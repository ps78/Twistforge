//! Optimal solving from a complete distance table: the 2×2×2, and any other small puzzle or part
//! of one (design.md, "Optimal solver": "full breadth-first distance tables").
//!
//! Nothing here knows the family. The caller names some orbits, the positions in them that stay
//! put (the reference corner), and a set of turns that leave those positions alone. The table
//! indexes every arrangement of the rest by a coordinate per orbit: the permutation of the free
//! positions, and their orientations with the last one dropped when the moves keep the sum of
//! orientations fixed (they do on every cube). A breadth-first search from the solved index
//! fills in each index's distance, at four bits an entry; solving is then walking downhill, one
//! move at a time, which gives an optimal solution in the given moves' metric.
//!
//! A *pinned* position never changes place, only orientation (a Pyraminx's axial pieces): it
//! has an orientation coordinate but no part in the permutation.
//!
//! The 2×2×2 has 7! · 3⁶ = 3 674 160 indices (1.8 MB), and every one is a reachable state, so the
//! published distance distribution is the test.

use crate::compile::CompiledPuzzle;
use crate::notation::Turn;
use crate::state::State;

use super::coord::{factorial, rank_permutation, unrank_permutation};
use super::moves::TurnMove;

/// The most indices a table may have: 2²⁶ at four bits is 32 MB.
pub const MAX_TABLE_SIZE: u64 = 1 << 26;

/// Unvisited, in the four-bit table.
const UNSEEN: u8 = 0xF;

/// The most orbits a table may span.
const MAX_PARTS: usize = 4;

/// One orbit's share of the coordinates.
#[derive(Clone, Debug)]
struct Part {
    orbit: usize,
    /// The positions that move, ascending.
    free: Vec<usize>,
    /// Position → its index in `free`, or `usize::MAX` for a fixed or pinned one.
    index_of: Vec<usize>,
    /// The positions whose orientation counts: the free and the pinned, ascending.
    tracked: Vec<usize>,
    /// Position → its index in `tracked`, or `usize::MAX` for a fixed one.
    tracked_of: Vec<usize>,
    /// Orientations per piece; 1 when they are not tracked.
    k: u8,
    /// Whether the last free position's orientation follows from the others.
    drop_last: bool,
    perm_size: u32,
    ori_size: u32,
    /// `perm_moves[coord * moves + m]`.
    perm_moves: Vec<u32>,
    /// `ori_moves[coord * moves + m]`.
    ori_moves: Vec<u32>,
}

/// A complete distance table over part of a puzzle.
#[derive(Clone, Debug)]
pub struct DistanceTable {
    parts: Vec<Part>,
    moves: Vec<Turn>,
    size: u64,
    /// Two entries per byte, low nibble first.
    distances: Vec<u8>,
    /// How many indices lie at each distance.
    pub distribution: Vec<u64>,
}

/// One orbit to include: its id, the positions that stay put, and whether orientation counts.
#[derive(Clone, Debug)]
pub struct TableOrbit {
    /// The orbit.
    pub orbit: usize,
    /// Positions (indices in the orbit) that no move may touch.
    pub fixed: Vec<usize>,
    /// Positions that no move may take a piece away from or bring one to, but moves may twist.
    pub pinned: Vec<usize>,
    /// Whether to track orientation (false for a centre whose spin does not show).
    pub orientation: bool,
}

