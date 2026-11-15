//! The icosahedron families: a regular icosahedron turned about its faces or about its vertices.
//!
//! As for every family, this file only *describes* a solid, axes and cuts; pieces, orbits and
//! moves are the compiler's. There are two mechanisms, and each is a family of sizes:
//!
//! - **Face-turning** ([`face_icosahedron`]): ten axes of order 3 through opposite faces. Measured
//!   from the centre in units of the inradius, the vertices lie in four rings of three along a
//!   face axis, at heights 1, φ⁻³, −φ⁻³ and −1: the same heights as a dodecahedron's face axis, so
//!   the cuts follow the rule the Megaminx used to have (`face_cut_heights`).
//! - **Vertex-turning** ([`vertex_icosahedron`]): six axes of order 5 through opposite vertices.
//!   They are the Megaminx's axes (an icosahedron's vertices are a dodecahedron's face normals),
//!   and with the cuts of `vertex_cut_heights` each odd size has exactly the pieces of the
//!   Megaminx of that size, shown on the dual solid: 3 is a Megaminx, 5 a Gigaminx, and so on.
//!   Even sizes add a cut through the centre, which here is a real puzzle.
//!
//! Both solids have twenty faces, coloured in ten pairs: each axis of the face-turning puzzle has a
//! hue, a darker shade on one face and a lighter one on the opposite face. Opposite faces never
//! touch, so no two faces that meet look alike.
//!
//! Their state counts are checked against a closed formula, orbit by orbit, for every size offered
//! (tests/group_orders.rs).

use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, NamedTurn, NotationStyle, NotationTable,
    PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};
use crate::megaminx;

/// The smallest face-turning icosahedron: one cut through the middle of each axis.
pub const MIN_FACE_ICOSAHEDRON_SIZE: u32 = 2;

/// The largest face-turning icosahedron. Five layers is 980 stickers on 722 pieces, about a
/// Petaminx (1 212 on 962); ten axes make every size bigger than the Megaminx of the same size.
pub const MAX_FACE_ICOSAHEDRON_SIZE: u32 = 5;

/// The smallest vertex-turning icosahedron: one cut through the middle of each axis.
pub const MIN_VERTEX_ICOSAHEDRON_SIZE: u32 = 2;

/// The largest vertex-turning icosahedron: nine layers, the Petaminx's pieces.
pub const MAX_VERTEX_ICOSAHEDRON_SIZE: u32 = 9;

/// The distance of each vertex from the centre. A Megaminx's corners lie at 1.70; the
/// icosahedron is a little less round, so a little more keeps it about as big on screen.
const CIRCUMRADIUS: f64 = 1.8;

/// Where a face axis's second ring of vertices lies, in units of the inradius: `φ⁻³ = √5 − 2`.
const SECOND_RING: f64 = 0.236_067_977_499_789_7;

/// `cos 72°`: the Megaminx's cut fraction, which the face-turning icosahedron shares.
const COS_72: f64 = 0.309_016_994_374_947_45;

/// The colours of the ten axes of the face-turning icosahedron, in the order of [`FACE_LETTERS`]:
/// the upper face's shade, then the lower face's.
const COLOURS: [(&str, &str); 10] = [
    ("#ffffff", "#9aa0a6"),
    ("#009b48", "#8fd14f"),
    ("#b71234", "#ff8fb8"),
    ("#0046ad", "#4fc3f7"),
    ("#ffd500", "#fff3a0"),
    ("#ff5800", "#ffb27a"),
    ("#7e3f98", "#d1a7e8"),
    ("#8d5524", "#d9b48f"),
    ("#00897b", "#7fe0d4"),
    ("#4b3fd1", "#b3adf5"),
];

