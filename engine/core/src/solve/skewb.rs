//! Optimal solving for the Skewb mechanism: the Skewb, the Skewb Ultimate and the Skewb Diamond.
//!
//! Recognised by structure alone ([`SkewbShape::of`]): four axes of order 3, each cut once
//! through the centre. Such a cut runs between pieces, never through one, so every piece lies in
//! one half of every axis. Holding one piece still, each axis turns the half it is not in: eight
//! moves (four halves, two ways each). The piece held is one that no named turn moves where there
//! is one (the Skewb's `UFR` corner, which WCA's `R`, `U`, `L`, `B` leave alone), so solutions
//! read in the notation people use; otherwise the puzzle's reference piece.
//!
//! The search is iterative deepening. Each orbit has its own complete distance table under those
//! moves ([`DistanceTable`]); the largest of the orbits' distances is a lower bound on the whole
//! state's, and the state is solved when every orbit is. The orbits are small (the Skewb's
//! corners, 52 488 indices; the Ultimate's six two-colour pieces, 23 040), so the tables build
//! in milliseconds, and the Skewb's God's number of 11 keeps the search short.

use std::ops::ControlFlow;

use crate::appearance::Appearance;
use crate::compile::CompiledPuzzle;
use crate::enumerate::Progress;
use crate::notation::Turn;
use crate::state::State;

use super::SolveError;
use super::moves::{TurnMove, single};
use super::table::{DistanceTable, TableOrbit};

/// The Skewb's structure: four axes of order 3, two layers each.
#[derive(Clone, Copy, Debug)]
pub struct SkewbShape;

impl SkewbShape {
    /// Recognises the mechanism by its axes alone. `None` for any other puzzle.
    pub fn of(puzzle: &CompiledPuzzle) -> Option<Self> {
        (puzzle.jamming.is_none()
            && puzzle.axes.len() == 4
            && puzzle
                .axes
                .iter()
                .all(|a| a.order == 3 && a.layer_count() == 2))
        .then_some(Self)
    }
}

/// The tables and moves of one Skewb-mechanism puzzle.
#[derive(Debug)]
pub struct SkewbParts {
    /// The eight turns: per axis, the half without the reference piece, both ways.
    moves: Vec<Turn>,
    /// One table per orbit, each over the same moves.
    tables: Vec<DistanceTable>,
}

