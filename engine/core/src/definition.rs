//! A puzzle definition: the data a generator produces and the geometry compiler consumes.
//!
//! A definition says what the puzzle *is* physically (an outer solid, axes with cut planes) and
//! how its moves are named. It derives nothing: pieces, stickers and moves are the compiler's job
//! ([`crate::compile`]). Every family (cube, cuboid, pyraminx, …) is a function that returns one
//! of these, so no other part of the engine needs to know which family it is looking at.

use crate::geometry::{Plane, Vec3};

/// A whole puzzle, before compilation.
#[derive(Clone, PartialEq, Debug)]
pub struct PuzzleDefinition {
    /// A short human name, such as `3×3×3`.
    pub name: String,
    /// The faces of the outer solid, a convex polyhedron. Each face's plane has its normal
    /// pointing outwards.
    pub faces: Vec<FaceDefinition>,
    /// The turning axes.
    pub axes: Vec<AxisDefinition>,
    /// How moves are written.
    pub notation: NotationTable,
    /// How many random moves a scramble takes. The family knows how long it takes to mix its
    /// puzzles (WCA lengths for cubes); the scrambler does not, so it is part of the definition.
    pub scramble_length: u32,
    /// Which blocks of layers a scramble may turn: the ones a hand can turn.
    pub scramble_blocks: ScrambleBlocks,
    /// Whether a turn can jam: it need not be a symmetry of what it turns, so it may change the
    /// outline (a 2×3 face turned by a quarter) or carry cuts out of line (a cube-shaped 3×3×9's
    /// thin slices). Then a turn is not a permutation of fixed positions: each piece carries its
    /// own rotation, and a turn is blocked while a piece lies across one of its cuts
    /// ([`crate::jam`]). False for every puzzle whose turns are symmetries of what they cut.
    pub jamming: bool,
    /// Parts of the solid that the turning cuts leave whole and that are cut by planes of their
    /// own instead: a cube-shaped 3×3×9 whose white centre is three upright strips where the rest
    /// of its top third is three thin layers. Only for a jamming puzzle; usually empty.
    pub regions: Vec<Region>,
    /// Groups of pieces fused together (a bandaged puzzle): each group names its pieces by a
    /// point inside each one's cell. A fused group moves as one, so a turn that would move part
    /// of it is blocked. The groups may have any shape (an edge fused with its two centres is
    /// an L), which is why they are lists of cells rather than regions. Only for a jamming
    /// puzzle, since whether a turn can be made then depends on where the groups are; usually
    /// empty.
    pub bandages: Vec<Vec<Vec3>>,
    /// Where a face without a sticker may show on a jamming puzzle ([`BareFaces`]). Ignored for
    /// every other puzzle, where no turn brings one into view.
    pub bare_faces: BareFaces,
    /// Parts of faces whose stickers have another colour than the rest of their face: the small
    /// cubes of Meffert's Pocket Cube are blue, green and yellow where the big ones round them
    /// are purple, on the same faces. Each becomes a face of its own in the compiled puzzle,
    /// with the plane of the face it lies on, so everything that reads a sticker's colour off
    /// its face reads these too. Only for a jamming puzzle, whose pieces carry their own
    /// stickers; usually empty.
    pub paints: Vec<Paint>,
    /// Layers turned off the grid when the puzzle is solved: a ghost puzzle's, whose solved
    /// state has two layers of one axis turned by a fraction of a quarter, so that the other
    /// axes' cuts do not line up across them and only that axis turns until they are turned
    /// back. The faces describe the solved solid; the compiler cuts each such layer's cells from
    /// the solid turned back onto the grid, so the compiled cells all lie on the grid, and the
    /// solved state is those layers turned out again ([`crate::jam::Jamming::solved`]). At
    /// most one axis. Only for a jamming puzzle; usually empty.
    pub offsets: Vec<LayerOffset>,
}

/// A layer turned off the grid when the puzzle is solved ([`PuzzleDefinition::offsets`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayerOffset {
    /// The axis, by index.
    pub axis: usize,
    /// The layer, counted from the axis's tip.
    pub layer: usize,
    /// How far it is turned from the grid, in the axis's steps (clockwise seen from the tip).
    pub steps: u32,
}

/// A part of a face painted its own colour ([`PuzzleDefinition::paints`]): every sticker on
/// `face` whose centre lies inside all of `within` takes `colour`. Stickers are told by their
/// centres because a paint follows pieces (a small cube's side), not a region of the plane
/// that a cut might cross.
#[derive(Clone, PartialEq, Debug)]
pub struct Paint {
    /// The name of the compiled face it becomes, such as `R·small`.
    pub name: String,
    /// The index of the face it lies on, in [`PuzzleDefinition::faces`].
    pub face: usize,
    /// The colour of its stickers on the solved puzzle, as `#rrggbb`.
    pub colour: String,
    /// Half-spaces, normals pointing out of the painted part: a sticker is painted when its
    /// centre lies on the inner side of every one.
    pub within: Vec<Plane>,
}

