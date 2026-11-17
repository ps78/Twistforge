//! Solving: which solver runs, and the check that every answer really solves.
//!
//! Three solvers, layered as design.md describes (principle 3, "correct first, short second,
//! optimal where it is affordable"):
//!
//! - [`commutator`]: the generic solver, for any puzzle whose moves form a group. Long solutions,
//!   always found.
//! - [`table`]: optimal solutions from a complete distance table, for small puzzles (the 2×2×2,
//!   and the Pyraminx's edges and axial pieces, searched together with its tips).
//! - [`skewb`]: optimal solutions for the Skewb mechanism (the Skewb, the Skewb Ultimate, the
//!   Skewb Diamond), searched with one distance table per orbit as the bound.
//! - [`twophase`]: Kociemba's two-phase algorithm for the 3×3×3: about twenty moves.
//! - [`poses`]: optimal solutions for small jamming puzzles (the bandaged cubes, the 2×2×3), from
//!   a complete distance table over their states, which are no group.
//! - [`shapes`]: jamming puzzles too big for that (the cuboids): the shape restored, then the
//!   colours solved in the group of turn sequences that keep the shape, by the solvers above on
//!   the shape-keeping turns where they can, and otherwise by [`words`], word tables over a
//!   stabiliser chain, which work for any group.
//! - [`square`]: the Square-2, whose turns never jam: read as a permutation of its 24 wedges
//!   and solved by 3-cycles.
//! - [`free`]: how the shape is restored on the bigger ones. The turns nothing ever blocks form
//!   a group; they are compiled as an ordinary puzzle (a 4×4×6's are a 4×4×4's), the scrambled
//!   shape is read as one of its states, and the solvers above solve it by look. Where they do
//!   not reach the shape, [`shapes`] searches.
//!
//! The 4×4×4 and the 5×5×5 are solved by true reduction ([`reduce`], [`reduce5`]): centres,
//! edges paired, then the 3×3×3. Bigger cubes are solved in stages: the commutator library's
//! parity stage first, then the cube's corners (and, on odd cubes, its middle edges) by the
//! 2×2×2 table or two-phase, using outer layers only, and then the remaining centres and edges
//! by pure 3-cycles, which leave the corners alone. That is shorter than commutators
//! throughout, though longer than reduction.
//!
//! The specialised solvers are accelerators (AGENTS.md): every solution, from any solver, is
//! applied to the state and checked to look solved before it is returned, and if a specialised
//! solver fails, the generic one takes over.

pub mod centres;
pub mod commutator;
pub mod coord;
pub mod edges;
pub mod free;
pub mod moves;
pub mod optimal;
pub mod poses;
pub mod reduce;
pub mod reduce5;
pub mod shapes;
pub mod skewb;
pub mod square;
pub mod table;
pub mod twophase;
pub mod words;

use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

use crate::appearance::Appearance;
use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::rng::Rng;
use crate::state::{SolvedLooks, State};

use commutator::{CommutatorError, Library};
use moves::{Rotation, TurnMove, apply_turns, block, find_frame, inverse, rotations, single};
use table::{DistanceTable, TableOrbit};

use crate::jam::PoseState;
use poses::{MAX_POSE_STATES, PoseTable};
use shapes::ShapeSolver;
use skewb::{SkewbParts, SkewbShape};
use square::SquareParts;
use twophase::{CubeParts, TwoPhase};

/// The optimal 3×3×3 solver's tables, once a process has installed them. They are 115 MB or
/// 1.7 GB and take seconds to a minute to build, so they are not built on demand: the service reads them from a file at
/// start (or builds and saves them once), and [`Method::Optimal`] on the 3×3×3 answers
/// "unavailable" until then, as it does in the browser.
static OPTIMAL_333: std::sync::OnceLock<Arc<optimal::Optimal>> = std::sync::OnceLock::new();

/// Installs the optimal 3×3×3 solver's tables for every solve in this process. Only the first call
/// counts: the tables never change.
pub fn install_optimal(tables: Arc<optimal::Optimal>) {
    let _ = OPTIMAL_333.set(tables);
}

/// Whether [`install_optimal`] has been called.
pub fn optimal_installed() -> bool {
    OPTIMAL_333.get().is_some()
}

