//! Solving: which solver runs, and the check that every answer really solves.
//!
//! Three solvers, layered as design.md describes (principle 3, "correct first, short second,
//! optimal where it is affordable"):
//!
//! - [`commutator`]: the generic solver, for any puzzle whose moves form a group. Long solutions,
//!   always found.
//! - [`table`]: optimal solutions from a complete distance table, for small puzzles (the 2×2×2).
//! - [`twophase`]: Kociemba's two-phase algorithm for the 3×3×3: about twenty moves.
//!
//! Big cubes are solved in stages: the commutator library's parity stage first, then the cube's
//! corners (and, on odd cubes, its middle edges) by the 2×2×2 table or two-phase, using outer
//! layers only, and then the remaining centres and edges by pure 3-cycles, which leave the
//! corners alone. That is shorter than commutators throughout, though longer than a true
//! reduction method (centres, edge pairing, then the 3×3×3), which is still to come.
//!
//! The specialised solvers are accelerators (AGENTS.md): every solution, from any solver, is
//! applied to the state and checked to look solved before it is returned, and if a specialised
//! solver fails, the generic one takes over.

pub mod commutator;
pub mod coord;
pub mod moves;
pub mod table;
pub mod twophase;

use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

use crate::appearance::Appearance;
use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::rng::Rng;
use crate::state::{SolvedLooks, State};

use commutator::{CommutatorError, Library};
use moves::{Rotation, apply_turns, find_frame, inverse, rotations, single};
use table::{DistanceTable, TableOrbit};
use twophase::{CubeParts, TwoPhase};

/// The solvers a request may ask for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    /// The best this puzzle has: optimal for the 2×2×2, two-phase for the 3×3×3, staged for
    /// bigger cubes, commutators for anything else.
    Auto,
    /// An optimal solution from a distance table, where the puzzle is small enough.
    Optimal,
    /// Kociemba's two-phase algorithm (3×3×3).
    TwoPhase,
    /// A big cube in stages: corners by the small-cube solvers, the rest by commutators.
    Staged,
    /// The generic solver.
    Commutator,
}

/// A solution, and how it was found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Solution {
    /// The solver that produced it (never [`Method::Auto`]).
    pub method: Method,
    /// Whether it is known to be as short as possible in the half-turn metric.
    pub optimal: bool,
    /// The turns, to apply in order.
    pub turns: Vec<Turn>,
}

/// Why there is no solution.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SolveError {
    /// The caller cancelled.
    Cancelled,
    /// The requested solver does not apply to this puzzle.
    Unavailable(String),
    /// Every solver that applies failed. A message for a developer: this is a bug.
    Failed(String),
}

impl From<CommutatorError> for SolveError {
    fn from(e: CommutatorError) -> Self {
        match e {
            CommutatorError::Cancelled => Self::Cancelled,
            CommutatorError::Unsolvable(m) => Self::Failed(m),
        }
    }
}

/// Two-phase stops searching at a solution this short.
pub const TWO_PHASE_TARGET: u32 = 20;
/// Two-phase stops looking for a shorter solution after this many nodes.
pub const TWO_PHASE_BUDGET: u64 = 2_000_000;

/// The parts of a puzzle that make it a cube of side `n`, found from its structure.
#[derive(Clone, Copy, Debug)]
struct CubeShape {
    n: usize,
    corners: usize,
    /// The twelve middle edges of an odd cube.
    midges: Option<usize>,
    /// The six middle centres of an odd cube.
    centres: Option<usize>,
}

impl CubeShape {
    fn of(puzzle: &CompiledPuzzle) -> Option<Self> {
        if puzzle.axes.len() != 3 || puzzle.axes.iter().any(|a| a.order != 4) {
            return None;
        }
        let n = puzzle.axes[0].layer_count();
        if puzzle.axes.iter().any(|a| a.layer_count() != n) {
            return None;
        }
        let find = |size: usize, stickers: usize| {
            puzzle
                .orbits
                .iter()
                .position(|o| o.pieces.len() == size && o.stickers_per_piece == stickers)
        };
        let corners = find(8, 3)?;
        let odd = n % 2 == 1;
        Some(Self {
            n,
            corners,
            midges: if odd { find(12, 2) } else { None },
            centres: if odd { find(6, 1) } else { None },
        })
    }
}

