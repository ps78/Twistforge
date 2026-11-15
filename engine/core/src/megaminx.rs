//! The Megaminx family: a dodecahedron whose faces turn by fifths.
//!
//! The solid is a regular dodecahedron. Each of its six axes of order 5 runs through the centres
//! of two opposite faces and is cut by planes placed symmetrically about the middle, so that a
//! face's cap turns as a layer. As for the cube, this file only *describes* that; the compiler
//! finds pieces, orbits and moves. Sizes are odd: `n = 2k + 1` slabs per axis, `k` cuts below each
//! face (3 the Megaminx, 5 the Gigaminx, 7 the Teraminx, 9 the Petaminx). Their state counts are
//! the published ones (tests/group_orders.rs). Even sizes (the Kilominx, 2, and the Master
//! Kilominx, 4) have a face of corner-like pieces meeting at its centre, which needs cuts through
//! the face centres: cuts perpendicular to the face axes cannot make that (docs/m4-plan.md).
//!
//! Measured from the centre in units of the solid's inradius, the vertices of a face axis lie in
//! four rings, at heights 1, φ⁻³, −φ⁻³, −1 (φ⁻³ = √5 − 2 = 0.236). A cut that is to leave the 20
//! corners whole has to fall between the outer two rings of its side, so every cut below does.

use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The smallest size the generator makes: the Megaminx.
pub const MIN_MEGAMINX_SIZE: u32 = 3;

/// The largest size the generator makes: the Petaminx, four cuts below each face, 1 212 stickers
/// on 962 pieces. The 11-layer Examinx compiles too, but its solver tables take long enough in a
/// browser that it is left out.
pub const MAX_MEGAMINX_SIZE: u32 = 9;

/// The distance from the centre to each face. A cube of half-size 1 has inradius 1 and reaches
/// 1.73; this puts the corners of the dodecahedron at 1.70, about as big on screen.
const INRADIUS: f64 = 1.35;

/// Where the second ring of vertices lies, as a fraction of the inradius: √5 − 2.
const SECOND_RING: f64 = 0.236_067_977_499_789_7;

/// The face ring each face belongs to.
#[derive(Clone, Copy)]
pub(crate) enum Ring {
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
pub(crate) const FACES: [(char, &str, Ring, f64, &str); 12] = [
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
pub(crate) fn normal(ring: Ring, azimuth: f64) -> Vec3 {
    let (y, h) = match ring {
        Ring::Top => return Vec3::new(0.0, 1.0, 0.0),
        Ring::Bottom => return Vec3::new(0.0, -1.0, 0.0),
        Ring::Upper => (1.0 / 5.0_f64.sqrt(), 2.0 / 5.0_f64.sqrt()),
        Ring::Lower => (-1.0 / 5.0_f64.sqrt(), 2.0 / 5.0_f64.sqrt()),
    };
    let a = azimuth.to_radians();
    Vec3::new(h * a.sin(), y, h * a.cos())
}

/// Heights of the cuts of one axis, descending, in units of the inradius: `k = (n − 1) / 2` below
/// each of its two faces.
///
/// A cut is best described where it crosses the edges that leave the face's corners (from the
/// first vertex ring to the second): cut `j` crosses them at the fraction `f_j = 2j / (4k + 1)` of
/// their length from the face. Those edges are the solid's edges, and each is crossed from both
/// ends, by the cuts of the faces at its two corners. So along an edge the corner piece has `f_1`,
/// each wing `f_j − f_(j−1)`, and the middle edge piece what is left, `1 − 2 f_k`. With these
/// fractions a corner and every wing take the same length and the middle edge piece half of it,
/// as on the real puzzles: 0.4, 0.2, 0.4 of an edge on the Megaminx (cut at height 0.694).
///
/// Every cut stays above `1/φ = 0.618` (the fraction stays below a half): there a cut crosses each
/// neighbouring face in a line parallel to the shared edge and less than halfway along the edges
/// beside it. Lower, the cuts of two non-adjacent neighbours would overlap on a face, which leaves
/// no middle edge and cuts the face into pieces no real Gigaminx or Teraminx has. The neighbours'
/// centres lie lower still, at `1/√5 = 0.447`, so every face keeps its centre.
fn cut_heights(n: u32) -> Vec<f64> {
    let k = (n - 1) / 2;
    let edge_drop = 1.0 - SECOND_RING;
    let below_face: Vec<f64> = (1..=k)
        .map(|j| {
            let fraction = f64::from(2 * j) / f64::from(4 * k + 1);
            (1.0 - fraction * edge_drop) * INRADIUS
        })
        .collect();
    let mut heights = below_face.clone();
    heights.extend(below_face.iter().rev().map(|h| -h));
    heights
}

/// Random moves per scramble: about what WCA gives the Megaminx (77), more for bigger ones.
fn scramble_length(n: u32) -> u32 {
    70 + 25 * (n - 3)
}

/// The usual name of each size.
fn name(n: u32) -> String {
    match n {
        3 => "Megaminx".to_owned(),
        5 => "Gigaminx".to_owned(),
        7 => "Teraminx".to_owned(),
        9 => "Petaminx".to_owned(),
        _ => format!("Megaminx {n}"),
    }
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
    if n % 2 == 0 {
        return Err(format!(
            "a Megaminx has an odd number of layers (3, 5, 7, …), not {n}: an even one needs \
             cuts through its face centres, which cuts parallel to the faces cannot make"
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
    let (axes, table) = axes_and_turns(&cut_heights(n));
    Ok(PuzzleDefinition {
        name: name(n),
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
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}

/// The six axes through opposite faces, each with `cuts`, and the twelve face letters that turn
/// them. The vertex-turning icosahedron has the same axes (an icosahedron's vertices are a
/// dodecahedron's face normals), so it takes them, letters included, from here.
///
/// Axis `i` points at face `i` of [`FACES`], one of the six that come first; layer 0 is that
/// face's cap, and its opposite face turns the last layer.
pub(crate) fn axes_and_turns(cuts: &[f64]) -> (Vec<AxisDefinition>, Vec<NamedTurn>) {
    let axes: Vec<AxisDefinition> = FACES[..6]
        .iter()
        .map(|&(letter, _, ring, azimuth, _)| AxisDefinition {
            name: letter.to_ascii_lowercase().to_string(),
            direction: normal(ring, azimuth),
            order: 5,
            cuts: cuts.to_vec(),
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
    (axes, table)
}
