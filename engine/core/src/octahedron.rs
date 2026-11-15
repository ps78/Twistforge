//! The octahedron families: a regular octahedron turned about its faces or about its vertices.
//!
//! As for every family, this file only *describes* a solid, axes and cuts; pieces, orbits and
//! moves are the compiler's. There are two mechanisms, and each is a family of sizes:
//!
//! - **Face-turning** ([`face_octahedron`]): four axes of order 3 through opposite faces, each cut
//!   into `n` slabs of equal thickness, so every face shows a grid of `n²` triangles as a
//!   Pyraminx's does. Two layers is the Skewb Diamond, three the Face-Turning Octahedron (FTO).
//! - **Vertex-turning** ([`vertex_octahedron`]): three axes of order 4 through opposite vertices,
//!   which is the cube's mechanism in an octahedral shell. Three layers is Trajber's Octahedron.
//!
//! Their state counts are checked against the published figures where there are some, and
//! against a closed formula, orbit by orbit, for every size offered (tests/group_orders.rs).

use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The smallest face-turning octahedron: the Skewb Diamond, one cut through the middle.
pub const MIN_FACE_OCTAHEDRON_SIZE: u32 = 2;

/// The largest face-turning octahedron, as many layers as the largest cube and Pyraminx. Ten
/// layers is 800 stickers on 686 pieces.
pub const MAX_FACE_OCTAHEDRON_SIZE: u32 = 10;

/// The smallest vertex-turning octahedron: Trajber's.
pub const MIN_VERTEX_OCTAHEDRON_SIZE: u32 = 3;

/// The largest vertex-turning octahedron: nine layers, the cube's 9×9×9 mechanism.
pub const MAX_VERTEX_OCTAHEDRON_SIZE: u32 = 9;

/// The distance of each vertex from the centre, as for the Pyraminx: a pointed solid looks about
/// as big as a cube of half-size 1 at this size, and stays inside the ball of radius 2 the
/// compiler assumes.
const CIRCUMRADIUS: f64 = 2.0;

/// The eight faces when the octahedron rests on a face: name, move letter, height of the normal
/// (`1`, `±1/3` or `−1`), azimuth in degrees (clockwise seen from above, the front at 0°), colour.
///
/// The names are the FTO's: `U` on top, `F`, `BR` and `BL` round it, sharing an edge with it, then
/// `R`, `B` and `L` below them, and `D` at the bottom. `BR` and `BL` are typed `G` and `H`, the
/// letters the Megaminx uses for its own back-right and back-left faces. Opposite faces share an
/// axis; each upper face is followed by its opposite.
const FACES: [(&str, char, Height, f64, &str); 8] = [
    ("U", 'U', Height::Top, 0.0, "#ffffff"),
    ("D", 'D', Height::Bottom, 0.0, "#9aa0a6"),
    ("F", 'F', Height::Upper, 0.0, "#b71234"),
    ("B", 'B', Height::Lower, 180.0, "#ffd500"),
    ("BR", 'G', Height::Upper, 120.0, "#0046ad"),
    ("L", 'L', Height::Lower, 300.0, "#009b48"),
    ("BL", 'H', Height::Upper, 240.0, "#7e3f98"),
    ("R", 'R', Height::Lower, 60.0, "#ff5800"),
];

/// Where a face's normal points, seen from the face the octahedron rests on.
#[derive(Clone, Copy)]
enum Height {
    Top,
    Upper,
    Lower,
    Bottom,
}

/// The outward unit normal of a face. The side faces' normals lie at `±1/3` and have a
/// horizontal part of `√8/3`.
fn face_normal(height: Height, azimuth: f64) -> Vec3 {
    let y = match height {
        Height::Top => return Vec3::new(0.0, 1.0, 0.0),
        Height::Bottom => return Vec3::new(0.0, -1.0, 0.0),
        Height::Upper => 1.0 / 3.0,
        Height::Lower => -1.0 / 3.0,
    };
    let h = 8.0_f64.sqrt() / 3.0;
    let a = azimuth.to_radians();
    Vec3::new(h * a.sin(), y, h * a.cos())
}