/// The solvers' tables for one puzzle, built the first time they are needed and kept.
///
/// They hold no reference to the puzzle: every call passes the same compiled puzzle in. Built
/// once per puzzle per process (the service keeps one per puzzle it has seen; a browser tab keeps
/// one in its solver worker).
#[derive(Default)]
pub struct Solvers {
    rotations: OnceLock<Vec<Rotation>>,
    library: OnceLock<Arc<Library>>,
    table: OnceLock<Result<Arc<DistanceTable>, String>>,
    two_phase: OnceLock<Result<Arc<TwoPhase>, String>>,
}

impl Solvers {
    /// No tables yet.
    pub fn new() -> Self {
        Self::default()
    }

    fn rotations(&self, puzzle: &CompiledPuzzle) -> &[Rotation] {
        self.rotations.get_or_init(|| rotations(puzzle))
    }

    fn library(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Arc<Library>, SolveError> {
        if let Some(lib) = self.library.get() {
            return Ok(Arc::clone(lib));
        }
        let lib = Arc::new(Library::build(
            puzzle,
            appearance,
            &generic_moves(puzzle),
            on_progress,
        )?);
        Ok(Arc::clone(self.library.get_or_init(|| lib)))
    }

    /// The corner table: the whole 2×2×2, or the corners of an even cube, turned by the three
    /// outer layers away from the reference corner.
    fn table(&self, puzzle: &CompiledPuzzle) -> Result<Arc<DistanceTable>, SolveError> {
        self.table
            .get_or_init(|| {
                let shape = CubeShape::of(puzzle).ok_or("not a cube")?;
                let reference = &puzzle.pieces[puzzle.reference_piece];
                if reference.orbit != shape.corners {
                    return Err("the reference piece is not a corner".to_owned());
                }
                let moves: Vec<Turn> = (0..3)
                    .flat_map(|axis| {
                        let far = if reference.layers[axis] == 0 {
                            shape.n - 1
                        } else {
                            0
                        };
                        (1..4).map(move |a| single(axis, far, a))
                    })
                    .collect();
                let spec = TableOrbit {
                    orbit: shape.corners,
                    fixed: vec![reference.index_in_orbit],
                    orientation: true,
                };
                DistanceTable::build(puzzle, &[spec], &moves).map(Arc::new)
            })
            .clone()
            .map_err(SolveError::Unavailable)
    }

    fn two_phase(&self, puzzle: &CompiledPuzzle) -> Result<Arc<TwoPhase>, SolveError> {
        self.two_phase
            .get_or_init(|| {
                let shape = CubeShape::of(puzzle).ok_or("not a cube")?;
                let edges = shape.midges.ok_or("an even cube has no middle edges")?;
                let parts = CubeParts {
                    corners: shape.corners,
                    edges,
                    ud_axis: 1,
                };
                TwoPhase::new(puzzle, parts).map(Arc::new)
            })
            .clone()
            .map_err(SolveError::Unavailable)
    }

    /// Solves `state`, which must be reachable (it came from moves).
    pub fn solve(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        method: Method,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Solution, SolveError> {
        let shape = CubeShape::of(puzzle);
        let chosen = match method {
            Method::Auto => match shape.map(|s| s.n) {
                Some(2) => Method::Optimal,
                Some(3) => Method::TwoPhase,
                Some(_) => Method::Staged,
                None => Method::Commutator,
            },
            m => m,
        };
        let looks = SolvedLooks::new(puzzle, appearance);
        if looks.is_solved(state, puzzle, appearance) {
            // Nothing to do, which no solver can beat.
            return Ok(Solution {
                method: chosen,
                optimal: true,
                turns: Vec::new(),
            });
        }
        let verify = |turns: Vec<Turn>, method: Method, optimal: bool| {
            let mut s = state.clone();
            apply_turns(puzzle, &mut s, &turns);
            if looks.is_solved(&s, puzzle, appearance) {
                Ok(Solution {
                    method,
                    optimal,
                    turns,
                })
            } else {
                Err(SolveError::Failed(format!(
                    "the {method:?} solver's answer does not solve the puzzle"
                )))
            }
        };
        let attempt = match chosen {
            Method::Optimal => self
                .solve_with_table(puzzle, state)
                .and_then(|t| verify(t, Method::Optimal, true)),
            Method::TwoPhase => self
                .solve_two_phase(puzzle, state, on_progress)
                .and_then(|t| verify(t, Method::TwoPhase, false)),
            Method::Staged => self
                .solve_staged(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::Staged, false)),
            Method::Commutator | Method::Auto => self
                .solve_generic(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::Commutator, false)),
        };
        match attempt {
            Ok(solution) => Ok(solution),
            Err(SolveError::Cancelled) => Err(SolveError::Cancelled),
            // Asked for by name and not available: say so rather than solve another way.
            Err(SolveError::Unavailable(m)) if method != Method::Auto => {
                Err(SolveError::Unavailable(m))
            }
            Err(_) if chosen != Method::Commutator => {
                let turns = self.solve_generic(puzzle, appearance, state, on_progress)?;
                verify(turns, Method::Commutator, false)
            }
            Err(e) => Err(e),
        }
    }

