//! The cube family: the N×N×N generator.
//!
//! A cube is the solid `[-1, 1]³` with three axes of order 4, each cut into `n` equal layers. This
//! file only *describes* that; everything else (pieces, orbits, moves) the compiler derives, the
//! same way it will for every other family.

use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The smallest cube the generator makes. A 1×1×1 has a piece with six stickers whose
/// orientation is not cyclic, which the compiler does not model.
pub const MIN_CUBE_SIZE: u32 = 2;

/// The largest cube the generator makes: the scope of the project (design.md, "Scope").
pub const MAX_CUBE_SIZE: u32 = 10;

/// The face letters, their outward normals and their colours. Colours follow the Western scheme
/// (white opposite yellow, green opposite blue, red opposite orange).
///
/// The order `U D F B R L` matters: a piece's reference sticker is the one on its lowest-numbered
/// face, so this order gives the usual orientation convention (corners and U/D edges are
/// referenced by their U or D sticker, the middle-layer edges by their F or B sticker). A quarter
/// turn of `R` then twists corners and flips no edge, a quarter turn of `F` flips four edges.
pub(crate) const FACES: [(&str, [f64; 3], &str); 6] = [
    ("U", [0.0, 1.0, 0.0], "#ffffff"),
    ("D", [0.0, -1.0, 0.0], "#ffd500"),
    ("F", [0.0, 0.0, 1.0], "#009b48"),
    ("B", [0.0, 0.0, -1.0], "#0046ad"),
    ("R", [1.0, 0.0, 0.0], "#b71234"),
    ("L", [-1.0, 0.0, 0.0], "#ff5800"),
];

/// Random moves per scramble: the WCA lengths where WCA scrambles with random moves (40 for
/// the 4×4×4 up to 100 for the 7×7×7, 20 more per layer), continued the same way to 10×10×10.
/// WCA scrambles the 2×2×2 and 3×3×3 from random states, which needs a solver (M3); until then
/// 15 and 25 random moves mix them well.
fn scramble_length(n: u32) -> u32 {
    match n {
        2 => 15,
        3 => 25,
        _ => 20 * (n - 2),
    }
}

/// The N×N×N cube, for `n` in [`MIN_CUBE_SIZE`]`..=`[`MAX_CUBE_SIZE`].
///
/// Axes: `x` points to `R`, `y` to `U`, `z` to `F`, so `R`, `U` and `F` are the positive turns of
/// layer 0 of their axes, and `L`, `D`, `B` turn the last layer the other way.
pub fn cube(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_CUBE_SIZE..=MAX_CUBE_SIZE).contains(&n) {
        return Err(format!(
            "a cube has between {MIN_CUBE_SIZE} and {MAX_CUBE_SIZE} layers, not {n}"
        ));
    }
    let faces = FACES
        .iter()
        .map(|&(name, [x, y, z], colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(Vec3::new(x, y, z), 1.0),
            colour: colour.to_owned(),
        })
        .collect();
    // Cuts at -1 + 2k/n for k = 1..n-1: n layers of equal thickness.
    let cuts: Vec<f64> = (1..n)
        .map(|k| -1.0 + 2.0 * f64::from(k) / f64::from(n))
        .collect();
    let axis = |name: &str, direction: Vec3| AxisDefinition {
        name: name.to_owned(),
        direction,
        order: 4,
        cuts: cuts.clone(),
    };
    let axes = vec![
        axis("x", Vec3::new(1.0, 0.0, 0.0)),
        axis("y", Vec3::new(0.0, 1.0, 0.0)),
        axis("z", Vec3::new(0.0, 0.0, 1.0)),
    ];
    Ok(PuzzleDefinition {
        name: format!("{n}×{n}×{n}"),
        faces,
        axes,
        notation: notation(),
        scramble_length: scramble_length(n),
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}

/// WCA/SiGN for the three axes `x` (`R`), `y` (`U`), `z` (`F`): shared with the cuboids, whose
/// axes are the same.
pub(crate) fn notation() -> NotationTable {
    let turn = |letter, axis, from_tip| NamedTurn {
        letter,
        axis,
        from_tip,
    };
    NotationTable {
        faces: vec![
            turn('R', 0, true),
            turn('L', 0, false),
            turn('U', 1, true),
            turn('D', 1, false),
            turn('F', 2, true),
            turn('B', 2, false),
        ],
        slices: vec![turn('M', 0, false), turn('E', 1, false), turn('S', 2, true)],
        rotations: vec![turn('x', 0, true), turn('y', 1, true), turn('z', 2, true)],
        style: NotationStyle::Sign,
    }
}