/// The octahedron's faces, at the distance its circumradius gives (`R/√3`).
fn faces() -> Vec<FaceDefinition> {
    FACES
        .iter()
        .map(|&(name, _, height, azimuth, colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(face_normal(height, azimuth), CIRCUMRADIUS / 3.0_f64.sqrt()),
            colour: colour.to_owned(),
        })
        .collect()
}

/// The face-turning octahedron of `n` layers, for `n` in
/// [`MIN_FACE_OCTAHEDRON_SIZE`]`..=`[`MAX_FACE_OCTAHEDRON_SIZE`].
///
/// Each of the four axes points at one of `U`, `F`, `BR`, `BL`; layer 0 is that face's cap, so a
/// positive turn is clockwise seen from that face, and its opposite face turns the last layer.
/// The cuts divide the distance between two opposite faces into `n` equal slabs: the same cuts
/// the Pyraminx makes, since an octahedron is a tetrahedron with its corners cut off to the
/// middle of its edges, and they cross each face in the same triangular grid.
pub fn face_octahedron(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_FACE_OCTAHEDRON_SIZE..=MAX_FACE_OCTAHEDRON_SIZE).contains(&n) {
        return Err(format!(
            "a face-turning octahedron has between {MIN_FACE_OCTAHEDRON_SIZE} and \
             {MAX_FACE_OCTAHEDRON_SIZE} layers, not {n}"
        ));
    }
    let inradius = CIRCUMRADIUS / 3.0_f64.sqrt();
    let cuts: Vec<f64> = (1..n)
        .map(|k| inradius - 2.0 * inradius * f64::from(k) / f64::from(n))
        .collect();
    let mut axes = Vec::new();
    let mut table = Vec::new();
    // The table lists each upper face and then its opposite: axis `i` is the pair `2i`, `2i + 1`.
    for (axis, pair) in FACES.chunks(2).enumerate() {
        let (_, letter, height, azimuth, _) = pair[0];
        axes.push(AxisDefinition {
            name: letter.to_ascii_lowercase().to_string(),
            direction: face_normal(height, azimuth),
            order: 3,
            cuts: cuts.clone(),
        });
        table.push(NamedTurn {
            letter,
            axis,
            from_tip: true,
        });
        table.push(NamedTurn {
            letter: pair[1].1,
            axis,
            from_tip: false,
        });
    }
    Ok(PuzzleDefinition {
        name: match n {
            2 => "Skewb Diamond".to_owned(),
            3 => "Face-Turning Octahedron".to_owned(),
            _ => format!("Face-Turning Octahedron {n}"),
        },
        faces: faces(),
        axes,
        notation: NotationTable {
            faces: table,
            slices: Vec::new(),
            rotations: Vec::new(),
            style: NotationStyle::Sign,
        },
        // About ten random turns per layer: the FTO is commonly scrambled with 30 or so.
        scramble_length: 10 * n + 5,
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}

/// How far out the cube's cuts reach, as a fraction of the circumradius: `n / (3n − 4)`.
///
/// The vertex-turning octahedron is an `n×n×n` cube's mechanism (cuts at `±c·R·(1 − 2k/n)`)
/// inside an octahedron. On a face, in barycentric coordinates, the cuts of the three axes are
/// lines parallel to the face's edges at `c(n − 2k)/n`. Equal steps of `2c/n` everywhere, the
/// triangle in the middle of the face included, need exactly this `c`. It also keeps every one of
/// the cube's outer pieces on the surface (its corners become the face centres), and no three cut
/// lines meet in one point: they would at `c = 1` (cuts in equal slabs between the vertices),
/// where the face centres shrink to nothing.
fn vertex_cut_reach(n: u32) -> f64 {
    f64::from(n) / f64::from(3 * n - 4)
}

/// The vertex-turning octahedron of `n` layers, for odd `n` in
/// [`MIN_VERTEX_OCTAHEDRON_SIZE`]`..=`[`MAX_VERTEX_OCTAHEDRON_SIZE`].
///
/// The six vertices are named as a cube's faces are, which is what they are in this mechanism:
/// `U` and `D` on top and at the bottom, `F`, `R`, `B`, `L` round the middle. Notation, slices and
/// rotations are the cube's.
///
/// Even sizes are rejected: they cut through the middle of every axis, and those planes contain
/// the octahedron's edges, so every piece would show a single sticker.
pub fn vertex_octahedron(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_VERTEX_OCTAHEDRON_SIZE..=MAX_VERTEX_OCTAHEDRON_SIZE).contains(&n) {
        return Err(format!(
            "a vertex-turning octahedron has between {MIN_VERTEX_OCTAHEDRON_SIZE} and \
             {MAX_VERTEX_OCTAHEDRON_SIZE} layers, not {n}"
        ));
    }
    if n % 2 == 0 {
        return Err(format!(
            "a vertex-turning octahedron has an odd number of layers (3, 5, 7, 9), not {n}: an \
             even one cuts along every edge of the solid"
        ));
    }
    let reach = vertex_cut_reach(n) * CIRCUMRADIUS;
    let cuts: Vec<f64> = (1..n)
        .map(|k| reach * (1.0 - 2.0 * f64::from(k) / f64::from(n)))
        .collect();
    let axis = |name: &str, direction: Vec3| AxisDefinition {
        name: name.to_owned(),
        direction,
        order: 4,
        cuts: cuts.clone(),
    };
    // The octahedron rests on a face for the face-turning family; here it stands on a vertex, as
    // a cube stands on a face, so the faces are turned to put `U` on top.
    let tilt = vertex_frame();
    let faces = faces()
        .into_iter()
        .map(|f| FaceDefinition {
            plane: Plane::new(tilt(f.plane.normal), f.plane.offset),
            ..f
        })
        .collect();
    let turn = |letter, axis, from_tip| NamedTurn {
        letter,
        axis,
        from_tip,
    };
    Ok(PuzzleDefinition {
        name: match n {
            3 => "Trajber's Octahedron".to_owned(),
            _ => format!("Vertex-Turning Octahedron {n}"),
        },
        faces,
        axes: vec![
            axis("x", Vec3::new(1.0, 0.0, 0.0)),
            axis("y", Vec3::new(0.0, 1.0, 0.0)),
            axis("z", Vec3::new(0.0, 0.0, 1.0)),
        ],
        notation: NotationTable {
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
        },
        // The cube's random-move lengths for the same mechanism.
        scramble_length: if n == 3 { 25 } else { 20 * (n - 2) },
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}

/// The rotation from the face-up frame of [`FACES`] to a vertex-up one: the octahedron's vertices
/// on the coordinate axes, so its faces' normals are `(±1, ±1, ±1)/√3`.
///
/// It takes the `U` face's normal to `(1, 1, 1)/√3` and the edge between `U` and `F` (its front
/// edge, at the bottom of `U` seen from the front) to the edge between the `x` and `z` vertices.
fn vertex_frame() -> impl Fn(Vec3) -> Vec3 {
    let up = Vec3::new(1.0, 1.0, 1.0).normalized();
    // In the face-up frame, `F` lies at azimuth 0, so the direction from `U`'s centre to its
    // front edge is +z. In the vertex-up frame that edge's midpoint is (1, 0, 1)/2, whose part
    // perpendicular to `up` points along (1, −2, 1).
    let front = Vec3::new(1.0, -2.0, 1.0).normalized();
    // +x is +y × +z, so its image completes the right-handed frame the same way.
    let side = up.cross(front);
    move |v: Vec3| side * v.x + up * v.y + front * v.z
}
