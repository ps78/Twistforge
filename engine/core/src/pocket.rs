//! Meffert's Pocket Cube (Justin Eplett, 2013): a 2×2×2 to look at, with one corner made of
//! eight small cubes, that changes shape as it turns.
//!
//! The mechanism is a 3×3×3's: three axes of order 4 through its centre, two cuts on each, a
//! centre layer one unit `s` wide. The outline is a cube of side `4s` set off that centre, so
//! that along every axis the layers are `s`, `s` and `2s`: the thin outer layer and the centre
//! layer together are as thick as the other outer layer. The owner confirmed this reading
//! (docs/decisions.md): seven big cubes of side `2s`, each fused from the cells it covers, and
//! one corner, the `UFR` one here, made of the eight cells of side `s` that the cuts leave there.
//! The innermost of those is the mechanism's core, never seen.
//!
//! At home only the thick layers `L`, `D` and `B` turn alone, since every other layer would split a
//! big cube (a hand turning `R` turns the half with the small cubes, `Rw`: [`crate::jam`]). But a thick layer turns about the mechanism's centre, not its own, so a quarter
//! turn stands it out past the cube by `s` on one side, and the cells of the big cubes then lie
//! where other cuts run: which turns are open depends on where the pieces are. That makes it a
//! jamming puzzle ([`crate::jam`]) with fused groups (as [`crate::bandaged`]) and an outline off
//! the centre (as [`crate::mirror`]), whose pieces show their bare sides wherever they stand out.
//!
//! Colours are the 4-colour edition's, as the owner chose: the big cubes purple all over, the
//! small cubes green on the faces that look along `x`, yellow along `y` and blue along `z`. The
//! three big cubes fused from four cells are told apart from the three fused from two only by
//! where they can go (each holds a centre of the mechanism, which never leaves its face), so a
//! solved Pocket Cube may have big cubes of one kind swapped: the "several solved states" that
//! the shops mention.

use crate::cube::{FACES, notation};
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, Paint, PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The colour of the big cubes, every face of them.
pub const POCKET_PURPLE: &str = "#7a3fa8";

/// The colours of the small cubes' stickers that look along `x`, `y` and `z`.
pub const POCKET_SMALL: [&str; 3] = ["#2fa04c", "#f2c40f", "#1f6fe0"];

/// The width of the small cubes and of the mechanism's centre layer, in a cube of side 2.
pub const POCKET_UNIT: f64 = 0.5;

/// Random moves per scramble: every single layer may be drawn, and most are blocked at any
/// time, so a scramble is a long walk.
const SCRAMBLE_LENGTH: u32 = 25;

/// The centres of the cells of one axis's layers, in the order the halves of the big cubes use:
/// the thick layer's alone, then the centre layer's and the thin layer's together.
fn halves() -> [Vec<f64>; 2] {
    let s = POCKET_UNIT;
    [vec![-1.5 * s], vec![0.0, s]]
}

/// The big cubes as fused groups: every combination of halves along the three axes but the one
/// that is the small corner, each the points inside its cells. The `LDB` cube is one cell, and
/// not a group.
fn big_cubes() -> Vec<Vec<Vec3>> {
    let halves = halves();
    let mut groups = Vec::new();
    for hx in 0..2 {
        for hy in 0..2 {
            for hz in 0..2 {
                let mut cells = Vec::new();
                for &x in &halves[hx] {
                    for &y in &halves[hy] {
                        for &z in &halves[hz] {
                            cells.push(Vec3::new(x, y, z));
                        }
                    }
                }
                if (hx, hy, hz) != (1, 1, 1) && cells.len() > 1 {
                    groups.push(cells);
                }
            }
        }
    }
    groups
}

/// Meffert's Pocket Cube: the 3×3×3 mechanism (cuts at `±s/2`) in a cube of side `4s = 2` whose
/// `R`, `U` and `F` faces lie `1.5s` from the centre and `L`, `D` and `B` `2.5s`, with the big
/// cubes fused and the small corner painted, in the cube's notation.
pub fn pocket_cube() -> PuzzleDefinition {
    let s = POCKET_UNIT;
    let faces: Vec<FaceDefinition> = FACES
        .iter()
        .map(|&(name, normal, _)| {
            // Out along a positive direction (R, U, F) the thin side; the thick side otherwise.
            let positive = normal.iter().sum::<f64>() > 0.0;
            FaceDefinition {
                name: name.to_owned(),
                plane: Plane::new(
                    Vec3::new(normal[0], normal[1], normal[2]),
                    if positive { 1.5 * s } else { 2.5 * s },
                ),
                colour: POCKET_PURPLE.to_owned(),
            }
        })
        .collect();
    // On each of R, U and F, the small cubes' stickers: those whose centres lie past the thick
    // layers along the two other axes.
    let paints = ["R", "U", "F"]
        .into_iter()
        .enumerate()
        .map(|(k, name)| {
            let face = faces
                .iter()
                .position(|f| f.name == name)
                .expect("a cube face");
            let within = (0..3)
                .filter(|&j| j != k)
                .map(|j| {
                    let mut out = [0.0; 3];
                    out[j] = -1.0;
                    Plane::new(Vec3::new(out[0], out[1], out[2]), s / 2.0)
                })
                .collect();
            Paint {
                name: format!("{name}·small"),
                face,
                colour: POCKET_SMALL[k].to_owned(),
                within,
            }
        })
        .collect();
    let axis = |name: &str, direction: Vec3| AxisDefinition {
        name: name.to_owned(),
        direction,
        order: 4,
        cuts: vec![-s / 2.0, s / 2.0],
    };
    PuzzleDefinition {
        name: "Pocket Cube".to_owned(),
        faces,
        axes: vec![
            axis("x", Vec3::new(1.0, 0.0, 0.0)),
            axis("y", Vec3::new(0.0, 1.0, 0.0)),
            axis("z", Vec3::new(0.0, 0.0, 1.0)),
        ],
        notation: notation(),
        scramble_length: SCRAMBLE_LENGTH,
        // At home only the thick faces turn, and the slices often open where faces do not.
        scramble_blocks: ScrambleBlocks::EveryLayer,
        jamming: true,
        regions: Vec::new(),
        bandages: big_cubes(),
        bare_faces: BareFaces::Anywhere,
        paints,
        offsets: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_big_cubes_are_fused_three_of_four_cells_and_three_of_two() {
        let mut sizes: Vec<usize> = big_cubes().iter().map(Vec::len).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [2, 2, 2, 4, 4, 4]);
    }
}