impl DistanceTable {
    /// Builds the table, or says why not: the moves touch a fixed position, or the table would
    /// exceed [`MAX_TABLE_SIZE`].
    pub fn build(
        puzzle: &CompiledPuzzle,
        orbits: &[TableOrbit],
        moves: &[Turn],
    ) -> Result<Self, String> {
        let effects: Vec<TurnMove> = moves
            .iter()
            .map(|t| TurnMove::new(puzzle, t.clone()))
            .collect();
        let m = moves.len();
        if orbits.len() > MAX_PARTS {
            return Err(format!("a table spans at most {MAX_PARTS} orbits"));
        }
        let symmetric = moves.iter().all(|t| {
            let order = puzzle.axes[t.axis].order;
            moves.iter().any(|u| {
                u.axis == t.axis && u.layers == t.layers && (u.amount + t.amount) % order == 0
            })
        });
        let mut parts = Vec::new();
        let mut size: u64 = 1;
        for spec in orbits {
            let orbit = &puzzle.orbits[spec.orbit];
            let n = orbit.pieces.len();
            let free: Vec<usize> = (0..n)
                .filter(|i| !spec.fixed.contains(i) && !spec.pinned.contains(i))
                .collect();
            let tracked: Vec<usize> = (0..n).filter(|i| !spec.fixed.contains(i)).collect();
            let mut index_of = vec![usize::MAX; n];
            for (j, &p) in free.iter().enumerate() {
                index_of[p] = j;
            }
            let mut tracked_of = vec![usize::MAX; n];
            for (j, &p) in tracked.iter().enumerate() {
                tracked_of[p] = j;
            }
            for e in &effects {
                let t = &e.orbits[spec.orbit];
                if spec
                    .fixed
                    .iter()
                    .any(|&p| t.targets[p] as usize != p || t.twists[p] != 0)
                {
                    return Err(format!(
                        "a move touches a fixed position of orbit {}",
                        spec.orbit
                    ));
                }
                if spec.pinned.iter().any(|&p| t.targets[p] as usize != p) {
                    return Err(format!(
                        "a move relocates a pinned position of orbit {}",
                        spec.orbit
                    ));
                }
            }
            if free.len() > 12 {
                return Err(format!("orbit {} has too many free positions", spec.orbit));
            }
            let k = if spec.orientation {
                orbit.orientations as u8
            } else {
                1
            };
            // The sum of orientations stays fixed when no move changes it.
            let drop_last = k > 1
                && effects.iter().all(|e| {
                    let t = &e.orbits[spec.orbit];
                    tracked.iter().map(|&p| u32::from(t.twists[p])).sum::<u32>() % u32::from(k) == 0
                });
            let digits = tracked.len() - usize::from(drop_last);
            let perm_size = factorial(free.len());
            let ori_size = u32::from(k).pow(digits as u32);
            size = size.saturating_mul(u64::from(perm_size) * u64::from(ori_size));
            if size > MAX_TABLE_SIZE {
                return Err(format!(
                    "the table would have more than {MAX_TABLE_SIZE} entries"
                ));
            }
            let mut part = Part {
                orbit: spec.orbit,
                free,
                index_of,
                tracked,
                tracked_of,
                k,
                drop_last,
                perm_size,
                ori_size,
                perm_moves: vec![0; perm_size as usize * m],
                ori_moves: vec![0; ori_size as usize * m],
            };
            let f = part.free.len();
            let mut arrangement = vec![0u8; f];
            let mut moved = vec![0u8; f];
            for coord in 0..perm_size {
                unrank_permutation(coord, &mut arrangement);
                for (mi, e) in effects.iter().enumerate() {
                    let t = &e.orbits[spec.orbit];
                    for (&from, &piece) in part.free.iter().zip(&arrangement) {
                        moved[part.index_of[t.targets[from] as usize]] = piece;
                    }
                    part.perm_moves[coord as usize * m + mi] = rank_permutation(&moved);
                }
            }
            let mut ori = vec![0u8; part.tracked.len()];
            let mut turned = vec![0u8; part.tracked.len()];
            for coord in 0..ori_size {
                part.decode_orientation(coord, &mut ori);
                for (mi, e) in effects.iter().enumerate() {
                    let t = &e.orbits[spec.orbit];
                    for (&p, &o) in part.tracked.iter().zip(&ori) {
                        turned[part.tracked_of[t.targets[p] as usize]] = (o + t.twists[p]) % k;
                    }
                    part.ori_moves[coord as usize * m + mi] = part.encode_orientation(&turned);
                }
            }
            parts.push(part);
        }

        let mut table = Self {
            parts,
            moves: moves.to_vec(),
            size,
            distances: vec![UNSEEN | (UNSEEN << 4); size.div_ceil(2) as usize],
            distribution: Vec::new(),
        };
        table.fill(symmetric);
        Ok(table)
    }

    /// The four-bit distance stored at `index`.
    fn get(&self, index: u64) -> u8 {
        let byte = self.distances[(index / 2) as usize];
        if index % 2 == 0 {
            byte & 0xF
        } else {
            byte >> 4
        }
    }

    /// Stores a four-bit distance at `index`, leaving its neighbour in the byte alone.
    fn set(&mut self, index: u64, value: u8) {
        let byte = &mut self.distances[(index / 2) as usize];
        if index % 2 == 0 {
            *byte = (*byte & 0xF0) | value;
        } else {
            *byte = (*byte & 0x0F) | (value << 4);
        }
    }

    /// An index's coordinates, each as the start of its row in its move table.
    fn rows(&self, index: u64) -> [usize; 2 * MAX_PARTS] {
        let moves = self.moves.len();
        let mut rows = [0; 2 * MAX_PARTS];
        let mut rest = index;
        for (i, part) in self.parts.iter().enumerate() {
            rows[2 * i] = (rest % u64::from(part.perm_size)) as usize * moves;
            rest /= u64::from(part.perm_size);
            rows[2 * i + 1] = (rest % u64::from(part.ori_size)) as usize * moves;
            rest /= u64::from(part.ori_size);
        }
        rows
    }