/// Waits for the one optimal search allowed at a time, asking `on_progress` every so often whether
/// to stop waiting. The guard lets the next one in when it is dropped.
#[cfg(feature = "threads")]
fn optimal_turn(
    on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
) -> Result<std::sync::MutexGuard<'static, ()>, SolveError> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    loop {
        match ONE_AT_A_TIME.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(p)) => return Ok(p.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => {
                if on_progress(Progress { depth: 0, nodes: 0 }).is_break() {
                    return Err(SolveError::Cancelled);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
}

/// The solvers a request may ask for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    /// The best this puzzle has: optimal for the 2×2×2, the Pyraminx and the Skewbs, two-phase
    /// for the 3×3×3, reduction for bigger cubes, commutators for anything else.
    Auto,
    /// An optimal solution from a distance table, where the puzzle is small enough.
    Optimal,
    /// Kociemba's two-phase algorithm (3×3×3).
    TwoPhase,
    /// A big cube in stages: corners by the small-cube solvers, the rest by commutators.
    Staged,
    /// A big cube reduced: centres, edges paired, then the 3×3×3 by two-phase ([`reduce`] for
    /// the 4×4×4, [`reduce5`] for the 5×5×5, [`centres`] then [`edges`] from 6×6×6).
    Reduction,
    /// The generic solver.
    Commutator,
    /// A jamming puzzle too big for a table: the shape first, then the colours ([`shapes`]).
    Shape,
}

/// A solution, and how it was found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Solution {
    /// The solver that produced it (never [`Method::Auto`]).
    pub method: Method,
    /// Whether it is known to be as short as possible: in the half-turn metric, or on a jamming
    /// puzzle in moves of one block each.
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

/// A commutator failure in the caller's terms: a state it cannot solve is a solver failure, a
/// puzzle beyond its reach means the method is unavailable.
impl From<CommutatorError> for SolveError {
    fn from(e: CommutatorError) -> Self {
        match e {
            CommutatorError::Cancelled => Self::Cancelled,
            CommutatorError::Unsolvable(m) => Self::Failed(m),
            CommutatorError::OutOfReach(m) => Self::Unavailable(m),
        }
    }
}

/// A jamming puzzle's solution, made again with the full rules on `state` and checked by look
/// before it is returned: what every jamming solver's answer goes through.
fn checked(
    puzzle: &CompiledPuzzle,
    state: &PoseState,
    method: Method,
    optimal: bool,
    turns: Vec<Turn>,
) -> Result<Solution, SolveError> {
    let mut check = state.clone();
    for turn in &turns {
        check
            .turn(puzzle, turn)
            .map_err(|b| SolveError::Failed(format!("a turn of the solution is blocked: {b}")))?;
    }
    if !check.is_solved(puzzle) {
        return Err(SolveError::Failed(format!(
            "the {method:?} solver's answer does not look solved"
        )));
    }
    Ok(Solution {
        method,
        optimal,
        turns,
    })
}

/// Two-phase stops searching at a solution this short.
pub const TWO_PHASE_TARGET: u32 = 20;
/// Two-phase stops looking for a shorter solution after this many nodes.
pub const TWO_PHASE_BUDGET: u64 = 2_000_000;
/// The same where the centres' spins show and come home in the same search: a few moves more
/// are needed, so a solution this short is short enough.
pub const TWO_PHASE_SPINS_TARGET: u32 = 24;

/// The corners, middle edges and U–D axis of a 3×3×3, as the two-phase and optimal solvers take
/// them; `None` for any other puzzle.
pub fn three_by_three_parts(puzzle: &CompiledPuzzle) -> Option<CubeParts> {
    let shape = CubeShape::of(puzzle).filter(|s| s.n == 3)?;
    Some(CubeParts {
        corners: shape.corners,
        edges: shape.midges?,
        ud_axis: 1,
        centres: None,
    })
}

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
    /// Recognises a cube by its structure alone (three axes of order 4 with `n` layers each, eight
    /// three-sticker corners), so a cube from any generator gets the cube solvers. `None`
    /// otherwise.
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

/// The parts of a puzzle that make it a classic Pyraminx, found from its structure: four axes of
/// order 3 with three layers, and orbits of six edges, four axial pieces and four tips.
#[derive(Clone, Copy, Debug)]
struct PyraminxShape {
    edges: usize,
    axials: usize,
    tips: usize,
}

impl PyraminxShape {
    /// Recognises a classic Pyraminx by its structure alone, telling tips from axial pieces by the
    /// layer they sit in. `None` for any other puzzle.
    fn of(puzzle: &CompiledPuzzle) -> Option<Self> {
        if puzzle.axes.len() != 4
            || puzzle
                .axes
                .iter()
                .any(|a| a.order != 3 || a.layer_count() != 3)
            || puzzle.orbits.len() != 3
        {
            return None;
        }
        let edges = puzzle
            .orbits
            .iter()
            .position(|o| o.pieces.len() == 6 && o.stickers_per_piece == 2)?;
        // A tip lies in the first layer of one axis, an axial piece in the second.
        let holds = |orbit: usize, layer: usize| {
            puzzle.orbits[orbit]
                .pieces
                .iter()
                .all(|&p| puzzle.pieces[p].layers.contains(&layer))
        };
        let of_four = |layer: usize| {
            (0..3).find(|&o| {
                puzzle.orbits[o].pieces.len() == 4
                    && puzzle.orbits[o].stickers_per_piece == 3
                    && holds(o, layer)
            })
        };
        Some(Self {
            edges,
            axials: of_four(1)?,
            tips: of_four(0)?,
        })
    }
}

/// What the Pyraminx's optimal solver needs: a table of its edges and axial pieces under the four
/// vertex turns, and the sixteen turns it searches with.
#[derive(Debug)]
struct PyraminxParts {
    shape: PyraminxShape,
    table: DistanceTable,
    /// The four vertex turns and four tip turns, each both ways. The first `table_moves` are the
    /// table's own, in its order.
    moves: Vec<TurnMove>,
    table_moves: usize,
    /// What each move does to each tip's twist.
    tip_twists: Vec<[u8; 4]>,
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
    /// Two-phase with the centres' spins, for a 3×3×3 on which they show.
    two_phase_spins: OnceLock<Result<Arc<TwoPhase>, String>>,
    pyraminx: OnceLock<Result<Arc<PyraminxParts>, String>>,
    skewb: OnceLock<Result<Arc<SkewbParts>, String>>,
    poses: OnceLock<Result<Arc<PoseTable>, String>>,
    shapes: OnceLock<Result<Arc<ShapeSolver>, String>>,
    square: OnceLock<Result<Arc<SquareParts>, String>>,
    reduction: OnceLock<Result<Arc<reduce::Reduction>, String>>,
    reduction5: OnceLock<Result<Arc<reduce5::Reduction5>, String>>,
    /// The centres of a cube from 6×6×6.
    centres: OnceLock<Result<Arc<centres::Centres>, String>>,
    /// The edges of a cube from 6×6×6.
    edges: OnceLock<Result<Arc<edges::Edges>, String>>,
}

impl Solvers {
    /// No tables yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The distance table of a small jamming puzzle, built on first use (reporting progress, and
    /// cancellable) and kept; a puzzle too big for one is remembered as such.
    fn pose_table(
        &self,
        puzzle: &CompiledPuzzle,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Arc<PoseTable>, SolveError> {
        if let Some(table) = self.poses.get() {
            return table.clone().map_err(SolveError::Unavailable);
        }
        let built = match PoseTable::build(puzzle, on_progress) {
            Ok(table) => Ok(Arc::new(table)),
            Err(SolveError::Unavailable(m)) => Err(m),
            Err(e) => return Err(e),
        };
        self.poses
            .get_or_init(|| built)
            .clone()
            .map_err(SolveError::Unavailable)
    }

    /// The shape solver of a jamming puzzle, built on first use (reporting progress, and
    /// cancellable) and kept.
    fn shape_solver(
        &self,
        puzzle: &CompiledPuzzle,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Arc<ShapeSolver>, SolveError> {
        if let Some(solver) = self.shapes.get() {
            return solver.clone().map_err(SolveError::Unavailable);
        }
        let built = match ShapeSolver::build(puzzle, on_progress) {
            Ok(solver) => Ok(Arc::new(solver)),
            Err(SolveError::Unavailable(m)) => Err(m),
            Err(e) => return Err(e),
        };
        self.shapes
            .get_or_init(|| built)
            .clone()
            .map_err(SolveError::Unavailable)
    }

    /// Whether a jamming puzzle is small enough for a complete table ([`poses`]): every bandaged
    /// puzzle, which the shape solver's group cannot hold, and any other whose shapes are all
    /// known and whose states, up to a turn of the whole puzzle, fit.
    fn fits_a_table(
        &self,
        puzzle: &CompiledPuzzle,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<bool, SolveError> {
        let jam = puzzle.jamming.as_ref().expect("a jamming puzzle");
        if !jam.bandages.is_empty() {
            return Ok(true);
        }
        let shapes = self.shape_solver(puzzle, on_progress)?;
        if !shapes.complete {
            return Ok(false);
        }
        // Labelled states over the 24 turns of the whole puzzle: a bound on the table's size,
        // which tells states apart only by look and up to such a turn.
        let states: f64 = shapes
            .order()
            .mul_small(shapes.near_shapes() as u32)
            .to_string()
            .parse()
            .unwrap_or(f64::INFINITY);
        Ok(states <= (MAX_POSE_STATES * jam.poses.len()) as f64)
    }

    /// Solves a jamming puzzle's state. [`Method::Optimal`] (and [`Method::Auto`] where the
    /// puzzle is small enough) uses a distance table over every state ([`poses`]): optimal, in
    /// moves of one block each. [`Method::Shape`] (and [`Method::Auto`] otherwise) restores the
    /// shape and then solves the colours ([`shapes`]). Either way the solution is made again
    /// with the full rules and checked by look before it is returned.
    pub fn solve_poses(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        method: Method,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Solution, SolveError> {
        // The Square-2 is a permutation puzzle in disguise: 3-cycles of its wedges.
        if let Ok(parts) = self.square(puzzle) {
            if !matches!(method, Method::Auto | Method::Commutator) {
                return Err(SolveError::Unavailable(
                    "the Square-2 is solved by 3-cycles of its wedges".into(),
                ));
            }
            let turns = if state.is_solved(puzzle) {
                Vec::new()
            } else {
                parts.solve(puzzle, state).map_err(SolveError::Failed)?
            };
            return checked(puzzle, state, Method::Commutator, false, turns);
        }
        let chosen = match method {
            Method::Optimal | Method::Shape => method,
            Method::Auto if self.fits_a_table(puzzle, on_progress)? => Method::Optimal,
            Method::Auto => Method::Shape,
            _ => {
                return Err(SolveError::Unavailable(
                    "a jamming puzzle is solved from a distance table (optimal) or shape first"
                        .into(),
                ));
            }
        };
        if state.is_solved(puzzle) {
            return Ok(Solution {
                method: chosen,
                optimal: true,
                turns: Vec::new(),
            });
        }
        let (turns, optimal) = if chosen == Method::Optimal {
            let table = self.pose_table(puzzle, on_progress)?;
            let turns = table.solve(puzzle, state).map_err(SolveError::Failed)?;
            (turns, table.optimal)
        } else if PoseState::grid_to_solved(puzzle).is_empty() {
            let shapes = self.shape_solver(puzzle, on_progress)?;
            (shapes.solve(puzzle, state, on_progress)?, false)
        } else {
            (self.solve_off_grid(puzzle, state, on_progress)?, false)
        };
        checked(puzzle, state, chosen, optimal, turns)
    }

    /// Solves a puzzle whose solved state has layers off the grid (a ghost puzzle, where only
    /// one axis turns until they are turned back): its layers turned onto the grid, the shape
    /// solver to the grid state, where every layer turns, any turn of the whole puzzle taken
    /// back, and the layers turned out again. The whole turn is found by trying them, the
    /// shortest first: the grid state looks like itself only one way, but the shape solver
    /// takes it as solved however it is turned.
    fn solve_off_grid(
        &self,
        puzzle: &CompiledPuzzle,
        state: &PoseState,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let mut turns = state.onto_grid(puzzle);
        let mut now = state.clone();
        for t in &turns {
            now.turn(puzzle, t)
                .map_err(|b| SolveError::Failed(format!("onto the grid: {b}")))?;
        }
        if !now.looks_like_grid(puzzle) {
            let shapes = self.shape_solver(puzzle, on_progress)?;
            let solved = shapes.solve(puzzle, &now, on_progress)?;
            for t in &solved {
                now.turn(puzzle, t)
                    .map_err(|b| SolveError::Failed(format!("to the grid: {b}")))?;
            }
            turns.extend(solved);
        }
        let out = PoseState::grid_to_solved(puzzle);
        // Turns of the whole puzzle, every axis by its coarse steps (a quarter), up to three.
        let wholes: Vec<Turn> = puzzle
            .axes
            .iter()
            .enumerate()
            .flat_map(|(axis, a)| {
                let quarter = a.order / 4;
                (1..4).map(move |k| Turn {
                    axis,
                    layers: 0..=a.layer_count() - 1,
                    amount: k * quarter.max(1),
                })
            })
            .collect();
        let mut words: Vec<Vec<Turn>> = vec![Vec::new()];
        let mut level: Vec<Vec<Turn>> = vec![Vec::new()];
        for _ in 0..3 {
            level = level
                .iter()
                .flat_map(|w| {
                    wholes.iter().map(move |t| {
                        let mut longer = w.clone();
                        longer.push(t.clone());
                        longer
                    })
                })
                .collect();
            words.extend(level.iter().cloned());
        }
        for word in words {
            let mut end = now.clone();
            if word.iter().chain(&out).all(|t| end.turn(puzzle, t).is_ok()) && end.is_solved(puzzle)
            {
                turns.extend(word);
                turns.extend(out);
                return Ok(shapes::merge_turns(puzzle, turns));
            }
        }
        Err(SolveError::Failed(
            "the grid state was reached, but no turn of the whole puzzle stands it upright".into(),
        ))
    }

    /// The Square-2's solver, built on first use and kept; why not, for any other puzzle.
    fn square(&self, puzzle: &CompiledPuzzle) -> Result<Arc<SquareParts>, String> {
        self.square
            .get_or_init(|| SquareParts::build(puzzle).map(Arc::new))
            .clone()
    }

    /// The puzzle's whole-puzzle rotations, found once.
    fn rotations(&self, puzzle: &CompiledPuzzle) -> &[Rotation] {
        self.rotations.get_or_init(|| rotations(puzzle))
    }

    /// The commutator library, built on first use (reporting progress, and cancellable) and kept.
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
                    pinned: Vec::new(),
                    orientation: true,
                };
                DistanceTable::build(puzzle, &[spec], &moves).map(Arc::new)
            })
            .clone()
            .map_err(SolveError::Unavailable)
    }

    /// The Pyraminx's table, over its edges (every arrangement and flip) and axial pieces (which
    /// only twist) under the turns of the two upper layers of each vertex. Its tips are not in
    /// it: they twist apart from everything, and the search looks after them.
    fn pyraminx(&self, puzzle: &CompiledPuzzle) -> Result<Arc<PyraminxParts>, SolveError> {
        self.pyraminx
            .get_or_init(|| {
                let shape = PyraminxShape::of(puzzle).ok_or("not a Pyraminx")?;
                let turns = |layers: std::ops::RangeInclusive<usize>| -> Vec<Turn> {
                    (0..4)
                        .flat_map(|axis| {
                            let layers = layers.clone();
                            (1..3).map(move |a| block(axis, layers.clone(), a))
                        })
                        .collect()
                };
                let upper = turns(0..=1);
                let specs = [
                    TableOrbit {
                        orbit: shape.edges,
                        fixed: Vec::new(),
                        pinned: Vec::new(),
                        orientation: true,
                    },
                    TableOrbit {
                        orbit: shape.axials,
                        fixed: Vec::new(),
                        pinned: (0..4).collect(),
                        orientation: true,
                    },
                ];
                let table = DistanceTable::build(puzzle, &specs, &upper)?;
                let table_moves = upper.len();
                let moves: Vec<TurnMove> = upper
                    .into_iter()
                    .chain(turns(0..=0))
                    .map(|t| TurnMove::new(puzzle, t))
                    .collect();
                // Tips never change place; a turn only twists them.
                let tip_twists = moves
                    .iter()
                    .map(|m| {
                        let t = &m.orbits[shape.tips];
                        let mut twists = [0u8; 4];
                        for (p, twist) in twists.iter_mut().enumerate() {
                            if t.targets[p] as usize != p {
                                return Err("a tip changed place".to_owned());
                            }
                            *twist = t.twists[p];
                        }
                        Ok(twists)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Arc::new(PyraminxParts {
                    shape,
                    table,
                    moves,
                    table_moves,
                    tip_twists,
                }))
            })
            .clone()
            .map_err(SolveError::Unavailable)
    }

    /// The two-phase tables for the corners and middle edges of an odd cube, built once. The 3×3×3
    /// solves with them, and staged solving uses them for the last stage of bigger odd cubes.
    /// With `spins`, the tables that bring a 3×3×3's centres' spins home in the same search, kept
    /// apart: they are larger, and only a puzzle whose centres show their spins needs them.
    fn two_phase(&self, puzzle: &CompiledPuzzle, spins: bool) -> Result<Arc<TwoPhase>, SolveError> {
        let tables = if spins {
            &self.two_phase_spins
        } else {
            &self.two_phase
        };
        tables
            .get_or_init(|| {
                let shape = CubeShape::of(puzzle).ok_or("not a cube")?;
                let edges = shape.midges.ok_or("an even cube has no middle edges")?;
                let parts = CubeParts {
                    corners: shape.corners,
                    edges,
                    ud_axis: 1,
                    centres: if spins { shape.centres } else { None },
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
                Some(n) if n >= 4 => Method::Reduction,
                Some(_) => Method::Staged,
                None if PyraminxShape::of(puzzle).is_some() => Method::Optimal,
                None if SkewbShape::of(puzzle).is_some() => Method::Optimal,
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
                .solve_with_table(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::Optimal, true)),
            Method::TwoPhase => self
                .solve_two_phase(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::TwoPhase, false)),
            Method::Staged => self
                .solve_staged(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::Staged, false)),
            Method::Reduction => self
                .solve_reduction(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::Reduction, false))
                .or_else(|e| match e {
                    // Reduction failing on a state is a bug to report, but the staged solver
                    // still answers before commutators do.
                    SolveError::Failed(_) if method == Method::Auto => self
                        .solve_staged(puzzle, appearance, state, on_progress)
                        .and_then(|t| verify(t, Method::Staged, false)),
                    e => Err(e),
                }),
            Method::Commutator | Method::Auto => self
                .solve_generic(puzzle, appearance, state, on_progress)
                .and_then(|t| verify(t, Method::Commutator, false)),
            Method::Shape => Err(SolveError::Unavailable(
                "shape first is for puzzles whose turns can jam".into(),
            )),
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

    /// The Pyraminx, optimally in its eight turns (the four vertices' upper layers and tips, both
    /// ways each): iterative deepening, with the table's exact distance for the edges and axial
    /// pieces as the bound, and the number of wrong tips (a move fixes at most one) as another.
    fn solve_pyraminx(
        &self,
        puzzle: &CompiledPuzzle,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let parts = self.pyraminx(puzzle)?;
        let axials = parts.shape.axials;
        // Hands never turn the base, so the axial pieces stay put; the frame makes them so.
        let (r, framed) = find_frame(puzzle, self.rotations(puzzle), state, |s| {
            s.orbits[axials]
                .pieces
                .iter()
                .enumerate()
                .all(|(i, &p)| p as usize == i)
        })
        .expect("some rotation brings the axial pieces home");

        let tips = &framed.orbits[parts.shape.tips];
        if tips
            .pieces
            .iter()
            .enumerate()
            .any(|(i, &p)| p as usize != i)
        {
            return Err(SolveError::Failed("a tip is out of place".into()));
        }
        let root = PyraminxNode {
            index: parts.table.index(&framed).ok_or_else(|| {
                SolveError::Failed("the Pyraminx's edges are not in its table".into())
            })?,
            tips: std::array::from_fn(|i| tips.orientations[i]),
        };
        let h0 = pyraminx_bound(&parts, &root).ok_or_else(|| {
            SolveError::Failed("the Pyraminx's edges are not in its table".into())
        })?;
        let mut nodes = 0u64;
        let mut found = Vec::new();
        for depth in h0.. {
            if on_progress(Progress { depth, nodes }).is_break() {
                return Err(SolveError::Cancelled);
            }
            found.clear();
            if pyraminx_search(
                &parts,
                root,
                depth,
                usize::MAX,
                &mut found,
                &mut nodes,
                on_progress,
            )? {
                break;
            }
        }
        let turns: Vec<Turn> = found.iter().map(|&m| parts.moves[m].turn.clone()).collect();
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// The optimal solver: the Pyraminx by its own table, the Skewbs by a search over a table per
    /// orbit, the 2×2×2 by the corner table. Any other
    /// puzzle is [`SolveError::Unavailable`].
    fn solve_with_table(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        if PyraminxShape::of(puzzle).is_some() {
            return self.solve_pyraminx(puzzle, state, on_progress);
        }
        if SkewbShape::of(puzzle).is_some() {
            let parts = self
                .skewb
                .get_or_init(|| SkewbParts::build(puzzle, appearance).map(Arc::new))
                .clone()
                .map_err(SolveError::Unavailable)?;
            let (r, framed) =
                find_frame(puzzle, self.rotations(puzzle), state, |s| parts.covers(s)).ok_or_else(
                    || SolveError::Failed("no turn of the whole Skewb holds its pieces".into()),
                )?;
            let turns = parts.solve(&framed, on_progress)?;
            return Ok(self.unframe(puzzle, r, &turns));
        }
        let shape = CubeShape::of(puzzle).ok_or(SolveError::Unavailable(
            "optimal solving is for the 2×2×2, the Pyraminx and the Skewbs".into(),
        ))?;
        if shape.n == 3 {
            return self.solve_optimal_333(puzzle, state, on_progress);
        }
        if shape.n != 2 {
            return Err(SolveError::Unavailable(
                "optimal solving is for the 2×2×2 and the 3×3×3".into(),
            ));
        }
        let table = self.table(puzzle)?;
        let (r, framed) = self.reference_frame(puzzle, state);
        let turns = table
            .solve(&framed)
            .ok_or_else(|| SolveError::Failed("the state is not in the 2×2×2 table".into()))?;
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// Solves a 3×3×3 by two-phase, after rotating the whole cube so its centres are home. Where
    /// the centres' spins show (a 3×3×3 whose every piece is told apart, as the free puzzle of a
    /// ghost cube is), the search brings them home with the corners and edges.
    fn solve_two_phase(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let shape = CubeShape::of(puzzle)
            .filter(|s| s.n == 3)
            .ok_or_else(|| SolveError::Unavailable("two-phase is for the 3×3×3".into()))?;
        let centres = shape.centres.expect("an odd cube has middle centres");
        let spins = appearance.shows_spin(puzzle, centres);
        let tp = self.two_phase(puzzle, spins)?;
        let (r, framed) = find_frame(puzzle, self.rotations(puzzle), state, |s| {
            s.orbits[centres]
                .pieces
                .iter()
                .enumerate()
                .all(|(i, &p)| p as usize == i)
        })
        .expect("some rotation brings the centres home");
        let target = if spins {
            TWO_PHASE_SPINS_TARGET
        } else {
            TWO_PHASE_TARGET
        };
        let turns = tp
            .solve(&framed, target, TWO_PHASE_BUDGET, on_progress)
            .map_err(|_| SolveError::Cancelled)?;
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// The 3×3×3 optimally, with the tables a process has installed ([`install_optimal`]): the
    /// state turned so its centres are home, solved on every core where the engine has threads,
    /// and the turns renamed back.
    fn solve_optimal_333(
        &self,
        puzzle: &CompiledPuzzle,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let optimal = OPTIMAL_333.get().ok_or_else(|| {
            SolveError::Unavailable(
                "the optimal 3×3×3 solver runs on the server, where its tables are loaded".into(),
            )
        })?;
        let shape = CubeShape::of(puzzle).filter(|s| s.n == 3).ok_or_else(|| {
            SolveError::Unavailable("the optimal tables are for the 3×3×3".into())
        })?;
        let centres = shape.centres.expect("an odd cube has middle centres");
        let (r, framed) = find_frame(puzzle, self.rotations(puzzle), state, |s| {
            s.orbits[centres]
                .pieces
                .iter()
                .enumerate()
                .all(|(i, &p)| p as usize == i)
        })
        .expect("some rotation brings the centres home");
        #[cfg(feature = "threads")]
        let turns = {
            // One optimal search at a time: each takes every core.
            let _turn = optimal_turn(on_progress)?;
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
            optimal.solve_parallel(&framed, threads, on_progress)
        };
        #[cfg(not(feature = "threads"))]
        let turns = optimal.solve(&framed, on_progress);
        let turns = turns.map_err(|_| SolveError::Cancelled)?;
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// Solves a cube from 4×4×4 in stages: the parity stage, then the corners (and middle edges) as
    /// a 2×2×2 or 3×3×3 would be, by table or two-phase, then every other orbit by commutators.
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
            let tp = self.two_phase(puzzle, false)?;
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

    /// Solves a 4×4×4 ([`reduce`]) or a 5×5×5 ([`reduce5`]) by reduction, and a bigger cube
    /// with its centres first ([`Solvers::solve_centres_first`]), the tables built on first use
    /// and kept.
    fn solve_reduction(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let n = CubeShape::of(puzzle).map(|s| s.n);
        if n == Some(5) {
            let parts = self
                .reduction5
                .get_or_init(|| reduce5::Reduction5::new(puzzle, appearance).map(Arc::new))
                .clone()
                .map_err(SolveError::Unavailable)?;
            return parts.solve(
                puzzle,
                appearance,
                self.rotations(puzzle),
                state,
                TWO_PHASE_TARGET,
                TWO_PHASE_BUDGET,
                on_progress,
            );
        }
        if n.is_some_and(|n| n >= 6) {
            return self.solve_centres_first(puzzle, appearance, state, on_progress);
        }
        if n != Some(4) {
            return Err(SolveError::Unavailable(
                "reduction is for cubes from 4×4×4".into(),
            ));
        }
        let parts = self
            .reduction
            .get_or_init(|| reduce::Reduction::new(puzzle, appearance).map(Arc::new))
            .clone()
            .map_err(SolveError::Unavailable)?;
        parts.solve(
            puzzle,
            appearance,
            self.rotations(puzzle),
            state,
            TWO_PHASE_TARGET,
            TWO_PHASE_BUDGET,
            on_progress,
        )
    }

    /// Solves a cube from 6×6×6 by reduction: the centres by search and by 3-cycles that are
    /// pure on the centres only, leaving every wing orbit even ([`centres`]); then the edges
    /// paired with sequences that keep the centres, and the 3×3×3 by two-phase ([`edges`]).
    /// Where the edges solver has no answer, the corners (and middle edges) follow by the
    /// small-cube solvers, whose face turns keep the centres, and the wings by pure 3-cycles.
    fn solve_centres_first(
        &self,
        puzzle: &CompiledPuzzle,
        appearance: &Appearance,
        state: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let shape = CubeShape::of(puzzle).filter(|s| s.n >= 6).ok_or_else(|| {
            SolveError::Unavailable("centres first is for cubes from 6×6×6".into())
        })?;
        let parts = self
            .centres
            .get_or_init(|| centres::Centres::new(puzzle).map(Arc::new))
            .clone()
            .map_err(SolveError::Unavailable)?;
        let lib = self.library(puzzle, appearance, on_progress)?;
        // The frame the colours' home faces are read in: an odd cube's middle centres home, an
        // even cube as it is (the first rotation is the identity).
        let (r, mut s) = find_frame(puzzle, self.rotations(puzzle), state, |s| {
            shape.centres.is_none_or(|c| {
                s.orbits[c]
                    .pieces
                    .iter()
                    .enumerate()
                    .all(|(i, &p)| p as usize == i)
            })
        })
        .expect("some rotation brings the centres home");
        let mut turns = parts.solve(puzzle, &mut s)?;
        // The edges paired and the 3×3×3, where that works; otherwise as the staged solver
        // goes on: corners, then wings by pure 3-cycles.
        let edges = self
            .edges
            .get_or_init(|| {
                edges::Edges::new(puzzle, appearance, self.rotations(puzzle)).map(Arc::new)
            })
            .clone();
        if let Ok(edges) = edges {
            let mut paired = s.clone();
            match edges.solve(
                puzzle,
                appearance,
                self.rotations(puzzle),
                &mut paired,
                TWO_PHASE_TARGET,
                TWO_PHASE_BUDGET,
                on_progress,
            ) {
                Ok(rest) => {
                    turns.extend(rest);
                    return Ok(self.unframe(puzzle, r, &turns));
                }
                Err(SolveError::Cancelled) => return Err(SolveError::Cancelled),
                Err(_) => {}
            }
        }
        let small_turns = if shape.n % 2 == 0 {
            // The corner table wants the reference corner home: face turns bring it there and
            // keep every face's centres on their face.
            let home = corner_home(puzzle, &s, shape.corners);
            apply_turns(puzzle, &mut s, &home);
            turns.extend(home);
            self.table(puzzle)?.solve(&s).ok_or_else(|| {
                SolveError::Failed("the corners are not in the corner table".into())
            })?
        } else {
            let tp = self.two_phase(puzzle, false)?;
            tp.solve(&s, TWO_PHASE_TARGET, TWO_PHASE_BUDGET, on_progress)
                .map_err(|_| SolveError::Cancelled)?
        };
        apply_turns(puzzle, &mut s, &small_turns);
        turns.extend(small_turns);
        let small = [Some(shape.corners), shape.midges, shape.centres];
        let others: Vec<usize> = (0..puzzle.orbits.len())
            .filter(|&o| !small.contains(&Some(o)) && !lib.is_rigid(o))
            .collect();
        turns.extend(
            lib.solve_orbits(puzzle, appearance, &mut s, &others)?
                .into_iter()
                .map(|m| lib.turn(m).clone()),
        );
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// The commutator solver, which works for every puzzle: places the rigid orbits first, then
    /// solves the others stage by stage, then twists whatever is left in place.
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
        let mut indices = place_rigid(&lib, puzzle, appearance, &mut s, &rigid, &others)?;
        indices.extend(lib.solve_orbits(puzzle, appearance, &mut s, &lib.stages(&others))?);
        indices.extend(lib.twist_alone(puzzle, &mut s));
        let turns: Vec<Turn> = indices.into_iter().map(|m| lib.turn(m).clone()).collect();
        Ok(self.unframe(puzzle, r, &turns))
    }

    /// A uniformly random state, where a solver can then solve it quickly: every state of the
    /// 2×2×2, the 3×3×3 and the Pyraminx. `None` for other puzzles, which are scrambled by random moves.
    pub fn random_state(&self, puzzle: &CompiledPuzzle, seed: u64) -> Option<State> {
        let mut rng = Rng::new(seed);
        if PyraminxShape::of(puzzle).is_some() {
            // Edges and axial pieces from a random reachable index, and every tip twisted at
            // random: uniform over the Pyraminx's 75 582 720 states.
            let parts = self.pyraminx(puzzle).ok()?;
            let mut state = loop {
                let index = rng.next_u64() % parts.table.size();
                if parts.table.reachable(index) {
                    break parts.table.state(puzzle, index);
                }
            };
            for o in &mut state.orbits[parts.shape.tips].orientations {
                *o = rng.below(3) as u8;
            }
            return Some(state);
        }
        let shape = CubeShape::of(puzzle)?;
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
                let tp = self.two_phase(puzzle, false).ok()?;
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

/// A Pyraminx position in the search: the table's index for the edges and axial pieces, and the
/// twist of each tip (a tip never leaves its place).
#[derive(Clone, Copy)]
struct PyraminxNode {
    index: u64,
    tips: [u8; 4],
}

/// A lower bound on the turns left: the table's exact distance for the edges and axial pieces, or
/// the wrong tips, which a turn fixes one of at most. `None` for an index the table cannot reach.
fn pyraminx_bound(parts: &PyraminxParts, node: &PyraminxNode) -> Option<u32> {
    let core = u32::from(parts.table.distance_at(node.index)?);
    let tips = node.tips.iter().filter(|&&o| o != 0).count() as u32;
    Some(core.max(tips))
}

/// Depth-first search for [`Solvers::solve_pyraminx`]: whether `node` can be solved in `left`
/// turns, leaving the turns in `path`.
fn pyraminx_search(
    parts: &PyraminxParts,
    node: PyraminxNode,
    left: u32,
    last: usize,
    path: &mut Vec<usize>,
    nodes: &mut u64,
    on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
) -> Result<bool, SolveError> {
    let Some(h) = pyraminx_bound(parts, &node) else {
        return Ok(false);
    };
    if h == 0 {
        return Ok(true);
    }
    if h > left {
        return Ok(false);
    }
    for (m, mv) in parts.moves.iter().enumerate() {
        // Two turns of the same layers in a row are one turn, which a shorter solution has.
        if last != usize::MAX {
            let before = &parts.moves[last].turn;
            if before.axis == mv.turn.axis && before.layers == mv.turn.layers {
                continue;
            }
        }
        *nodes += 1;
        if *nodes % 65_536 == 0
            && on_progress(Progress {
                depth: left,
                nodes: *nodes,
            })
            .is_break()
        {
            return Err(SolveError::Cancelled);
        }
        // The first eight turns are the table's own; a tip turn leaves the table's part alone.
        let index = if m < parts.table_moves {
            parts.table.step_index(node.index, m)
        } else {
            node.index
        };
        let mut tips = node.tips;
        for (tip, twist) in tips.iter_mut().zip(parts.tip_twists[m]) {
            *tip = (*tip + twist) % 3;
        }
        path.push(m);
        if pyraminx_search(
            parts,
            PyraminxNode { index, tips },
            left - 1,
            m,
            path,
            nodes,
            on_progress,
        )? {
            return Ok(true);
        }
        path.pop();
    }
    Ok(false)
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

/// The fewest face turns that bring a cube's reference corner home, untwisted: a breadth-first
/// search over the 24 ways one corner can lie.
fn corner_home(puzzle: &CompiledPuzzle, state: &State, corners: usize) -> Vec<Turn> {
    let home = puzzle.pieces[puzzle.reference_piece].index_in_orbit;
    let n = puzzle.axes[0].layer_count();
    let faces: Vec<TurnMove> = (0..3)
        .flat_map(|axis| [0, n - 1].map(|layer| (axis, layer)))
        .flat_map(|(axis, layer)| (1..4).map(move |amount| single(axis, layer, amount)))
        .map(|t| TurnMove::new(puzzle, t))
        .collect();
    let orbit = &state.orbits[corners];
    let at = orbit
        .pieces
        .iter()
        .position(|&p| p as usize == home)
        .expect("the reference corner is somewhere");
    // A way of lying is a place and a twist; each remembers the turn that reached it and the
    // way it came from.
    let start = at * 3 + orbit.orientations[at] as usize;
    let goal = home * 3;
    let mut came: Vec<Option<(usize, usize)>> = vec![None; 24];
    let mut seen = [false; 24];
    seen[start] = true;
    let mut queue = VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        if node == goal {
            break;
        }
        for (f, face) in faces.iter().enumerate() {
            let t = &face.orbits[corners];
            let (place, twist) = (node / 3, node % 3);
            let next = t.targets[place] as usize * 3 + (twist + t.twists[place] as usize) % 3;
            if !seen[next] {
                seen[next] = true;
                came[next] = Some((f, node));
                queue.push_back(next);
            }
        }
    }
    let mut turns = Vec::new();
    let mut node = goal;
    while let Some((f, from)) = came[node] {
        turns.push(faces[f].turn.clone());
        node = from;
    }
    turns.reverse();
    turns
}

/// Puts the orbits without pure 3-cycles home and makes every other orbit's invariants right
/// ([`Library::parity_stage`]), in stages where it can.
///
/// One search over every rigid orbit at once visits the product of their arrangements: on a
/// 4-layer FTO, the corners (11 520 arrangements) times two orbits of four on-axis centres (144),
/// which takes seconds. So the rigid orbits are placed in turn instead, each search using only
/// the moves that leave the orbits already placed alone (an FTO's inner slices never touch its
/// corners). Where an orbit cannot be placed that way, it is searched together with the next
/// ones; where even all the rest together cannot, one search over every rigid orbit with every
/// move, as before.
fn place_rigid(
    lib: &Library,
    puzzle: &CompiledPuzzle,
    appearance: &Appearance,
    state: &mut State,
    rigid: &[usize],
    others: &[usize],
) -> Result<Vec<usize>, SolveError> {
    if rigid.is_empty() {
        // Nothing to place, but the invariants still have to be made right.
        return Ok(lib.parity_stage(puzzle, appearance, state, &[], others, &[])?);
    }
    let mut out = Vec::new();
    let mut keep: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    'stages: while start < rigid.len() {
        for end in start + 1..=rigid.len() {
            let group = &rigid[start..end];
            if let Ok(path) = lib.parity_stage(puzzle, appearance, state, group, others, &keep) {
                out.extend(path);
                for &o in group {
                    keep.extend((0..puzzle.orbits[o].pieces.len()).map(|p| (o, p)));
                }
                start = end;
                continue 'stages;
            }
        }
        // Nothing placed the rest with the orbits before it held still: search them all.
        out.extend(lib.parity_stage(puzzle, appearance, state, rigid, others, &[])?);
        break;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::scramble::scramble;

    /// A progress callback that never cancels.
    fn keep_going(_: Progress) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    /// Scrambles the `n`-cube once per seed, solves it with `method`, asserts that each solution
    /// solves it, and returns the solution lengths.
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
