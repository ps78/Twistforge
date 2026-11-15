//! The Square-2: a Square-1 whose corners are cut in half, so that its top and bottom layers are
//! each twelve wedges of 30° and the slice can always turn.
//!
//! The mechanism is the Square-1's (Jaap Scherphuis's Square-2 page, docs/m4-plan.md): a cube
//! of three layers, `U` and `D` turning about the vertical axis, and one vertical cut through the
//! centre, from front left to back right, about whose normal the right half turns by a half
//! (`R`). The cut runs between an edge and a corner on both sides, at 15° from the front and back
//! faces' middles. The top and bottom layers are cut like a pie into twelve wedges of 30° each,
//! along the slice's plane and five more at 30° from one another, so each side of a layer shows
//! three pieces: an edge between two half corners. The middle layer is cut by the slice's plane
//! alone, into two halves.
//!
//! Every wedge boundary lies on one of those six planes in every pose, since a turn of `U` or `D`
//! by 30° carries them onto each other and so does the half turn: the slice is never blocked by
//! the top or bottom layer, as it is on a Square-1. Only the middle layer turned by itself
//! (`2U`, which no scramble makes) blocks it. But an edge is narrower than a half corner, so the
//! outline changes as pieces trade layers: a jamming puzzle ([`crate::jam`]) whose poses are the
//! 24 rotations of a dodecagonal prism, cells cut by planes that are not a turning axis's (the
//! wedges are [regions](crate::definition::Region)), with no grid of boxes and so no rules for
//! holding together or showing bare faces, which no turn of it can break.
//!
//! Notation is Jaap's: `U` and `D` clockwise by 30° seen from their face (`U6` a half turn,
//! `U'` back by 30°), `R` the slice. The Square-1's `(x,y)/` is not read.
//!
//! The middle layer's height is a third of the cube's, *to confirm* on the owner's puzzle.

use crate::cube::FACES;
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, Region, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// How far the middle layer reaches up and down from the centre, in a cube of side 2.
pub const SQUARE2_MIDDLE: f64 = 1.0 / 3.0;

/// Random moves per scramble: one `U` and one `D` amount and a slice, repeated, as on a
/// Square-1, whose WCA scrambles are random states of about a dozen such rounds.
const SCRAMBLE_LENGTH: u32 = 36;

/// The slice's axis: the normal of the vertical cut from front left to back right, pointing
/// right. The cut leaves the front face 15° left of its middle, between the front edge and the
/// half corner beside it.
pub fn slice_normal() -> Vec3 {
    let a = 15f64.to_radians();
    Vec3::new(a.cos(), 0.0, a.sin())
}

/// The six vertical planes through the centre that the wedges lie between: the slice's plane
/// and its turns by 30°, 60°, … about the vertical.
fn wedge_planes() -> Vec<Plane> {
    let n = slice_normal();
    (0..6)
        .map(|k| {
            let a = f64::from(k) * 30f64.to_radians();
            // Turned about y by `a`.
            let normal = Vec3::new(
                n.x * a.cos() + n.z * a.sin(),
                0.0,
                -n.x * a.sin() + n.z * a.cos(),
            );
            Plane::new(normal, 0.0)
        })
        .collect()
}

/// Jaap's notation: `U` and `D` on the vertical axis, `R` the slice, and `y` the whole puzzle.
fn notation() -> NotationTable {
    // One name in the table.
    let turn = |letter, axis, from_tip| NamedTurn {
        letter,
        axis,
        from_tip,
    };
    NotationTable {
        faces: vec![turn('U', 0, true), turn('D', 0, false), turn('R', 1, true)],
        slices: Vec::new(),
        rotations: vec![turn('y', 0, true)],
        style: NotationStyle::Sign,
    }
}

/// The Square-2: the cube `[-1, 1]³` in the usual colours, the vertical axis of order 12 cut at
/// `±`[`SQUARE2_MIDDLE`], the slice's axis of order 2 cut through the centre, and the top and
/// bottom layers each a region cut into twelve wedges.
pub fn square_two() -> PuzzleDefinition {
    let faces = FACES
        .iter()
        .map(|&(name, [x, y, z], colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(Vec3::new(x, y, z), 1.0),
            colour: colour.to_owned(),
        })
        .collect();
    let h = SQUARE2_MIDDLE;
    let up = Vec3::new(0.0, 1.0, 0.0);
    // The top (`side` 1) or bottom (`side` -1) layer as a region cut into wedges.
    let layer = |side: f64| Region {
        // Normals out of the region: below the cut for the top layer, above it for the bottom.
        bounds: vec![Plane::new(up * -side, -h)],
        cuts: wedge_planes(),
    };
    PuzzleDefinition {
        name: "Square-2".to_owned(),
        faces,
        axes: vec![
            AxisDefinition {
                name: "y".to_owned(),
                direction: up,
                order: 12,
                cuts: vec![-h, h],
            },
            AxisDefinition {
                name: "slice".to_owned(),
                direction: slice_normal(),
                order: 2,
                cuts: vec![0.0],
            },
        ],
        notation: notation(),
        scramble_length: SCRAMBLE_LENGTH,
        scramble_blocks: ScrambleBlocks::FaceLetters,
        jamming: true,
        regions: vec![layer(1.0), layer(-1.0)],
        bandages: Vec::new(),
        bare_faces: BareFaces::Anywhere,
        paints: Vec::new(),
        offsets: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wedge_planes_hold_the_slice_and_a_cube_corner() {
        let planes = wedge_planes();
        assert!(planes[0].normal.close_to(slice_normal()));
        // The plane through the front-right vertical edge, (1, 0, 1).
        assert!(
            planes
                .iter()
                .any(|p| p.signed_distance(Vec3::new(1.0, 0.0, 1.0)).abs() < 1e-9)
        );
    }
}