    /// The index after move `m`, from the coordinates' rows.
    fn step_rows(&self, rows: &[usize; 2 * MAX_PARTS], m: usize) -> u64 {
        let mut out = 0u64;
        let mut stride = 1u64;
        for (i, part) in self.parts.iter().enumerate() {
            out += stride * u64::from(part.perm_moves[rows[2 * i] + m]);
            stride *= u64::from(part.perm_size);
            out += stride * u64::from(part.ori_moves[rows[2 * i + 1] + m]);
            stride *= u64::from(part.ori_size);
        }
        out
    }

    /// The index after move `m`.
    fn step(&self, index: u64, m: usize) -> u64 {
        self.step_rows(&self.rows(index), m)
    }

    /// Breadth-first, one depth at a time. While the frontier is small, each of its entries
    /// marks its unseen neighbours; once it outnumbers the entries still unseen, each of those
    /// looks for a neighbour in the frontier instead (the moves are closed under inverse, so
    /// "neighbour" means the same both ways). The last few depths, which hold most of the
    /// states, then cost one scan each.
    fn fill(&mut self, symmetric: bool) {
        self.set(0, 0);
        self.distribution = vec![1];
        let mut depth = 0u8;
        let mut seen = 1u64;
        loop {
            let mut found = 0u64;
            let frontier = self.distribution[depth as usize];
            if symmetric && frontier > self.size - seen {
                for index in 0..self.size {
                    if self.get(index) != UNSEEN {
                        continue;
                    }
                    let rows = self.rows(index);
                    if (0..self.moves.len()).any(|m| self.get(self.step_rows(&rows, m)) == depth) {
                        self.set(index, depth + 1);
                        found += 1;
                    }
                }
            } else {
                for index in 0..self.size {
                    if self.get(index) != depth {
                        continue;
                    }
                    let rows = self.rows(index);
                    for m in 0..self.moves.len() {
                        let next = self.step_rows(&rows, m);
                        if self.get(next) == UNSEEN {
                            self.set(next, depth + 1);
                            found += 1;
                        }
                    }
                }
            }
            if found == 0 {
                break;
            }
            self.distribution.push(found);
            seen += found;
            depth += 1;
            assert!(depth < UNSEEN - 1, "distances must fit in four bits");
        }
    }

    /// The index of a state, or `None` when a fixed position is out of place (the state is not
    /// one this table covers).
    pub fn index(&self, state: &State) -> Option<u64> {
        let mut index = 0u64;
        let mut stride = 1u64;
        for part in &self.parts {
            let o = &state.orbits[part.orbit];
            let mut arrangement = vec![0u8; part.free.len()];
            let mut ori = vec![0u8; part.tracked.len()];
            for (position, (&piece, &orientation)) in
                o.pieces.iter().zip(&o.orientations).enumerate()
            {
                let tracked = part.tracked_of[position];
                if tracked == usize::MAX {
                    if piece as usize != position || (part.k > 1 && orientation != 0) {
                        return None;
                    }
                    continue;
                }
                ori[tracked] = if part.k > 1 { orientation % part.k } else { 0 };
                match part.index_of[position] {
                    // Pinned: the piece must be the one that belongs here.
                    usize::MAX if piece as usize != position => return None,
                    usize::MAX => {}
                    j => {
                        let home = part.index_of[piece as usize];
                        if home == usize::MAX {
                            return None;
                        }
                        arrangement[j] = home as u8;
                    }
                }
            }
            if part.drop_last {
                let sum: u32 = ori.iter().map(|&x| u32::from(x)).sum();
                if sum % u32::from(part.k) != 0 {
                    return None;
                }
            }
            index += stride * u64::from(rank_permutation(&arrangement));
            stride *= u64::from(part.perm_size);
            index += stride * u64::from(part.encode_orientation(&ori));
            stride *= u64::from(part.ori_size);
        }
        Some(index)
    }

    /// The index after move `m` (an index into the moves the table was built with).
    pub fn step_index(&self, index: u64, m: usize) -> u64 {
        self.step(index, m)
    }

    /// The distance of an index from solved, or `None` if it is not reachable.
    pub fn distance_at(&self, index: u64) -> Option<u8> {
        let d = self.get(index);
        (d != UNSEEN).then_some(d)
    }

    /// The distance of a state from solved in the table's moves, or `None` if it is not covered
    /// or not reachable.
    pub fn distance(&self, state: &State) -> Option<u8> {
        let d = self.get(self.index(state)?);
        (d != UNSEEN).then_some(d)
    }