impl SkewbParts {
    /// Builds the tables, or says why they cannot be built (not this mechanism, or an orbit too
    /// big for a table). Orientations are tracked where `appearance` shows them: the Skewb's
    /// centres turn by halves in place, which no one sees, and solving them would cost moves.
    pub fn build(puzzle: &CompiledPuzzle, appearance: &Appearance) -> Result<Self, String> {
        SkewbShape::of(puzzle).ok_or("not a Skewb")?;
        // A piece in the far half of every axis lies in no named turn's layer.
        let held = puzzle
            .pieces
            .iter()
            .find(|p| p.layers.iter().all(|&l| l == 1))
            .unwrap_or(&puzzle.pieces[puzzle.reference_piece]);
        let moves: Vec<Turn> = (0..puzzle.axes.len())
            .flat_map(|axis| {
                let far = 1 - held.layers[axis];
                (1..3).map(move |a| single(axis, far, a))
            })
            .collect();
        let effects: Vec<TurnMove> = moves
            .iter()
            .map(|t| TurnMove::new(puzzle, t.clone()))
            .collect();
        let tables = (0..puzzle.orbits.len())
            .map(|orbit| {
                // A position no move relocates is pinned (it only twists), and fixed if no move
                // twists it either: the reference piece, and on the Skewb the corners round it.
                let n = puzzle.orbits[orbit].pieces.len();
                let stays = |p: usize| {
                    effects
                        .iter()
                        .all(|e| e.orbits[orbit].targets[p] as usize == p)
                };
                let twists = |p: usize| effects.iter().any(|e| e.orbits[orbit].twists[p] != 0);
                let fixed: Vec<usize> = (0..n).filter(|&p| stays(p) && !twists(p)).collect();
                let pinned: Vec<usize> = (0..n).filter(|&p| stays(p) && twists(p)).collect();
                let spec = TableOrbit {
                    orbit,
                    fixed,
                    pinned,
                    orientation: puzzle.orbits[orbit].orientations > 1
                        && (puzzle.orbits[orbit].stickers_per_piece > 1
                            || appearance.shows_spin(puzzle, orbit)),
                };
                DistanceTable::build(puzzle, &[spec], &moves)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { moves, tables })
    }

    /// Whether the tables cover this state: every piece the eight turns never move is home and
    /// untwisted. A state turned as a whole so that it is ([`super::moves::find_frame`]) can be
    /// solved.
    pub fn covers(&self, state: &State) -> bool {
        self.tables.iter().all(|t| t.index(state).is_some())
    }

    /// An optimal solution, in the eight turns, of a state the tables cover ([`Self::covers`]).
    pub fn solve(
        &self,
        framed: &State,
        on_progress: &mut dyn FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<Vec<Turn>, SolveError> {
        let root: Vec<u64> = self
            .tables
            .iter()
            .map(|t| t.index(framed))
            .collect::<Option<_>>()
            .ok_or_else(|| {
                SolveError::Failed("a fixed piece of the Skewb is out of place".into())
            })?;
        let h0 = self
            .bound(&root)
            .ok_or_else(|| SolveError::Failed("the Skewb's state is not reachable".into()))?;
        let mut search = Search {
            parts: self,
            path: Vec::new(),
            nodes: 0,
            on_progress,
        };
        for depth in h0.. {
            if (search.on_progress)(Progress {
                depth,
                nodes: search.nodes,
            })
            .is_break()
            {
                return Err(SolveError::Cancelled);
            }
            search.path.clear();
            if search.descend(&root, depth, usize::MAX)? {
                break;
            }
        }
        Ok(search.path.iter().map(|&m| self.moves[m].clone()).collect())
    }

    /// The largest of the orbits' distances: a lower bound on the state's. `None` if some orbit
    /// is in an unreachable arrangement.
    fn bound(&self, indices: &[u64]) -> Option<u32> {
        self.tables
            .iter()
            .zip(indices)
            .map(|(t, &i)| t.distance_at(i).map(u32::from))
            .try_fold(0, |a, d| d.map(|d| a.max(d)))
    }
}

/// One iterative-deepening search: the path so far and the work done.
struct Search<'a, 'p> {
    parts: &'a SkewbParts,
    path: Vec<usize>,
    nodes: u64,
    on_progress: &'p mut dyn FnMut(Progress) -> ControlFlow<()>,
}

impl Search<'_, '_> {
    /// Whether a solution of at most `left` more moves lies below `indices`; it is left on the
    /// path. Never turns the axis just turned: the two turns would be one.
    fn descend(&mut self, indices: &[u64], left: u32, last: usize) -> Result<bool, SolveError> {
        let Some(h) = self.parts.bound(indices) else {
            return Ok(false);
        };
        if h == 0 {
            return Ok(true);
        }
        if h > left {
            return Ok(false);
        }
        for m in 0..self.parts.moves.len() {
            if last != usize::MAX && self.parts.moves[m].axis == self.parts.moves[last].axis {
                continue;
            }
            self.nodes += 1;
            if self.nodes % 65_536 == 0
                && (self.on_progress)(Progress {
                    depth: left,
                    nodes: self.nodes,
                })
                .is_break()
            {
                return Err(SolveError::Cancelled);
            }
            let next: Vec<u64> = self
                .parts
                .tables
                .iter()
                .zip(indices)
                .map(|(t, &i)| t.step_index(i, m))
                .collect();
            self.path.push(m);
            if self.descend(&next, left - 1, m)? {
                return Ok(true);
            }
            self.path.pop();
        }
        Ok(false)
    }
}
