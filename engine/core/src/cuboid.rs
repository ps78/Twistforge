//! The cuboids: the shape-shifting x×y×z generator, and the cube-shaped cuboids with squashed
//! layers ([`cube_shaped`]).
//!
//! A cuboid is a block of x × y × z unit cubes, from 2 to 10 along each axis, with the cube's
//! three axes of order 4 through its centre and a cut between every two cubes. Every layer turns by
//! a quarter, whether or not its face is square: a 2×4 layer turned by a quarter stands 4 high
//! where it lay 2 high, so the outline changes, and some turns are blocked until it is turned
//! back. That makes it a jamming puzzle ([`crate::jam`]); the cuts and the axes stay where
//! the solved block has them, as a core would hold them.
//!
//! A layer whose two sides differ in parity (2×3) comes out of a quarter turn half a cube off the
//! grid of the rest; the turns that would cut through it are then blocked. Nothing here says so:
//! it follows from the geometry. A cuboid with three equal sides turns like the cube of that size,
//! which the tests use as an oracle.

use crate::cube::{FACES, notation};
use crate::definition::{
    AxisDefinition, BareFaces, FaceDefinition, PuzzleDefinition, Region, ScrambleBlocks,
};
use crate::geometry::{Plane, Vec3};

/// The fewest cubes along an axis. One would leave a face without a layer to turn.
pub const MIN_CUBOID_SIDE: u32 = 2;

/// The most cubes along an axis: the scope of the project (design.md, "Scope").
pub const MAX_CUBOID_SIDE: u32 = 10;

/// Random moves per scramble: the cube's length for the longest side, at least 25, since a
/// shape-shifting cuboid blocks some of its turns and mixes more slowly.
fn scramble_length(longest: u32) -> u32 {
    (20 * longest.saturating_sub(2)).max(25)
}

/// The x×y×z cuboid: `x` cubes from `L` to `R`, `y` from `D` to `U`, `z` from `B` to `F`, each from
/// [`MIN_CUBOID_SIDE`] to [`MAX_CUBOID_SIDE`]. The longest side spans `[-1, 1]`, like a cube.
pub fn cuboid(x: u32, y: u32, z: u32) -> Result<PuzzleDefinition, String> {
    let sides = [x, y, z];
    if let Some(&bad) = sides
        .iter()
        .find(|s| !(MIN_CUBOID_SIDE..=MAX_CUBOID_SIDE).contains(*s))
    {
        return Err(format!(
            "a cuboid has between {MIN_CUBOID_SIDE} and {MAX_CUBOID_SIDE} cubes along each axis, \
             not {bad}"
        ));
    }
    let longest = sides.into_iter().max().unwrap_or(MIN_CUBOID_SIDE);
    let unit = 2.0 / f64::from(longest);
    // Half the size along each axis, x, y, z.
    let half = sides.map(|s| f64::from(s) * unit / 2.0);
    let faces = FACES
        .iter()
        .map(|&(name, [nx, ny, nz], colour)| {
            let along = if nx != 0.0 {
                half[0]
            } else if ny != 0.0 {
                half[1]
            } else {
                half[2]
            };
            FaceDefinition {
                name: name.to_owned(),
                plane: Plane::new(Vec3::new(nx, ny, nz), along),
                colour: colour.to_owned(),
            }
        })
        .collect();
    let axis = |name: &str, direction: Vec3, i: usize| AxisDefinition {
        name: name.to_owned(),
        direction,
        order: 4,
        // A cut between every two cubes.
        cuts: (1..sides[i])
            .map(|k| -half[i] + f64::from(k) * unit)
            .collect(),
    };
    let axes = vec![
        axis("x", Vec3::new(1.0, 0.0, 0.0), 0),
        axis("y", Vec3::new(0.0, 1.0, 0.0), 1),
        axis("z", Vec3::new(0.0, 0.0, 1.0), 2),
    ];
    Ok(PuzzleDefinition {
        name: format!("{x}×{y}×{z}"),
        faces,
        axes,
        notation: notation(),
        scramble_length: scramble_length(longest),
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: true,
        regions: Vec::new(),
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    })
}

/// The cube-shaped cuboids: a 3×3×3's outline and mechanism with its top-to-bottom layers
/// squashed, so that more of them fit in the cube's height. They never change shape, every
/// quarter turn of a regular layer is possible, and once a side has turned by a quarter its thin
/// slices stand upright and block the thin turns across them ([`crate::jam`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CubeShaped {
    /// Nine equal thin layers from `U` to `D`, each a third of a cube's.
    ThreeByThreeByNine,
    /// The same, but the `U` and `D` centres are each three upright strips, a third of a cube
    /// wide and a whole cube deep, like the side centres (WitEden's 3×3×9 II). The thin top and
    /// bottom layers turn round them.
    ThreeByThreeByNineII,
    /// A regular middle layer, and the top and bottom thirds each cut once into two thin layers
    /// (C4U's 3×3×5 in a cube's shape).
    ThreeByThreeByFive,
}

/// A cube-shaped cuboid: the 3×3×3's faces and side axes, its `U`–`D` axis cut as the model
/// says, turning by quarters and jamming where the geometry says.
pub fn cube_shaped(model: CubeShaped) -> PuzzleDefinition {
    let third = 1.0 / 3.0;
    let ninths = |k: i32| -1.0 + 2.0 * f64::from(k) / 9.0;
    let (name, cuts, length) = match model {
        CubeShaped::ThreeByThreeByNine => ("3×3×9 cube", (1..9).map(ninths).collect(), 40),
        CubeShaped::ThreeByThreeByNineII => ("3×3×9 II cube", (1..9).map(ninths).collect(), 40),
        CubeShaped::ThreeByThreeByFive => (
            "3×3×5 cube",
            vec![-2.0 * third, -third, third, 2.0 * third],
            30,
        ),
    };
    let faces = FACES
        .iter()
        .map(|&(name, [x, y, z], colour)| FaceDefinition {
            name: name.to_owned(),
            plane: Plane::new(Vec3::new(x, y, z), 1.0),
            colour: colour.to_owned(),
        })
        .collect();
    let axis = |name: &str, direction: Vec3, cuts: Vec<f64>| AxisDefinition {
        name: name.to_owned(),
        direction,
        order: 4,
        cuts,
    };
    let (x, y, z) = (
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    );
    // The U and D centres of the II: the centre column of the top (bottom) third, cut into three
    // strips across x instead of into thin layers.
    let centre = |up: f64| Region {
        bounds: vec![
            Plane::new(x, third),
            Plane::new(-x, third),
            Plane::new(z, third),
            Plane::new(-z, third),
            Plane::new(y * -up, -third),
        ],
        cuts: vec![Plane::new(x, -third / 3.0), Plane::new(x, third / 3.0)],
    };
    let regions = match model {
        CubeShaped::ThreeByThreeByNineII => vec![centre(1.0), centre(-1.0)],
        _ => Vec::new(),
    };
    PuzzleDefinition {
        name: name.to_owned(),
        faces,
        axes: vec![
            axis("x", x, vec![-third, third]),
            axis("y", y, cuts),
            axis("z", z, vec![-third, third]),
        ],
        notation: notation(),
        scramble_length: length,
        scramble_blocks: ScrambleBlocks::EitherEnd,
        jamming: true,
        regions,
        bandages: Vec::new(),
        bare_faces: BareFaces::OnSides,
        paints: Vec::new(),
        offsets: Vec::new(),
    }
}
