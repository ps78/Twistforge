//! What the puzzle looks like, and so what "solved" means (design.md, principle 2).
//!
//! An appearance gives every sticker a colour and says, per orbit, whether a one-sticker piece's
//! spin can be seen (a picture on a centre). From that follow which pieces are
//! indistinguishable and which states are solved. The plain appearance colours each sticker by
//! its face and hides every spin; the builder studio (M7) will make others.

use std::collections::HashMap;

use crate::compile::CompiledPuzzle;

/// The look of a puzzle.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Appearance {
    /// The colour of each sticker on the solved puzzle, as an index (a face colour, normally).
    pub colours: Vec<u16>,
    /// Per orbit: whether the spin of its (one-sticker) pieces is visible. Ignored for orbits
    /// whose pieces have several stickers, whose orientation always shows.
    pub spin_visible: Vec<bool>,
}

impl Appearance {
    /// Every sticker in its face's colour, no spin visible: a normal sticker set.
    pub fn plain(puzzle: &CompiledPuzzle) -> Self {
        Self {
            colours: puzzle.stickers.iter().map(|s| s.face as u16).collect(),
            spin_visible: vec![false; puzzle.orbits.len()],
        }
    }

    /// The plain appearance with every centre's spin visible: the "supercube", where a centre
    /// turned in place counts as unsolved.
    pub fn with_visible_spins(puzzle: &CompiledPuzzle) -> Self {
        Self {
            spin_visible: puzzle
                .orbits
                .iter()
                .map(|o| o.stickers_per_piece == 1 && o.orientations > 1)
                .collect(),
            ..Self::plain(puzzle)
        }
    }

    /// Whether the spin of pieces in `orbit` shows.
    pub fn shows_spin(&self, puzzle: &CompiledPuzzle, orbit: usize) -> bool {
        let o = &puzzle.orbits[orbit];
        self.spin_visible[orbit] && o.stickers_per_piece == 1 && o.orientations > 1
    }

    /// The colours of a piece's stickers, in its sticker order.
    pub fn piece_colours(&self, puzzle: &CompiledPuzzle, piece: usize) -> Vec<u16> {
        puzzle.pieces[piece]
            .stickers
            .iter()
            .map(|&s| self.colours[s])
            .collect()
    }

    /// The indistinguishable pieces: per orbit, the classes of pieces (by index in the orbit)
    /// that look the same. Classes of one piece are left out.
    ///
    /// Two pieces are alike when their stickers show the same colours in the same order *and*
    /// their reference stickers can reach the same places. The second condition separates the
    /// two wings of a big cube's edge: same colours, but each is the other's mirror image, so
    /// one can never stand in for the other.
    pub fn alike_pieces(&self, puzzle: &CompiledPuzzle) -> Vec<Vec<Vec<usize>>> {
        let sticker_orbit = sticker_orbits(puzzle);
        puzzle
            .orbits
            .iter()
            .map(|orbit| {
                let mut by_look: HashMap<(Vec<u16>, usize), Vec<usize>> = HashMap::new();
                let mut order = Vec::new();
                for (index, &piece) in orbit.pieces.iter().enumerate() {
                    let reference = puzzle.pieces[piece].stickers[0];
                    let look = (self.piece_colours(puzzle, piece), sticker_orbit[reference]);
                    let entry = by_look.entry(look.clone()).or_default();
                    if entry.is_empty() {
                        order.push(look);
                    }
                    entry.push(index);
                }
                order
                    .into_iter()
                    .map(|look| by_look.remove(&look).unwrap())
                    .filter(|class| class.len() > 1)
                    .collect()
            })
            .collect()
    }

    /// Whether some piece looks the same after a twist in place (its colours repeat around it),
    /// so that part of its orientation is invisible. The plain cube has none.
    pub fn has_symmetric_piece(&self, puzzle: &CompiledPuzzle) -> bool {
        puzzle.pieces.iter().enumerate().any(|(id, piece)| {
            let colours = self.piece_colours(puzzle, id);
            let n = colours.len();
            n > 1
                && (1..n).any(|shift| (0..n).all(|i| colours[i] == colours[(i + shift) % n]))
                && puzzle.orbits[piece.orbit].stickers_per_piece > 1
        })
    }
}

/// For each sticker, a representative of the set of places layer moves can take it. Shared with
/// [`crate::read`], which tells mirror-image pieces apart by it.
pub(crate) fn sticker_orbits(puzzle: &CompiledPuzzle) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..puzzle.stickers.len()).collect();
    /// Union–find lookup with path halving: the representative of `x`'s sticker orbit.
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for m in &puzzle.moves {
        for (s, &t) in m.stickers.images().iter().enumerate() {
            let (a, b) = (root(&mut parent, s), root(&mut parent, t as usize));
            if a != b {
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    (0..parent.len()).map(|s| root(&mut parent, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::compile;
    use crate::cube::cube;

    #[test]
    fn big_cube_centres_come_in_classes_of_four() {
        let p = compile(&cube(4).unwrap()).unwrap();
        let a = Appearance::plain(&p);
        let alike = a.alike_pieces(&p);
        for (orbit, classes) in p.orbits.iter().zip(&alike) {
            if orbit.stickers_per_piece == 1 {
                assert_eq!(classes.len(), 6);
                assert!(classes.iter().all(|c| c.len() == 4));
            } else {
                assert!(classes.is_empty(), "corners and wings all look different");
            }
        }
        assert!(!a.has_symmetric_piece(&p));
    }
}