    /// Rotates the state so the reference piece is at home, untwisted.
    fn reference_frame(&self, puzzle: &CompiledPuzzle, state: &State) -> (usize, State) {
        let reference = &puzzle.pieces[puzzle.reference_piece];
        let (orbit, index) = (reference.orbit, reference.index_in_orbit);
        find_frame(puzzle, self.rotations(puzzle), state, |s| {
            let o = &s.orbits[orbit];
            o.pieces[index] as usize == index && o.orientations[index] == 0
        })
        .expect("some rotation brings the reference piece home")
    }

    /// The turns of a frame's solution, renamed back to the state as it was.
    fn unframe(&self, puzzle: &CompiledPuzzle, rotation: usize, turns: &[Turn]) -> Vec<Turn> {
        let r = &self.rotations(puzzle)[rotation];
        turns.iter().map(|t| r.rename(t)).collect()
    }

    fn solve_with_table(
        &self,
        puzzle: &CompiledPuzzle,
        state: &State,
    ) -> Result<Vec<Turn>, SolveError> {
        let shape = CubeShape::of(puzzle).ok_or(SolveError::Unavailable(
            "optimal solving is for the 2×2×2".into(),
        ))?;
        if shape.n != 2 {
            return Err(SolveError::Unavailable(
                "optimal solving is for the 2×2×2 (the 3×3×3 comes with the server's tables)"
                    .into(),
            ));
        }
        let table = self.table(puzzle)?;
        let (r, framed) = self.reference_frame(puzzle, state);
        let turns = table
            .solve(&framed)
            .ok_or_else(|| SolveError::Failed("the state is not in the 2×2×2 table".into()))?;
        Ok(self.unframe(puzzle, r, &turns))
    }

    fn solve_two_phase(
        &self,
        puzzle: &CompiledPuzzle,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let shape = CubeShape::of(puzzle)
            .filter(|s| s.n == 3)
            .ok_or_else(|| SolveError::Unavailable("two-phase is for the 3×3×3".into()))?;
        let tp = self.two_phase(puzzle)?;
        let centres = shape.centres.expect("an odd cube has middle centres");
        let (r, framed) = find_frame(puzzle, self.rotations(puzzle), state, |s| {
            s.orbits[centres]
                .pieces
                .iter()
                .enumerate()
                .all(|(i, &p)| p as usize == i)
        })
        .expect("some rotation brings the centres home");
        let turns = tp
            .solve(&framed, TWO_PHASE_TARGET, TWO_PHASE_BUDGET, on_progress)
            .map_err(|_| SolveError::Cancelled)?;
        Ok(self.unframe(puzzle, r, &turns))
    }