/// The face letters, axis by axis: the upper face's, then its opposite's.
///
/// Resting on a face, the icosahedron shows `U` on top. The three faces sharing an edge with it
/// are named as an FTO's are, `F` at the front and `BR`, `BL` behind (typed `G` and `H`), and
/// their opposites `B`, `L`, `R`. The six faces that touch `U` at a vertex only and their
/// opposites have no usual names; they get the letters `A C E I J K` round the top, from the front
/// clockwise seen from above, and `M N O P Q S` opposite them. As on the Megaminx, the letters are
/// for typing, not for meaning.
const FACE_LETTERS: [(char, char); 10] = [
    ('U', 'D'),
    ('F', 'B'),
    ('G', 'L'),
    ('H', 'R'),
    ('A', 'M'),
    ('C', 'N'),
    ('E', 'O'),
    ('I', 'P'),
    ('J', 'Q'),
    ('K', 'S'),
];

/// A face's name: its letter, or `BR` and `BL` for `G` and `H`, as on an FTO and a Megaminx.
fn face_name(letter: char) -> String {
    match letter {
        'G' => "BR".to_owned(),
        'H' => "BL".to_owned(),
        c => c.to_string(),
    }
}

/// One face of the icosahedron: its letter, its colour, its outward unit normal with a vertex on
/// top (the Megaminx's frame, which the vertex-turning puzzle uses) and with a face on top (the
/// face-turning puzzle's).
struct IcosahedronFace {
    letter: char,
    colour: &'static str,
    vertex_up: Vec3,
    face_up: Vec3,
}

/// The twenty faces, listed by axis of the face-turning puzzle: the upper face, then its
/// opposite. Computed from the twelve vertices, which are the Megaminx's face normals.
fn icosahedron_faces() -> Vec<IcosahedronFace> {
    let vertices: Vec<Vec3> = megaminx::FACES
        .iter()
        .map(|&(_, _, ring, azimuth, _)| megaminx::normal(ring, azimuth))
        .collect();
    // Two vertices are neighbours when their directions are 63.4° apart (cos = 1/√5); a face is
    // three mutual neighbours, and its normal the direction of their sum.
    let near = |a: Vec3, b: Vec3| (a.dot(b) - 1.0 / 5.0_f64.sqrt()).abs() < 1e-9;
    let mut normals = Vec::new();
    for i in 0..12 {
        for j in i + 1..12 {
            for k in j + 1..12 {
                let (a, b, c) = (vertices[i], vertices[j], vertices[k]);
                if near(a, b) && near(b, c) && near(a, c) {
                    normals.push((a + b + c).normalized());
                }
            }
        }
    }
    debug_assert_eq!(normals.len(), 20);
    // The face-up frame: the face round the top vertex at azimuths 0° and 72° goes to the top, and
    // the face across its lower edge (which shares that edge) to the front.
    let top = (vertices[0] + vertices[1] + vertices[2]).normalized();
    let front = normals
        .iter()
        .copied()
        .filter(|n| (n.dot(top) - 5.0_f64.sqrt() / 3.0).abs() < 1e-9)
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("a face shares each edge of the top face");
    let to_face_up = frame(top, front);
    // Sort the upper faces by height, then by azimuth from the front clockwise seen from above;
    // each is followed by its opposite. Both are rounded, so that a face at the front (azimuth 0,
    // or 359.99… after rounding errors) and faces at one height sort the same every time.
    let key = |n: Vec3| {
        let v = to_face_up(n);
        let azimuth = (v.x.atan2(v.z).to_degrees() * 1e3).round() as i64;
        ((-v.y * 1e6).round() as i64, azimuth.rem_euclid(360_000))
    };
    let mut upper: Vec<Vec3> = normals
        .iter()
        .copied()
        .filter(|n| to_face_up(*n).y > 1e-9)
        .collect();
    upper.sort_by_key(|n| key(*n));
    let mut faces = Vec::new();
    for ((n, &(upper_letter, lower_letter)), &(upper_colour, lower_colour)) in
        upper.iter().zip(&FACE_LETTERS).zip(&COLOURS)
    {
        faces.push(IcosahedronFace {
            letter: upper_letter,
            colour: upper_colour,
            vertex_up: *n,
            face_up: to_face_up(*n),
        });
        faces.push(IcosahedronFace {
            letter: lower_letter,
            colour: lower_colour,
            vertex_up: -*n,
            face_up: -to_face_up(*n),
        });
    }
    faces
}