    /// An optimal solution in the table's moves: from each index, a move one step closer.
    pub fn solve(&self, state: &State) -> Option<Vec<Turn>> {
        let mut index = self.index(state)?;
        let mut d = self.get(index);
        if d == UNSEEN {
            return None;
        }
        let mut out = Vec::with_capacity(d as usize);
        while d > 0 {
            let (m, next) = (0..self.moves.len())
                .map(|m| (m, self.step(index, m)))
                .find(|&(_, next)| self.get(next) == d - 1)
                .expect("a reached index has a neighbour one closer");
            out.push(self.moves[m].clone());
            index = next;
            d -= 1;
        }
        Some(out)
    }

    /// How many indices the table has.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// The state with this index, every orbit not in the table solved. Used for random-state
    /// scrambles: a uniformly random index is a uniformly random state, when it is reachable.
    pub fn state(&self, puzzle: &CompiledPuzzle, index: u64) -> State {
        let mut state = State::solved(puzzle);
        let mut rest = index;
        for part in &self.parts {
            let perm = (rest % u64::from(part.perm_size)) as u32;
            rest /= u64::from(part.perm_size);
            let ori = (rest % u64::from(part.ori_size)) as u32;
            rest /= u64::from(part.ori_size);
            let mut arrangement = vec![0u8; part.free.len()];
            let mut orientation = vec![0u8; part.tracked.len()];
            unrank_permutation(perm, &mut arrangement);
            part.decode_orientation(ori, &mut orientation);
            let o = &mut state.orbits[part.orbit];
            for (j, &position) in part.free.iter().enumerate() {
                o.pieces[position] = part.free[arrangement[j] as usize] as u16;
            }
            for (j, &position) in part.tracked.iter().enumerate() {
                o.orientations[position] = orientation[j];
            }
        }
        state
    }

    /// Whether an index is a reachable state.
    pub fn reachable(&self, index: u64) -> bool {
        self.get(index) != UNSEEN
    }
}

impl Part {
    /// Writes the orientations of the tracked positions that `coord` stands for: base-`k` digits,
    /// and, when the twist sum is fixed, the last one made to complete it.
    fn decode_orientation(&self, mut coord: u32, out: &mut [u8]) {
        let k = u32::from(self.k);
        if k <= 1 {
            out.fill(0);
            return;
        }
        let digits = out.len() - usize::from(self.drop_last);
        let mut sum = 0u32;
        for d in out.iter_mut().take(digits) {
            *d = (coord % k) as u8;
            sum += u32::from(*d);
            coord /= k;
        }
        if self.drop_last {
            out[digits] = ((k - sum % k) % k) as u8;
        }
    }

    /// The orientation coordinate of the tracked positions, the inverse of `decode_orientation`.
    fn encode_orientation(&self, ori: &[u8]) -> u32 {
        let k = u32::from(self.k);
        if k <= 1 {
            return 0;
        }
        let digits = ori.len() - usize::from(self.drop_last);
        ori[..digits]
            .iter()
            .rev()
            .fold(0, |acc, &d| acc * k + u32::from(d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;
    use crate::solve::moves::single;

    /// The 2×2×2's corners with the reference corner fixed, turned by the three far layers.
    fn two_by_two() -> (CompiledPuzzle, DistanceTable) {
        let p = compile(&cube(2).unwrap()).unwrap();
        let reference = &p.pieces[p.reference_piece];
        let orbit = reference.orbit;
        let moves: Vec<Turn> = (0..3)
            .flat_map(|axis| {
                let layer = 1 - reference.layers[axis];
                (1..4).map(move |a| single(axis, layer, a))
            })
            .collect();
        let spec = TableOrbit {
            orbit,
            fixed: vec![reference.index_in_orbit],
            pinned: Vec::new(),
            orientation: true,
        };
        let table = DistanceTable::build(&p, &[spec], &moves).unwrap();
        (p, table)
    }

    #[test]
    fn the_two_by_two_has_its_published_distance_distribution() {
        // Half-turn metric, every state of the 2×2×2 (God's number 11).
        let (_, table) = two_by_two();
        assert_eq!(table.size(), 3_674_160);
        assert_eq!(
            table.distribution,
            [
                1, 9, 54, 321, 1847, 9992, 50136, 227536, 870072, 1887748, 623800, 2644
            ]
        );
    }

    #[test]
    fn indices_round_trip_and_solutions_solve() {
        let (p, table) = two_by_two();
        let mut rng = crate::rng::Rng::new(5);
        for _ in 0..50 {
            let index = rng.next_u64() % table.size();
            let state = table.state(&p, index);
            assert_eq!(table.index(&state), Some(index));
            let solution = table.solve(&state).unwrap();
            assert!(solution.len() <= 11);
            let mut s = state.clone();
            crate::solve::moves::apply_turns(&p, &mut s, &solution);
            assert_eq!(s, State::solved(&p));
        }
    }
}