    fn solve_staged(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let shape = CubeShape::of(puzzle).filter(|s| s.n >= 4).ok_or_else(|| {
            SolveError::Unavailable("staged solving is for cubes from 4×4×4".into())
        })?;
        let lib = self.library(puzzle, appearance, on_progress)?;
        let (r, mut s) = self.reference_frame(puzzle, state);
        let small: Vec<usize> = [Some(shape.corners), shape.midges]
            .into_iter()
            .flatten()
            .collect();
        let rest: Vec<usize> = (0..puzzle.orbits.len())
            .filter(|o| !small.contains(o))
            .collect();
        let (rigid, others): (Vec<usize>, Vec<usize>) =
            rest.iter().partition(|&&o| lib.is_rigid(o));
        // The corner table needs the reference corner where it is.
        let reference = &puzzle.pieces[puzzle.reference_piece];
        let keep = [(reference.orbit, reference.index_in_orbit)];
        let mut turns: Vec<Turn> = lib
            .parity_stage(puzzle, appearance, &mut s, &rigid, &others, &keep)?
            .into_iter()
            .map(|m| lib.turn(m).clone())
            .collect();
        let small_turns = if shape.n % 2 == 0 {
            self.table(puzzle)?.solve(&s).ok_or_else(|| {
                SolveError::Failed("the corners are not in the corner table".into())
            })?
        } else {
            let tp = self.two_phase(puzzle)?;
            tp.solve(&s, TWO_PHASE_TARGET, TWO_PHASE_BUDGET, on_progress)
                .map_err(|_| SolveError::Cancelled)?
        };
        apply_turns(puzzle, &mut s, &small_turns);
        turns.extend(small_turns);
        turns.extend(
            lib.solve_orbits(puzzle, appearance, &mut s, &others)?
                .into_iter()
                .map(|m| lib.turn(m).clone()),
        );
        Ok(self.unframe(puzzle, r, &turns))
    }

