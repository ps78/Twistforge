//! Mirror Blocks: a 3×3×3 mechanism in a cube that sits off its centre, a different amount along
//! each axis, every face the same gold.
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
//! The layers are the owner's puzzle's, in millimetres ([`MIRROR_LAYERS`], docs/decisions.md): 57
//! each way round a centre of 19, the `R`, `U` and `F` layers the thick ones, the thinnest (`D`,
//! 9 mm) under half the centre's and the thickest (`U`, 29 mm) over one and a half times it.

use crate::cube::{FACES, notation};
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The colour of every face: the owner's puzzle's golden mirror finish, as one gold.
pub const MIRROR_GOLD: &str = "#d4af37";

/// The three layers along `x`, `y` and `z` in millimetres, each from the negative end to the
/// positive one (`L` to `R`, `D` to `U`, `B` to `F`), as measured on the owner's puzzle. Each
/// axis adds up to the same 57 mm round the same 19 mm centre layer; no two outer layers are
/// alike, so every piece has its own size.
pub const MIRROR_LAYERS: [[f64; 3]; 3] =
    [[12.0, 19.0, 26.0], [9.0, 19.0, 29.0], [17.0, 19.0, 21.0]];

/// How far the outline sits off the centre along `x`, `y` and `z`, in centre-layer widths: half
/// the difference of an axis's two outer layers ([`MIRROR_LAYERS`]). Positive where the layer at
/// the positive end is the thick one.
pub fn mirror_offsets() -> [f64; 3] {
    MIRROR_LAYERS.map(|[low, centre, high]| (high - low) / 2.0 / centre)
}

/// Random moves per scramble: the 3×3×3's.
const SCRAMBLE_LENGTH: u32 = 25;

/// Mirror Blocks: the 3×3×3 mechanism (cuts at ±⅓, the centre layer ⅔ wide) in a cube of side 2
/// moved off the centre by [`mirror_offsets`], with the cube's notation.
pub fn mirror_blocks() -> PuzzleDefinition {
    let unit = 2.0 / 3.0;
    let offset = mirror_offsets().map(|o| o * unit);
    let faces = FACES
        .iter()
        .map(|&(name, normal, _)| {
            // The face's distance from the centre: 1, moved by the offset along its axis, out on
            // the positive side and in on the negative one.
            let shift: f64 = (0..3).map(|k| normal[k] * offset[k]).sum();
            FaceDefinition {
                name: name.to_owned(),
                plane: Plane::new(Vec3::new(normal[0], normal[1], normal[2]), 1.0 + shift),
                colour: MIRROR_GOLD.to_owned(),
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