/// The rotation that takes `up` to +y and the part of `front` perpendicular to it to +z.
fn frame(up: Vec3, front: Vec3) -> impl Fn(Vec3) -> Vec3 {
    let up = up.normalized();
    let front = (front - up * front.dot(up)).normalized();
    // +x is +y × +z in a right-handed frame.
    let side = up.cross(front);
    move |v: Vec3| Vec3::new(v.dot(side), v.dot(up), v.dot(front))
}

/// The inradius: how far each face lies from the centre.
fn inradius() -> f64 {
    // A face's normal and one of its vertices are 37.4° apart: cos² = (5 + 2√5)/15.
    CIRCUMRADIUS * ((5.0 + 2.0 * 5.0_f64.sqrt()) / 15.0).sqrt()
}

/// The faces as a definition wants them, in the face-up or the vertex-up frame.
fn face_definitions(face_up: bool) -> Vec<FaceDefinition> {
    let r = inradius();
    icosahedron_faces()
        .into_iter()
        .map(|f| FaceDefinition {
            name: face_name(f.letter),
            plane: Plane::new(if face_up { f.face_up } else { f.vertex_up }, r),
            colour: f.colour.to_owned(),
        })
        .collect()
}

/// Heights of the cuts of one face axis, descending, for `n` layers: `⌊(n − 1)/2⌋` below each
/// face and, for even `n`, one through the centre.
///
/// The Megaminx's first rule, for the same reason (the Megaminx has since moved its cuts to the
/// real puzzle's proportions, which the icosahedra have no model for). Cut `j` crosses the edges that run from the face to
/// the second ring of vertices at the fraction `j · 3 cos 72° / n` of their length, which is
/// always below a half. At a half, the three cuts of a face's edge neighbours meet at the middles
/// of its edges and its middle edge pieces vanish (the compiled puzzle loses its 30 edges there;
/// deeper still, the neighbours' cuts cross and make pieces no regular grid has). Within that
/// range every depth gives the same pieces; this one keeps the stickers along an edge in about
/// the same proportions at every size.
fn face_cut_heights(n: u32) -> Vec<f64> {
    let r = inradius();
    let k = (n - 1) / 2;
    let below_face: Vec<f64> = (1..=k)
        .map(|j| {
            let fraction = f64::from(j) * 3.0 * COS_72 / f64::from(n);
            (1.0 - fraction * (1.0 - SECOND_RING)) * r
        })
        .collect();
    let mut heights = below_face.clone();
    if n % 2 == 0 {
        heights.push(0.0);
    }
    heights.extend(below_face.iter().rev().map(|h| -h));
    heights
}

/// Heights of the cuts of one vertex axis, descending, for `n` layers: `k = ⌊(n − 1)/2⌋` below
/// each vertex and, for even `n`, one through the centre.
///
/// Along a vertex axis the vertices lie at `R`, `R/√5` (the five neighbours), `−R/√5` and `−R`.
/// Measured as the fraction `t` of the way from the vertex down to its neighbours, a cut makes a
/// puzzle only for `2/3 < t < 1`. Above `2/3` it passes above the centres of the five faces round
/// the vertex, so the caps of neighbouring vertices do not overlap and everything but the tips is
/// one rigid piece with stickers on every face. Below `1` it would cut the neighbouring vertices
/// off their own tips. In between, every depth gives the Megaminx's pieces.
///
/// The cuts divide that window into equal steps, `t = 2/3 + 2j / (3(n + 1))`: `k + 1` steps for
/// odd `n`, and for even `n` half a step more, as if the cut through the centre were half a cut
/// on each side. Dividing it into `k + 1` steps for every `n` would put the 8-layer puzzle's first
/// cut at `t = 3/4`, where two vertices' cuts and the centre cut cross a face in one point and a
/// sticker vanishes (tests/polyhedra.rs nudges every cut of every size to catch that).
fn vertex_cut_heights(n: u32) -> Vec<f64> {
    let k = (n - 1) / 2;
    let ring = CIRCUMRADIUS / 5.0_f64.sqrt();
    let below_vertex: Vec<f64> = (1..=k)
        .map(|j| {
            let t = 2.0 / 3.0 + 2.0 * f64::from(j) / f64::from(3 * (n + 1));
            CIRCUMRADIUS - t * (CIRCUMRADIUS - ring)
        })
        .collect();
    let mut heights = below_vertex.clone();
    if n % 2 == 0 {
        heights.push(0.0);
    }
    heights.extend(below_vertex.iter().rev().map(|h| -h));
    heights
}

