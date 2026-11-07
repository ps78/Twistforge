//! The Megaminx family: a dodecahedron whose faces turn by fifths.
//!
//! The solid is a regular dodecahedron. Each of its six axes of order 5 runs through the centres
//! of two opposite faces and is cut by planes placed symmetrically about the middle, so that a
//! face's cap turns as a layer. As for the cube, this file only *describes* that; the compiler
//! finds pieces, orbits and moves. Only the classic size, 3, is offered so far. Bigger ones (4
//! Master Kilominx, 5 Gigaminx, …) compile from the same code but have no published state count
//! to check them against yet, and the 2-layer Kilominx cannot be described by cuts perpendicular
//! to the face axes at all (docs/m4-plan.md, "What is not done").
//!
//! Measured from the centre in units of the solid's inradius, the vertices of a face axis lie in
//! four rings, at heights 1, φ⁻³, −φ⁻³, −1 (φ⁻³ = √5 − 2 = 0.236). A cut that is to leave the 20
//! corners whole has to fall between the outer two rings of its side, so every cut below does.

use crate::definition::{
    AxisDefinition, FaceDefinition, NamedTurn, NotationStyle, NotationTable, PuzzleDefinition,
    ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The smallest size the generator makes: the Megaminx.
pub const MIN_MEGAMINX_SIZE: u32 = 3;

/// The largest size the generator makes.
pub const MAX_MEGAMINX_SIZE: u32 = 3;

/// The distance from the centre to each face. A cube of half-size 1 has inradius 1 and reaches
/// 1.73; this puts the corners of the dodecahedron at 1.70, about as big on screen.
const INRADIUS: f64 = 1.35;

/// Where the second ring of vertices lies, as a fraction of the inradius: √5 − 2.
const SECOND_RING: f64 = 0.236_067_977_499_789_7;

/// The face ring each face belongs to.
#[derive(Clone, Copy)]
enum Ring {
    Top,
    Upper,
    Lower,
    Bottom,
}

/// The twelve faces: move letter, name, ring, and the azimuth in degrees (clockwise seen from
/// above, the front being 0°), and colour.
///
/// The letters are for typing, not for meaning: `U D F B R L` and six more. Opposite faces share
/// an axis, so they are listed by the axis that has them: the six upper faces first, each
/// followed (in the second table) by its opposite.
const FACES: [(char, &str, Ring, f64, &str); 12] = [
    ('U', "U", Ring::Top, 0.0, "#ffffff"),
    ('F', "F", Ring::Upper, 0.0, "#009b48"),
    ('R', "R", Ring::Upper, 72.0, "#b71234"),
    ('G', "BR", Ring::Upper, 144.0, "#ff8fb8"),
    ('H', "BL", Ring::Upper, 216.0, "#4fc3f7"),
    ('L', "L", Ring::Upper, 288.0, "#ffd500"),
    ('D', "D", Ring::Bottom, 0.0, "#9aa0a6"),
    ('B', "B", Ring::Lower, 180.0, "#0046ad"),
    ('N', "DBL", Ring::Lower, 252.0, "#ff5800"),
    ('K', "DL", Ring::Lower, 324.0, "#8fd14f"),
    ('J', "DR", Ring::Lower, 36.0, "#8d5524"),
    ('M', "DBR", Ring::Lower, 108.0, "#7e3f98"),
];

/// The outward unit normal of a face: a vertex of the icosahedron, which is the dodecahedron's
/// dual. The rings lie at `±1/√5` and have radius `2/√5`.
fn normal(ring: Ring, azimuth: f64) -> Vec3 {
    let (y, h) = match ring {
        Ring::Top => return Vec3::new(0.0, 1.0, 0.0),
        Ring::Bottom => return Vec3::new(0.0, -1.0, 0.0),
        Ring::Upper => (1.0 / 5.0_f64.sqrt(), 2.0 / 5.0_f64.sqrt()),
        Ring::Lower => (-1.0 / 5.0_f64.sqrt(), 2.0 / 5.0_f64.sqrt()),
    };
    let a = azimuth.to_radians();
    Vec3::new(h * a.sin(), y, h * a.cos())
}

/// Heights of the cuts of one axis, descending, in units of the inradius.
///
/// The cuts step down from the face by `√5 − 2` each (so the first, the Megaminx's, is at
/// `3 − √5 = 0.764`), where they cross each edge that leaves a corner at 0.309, `cos 72°`, of its
/// length from that corner. Even sizes add the middle cut.
fn cut_heights(n: u32) -> Vec<f64> {
    let fraction: Vec<f64> = (1..=(n - 1) / 2)
        .map(|j| 1.0 - f64::from(j) * SECOND_RING)
        .collect();
    let mut heights: Vec<f64> = fraction.iter().map(|f| f * INRADIUS).collect();
    if n % 2 == 0 {
        heights.push(0.0);
    }
    heights.extend(fraction.iter().rev().map(|f| -f * INRADIUS));
    heights
}

/// Random moves per scramble: about what WCA gives the Megaminx (77), more for bigger ones.
fn scramble_length(n: u32) -> u32 {
    70 + 25 * (n - 3)
}

/// The Megaminx family at size `n`, for `n` in [`MIN_MEGAMINX_SIZE`]`..=`[`MAX_MEGAMINX_SIZE`].
///
/// Each axis points at the centre of one of the six upper faces, and layer 0 is that face's
/// cap, so a positive turn is clockwise seen from that face. Its opposite face turns the last
/// layer the other way.
pub fn megaminx(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_MEGAMINX_SIZE..=MAX_MEGAMINX_SIZE).contains(&n) {
        return Err(format!(
            "a Megaminx has between {MIN_MEGAMINX_SIZE} and {MAX_MEGAMINX_SIZE} layers, not {n}"
        ));
    }
    let faces = FACES
        .iter()
        .map(|&(_, name, ring, azimuth, colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(normal(ring, azimuth), INRADIUS),
            colour: colour.to_owned(),
        })
        .collect();
    let cuts = cut_heights(n);
    // Axis `i` is the face `i` of the table, for the six that come first; its other end is the
    // face `6 + i` listed after them. The upper faces' opposites are in the same order.
    let axes: Vec<AxisDefinition> = FACES[..6]
        .iter()
        .map(|&(letter, _, ring, azimuth, _)| AxisDefinition {
            name: letter.to_ascii_lowercase().to_string(),
            direction: normal(ring, azimuth),
            order: 5,
            cuts: cuts.clone(),
        })
        .collect();
    // Which table entry is opposite which: the one whose normal is the negation.
    let opposite = |i: usize| {
        let n = normal(FACES[i].2, FACES[i].3);
        (0..FACES.len())
            .find(|&j| {
                let m = normal(FACES[j].2, FACES[j].3);
                (m + n).length() < 1e-9
            })
            .expect("every face has an opposite")
    };
    let mut table = Vec::new();
    for axis in 0..6 {
        table.push(NamedTurn {
            letter: FACES[axis].0,
            axis,
            from_tip: true,
        });
        table.push(NamedTurn {
            letter: FACES[opposite(axis)].0,
            axis,
            from_tip: false,
        });
    }
    Ok(PuzzleDefinition {
        name: match n {
            3 => "Megaminx".to_owned(),
            4 => "Master Kilominx".to_owned(),
            5 => "Gigaminx".to_owned(),
            _ => format!("Megaminx {n}"),
        },
        faces,
        axes,
        notation: NotationTable {
            faces: table,
            slices: Vec::new(),
            rotations: Vec::new(),
            style: NotationStyle::Sign,
        },
        scramble_length: scramble_length(n),
        scramble_blocks: ScrambleBlocks::EitherEnd,
    })
}
