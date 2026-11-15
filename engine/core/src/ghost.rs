//! Meffert's Ghost Hedgehog (Adam G. Cowan and Benjy Oliver): a plain 3×3×3 mechanism in a
//! cylinder, solved with two layers of one axis turned off the grid, so that only that axis
//! turns until they are turned back.
//!
//! The mechanism is the 3×3×3's: three axes of order 4 through the centre, square to each other,
//! two cuts on each a centre layer apart. The outline is a cylinder standing upright, as high as
//! it is across, with flat ends. The axes sit in it as the owner describes the puzzle
//! (docs/decisions.md):
//!
//! - **`z`** runs from back to front, nearly level: its front end dips below the level by
//!   [`GHOST_TILT`]. Its cuts are the lines across the two ends;
//! - **`y`** and **`x`** are square to `z` and stand slanted, rolled about `z` by [`GHOST_ROLL`]:
//!   seen from the front, `y` runs from the top left to the bottom right and `x` from the top
//!   right to the bottom left, so their cuts cross the side as diamonds;
//! - **`y` is the free axis.** In the solved state its middle layer sits on the grid and its two
//!   outer layers are turned off it, by [`GHOST_OFFSETS`] steps of a tenth of a quarter (10° and
//!   30°, both anticlockwise seen from `y`'s tip at the top left). So the cuts of `x` and `z` do
//!   not line up across `y`'s layers, and every turn of theirs is blocked: only `y`'s three
//!   layers turn. Turned back onto the grid (`U` and `D3'` of tenths), the puzzle is a 3×3×3
//!   whose nine layers all turn, in a shape that is no cylinder; solving it means coming back to
//!   that grid state and turning the two layers out.
//!
//! `y` therefore turns by tenths of a quarter (order 36, `U9` a quarter turn), and its layers
//! off the grid are [`crate::definition::PuzzleDefinition::offsets`]: the compiler cuts their
//! cells from the cylinder turned back onto the grid, so the compiled pieces lie on the grid,
//! and the solved state is those two layers turned out again. A piece turned off the grid
//! cannot take a quarter turn of `x` or `z`: its pose then has no entry, which blocks the turn
//! ([`crate::jam::NO_POSE`]).
//!
//! **A curved face as facets.** A definition's outline is a convex polyhedron, and the cylinder
//! is one only approximately: its side is [`CYLINDER_SIDES`] planes round its axis. The renderer
//! draws a piece's facets of one colour as one sticker, so the side reads as round.
//!
//! Nothing but the offsets ever blocks a turn: on the grid every piece is a whole cell of the
//! 3×3×3's cuts. A turn is not a symmetry of the cylinder, so the outline changes, and this is a
//! jamming puzzle ([`crate::jam`]) with bare faces allowed wherever a piece stands out
//! ([`BareFaces::Anywhere`]), as Mirror Blocks are ([`crate::mirror`]). Its pieces are not boxes,
//! so no grid of cells fits them and the rules that rely on one do not run, as on the Square-2.
//!
//! "Solved" is by look: the cylinder upright, each piece where it was, turned the same way. Every
//! piece has its own shape and shows its turn, the centres too.
//!
//! The size is the shop's (68.5 mm each way). The tilt, the roll and the two layers' turns are
//! measured on the owner's photos of the puzzle (`photos/ghost_hedgehog`, docs/decisions.md): the
//! cut lines on the two ends, their angles and their distances from the middle, fitted by a
//! centred mechanism with cuts at a third. The fit is good to a few degrees; the layers' turns
//! are rounded to the tenths of a quarter the free axis turns by.

use std::f64::consts::TAU;

use crate::cube::notation;
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, LayerOffset, PuzzleDefinition, ScrambleBlocks,
};
use crate::geometry::{Plane, Rotation, Vec3};

/// The colour of every face: the white edition's stickers (the shop sells it in white, black
/// and metallic finishes, one colour each).
pub const GHOST_WHITE: &str = "#f2f2f2";

/// Sides round the cylinder's axis, one every 5°: enough that the outline reads as round (the
/// renderer lights the facets as one smooth surface, but the silhouette keeps their corners).
pub const CYLINDER_SIDES: usize = 72;

/// The cylinder's radius, to the middle of a side, and half its height: it is as high as it is
/// across (68.5 mm both ways, as the shop gives it), so both are 1.
pub const CYLINDER_RADIUS: f64 = 1.0;

