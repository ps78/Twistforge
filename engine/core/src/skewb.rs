//! The Skewb family: four corner axes of order 3, each cut once through the centre.
//!
//! As for every family, this file only *describes* a solid, axes and cuts; pieces, orbits and
//! moves are the compiler's. The mechanism is the one of the Skewb Diamond
//! ([`crate::octahedron::face_octahedron`] of two layers), whose faces are the cube's corners. Two
//! shells are offered:
//!
//! - **The Skewb** ([`skewb`]): a cube. Each cut runs through the centre across a corner axis,
//!   so a face shows a square centre and four corner triangles.
//! - **Meffert's Skewb Ultimate** ([`skewb_ultimate`]): a dodecahedron, cut by the same four
//!   planes. A cube fits inside a dodecahedron with its eight corners on eight of the
//!   dodecahedron's twenty, so the four axes are four of its ten vertex axes, and a third of a
//!   turn about one is a symmetry of the dodecahedron. The Skewb's square centres become pieces
//!   on two faces, whose turn in place now shows.
//!
//! Their state counts are checked against the published figures (tests/group_orders.rs).

use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The golden ratio, which places the dodecahedron's faces.
const PHI: f64 = 1.618_033_988_749_895;

/// The Skewb Ultimate's inradius: the Megaminx's, so the two dodecahedra look the same size.
const ULTIMATE_INRADIUS: f64 = 1.35;

/// The four turning corners, as WCA names Skewb turns: each letter turns the half of the puzzle
/// round that corner, clockwise seen from it. Axes are `x` to `R`, `y` to `U`, `z` to `F`, as
/// on the cube.
///
/// The four corners lie on four different axes (no two are opposite), and the corner opposite
/// each, the `UFR` corner and the three next to it round the top, is never turned: holding it is
/// what fixes the puzzle in space, as with WCA scrambles.
const CORNERS: [(char, &str, [f64; 3]); 4] = [
    ('R', "DRB", [1.0, -1.0, -1.0]),
    ('U', "ULB", [-1.0, 1.0, -1.0]),
    ('L', "DLF", [-1.0, -1.0, 1.0]),
    ('B', "DLB", [-1.0, -1.0, -1.0]),
];

/// The twelve faces of the Skewb Ultimate: name, the direction of the normal (unnormalised),
/// colour.
///
/// The normals are `(0, ±φ, ±1)` and its cyclic shifts: the dodecahedron round the cube
/// `[-1, 1]³`. Each pair of faces lies over one of the cube's faces, split along the line where
/// the cube's face meets the dodecahedron's edge, so the faces are named by the cube's face
/// and the side they lean towards: `UF` is the half of the top leaning to the front. The
/// colours are the Megaminx's, each pair over a cube face taking two that are told apart easily.
const ULTIMATE_FACES: [(&str, [f64; 3], &str); 12] = [
    ("UF", [0.0, PHI, 1.0], "#ffffff"),
    ("UB", [0.0, PHI, -1.0], "#9aa0a6"),
    ("DF", [0.0, -PHI, 1.0], "#ffd500"),
    ("DB", [0.0, -PHI, -1.0], "#8d5524"),
    ("FR", [1.0, 0.0, PHI], "#009b48"),
    ("FL", [-1.0, 0.0, PHI], "#8fd14f"),
    ("BR", [1.0, 0.0, -PHI], "#0046ad"),
    ("BL", [-1.0, 0.0, -PHI], "#4fc3f7"),
    ("RU", [PHI, 1.0, 0.0], "#b71234"),
    ("RD", [PHI, -1.0, 0.0], "#ff8fb8"),
    ("LU", [-PHI, 1.0, 0.0], "#ff5800"),
    ("LD", [-PHI, -1.0, 0.0], "#7e3f98"),
];

/// The four axes and the WCA names of their turns: one layer each side of the centre, the named
/// corner's at the tip.
fn axes_and_notation() -> (Vec<AxisDefinition>, NotationTable) {
    let mut axes = Vec::new();
    let mut faces = Vec::new();
    for (axis, &(letter, corner, [x, y, z])) in CORNERS.iter().enumerate() {
        axes.push(AxisDefinition {
            name: corner.to_lowercase(),
            direction: Vec3::new(x, y, z).normalized(),
            order: 3,
            cuts: vec![0.0],
        });
        faces.push(NamedTurn {
            letter,
            axis,
            from_tip: true,
        });
    }
    let notation = NotationTable {
        faces,
        slices: Vec::new(),
        rotations: Vec::new(),
        style: NotationStyle::Sign,
    };
    (axes, notation)
}

/// A definition of the Skewb mechanism in the given shell.
fn skewb_in(name: &str, faces: Vec<FaceDefinition>) -> PuzzleDefinition {
    let (axes, notation) = axes_and_notation();
    PuzzleDefinition {
        name: name.to_owned(),
        faces,
        axes,
        notation,
        // WCA scrambles the Skewb from a random state; eleven moves is God's number, and 15
        // random turns of four axes mix it as well as the 2×2×2's 15 do.
        scramble_length: 15,
        // Only the four named halves, as WCA scrambles: the `UFR` corner stays, and a solution in
        // `R`, `U`, `L`, `B` needs no turn of the whole puzzle.
        scramble_blocks: ScrambleBlocks::FromTip,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    }
}

/// The Skewb: the cube `[-1, 1]³` in the cube's colours, turned about four of its corners.
pub fn skewb() -> PuzzleDefinition {
    let faces = crate::cube::FACES
        .iter()
        .map(|&(name, [x, y, z], colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(Vec3::new(x, y, z), 1.0),
            colour: colour.to_owned(),
        })
        .collect();
    skewb_in("Skewb", faces)
}

/// Meffert's Skewb Ultimate: the Skewb's mechanism in a dodecahedron with twelve colours.
pub fn skewb_ultimate() -> PuzzleDefinition {
    let faces = ULTIMATE_FACES
        .iter()
        .map(|&(name, [x, y, z], colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(Vec3::new(x, y, z).normalized(), ULTIMATE_INRADIUS),
            colour: colour.to_owned(),
        })
        .collect();
    skewb_in("Skewb Ultimate", faces)
}