    fn solve_generic(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let lib = self.library(puzzle, appearance, on_progress)?;
        let (r, mut s) = self.reference_frame(puzzle, state);
        let (rigid, others): (Vec<usize>, Vec<usize>) =
            (0..puzzle.orbits.len()).partition(|&o| lib.is_rigid(o));
        let mut indices = lib.parity_stage(puzzle, appearance, &mut s, &rigid, &others, &[])?;
        indices.extend(lib.solve_orbits(puzzle, appearance, &mut s, &others)?);
        let turns: Vec<Turn> = indices.into_iter().map(|m| lib.turn(m).clone()).collect();
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// A uniformly random state, where a solver can then solve it quickly: every state of the
    /// 2×2×2 and of the 3×3×3. `None` for other puzzles, which are scrambled by random moves.
    pub fn random_state(&self, puzzle: &CompiledPuzzle, seed: u64) -> Option<State> {
        let shape = CubeShape::of(puzzle)?;
        let mut rng = Rng::new(seed);
        match shape.n {
            2 => {
                let table = self.table(puzzle).ok()?;
                loop {
                    let index = rng.next_u64() % table.size();
                    // WCA: a 2×2×2 scramble needs at least four moves to solve.
                    let state = table.state(puzzle, index);
                    if table.distance(&state).is_some_and(|d| d >= 4) {
                        return Some(state);
                    }
                }
            }
            3 => {
                let tp = self.two_phase(puzzle).ok()?;
                Some(tp.random_state(puzzle, &mut rng))
            }
            _ => None,
        }
    }

    /// A random-state scramble: a random state's solution, inverted, renamed through the
    /// rotation that turns the most layers counted from the tip (`R U F` rather than `L D B`).
    pub fn random_state_scramble(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        seed: u64,
    ) -> Option<Vec<Turn>> {
        let mut seed = seed;
        loop {
            let state = self.random_state(puzzle, seed)?;
            let solution = self
                .solve(puzzle, appearance, &state, Method::Auto, &mut |_| {
                    ControlFlow::Continue(())
                })
                .ok()?;
            // WCA: at least two moves to solve.
            if solution.turns.len() < 2 {
                seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
                continue;
            }
            let scramble: Vec<Turn> = solution
                .turns
                .iter()
                .rev()
                .map(|t| inverse(puzzle, t))
                .collect();
            let best = self
                .rotations(puzzle)
                .iter()
                .map(|r| scramble.iter().map(|t| r.rename(t)).collect::<Vec<_>>())
                .max_by_key(|turns| turns.iter().filter(|t| *t.layers.start() == 0).count())
                .unwrap_or(scramble);
            return Some(best);
        }
    }
}

/// The generic solver's moves: every single-layer turn. Moves that turn the reference piece are
/// included: a 3×3×3's corner commutators need two opposite faces (`[R' D' R, U]`), and a pure
/// 3-cycle leaves the reference piece alone anyway unless it is one of the three.
fn generic_moves(puzzle: &CompiledPuzzle) -> Vec<Turn> {
    let mut moves = Vec::new();
    for (axis, info) in puzzle.axes.iter().enumerate() {
        for layer in 0..info.layer_count() {
            for amount in 1..info.order {
                moves.push(single(axis, layer, amount));
            }
        }
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::scramble::scramble;

    fn keep_going(_: Progress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn check(n: u32, method: Method, seeds: std::ops::Range<u64>) -> Vec<usize> {
        let p = compile(&cube(n).unwrap()).unwrap();
        let look = Appearance::plain(&p);
        let solvers = Solvers::new();
        let looks = SolvedLooks::new(&p, &look);
        seeds
            .map(|seed| {
                let mut state = State::solved(&p);
                crate::notation::apply(&p, &mut state, &scramble(&p, seed, p.scramble_length));
                let solution = solvers
                    .solve(&p, &look, &state, method, &mut keep_going)
                    .unwrap_or_else(|e| panic!("{n}: {e:?}"));
                let mut s = state.clone();
                apply_turns(&p, &mut s, &solution.turns);
                assert!(looks.is_solved(&s, &p, &look), "{n} seed {seed}");
                solution.turns.len()
            })
            .collect()
    }

    #[test]
    fn the_two_by_two_is_solved_optimally() {
        let lengths = check(2, Method::Auto, 0..10);
        assert!(lengths.iter().all(|&l| l <= 11), "{lengths:?}");
    }

    #[test]
    fn the_three_by_three_is_solved_by_two_phase() {
        let lengths = check(3, Method::Auto, 0..5);
        assert!(lengths.iter().all(|&l| l <= 24), "{lengths:?}");
    }

    #[test]
    fn commutators_solve_small_cubes() {
        for n in 2..=5 {
            check(n, Method::Commutator, 0..3);
        }
    }

    #[test]
    fn big_cubes_are_solved_in_stages() {
        for n in 4..=5 {
            check(n, Method::Staged, 0..3);
        }
    }

    #[test]
    fn a_solved_state_needs_nothing_and_a_wrong_method_says_so() {
        let p = compile(&cube(4).unwrap()).unwrap();
        let look = Appearance::plain(&p);
        let solvers = Solvers::new();
        let s = State::solved(&p);
        let none = solvers
            .solve(&p, &look, &s, Method::Auto, &mut keep_going)
            .unwrap();
        assert!(none.turns.is_empty());
        let mut t = s.clone();
        t.apply_turn(&p, 0, 0..=0, 1);
        assert!(matches!(
            solvers.solve(&p, &look, &t, Method::TwoPhase, &mut keep_going),
            Err(SolveError::Unavailable(_))
        ));
    }

    #[test]
    fn random_state_scrambles_scramble() {
        for n in [2, 3] {
            let p = compile(&cube(n).unwrap()).unwrap();
            let look = Appearance::plain(&p);
            let solvers = Solvers::new();
            let looks = SolvedLooks::new(&p, &look);
            let a = solvers.random_state_scramble(&p, &look, 3).unwrap();
            assert_eq!(a, solvers.random_state_scramble(&p, &look, 3).unwrap());
            let mut s = State::solved(&p);
            apply_turns(&p, &mut s, &a);
            assert!(!looks.is_solved(&s, &p, &look));
            assert!(a.len() <= if n == 2 { 11 } else { 24 });
        }
    }
}