/// How far `z`'s front end dips below the level, in radians (25°): the mechanism is tilted by
/// this about the level line from left to right.
pub const GHOST_TILT: f64 = 25.0 * TAU / 360.0;

/// How far the tilted mechanism is then rolled about `z`, in radians (48°, anticlockwise seen
/// from the front): it brings `y`'s tip to the top left and `x`'s to the top right, both about
/// as steep.
pub const GHOST_ROLL: f64 = 48.0 * TAU / 360.0;

/// The free axis's order: steps of a tenth of a quarter (10°), fine enough for its layers'
/// solved turns.
pub const FREE_ORDER: u32 = 36;

/// How far the free axis's two outer layers are turned off the grid when solved, in steps of
/// [`FREE_ORDER`], counted clockwise seen from the tip as every turn is: the tip layer (`U`, top
/// left) one step short of a whole turn and the far one (`D`, bottom right) three short, which
/// is 10° and 30° anticlockwise. So one clockwise step of `U` and three of `D`'s layer bring
/// them onto the grid.
pub const GHOST_OFFSETS: [u32; 2] = [FREE_ORDER - 1, FREE_ORDER - 3];

/// Random moves per scramble: the 3×3×3's.
const SCRAMBLE_LENGTH: u32 = 25;

/// The cylinder's faces, centred on the origin with its axis along `y`: one per side round the
/// axis (`S0` … `S71`), then the two ends (`U`, `D`). Each is a plane, the normal outwards.
pub fn cylinder_planes() -> Vec<(String, Plane)> {
    let mut planes = Vec::with_capacity(CYLINDER_SIDES + 2);
    for side in 0..CYLINDER_SIDES {
        let angle = TAU * side as f64 / CYLINDER_SIDES as f64;
        let (s, c) = angle.sin_cos();
        planes.push((
            format!("S{side}"),
            Plane::new(Vec3::new(c, 0.0, s), CYLINDER_RADIUS),
        ));
    }
    planes.push(("U".to_owned(), Plane::new(Vec3::new(0.0, 1.0, 0.0), 1.0)));
    planes.push(("D".to_owned(), Plane::new(Vec3::new(0.0, -1.0, 0.0), 1.0)));
    planes
}

/// Meffert's Ghost Hedgehog: the 3×3×3 mechanism (cuts at ±⅓ along each axis, the centre layer
/// ⅔ wide) in the cylinder of [`cylinder_planes`], tilted by [`GHOST_TILT`] and rolled by
/// [`GHOST_ROLL`], `y` turning by tenths of a quarter, its outer layers solved off the grid by
/// [`GHOST_OFFSETS`]. The cube's notation, so `R`, `U` and `F` name the three axes.
pub fn ghost_hedgehog() -> PuzzleDefinition {
    let faces = cylinder_planes()
        .into_iter()
        .map(|(name, plane)| FaceDefinition {
            name,
            plane,
            colour: GHOST_WHITE.to_owned(),
        })
        .collect();
    let tilt = Rotation::about(Vec3::new(1.0, 0.0, 0.0), GHOST_TILT);
    let roll = Rotation::about(tilt.apply(Vec3::new(0.0, 0.0, 1.0)), GHOST_ROLL);
    let cut = 1.0 / 3.0;
    let axis = |name: &str, direction: Vec3, order: u32| AxisDefinition {
        name: name.to_owned(),
        direction: roll.apply(tilt.apply(direction)),
        order,
        cuts: vec![-cut, cut],
    };
    PuzzleDefinition {
        name: "Ghost Hedgehog".to_owned(),
        faces,
        axes: vec![
            axis("x", Vec3::new(1.0, 0.0, 0.0), 4),
            axis("y", Vec3::new(0.0, 1.0, 0.0), FREE_ORDER),
            axis("z", Vec3::new(0.0, 0.0, 1.0), 4),
        ],
        notation: notation(),
        scramble_length: SCRAMBLE_LENGTH,
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: true,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::Anywhere,
        paints: Vec::new(),
        offsets: vec![
            LayerOffset {
                axis: 1,
                layer: 0,
                steps: GHOST_OFFSETS[0],
            },
            LayerOffset {
                axis: 1,
                layer: 2,
                steps: GHOST_OFFSETS[1],
            },
        ],
    }
}