/// Where the faces that were inside at home may show once a jamming puzzle has turned: a rule of
/// the physical puzzle, not of the geometry, so the definition says which.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BareFaces {
    /// Only on the side of a piece that sticks out from a face of the smallest cube round the
    /// puzzle, and a turn that would show one anywhere else is refused: shape-shifting cuboids
    /// are cubes with parts taken away, and the owner's never show an inner face outward.
    #[default]
    OnSides,
    /// Anywhere a piece leaves a neighbour's face uncovered: Mirror Blocks, whose mechanism is
    /// a 3×3×3's and never jams, and whose pieces show their bare sides wherever they stand out.
    Anywhere,
}

/// A part of the solid cut its own way ([`PuzzleDefinition::regions`]).
///
/// It must be made of whole cells of the turning cuts. Those cells are replaced by the region
/// itself, cut by `cuts` alone. A turn can still lie across the pieces this makes; whether it is
/// then blocked is decided like any other piece's ([`crate::jam`]).
#[derive(Clone, PartialEq, Debug)]
pub struct Region {
    /// The planes that bound it, normals pointing out of it.
    pub bounds: Vec<Plane>,
    /// The planes that cut it into pieces.
    pub cuts: Vec<Plane>,
}

/// The blocks of layers that are real turns of a puzzle, as opposed to turns of the whole puzzle
/// minus something. The scrambler draws only these (see [`crate::scramble`]); every block is
/// still a legal move.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ScrambleBlocks {
    /// Blocks of up to half the layers, counted from either end of the axis: cubes and
    /// dodecahedra, whose faces turn from both sides.
    #[default]
    EitherEnd,
    /// Blocks of one up to all but the last layer, counted from the tip: a tetrahedron's
    /// vertices turn, and the base layer is the rest of the puzzle.
    FromTip,
    /// Every single layer, the inner ones too: a bandaged cube, whose slices often turn where
    /// none of its faces can, so a scramble of faces alone runs into dead ends.
    EveryLayer,
    /// The outer layer each face letter of the notation names, alone: the Square-2, whose
    /// scrambles turn `U`, `D` and the right half (`R`), never the left half, which is the same
    /// slice with the puzzle turned over.
    FaceLetters,
}

/// One face of the outer solid, and the colour its stickers have when solved.
#[derive(Clone, PartialEq, Debug)]
pub struct FaceDefinition {
    /// The face's name, such as `U`.
    pub name: String,
    /// The face's plane, normal outwards.
    pub plane: Plane,
    /// The colour of its stickers on the solved puzzle, as `#rrggbb`.
    pub colour: String,
}

/// A turning axis with its cut planes.
#[derive(Clone, PartialEq, Debug)]
pub struct AxisDefinition {
    /// The axis's name, such as `x`.
    pub name: String,
    /// The direction of the axis through the centre. Layer 0 is the layer at the tip of this
    /// direction, and a positive turn is clockwise as seen from that tip.
    pub direction: Vec3,
    /// How many turns make a full rotation: 4 for a cube face, 2 for a cuboid's long face.
    pub order: u32,
    /// The cut planes, as signed distances from the centre along `direction`. Any order; the
    /// compiler sorts them.
    pub cuts: Vec<f64>,
}

/// The names of moves, for one notation (WCA/SiGN for cubes).
///
/// Every name points at an axis and says from which end of it layers are counted, so the parser
/// in [`crate::notation`] is the same code for every puzzle that uses this style of notation.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct NotationTable {
    /// Face turns: `R` turns the outer layer seen from the `R` end, clockwise.
    pub faces: Vec<NamedTurn>,
    /// Slice turns: `M` turns every inner layer the way its reference face turns.
    pub slices: Vec<NamedTurn>,
    /// Whole-puzzle rotations: `x` turns every layer the way its reference face turns.
    pub rotations: Vec<NamedTurn>,
    /// How a letter's case and a layer number are read.
    pub style: NotationStyle,
}

/// How the parser reads a face letter without a layer number.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NotationStyle {
    /// SiGN, for cubes and dodecahedra: `R` is the outer layer, `Rw` or `r` the outer two, `2R`
    /// the second layer, and a range needs `w` (`2-3Rw`).
    #[default]
    Sign,
    /// WCA Pyraminx: `R` is every layer but the base, `r` the tip alone, `2R` the second layer
    /// and `2-3R` a range, with no `w`.
    Pyraminx,
}

/// One name in a [`NotationTable`].
#[derive(Clone, PartialEq, Debug)]
pub struct NamedTurn {
    /// The letter, such as `R` or `x`.
    pub letter: char,
    /// The axis it turns.
    pub axis: usize,
    /// True when layers are counted from the tip of the axis direction (layer 0 first) and the
    /// turn is clockwise seen from there; false when counted, and seen, from the other end.
    pub from_tip: bool,
}