/// The face-turning icosahedron of `n` layers, for `n` in
/// [`MIN_FACE_ICOSAHEDRON_SIZE`]`..=`[`MAX_FACE_ICOSAHEDRON_SIZE`].
///
/// Axis `i` points at the upper face of the pair `i` of `FACE_LETTERS`; layer 0 is that face's
/// cap, so a positive turn is clockwise seen from that face, and its opposite face turns the last
/// layer the other way.
pub fn face_icosahedron(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_FACE_ICOSAHEDRON_SIZE..=MAX_FACE_ICOSAHEDRON_SIZE).contains(&n) {
        return Err(format!(
            "a face-turning icosahedron has between {MIN_FACE_ICOSAHEDRON_SIZE} and \
             {MAX_FACE_ICOSAHEDRON_SIZE} layers, not {n}"
        ));
    }
    let faces = icosahedron_faces();
    let cuts = face_cut_heights(n);
    let mut axes = Vec::new();
    let mut table = Vec::new();
    for (axis, pair) in faces.chunks(2).enumerate() {
        axes.push(AxisDefinition {
            name: pair[0].letter.to_ascii_lowercase().to_string(),
            direction: pair[0].face_up,
            order: 3,
            cuts: cuts.clone(),
        });
        table.push(NamedTurn {
            letter: pair[0].letter,
            axis,
            from_tip: true,
        });
        table.push(NamedTurn {
            letter: pair[1].letter,
            axis,
            from_tip: false,
        });
    }
    Ok(PuzzleDefinition {
        name: format!("Face-Turning Icosahedron {n}"),
        faces: face_definitions(true),
        axes,
        notation: NotationTable {
            faces: table,
            slices: Vec::new(),
            rotations: Vec::new(),
            style: NotationStyle::Sign,
        },
        // Ten axes: more turns than a Megaminx needs to mix.
        scramble_length: 30 * n,
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}

/// The vertex-turning icosahedron of `n` layers, for `n` in
/// [`MIN_VERTEX_ICOSAHEDRON_SIZE`]`..=`[`MAX_VERTEX_ICOSAHEDRON_SIZE`].
///
/// Axes, letters and turn directions are the Megaminx's: each of its twelve face letters names a
/// vertex here, and a positive turn is clockwise seen from that vertex.
pub fn vertex_icosahedron(n: u32) -> Result<PuzzleDefinition, String> {
    if !(MIN_VERTEX_ICOSAHEDRON_SIZE..=MAX_VERTEX_ICOSAHEDRON_SIZE).contains(&n) {
        return Err(format!(
            "a vertex-turning icosahedron has between {MIN_VERTEX_ICOSAHEDRON_SIZE} and \
             {MAX_VERTEX_ICOSAHEDRON_SIZE} layers, not {n}"
        ));
    }
    let (axes, table) = megaminx::axes_and_turns(&vertex_cut_heights(n));
    Ok(PuzzleDefinition {
        name: format!("Vertex-Turning Icosahedron {n}"),
        faces: face_definitions(false),
        axes,
        notation: NotationTable {
            faces: table,
            slices: Vec::new(),
            rotations: Vec::new(),
            style: NotationStyle::Sign,
        },
        // The Megaminx's lengths for the same pieces; the even sizes' centre cut turns half the
        // puzzle, which mixes faster, so they take the next smaller odd size's.
        scramble_length: if n == 2 {
            30
        } else {
            70 + 25 * (n - 1 + n % 2 - 3)
        },
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: false,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}
