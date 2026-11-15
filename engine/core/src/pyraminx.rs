//! The Pyraminx family: a tetrahedron turned about its four vertices.
//!
//! A Pyraminx of `n` layers is a regular tetrahedron with four axes of order 3, one through each
//! vertex, each cut into `n` slabs of equal thickness. As for the cube, this file only *describes*
//! that; pieces, orbits and moves are the compiler's. For `n = 3` they come out as the classic
//! puzzle: four tips and four axial pieces with three stickers, six edges with two. Bigger sizes
//! (4 the Master Pyraminx, 5 the Professor) add wings along the edges and centres on the faces,
//! as a big cube does: the cuts parallel to the faces split the solid into small tetrahedra and
//! octahedra, and every one of those that shows is a piece. Their state counts are the published
//! ones for every size offered (tests/group_orders.rs).
//!
//! The base slab of an axis (the layer farthest from its vertex) is a legal turn, as the middle
//! layers alone are: they equal a turn of the upper layers combined with a rotation of the whole
//! puzzle. Hands turn the upper layers and the tip, which is what the notation and the scrambler
//! treat as the moves (see [`crate::definition::ScrambleBlocks::FromTip`]).

use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The smallest Pyraminx the generator makes: the classic one. With two layers the axial pieces
/// and the tips are one and the same.
pub const MIN_PYRAMINX_SIZE: u32 = 3;

/// The largest Pyraminx the generator makes, as big as the largest cube. A 10-layer Pyraminx has
/// 400 stickers on 294 pieces (a 10×10×10 has 600 on 488).
pub const MAX_PYRAMINX_SIZE: u32 = 10;

/// The distance of each vertex from the centre. A cube of half-size 1 reaches 1.73; this keeps a
/// Pyraminx about as big on screen, and inside the ball of radius 2 the compiler assumes.
const CIRCUMRADIUS: f64 = 2.0;

/// The vertices, which are also the axes: letter, horizontal direction `(x, z)`, in the usual
/// holding: `U` on top, `L` and `R` at the front, `B` at the back.
const VERTICES: [(&str, f64, f64); 4] = [
    ("U", 0.0, 0.0),
    ("L", -0.866_025_403_784_438_6, 0.5),
    ("R", 0.866_025_403_784_438_6, 0.5),
    ("B", 0.0, -1.0),
];

/// The faces: name, the vertex it lies opposite, and its colour. A face is named for where it
/// is, since the letters belong to the vertices.
const FACES: [(&str, usize, &str); 4] = [
    ("Bottom", 0, "#ffd500"),
    ("Front", 3, "#009b48"),
    ("Left", 2, "#b71234"),
    ("Right", 1, "#0046ad"),
];

/// The unit direction from the centre to vertex `i`.
fn vertex_direction(i: usize) -> Vec3 {
    if i == 0 {
        return Vec3::new(0.0, 1.0, 0.0);
    }
    // The other three lie below the centre by a third of the radius.
    let horizontal = (8.0_f64).sqrt() / 3.0;
    let (_, x, z) = VERTICES[i];
    Vec3::new(x * horizontal, -1.0 / 3.0, z * horizontal)
}

/// Random moves per scramble. WCA scrambles a Pyraminx with 11 moves of the upper layers and then
/// turns the tips at random; the scrambler draws tips among its moves, so a little more mixes as
/// well. Bigger ones turn more layers, so take more.
fn scramble_length(n: u32) -> u32 {
    9 + 3 * n
}

/// The Pyraminx of `n` layers, for `n` in [`MIN_PYRAMINX_SIZE`]`..=`[`MAX_PYRAMINX_SIZE`].
///
/// Axes `U`, `L`, `R`, `B` point to the vertices, and layer 0 is the tip, so a positive turn is
/// clockwise seen from the vertex, as in WCA notation.
pub fn pyraminx(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_PYRAMINX_SIZE..=MAX_PYRAMINX_SIZE).contains(&n) {
        return Err(format!(
            "a Pyraminx has between {MIN_PYRAMINX_SIZE} and {MAX_PYRAMINX_SIZE} layers, not {n}"
        ));
    }
    let faces = FACES
        .iter()
        .map(|&(name, opposite, colour)| FaceDefinition {
            name: name.to_owned(),
            // The face opposite a vertex lies a third of the radius from the centre, on the far
            // side from that vertex.
            plane: Plane::new(-vertex_direction(opposite), CIRCUMRADIUS / 3.0),
            colour: colour.to_owned(),
        })
        .collect();
    // From the tip down: `k` layers' thickness below the vertex, the vertex at `CIRCUMRADIUS`.
    let height = 4.0 * CIRCUMRADIUS / 3.0;
    let cuts: Vec<f64> = (1..n)
        .map(|k| CIRCUMRADIUS - height * f64::from(k) / f64::from(n))
        .collect();
    let axes = (0..4)
        .map(|i| AxisDefinition {
            name: VERTICES[i].0.to_lowercase(),
            direction: vertex_direction(i),
            order: 3,
            cuts: cuts.clone(),
        })
        .collect();
    let turn = |letter: char, axis| NamedTurn {
        letter,
        axis,
        from_tip: true,
    };
    let notation = NotationTable {
        faces: vec![turn('U', 0), turn('L', 1), turn('R', 2), turn('B', 3)],
        slices: Vec::new(),
        rotations: Vec::new(),
        style: NotationStyle::Pyraminx,
    };
    Ok(PuzzleDefinition {
        name: match n {
            3 => "Pyraminx".to_owned(),
            4 => "Master Pyraminx".to_owned(),
            5 => "Professor Pyraminx".to_owned(),
            _ => format!("Pyraminx {n}"),
        },
        faces,
        axes,
        notation,
        scramble_length: scramble_length(n),
        scramble_blocks: ScrambleBlocks::FromTip,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}
