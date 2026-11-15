//! Mirror Blocks: a 3×3×3 mechanism in a cube that sits off its centre, a different amount along
//! each axis, every face the same silver.
//!
//! The mechanism is the 3×3×3's: three axes of order 4 through the centre, two cuts on each, a
//! centre layer one unit wide. The outline is a cube of three units, but moved off the centre, so
//! the two outer layers along an axis have different thicknesses, and no two axes are moved by
//! the same amount. Every piece then has its own size, and the pieces are told apart by that
//! alone: there is one colour.
//!
//! Nothing ever jams: the cuts are the 3×3×3's and every piece is a whole cell of them, so every
//! quarter turn is possible in every state. But a turn is not a symmetry of what it turns (a
//! thick `R` layer turned by a quarter stands its thick edge where a thin one was), so the outline
//! changes, and a piece's place and pose are not a permutation of fixed slots. That makes it a
//! jamming puzzle ([`crate::jam`]) that never jams, with the outline off the centre and bare
//! faces allowed wherever a piece sticks out ([`crate::definition::PuzzleDefinition::bare_faces`]).
//!
//! "Solved" is by look, as for every jamming puzzle: the outline a cube, each piece where a piece
//! of its size was, with the same faces outwards. A centre spun in place keeps its square
//! section, so it is not seen, just as on the real puzzle.
//!
//! The offsets are the owner's to confirm (docs/m4-plan.md): a sixth, a third and a half of the
//! centre layer, along `x`, `y` and `z`, so the thinnest layer is half the centre's and the
//! thickest one and a half times it, which is about what photographs of the Rubik's-branded
//! puzzle show.

use crate::cube::{FACES, notation};
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The colour of every face: the mirror finish, as one silver.
pub const MIRROR_SILVER: &str = "#c9ced6";

/// How far the outline sits off the centre along `x`, `y` and `z`, in centre-layer widths.
/// Positive: the `R`, `U` and `F` layers are the thick ones.
pub const MIRROR_OFFSETS: [f64; 3] = [1.0 / 6.0, 1.0 / 3.0, 0.5];

/// Random moves per scramble: the 3×3×3's.
const SCRAMBLE_LENGTH: u32 = 25;

/// Mirror Blocks: the 3×3×3 mechanism (cuts at ±⅓, the centre layer ⅔ wide) in a cube of side 2
/// moved off the centre by [`MIRROR_OFFSETS`], with the cube's notation.
pub fn mirror_blocks() -> PuzzleDefinition {
    let unit = 2.0 / 3.0;
    let offset = MIRROR_OFFSETS.map(|o| o * unit);
    let faces = FACES
        .iter()
        .map(|&(name, normal, _)| {
            // The face's distance from the centre: 1, moved by the offset along its axis, out on
            // the positive side and in on the negative one.
            let shift: f64 = (0..3).map(|k| normal[k] * offset[k]).sum();
            FaceDefinition {
                name: name.to_owned(),
                plane: Plane::new(Vec3::new(normal[0], normal[1], normal[2]), 1.0 + shift),
                colour: MIRROR_SILVER.to_owned(),
            }
        })
        .collect();
    let axis = |name: &str, direction: Vec3| AxisDefinition {
        name: name.to_owned(),
        direction,
        order: 4,
        cuts: vec![-unit / 2.0, unit / 2.0],
    };
    PuzzleDefinition {
        name: "Mirror Blocks".to_owned(),
        faces,
        axes: vec![
            axis("x", Vec3::new(1.0, 0.0, 0.0)),
            axis("y", Vec3::new(0.0, 1.0, 0.0)),
            axis("z", Vec3::new(0.0, 0.0, 1.0)),
        ],
        notation: notation(),
        scramble_length: SCRAMBLE_LENGTH,
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: true,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::Anywhere,
        paints: Vec::new(),
        offsets: Vec::new(),
    }
}
