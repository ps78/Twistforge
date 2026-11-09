//! Jamming puzzles: pieces that carry their own pose, and turns that a piece can block.
//!
//! On most puzzles a turn is a symmetry of the layers it turns, so it carries positions onto
//! positions, and a state is a permutation of fixed places ([`crate::state`]). Two kinds of puzzle
//! break that:
//!
//! - **shape-shifting**: a quarter turn of a cuboid's 2×4 face stands the layer 4 high where it lay
//!   2 high, and the outline changes;
//! - **squashed layers** in a regular outline: a cube-shaped 3×3×9 has nine thin layers one way
//!   and three regular ones the others. A quarter turn of a side keeps the cube, but stands its
//!   thin slices upright, and the thin cuts no longer run through it: once scrambled, the thin
//!   slices are blocked while the regular layers always turn.
//!
//! Either way, which pieces the next turn moves depends on where they are now. So here every piece
//! carries its **pose**, the rotation that took it from home to where it is, drawn from the finite
//! group the axes' steps generate (the 24 rotations of a cube for a cuboid). A turn of a block of
//! layers:
//!
//! - is **blocked** while some piece lies across one of the block's two bounding cuts (its cell,
//!   in its pose, reaches past the cut on both sides): that is a jammed puzzle in the hand;
//! - except when the pieces lying across the cuts together make a **column round the axis**: the
//!   turn carries their outline seen along the axis onto itself, and nothing the turn moves
//!   overlaps it. Then they stay where they are and the rest turns round them, as a layer of a
//!   cube turns round its centre. A 3×3×9 whose white centre is three upright strips, each as
//!   tall as three thin layers, turns its thin top layers round them;
//! - otherwise turns every piece that lies wholly inside the block: its pose gains the turn's
//!   rotation about the axis, which passes through the centre;
//! - unless that would move part of a group of pieces **fused together** (a bandaged puzzle):
//!   a fused group moves as one, so a turn that would split it is blocked. Bandaged cubes are
//!   jamming puzzles for this reason alone, since their turns are symmetries of the cube.
//!
//! - and is **blocked too if it would leave pieces hanging free**: after it, every piece must
//!   still be joined to the rest, face to face. A block that holds only part of a layer's
//!   section (a shape-shifted cuboid's) swings round the centre, and could otherwise come to rest
//!   touching nothing;
//! - and **if it would turn an inside face outward**. Real shape-shifting cuboids (a 2×2×4 and a
//!   4×4×6 are a 4×4×4 and a 6×6×6 with parts removed) show the bare faces that were inside only
//!   on the sides of pieces that stick out from a face, never facing outward. So after a turn,
//!   a face without a sticker that nothing covers is allowed only on a piece that reaches the
//!   surface of the smallest cube round the puzzle, and only across that piece's way out: a
//!   piece on that cube's top may show a bare side, never a bare top or bottom. Every other
//!   piece shows only stickers. A 2×2×10's long sides cannot turn by a quarter then, as with
//!   real towers: the layer beside would show its bare inner face.
//!
//! A turn refused for either of those last two reasons is often one a hand makes anyway: the
//! pieces beyond the block that would hang free or show a bare foot are held only through the
//! block, so they ride along with it. [`PoseState::make`] makes such a turn with the block widened
//! to the end of its axis on the side that lets it pass, when exactly one side does, and says so;
//! [`PoseState::turn`] makes only the block asked for.
//!
//! Turns are rotations about the centre, so a piece's place follows from its pose alone, and two
//! pieces never overlap: the turning block is rigid, and everything else lies outside its slab.
//! Pieces inside the solid count like the rest, since they too can lie across a cut. A turn of the
//! whole puzzle is never blocked, and a block turned back is never blocked either, since it holds
//! the same pieces in the same places.
//!
//! "Solved" is still decided by look ([`Jamming::looks_solved`]): every piece where some
//! piece that looks the same was at home, with the same stickers facing the same way, all of it
//! up to one rotation of the whole puzzle.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt;
use std::ops::{Range, RangeInclusive};

use crate::compile::{Axis, CompileError, CompiledPuzzle, Face, Piece, Sticker};
use crate::definition::ScrambleBlocks;
use crate::geometry::{POINT_TOLERANCE, Rotation, Vec3};
use crate::notation::{Move, Turn, name_turn};
use crate::rng::Rng;

/// The most poses the axes may generate: the 60 rotations of an icosahedron. Axes that generate
/// more (an infinite group, in practice) describe no puzzle a hand can hold.
pub const MAX_POSES: usize = 60;

/// A rotation matrix, by rows.
pub type Matrix = [[f64; 3]; 3];

const IDENTITY: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A grid cell no piece covers.
const EMPTY: u32 = u32::MAX;

/// `m · v`: the matrix applied to a vector.
fn apply(m: &Matrix, v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

/// `a · b`: `b` first, then `a`.
fn product(a: &Matrix, b: &Matrix) -> Matrix {
    let mut m = [[0.0; 3]; 3];
    for (r, row) in m.iter_mut().enumerate() {
        for (c, entry) in row.iter_mut().enumerate() {
            *entry = (0..3).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    m
}

/// Whether two matrices agree entry by entry to within rounding, which is how a pose reached by
/// different turns is recognised as one already listed.
fn close(a: &Matrix, b: &Matrix) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .all(|(x, y)| (x - y).abs() < 1e-6)
}

/// The matrix of a rotation, whose columns are the images of the three unit vectors.
fn matrix_of(rotation: &Rotation) -> Matrix {
    let columns = [
        rotation.apply(Vec3::new(1.0, 0.0, 0.0)),
        rotation.apply(Vec3::new(0.0, 1.0, 0.0)),
        rotation.apply(Vec3::new(0.0, 0.0, 1.0)),
    ];
    let mut m = [[0.0; 3]; 3];
    for (c, column) in columns.iter().enumerate() {
        m[0][c] = column.x;
        m[1][c] = column.y;
        m[2][c] = column.z;
    }
    m
}

/// A point as a hash key: coordinates on a grid far finer than any two distinct places, and far
/// coarser than rounding errors.
fn key(v: Vec3) -> [i64; 3] {
    let k = |x: f64| (x * 1e4).round() as i64;
    [k(v.x), k(v.y), k(v.z)]
}

/// A piece's cell vertices, each once.
fn unique_vertices(piece: &Piece) -> Vec<Vec3> {
    let mut vertices: Vec<Vec3> = Vec::new();
    for face in &piece.cell {
        for &v in &face.polygon.vertices {
            if !vertices.iter().any(|w| w.close_to(v)) {
                vertices.push(v);
            }
        }
    }
    vertices
}

/// Two axes square to each other.
fn square_pair(a: &Axis, b: &Axis) -> bool {
    a.direction.dot(b.direction).abs() < POINT_TOLERANCE
}

/// A piece's outline seen along an axis, as its reach along the two axes across it.
type Outline = ((f64, f64), (f64, f64));

/// Whether two outlines share more than an edge.
fn overlap(a: &Outline, b: &Outline) -> bool {
    let apart =
        |x: (f64, f64), y: (f64, f64)| x.1 <= y.0 + POINT_TOLERANCE || y.1 <= x.0 + POINT_TOLERANCE;
    !apart(a.0, b.0) && !apart(a.1, b.1)
}

/// Whether two sets of outlines cover the same region: every cell of the grid their edges make is
/// inside both or neither.
fn same_region(a: &[Outline], b: &[Outline]) -> bool {
    let grid = |pick: fn(&Outline) -> (f64, f64)| {
        let mut lines: Vec<f64> = a
            .iter()
            .chain(b)
            .flat_map(|o| [pick(o).0, pick(o).1])
            .collect();
        lines.sort_by(f64::total_cmp);
        lines.dedup_by(|x, y| (*x - *y).abs() < POINT_TOLERANCE);
        lines
    };
    let (us, vs) = (grid(|o| o.0), grid(|o| o.1));
    let covers = |set: &[Outline], u: f64, v: f64| {
        set.iter()
            .any(|o| o.0.0 < u && u < o.0.1 && o.1.0 < v && v < o.1.1)
    };
    us.windows(2).all(|du| {
        let u = (du[0] + du[1]) / 2.0;
        vs.windows(2).all(|dv| {
            let v = (dv[0] + dv[1]) / 2.0;
            covers(a, u, v) == covers(b, u, v)
        })
    })
}

/// Why a turn cannot be made now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// A piece lies across one of the turn's cuts.
    Across,
    /// The turn would leave pieces hanging free.
    Apart,
    /// The turn would leave a face without a sticker facing outward.
    Inside,
    /// The turn would move part of a group of pieces fused together (a bandaged puzzle).
    Fused,
}

/// A turn that cannot be made now, and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Blocked {
    /// The piece that lies across a cut, that would show an inside face, or one the turn moves.
    pub piece: usize,
    /// Why the turn is blocked.
    pub why: Why,
}

/// Says in words why the turn was refused, for the message the player sees.
impl fmt::Display for Blocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.why {
            Why::Across => "a piece lies across its cut",
            Why::Apart => "it would leave pieces hanging free",
            Why::Inside => "it would turn an inside face outward",
            Why::Fused => "it would split pieces that are fused together",
        })
    }
}

/// A grid fine enough that every piece, in every pose, covers whole cells of it, along three
/// axes square to each other: what tells whether pieces still hold together, and which faces
/// show. It spans everything any piece reaches in any pose: for a cuboid, the smallest cube
/// round it.
#[derive(Clone, PartialEq, Debug)]
struct Grid {
    /// The three axes, by index.
    axes: [usize; 3],
    /// The lowest point any piece reaches along each.
    low: [f64; 3],
    /// The side of a cell.
    step: f64,
    /// Cells along each axis.
    size: [usize; 3],
}

impl Grid {
    /// The grid for these reaches, if the puzzle has three axes square to each other and every
    /// reach is a whole number of steps from every other.
    fn new(axes: &[Axis], extents: &[(f64, f64)], pieces: usize, poses: usize) -> Option<Self> {
        let n = axes.len();
        let trio = (0..n)
            .flat_map(|a| (a + 1..n).flat_map(move |b| (b + 1..n).map(move |c| [a, b, c])))
            .find(|&[a, b, c]| {
                square_pair(&axes[a], &axes[b])
                    && square_pair(&axes[a], &axes[c])
                    && square_pair(&axes[b], &axes[c])
            })?;
        let mut values = Vec::new();
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for piece in 0..pieces {
            for pose in 0..poses {
                for (k, &axis) in trio.iter().enumerate() {
                    let (l, h) = extents[(piece * poses + pose) * n + axis];
                    values.extend([l, h]);
                    low[k] = low[k].min(l);
                    high[k] = high[k].max(h);
                }
            }
        }
        values.sort_by(f64::total_cmp);
        values.dedup_by(|a, b| (*a - *b).abs() < POINT_TOLERANCE);
        let step = values
            .windows(2)
            .map(|w| w[1] - w[0])
            .min_by(f64::total_cmp)?;
        let whole = |x: f64| (x / step - (x / step).round()).abs() < 1e-6;
        if !values.iter().all(|&v| whole(v - values[0])) {
            return None;
        }
        let size = [0, 1, 2].map(|k| ((high[k] - low[k]) / step).round() as usize);
        Some(Self {
            axes: trio,
            low,
            step,
            size,
        })
    }
}

/// What a jamming puzzle's poses need, worked out once by the compiler.
#[derive(Clone, PartialEq, Debug)]
pub struct Jamming {
    /// Every pose a piece can have, as a rotation matrix; the identity first.
    pub poses: Vec<Matrix>,
    /// `compose[a][b]` is the pose `a · b`: rotation `b` and then rotation `a`.
    pub compose: Vec<Vec<u8>>,
    /// The inverse of each pose.
    pub inverse: Vec<u8>,
    /// Per axis, the pose of one step: clockwise by `2π / order` seen from the tip.
    pub steps: Vec<u8>,
    /// How many axes: the stride of `extents`.
    axis_count: usize,
    /// Per axis, two other axes perpendicular to it and to each other, if the puzzle has them
    /// (a cuboid's): what a piece's outline seen along the axis is measured on.
    across: Vec<Option<(usize, usize)>>,
    /// The grid pieces are told to touch on; `None` for a puzzle without three square axes,
    /// which is then not checked for holding together or for faces it shows.
    grid: Option<Grid>,
    /// Per piece and pose (flattened), the grid directions its stickers face: bit `2k` for
    /// along grid axis `k`, bit `2k + 1` against it.
    shown: Vec<u8>,
    /// Per piece, pose and axis (in that order, flattened), how far the piece reaches along the
    /// axis: the lowest and highest of its cell's vertices.
    extents: Vec<(f64, f64)>,
    /// Each piece's centre at home (the mean of its cell's vertices, which turns with it).
    centres: Vec<Vec3>,
    /// Each piece's stickers at home: outward normal and colour (an index into the distinct
    /// face colours, so faces of one colour look alike).
    looks: Vec<Vec<(Vec3, usize)>>,
    /// The piece whose home centre is at each place.
    home: HashMap<[i64; 3], usize>,
    /// Groups of pieces fused together, by piece id (a bandaged puzzle); usually none.
    pub bandages: Vec<Vec<usize>>,
}

impl Jamming {
    /// Works out the poses and every piece's reach in each, and keeps the fused groups. Fails
    /// when the axes generate more than [`MAX_POSES`] rotations.
    pub fn new(
        axes: &[Axis],
        pieces: &[Piece],
        stickers: &[Sticker],
        faces: &[Face],
        bandages: Vec<Vec<usize>>,
    ) -> Result<Self, CompileError> {
        let step_matrices: Vec<Matrix> = axes
            .iter()
            .map(|a| matrix_of(&Rotation::about(a.direction, -TAU / f64::from(a.order))))
            .collect();
        let find = |list: &[Matrix], m: &Matrix| list.iter().position(|p| close(p, m));
        let mut poses = vec![IDENTITY];
        let mut next = 0;
        while next < poses.len() {
            let pose = poses[next];
            next += 1;
            for step in &step_matrices {
                let child = product(step, &pose);
                if find(&poses, &child).is_none() {
                    if poses.len() == MAX_POSES {
                        return Err(CompileError(format!(
                            "the axes turn pieces into more than {MAX_POSES} orientations"
                        )));
                    }
                    poses.push(child);
                }
            }
        }
        let index = |m: &Matrix| -> Result<u8, CompileError> {
            find(&poses, m)
                .map(|i| i as u8)
                .ok_or_else(|| CompileError("the poses are not closed under turns".into()))
        };
        let mut compose = Vec::with_capacity(poses.len());
        for a in &poses {
            compose.push(
                poses
                    .iter()
                    .map(|b| index(&product(a, b)))
                    .collect::<Result<Vec<_>, _>>()?,
            );
        }
        let inverse: Vec<u8> = (0..poses.len())
            .map(|a| {
                (0..poses.len())
                    .find(|&b| compose[a][b] == 0)
                    .map(|b| b as u8)
                    .ok_or_else(|| CompileError("a pose has no inverse".into()))
            })
            .collect::<Result<_, _>>()?;
        let steps = step_matrices
            .iter()
            .map(&index)
            .collect::<Result<Vec<_>, _>>()?;

        let mut colours: Vec<&str> = Vec::new();
        let colour_of: Vec<usize> = faces
            .iter()
            .map(|f| {
                colours
                    .iter()
                    .position(|&c| c == f.colour)
                    .unwrap_or_else(|| {
                        colours.push(&f.colour);
                        colours.len() - 1
                    })
            })
            .collect();

        let mut extents = Vec::with_capacity(pieces.len() * poses.len() * axes.len());
        let mut centres = Vec::with_capacity(pieces.len());
        let mut looks = Vec::with_capacity(pieces.len());
        let mut home = HashMap::with_capacity(pieces.len());
        for (id, piece) in pieces.iter().enumerate() {
            let vertices = unique_vertices(piece);
            let sum = vertices.iter().fold(Vec3::default(), |acc, &v| acc + v);
            let centre = sum * (1.0 / vertices.len() as f64);
            if home.insert(key(centre), id).is_some() {
                return Err(CompileError("two pieces share a centre".into()));
            }
            centres.push(centre);
            looks.push(
                piece
                    .stickers
                    .iter()
                    .map(|&s| (stickers[s].normal, colour_of[stickers[s].face]))
                    .collect(),
            );
            for pose in &poses {
                for axis in axes {
                    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
                    for &v in &vertices {
                        let along = apply(pose, v).dot(axis.direction);
                        low = low.min(along);
                        high = high.max(along);
                    }
                    extents.push((low, high));
                }
            }
        }
        let grid = Grid::new(axes, &extents, pieces.len(), poses.len());
        let mut shown = Vec::new();
        if let Some(grid) = &grid {
            for look in &looks {
                for pose in &poses {
                    let mut bits = 0u8;
                    for &(normal, _) in look {
                        let normal = apply(pose, normal);
                        for (k, &axis) in grid.axes.iter().enumerate() {
                            let along = normal.dot(axes[axis].direction);
                            if along > 0.5 {
                                bits |= 1 << (2 * k);
                            } else if along < -0.5 {
                                bits |= 1 << (2 * k + 1);
                            }
                        }
                    }
                    shown.push(bits);
                }
            }
        }
        Ok(Self {
            grid,
            shown,
            poses,
            compose,
            inverse,
            steps,
            axis_count: axes.len(),
            across: axes
                .iter()
                .map(|a| {
                    let square = |b: &Axis| a.direction.dot(b.direction).abs() < POINT_TOLERANCE;
                    let others: Vec<usize> =
                        (0..axes.len()).filter(|&i| square(&axes[i])).collect();
                    others
                        .iter()
                        .flat_map(|&p| others.iter().map(move |&q| (p, q)))
                        .find(|&(p, q)| p < q && square_pair(&axes[p], &axes[q]))
                })
                .collect(),
            extents,
            centres,
            looks,
            home,
            bandages,
        })
    }

    /// How far `piece` reaches along `axis` in `pose`: its lowest and highest point.
    pub fn extent(&self, piece: usize, pose: u8, axis: usize) -> (f64, f64) {
        self.extents[(piece * self.poses.len() + pose as usize) * self.axis_count + axis]
    }

    /// The pose of `amount` steps of `axis`.
    pub fn turn_pose(&self, axis: usize, amount: u32) -> u8 {
        (0..amount).fold(0, |pose, _| {
            self.compose[self.steps[axis] as usize][pose as usize]
        })
    }

    /// The pieces a turn of `amount` steps of `layers` on `axis` moves, given every piece's pose;
    /// or the piece that blocks it.
    pub fn turn_pieces(
        &self,
        axis_id: usize,
        axis: &Axis,
        poses: &[u8],
        layers: &RangeInclusive<usize>,
        amount: u32,
    ) -> Result<Vec<usize>, Blocked> {
        let (low_layer, high_layer) = (*layers.start(), *layers.end());
        // Cuts run from the tip down: the block lies below `cuts[first - 1]` and above
        // `cuts[last]`; an outer layer is open on its side.
        let top = (low_layer > 0).then(|| axis.cuts[low_layer - 1]);
        let bottom = (high_layer < axis.cuts.len()).then(|| axis.cuts[high_layer]);
        let across = |(low, high): (f64, f64), cut: f64| {
            low < cut - POINT_TOLERANCE && high > cut + POINT_TOLERANCE
        };
        let mut moved = Vec::new();
        let mut crossing = Vec::new();
        for (piece, &pose) in poses.iter().enumerate() {
            let reach = self.extent(piece, pose, axis_id);
            if top.is_some_and(|c| across(reach, c)) || bottom.is_some_and(|c| across(reach, c)) {
                crossing.push(piece);
                continue;
            }
            let below_top = top.is_none_or(|c| reach.1 <= c + POINT_TOLERANCE);
            let above_bottom = bottom.is_none_or(|c| reach.0 >= c - POINT_TOLERANCE);
            if below_top && above_bottom {
                moved.push(piece);
            }
        }
        match crossing.first() {
            None => {}
            Some(_) if self.a_column(axis_id, poses, &crossing, &moved, amount) => {}
            Some(&piece) => {
                return Err(Blocked {
                    piece,
                    why: Why::Across,
                });
            }
        }
        if let Some(piece) = self.split_group(&moved) {
            return Err(Blocked {
                piece,
                why: Why::Fused,
            });
        }
        Ok(moved)
    }

    /// A piece of a fused group that `moved` (ascending) takes only part of, if any: the first
    /// member it leaves behind.
    fn split_group(&self, moved: &[usize]) -> Option<usize> {
        self.bandages.iter().find_map(|group| {
            let left: Vec<usize> = group
                .iter()
                .copied()
                .filter(|p| moved.binary_search(p).is_err())
                .collect();
            (!left.is_empty() && left.len() != group.len()).then(|| left[0])
        })
    }

    /// Whether the pieces `moved` fill, in `after`, exactly the boxes they filled in `before`:
    /// a half turn, or a quarter turn of a square layer, puts a cube wherever a cube was. Then the
    /// cells filled are the same, and a puzzle that held together still does, with no need to look.
    pub fn fills_the_same(&self, moved: &[usize], before: &[u8], after: &[u8]) -> bool {
        let Some(grid) = &self.grid else {
            return true;
        };
        let boxes = |poses: &[u8]| {
            let mut boxes: Vec<[i64; 6]> = moved
                .iter()
                .map(|&piece| {
                    let mut b = [0; 6];
                    for k in 0..3 {
                        let (l, h) = self.extent(piece, poses[piece], grid.axes[k]);
                        b[2 * k] = ((l - grid.low[k]) / grid.step).round() as i64;
                        b[2 * k + 1] = ((h - grid.low[k]) / grid.step).round() as i64;
                    }
                    b
                })
                .collect();
            boxes.sort_unstable();
            boxes
        };
        boxes(before) == boxes(after)
    }

    /// The cells `piece` covers in `pose`, along each grid axis.
    fn cells(&self, grid: &Grid, piece: usize, pose: u8) -> [Range<usize>; 3] {
        [0, 1, 2].map(|k| {
            let (l, h) = self.extent(piece, pose, grid.axes[k]);
            let cell = |v: f64| ((v - grid.low[k]) / grid.step).round() as usize;
            cell(l)..cell(h)
        })
    }

    /// Every cell of the grid: the piece in it, or [`EMPTY`].
    fn fill(&self, grid: &Grid, poses: &[u8]) -> Vec<u32> {
        let [sx, sy, sz] = grid.size;
        let mut cells = vec![EMPTY; sx * sy * sz];
        for (piece, &pose) in poses.iter().enumerate() {
            let [rx, ry, rz] = self.cells(grid, piece, pose);
            for x in rx {
                for y in ry.clone() {
                    for z in rz.clone() {
                        cells[(x * sy + y) * sz + z] = piece as u32;
                    }
                }
            }
        }
        cells
    }

    /// A piece that shows a face without a sticker where real puzzles never do, in these poses,
    /// if any. A face shows when some cell just past it is empty. A bare face may show only on a
    /// piece that reaches the edge of the grid (the smallest cube round the puzzle, which every
    /// pose stays in), and only facing across the axes along which it reaches it: the side of a
    /// piece that sticks out from a face. A bare face lying on the edge of the grid, a piece's
    /// face back towards the middle, and any bare face of a piece inside never show.
    pub fn shows_inside(&self, poses: &[u8]) -> Option<usize> {
        let grid = self.grid.as_ref()?;
        let [_, sy, sz] = grid.size;
        let cells = self.fill(grid, poses);
        let empty = |x: usize, y: usize, z: usize| cells[(x * sy + y) * sz + z] == EMPTY;
        for (piece, &pose) in poses.iter().enumerate() {
            let shown = self.shown[piece * self.poses.len() + pose as usize];
            let ranges = self.cells(grid, piece, pose);
            let edges: Vec<usize> = (0..3)
                .filter(|&k| ranges[k].start == 0 || ranges[k].end == grid.size[k])
                .collect();
            for k in 0..3 {
                let sides = [
                    (0, Some(ranges[k].end)),
                    (1, ranges[k].start.checked_sub(1)),
                ];
                for (side, beyond) in sides {
                    if shown & (1 << (2 * k + side)) != 0 {
                        continue;
                    }
                    // The layer of cells just past this face; past the grid's edge, it shows.
                    let bare = match beyond {
                        Some(next) if next < grid.size[k] => {
                            let mut layer = ranges.clone();
                            layer[k] = next..next + 1;
                            let [rx, ry, rz] = layer;
                            rx.into_iter()
                                .any(|x| ry.clone().any(|y| rz.clone().any(|z| empty(x, y, z))))
                        }
                        _ => true,
                    };
                    if bare && (edges.is_empty() || edges.contains(&k)) {
                        return Some(piece);
                    }
                }
            }
        }
        None
    }

    /// Whether every piece, in these poses, is joined to every other through pieces that touch
    /// face to face: whether the puzzle is still one thing. Each piece is laid on the grid, and
    /// neighbouring cells of different pieces join them.
    pub fn holds_together(&self, poses: &[u8]) -> bool {
        let Some(grid) = &self.grid else {
            return true;
        };
        let [sx, sy, sz] = grid.size;
        let empty = EMPTY;
        let cells = self.fill(grid, poses);
        let at = |x: usize, y: usize, z: usize| (x * sy + y) * sz + z;
        let mut parent: Vec<u32> = (0..poses.len() as u32).collect();
        /// Union–find lookup with path halving: the representative of piece `i`'s connected group.
        fn root(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                parent[i as usize] = parent[parent[i as usize] as usize];
                i = parent[i as usize];
            }
            i
        }
        let mut groups = poses.len();
        for x in 0..sx {
            for y in 0..sy {
                for z in 0..sz {
                    let here = cells[at(x, y, z)];
                    if here == empty {
                        continue;
                    }
                    let next = [
                        (x + 1 < sx).then(|| at(x + 1, y, z)),
                        (y + 1 < sy).then(|| at(x, y + 1, z)),
                        (z + 1 < sz).then(|| at(x, y, z + 1)),
                    ];
                    for there in next.into_iter().flatten().map(|i| cells[i]) {
                        if there == empty || there == here {
                            continue;
                        }
                        let (a, b) = (root(&mut parent, here), root(&mut parent, there));
                        if a != b {
                            parent[a as usize] = b;
                            groups -= 1;
                        }
                    }
                }
            }
        }
        groups <= 1
    }

    /// Whether the pieces `crossing` a turn's cuts make a column round its axis that the turn can
    /// leave standing: seen along the axis, `amount` steps carry their outline onto itself, and no
    /// piece of `moved` overlaps it. Outlines are measured along the two axes across this one
    /// (exact for the boxes of a cuboid); a puzzle without such axes has no columns.
    fn a_column(
        &self,
        axis_id: usize,
        poses: &[u8],
        crossing: &[usize],
        moved: &[usize],
        amount: u32,
    ) -> bool {
        let Some((p, q)) = self.across[axis_id] else {
            return false;
        };
        let rotation = self.turn_pose(axis_id, amount) as usize;
        let outline =
            |piece: usize, pose: u8| (self.extent(piece, pose, p), self.extent(piece, pose, q));
        let now: Vec<Outline> = crossing.iter().map(|&i| outline(i, poses[i])).collect();
        let turned: Vec<Outline> = crossing
            .iter()
            .map(|&i| outline(i, self.compose[rotation][poses[i] as usize]))
            .collect();
        same_region(&now, &turned)
            && moved.iter().all(|&i| {
                let mine = outline(i, poses[i]);
                now.iter().all(|column| !overlap(&mine, column))
            })
    }

    /// Whether the pieces in these poses look like the solved puzzle, turned as a whole in some
    /// way: each piece where a piece that looks like it was at home, reaching as far along each
    /// axis, with the same colours facing the same ways.
    pub fn looks_solved(&self, poses: &[u8]) -> bool {
        'whole: for whole in 0..self.poses.len() {
            let back = self.inverse[whole] as usize;
            for (piece, &pose) in poses.iter().enumerate() {
                let at = apply(&self.poses[pose as usize], self.centres[piece]);
                let Some(&there) = self.home.get(&key(apply(&self.poses[back], at))) else {
                    continue 'whole;
                };
                let (mine, theirs) = (&self.looks[piece], &self.looks[there]);
                if mine.len() != theirs.len() {
                    continue 'whole;
                }
                // The piece's turn relative to the one at home there, the whole turn taken off.
                let relative = &self.poses[self.compose[back][pose as usize] as usize];
                let same_sticker = |&(normal, colour): &(Vec3, usize)| {
                    let normal = apply(relative, normal);
                    theirs
                        .iter()
                        .any(|&(n, c)| c == colour && n.close_to(normal))
                };
                if !mine.iter().all(same_sticker) {
                    continue 'whole;
                }
                for axis in 0..self.axis_count {
                    let (a, b) = (
                        self.extent(piece, pose, axis),
                        self.extent(there, whole as u8, axis),
                    );
                    if (a.0 - b.0).abs() > POINT_TOLERANCE || (a.1 - b.1).abs() > POINT_TOLERANCE {
                        continue 'whole;
                    }
                }
            }
            return true;
        }
        false
    }
}

/// The pose data of a jamming puzzle.
///
/// # Panics
///
/// If the puzzle does not jam: the caller checks
/// [`CompiledPuzzle::jamming`] first.
fn data(puzzle: &CompiledPuzzle) -> &Jamming {
    puzzle.jamming.as_ref().expect("a jamming puzzle")
}

/// The state of a jamming puzzle: every piece's pose, by piece id.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PoseState {
    /// `poses[piece]` indexes [`Jamming::poses`].
    pub poses: Vec<u8>,
}

impl PoseState {
    /// Every piece at home.
    pub fn solved(puzzle: &CompiledPuzzle) -> Self {
        Self {
            poses: vec![0; puzzle.pieces.len()],
        }
    }

    /// The pieces `turn` would move now, or what blocks it.
    pub fn turn_pieces(&self, puzzle: &CompiledPuzzle, turn: &Turn) -> Result<Vec<usize>, Blocked> {
        data(puzzle).turn_pieces(
            turn.axis,
            &puzzle.axes[turn.axis],
            &self.poses,
            &turn.layers,
            turn.amount % puzzle.axes[turn.axis].order,
        )
    }

    /// Makes a turn, unless it is blocked: by a piece across its cuts, because it would leave
    /// pieces hanging free, or because it would turn an inside face outward. A blocked turn
    /// changes nothing.
    pub fn turn(&mut self, puzzle: &CompiledPuzzle, turn: &Turn) -> Result<(), Blocked> {
        let (next, unsure) = self.turned(puzzle, turn)?;
        if let Some(piece) = unsure {
            if !next.holds_together(puzzle) {
                return Err(Blocked {
                    piece,
                    why: Why::Apart,
                });
            }
        }
        // Checked whatever cells the turn fills: a turn into the same cells can still bring a
        // bare face round to where it shows.
        if let Some(piece) = data(puzzle).shows_inside(&next.poses) {
            return Err(Blocked {
                piece,
                why: Why::Inside,
            });
        }
        *self = next;
        Ok(())
    }

    /// The state after `turn`, if nothing lies across its cuts, and whether it still has to be
    /// checked for holding together: `Some(a moved piece)` when the turned pieces fill other cells
    /// than before. Every state a turn reaches holds together, so a turn that fills the same cells
    /// cannot break it apart. Split from [`PoseState::turn`] so that a scramble can rule turns out
    /// on cheaper grounds before paying for that check.
    fn turned(
        &self,
        puzzle: &CompiledPuzzle,
        turn: &Turn,
    ) -> Result<(Self, Option<usize>), Blocked> {
        let jam = data(puzzle);
        let moved = self.turn_pieces(puzzle, turn)?;
        let rotation = jam.turn_pose(turn.axis, turn.amount % puzzle.axes[turn.axis].order);
        let mut poses = self.poses.clone();
        for &piece in &moved {
            poses[piece] = jam.compose[rotation as usize][poses[piece] as usize];
        }
        let unsure = (!jam.fills_the_same(&moved, &self.poses, &poses))
            .then(|| moved.first().copied().unwrap_or(0));
        Ok((Self { poses }, unsure))
    }

    /// Makes a turn as a hand would, and says which turn that was. Usually it is `turn` itself.
    /// But when `turn` is refused because it would leave pieces hanging free or turn an inside
    /// face outward, the pieces beyond the block that cause it are held only through the block,
    /// and in the hand they ride along with it: the owner's 2×2×4 after `R` turns the plane behind
    /// `F` and the two cubes left in `F` with it. So the block is widened to the end of the axis
    /// on one side or the other, short of the whole axis (which would only turn the puzzle over).
    /// If exactly one of the two passes every rule, that is the turn made; if neither or both
    /// does, `turn` stays refused for its own reason, since a hand could not say which.
    ///
    /// Scrambles use [`PoseState::turn`] instead: a widened block is a turn of its own there.
    pub fn make(&mut self, puzzle: &CompiledPuzzle, turn: &Turn) -> Result<Turn, Blocked> {
        let blocked = match self.turn(puzzle, turn) {
            Ok(()) => return Ok(turn.clone()),
            // Nothing a hand does widens a turn past a piece across its cut or a fused group
            // it would split: those block outright.
            Err(blocked) if matches!(blocked.why, Why::Across | Why::Fused) => return Err(blocked),
            Err(blocked) => blocked,
        };
        let last = puzzle.axes[turn.axis].layer_count() - 1;
        let (low, high) = (*turn.layers.start(), *turn.layers.end());
        let mut wider = Vec::with_capacity(2);
        if low > 0 && high < last {
            wider.push(0..=high);
            wider.push(low..=last);
        }
        let mut made = wider.into_iter().filter_map(|layers| {
            let widened = Turn {
                axis: turn.axis,
                layers,
                amount: turn.amount,
            };
            let mut next = self.clone();
            next.turn(puzzle, &widened).ok().map(|()| (next, widened))
        });
        match (made.next(), made.next()) {
            (Some((next, widened)), None) => {
                *self = next;
                Ok(widened)
            }
            _ => Err(blocked),
        }
    }

    /// Whether the puzzle is still one thing: every piece joined to the rest face to face.
    pub fn holds_together(&self, puzzle: &CompiledPuzzle) -> bool {
        data(puzzle).holds_together(&self.poses)
    }

    /// Whether the puzzle looks solved.
    pub fn is_solved(&self, puzzle: &CompiledPuzzle) -> bool {
        data(puzzle).looks_solved(&self.poses)
    }
}

/// Applies moves in order, as a hand would ([`PoseState::make`]), and returns the moves made: a
/// move whose block had to carry pieces beyond it comes back widened (`2F` as `Fw`), so that
/// undoing it and naming it say what happened. Stops at the first blocked one and says which it
/// was; the moves before it stay made.
pub fn apply_moves(
    puzzle: &CompiledPuzzle,
    state: &mut PoseState,
    moves: &[Move],
) -> Result<Vec<Move>, (usize, Blocked)> {
    let mut made = Vec::with_capacity(moves.len());
    for (index, m) in moves.iter().enumerate() {
        let turn = state
            .make(puzzle, &m.turn(puzzle))
            .map_err(|blocked| (index, blocked))?;
        // A widened block reaches an end of its axis, which notation always names.
        made.push(if turn == m.turn(puzzle) {
            *m
        } else {
            name_turn(puzzle, &turn).expect("a block from an end of its axis has a name")
        });
    }
    Ok(made)
}

/// The blocks of layers a scramble turns on an axis of `n` layers ([`ScrambleBlocks`]).
fn scramble_blocks(puzzle: &CompiledPuzzle, n: usize) -> Vec<RangeInclusive<usize>> {
    let mut blocks = Vec::new();
    match puzzle.scramble_blocks {
        ScrambleBlocks::EitherEnd => {
            for depth in 1..=(n / 2).max(1) {
                blocks.push(0..=depth - 1);
                if n - depth != 0 {
                    blocks.push(n - depth..=n - 1);
                }
            }
        }
        ScrambleBlocks::FromTip => {
            for last in 0..(n - 1).max(1) {
                blocks.push(0..=last);
            }
        }
        ScrambleBlocks::EveryLayer => blocks.extend((0..n).map(|layer| layer..=layer)),
    }
    blocks
}

/// Whether, after `turn`, every other axis still has a block a scramble could turn. A quarter turn
/// of a layer whose sides differ in parity fails this: it locks the other axes until its own axis
/// brings it back in line, so a scramble that made it would only shuffle that axis for a while.
fn leaves_open(puzzle: &CompiledPuzzle, next: &PoseState, turn: &Turn) -> bool {
    puzzle.axes.iter().enumerate().all(|(axis, info)| {
        axis == turn.axis
            || scramble_blocks(puzzle, info.layer_count())
                .into_iter()
                .any(|layers| {
                    let probe = Turn {
                        axis,
                        layers,
                        amount: 1,
                    };
                    next.turn_pieces(puzzle, &probe).is_ok()
                })
    })
}

/// The next turn of a scramble, drawn evenly from the turns allowed now, or `None` if there is
/// none. Preferred: on any axis but `previous`'s, leaving every other axis free to turn. Else any
/// possible turn on those axes; else, when a layer out of line blocks them all, another block of
/// `previous`'s axis. Turns in `avoid`, found to lead only into dead ends from here, are never
/// drawn (the same block by another amount still may be).
///
/// Candidates that nothing lies across are drawn at random and only then checked in full (holding
/// together is the dearest test); one that fails is dropped and another drawn. That is still an
/// even draw among the turns that pass, and it rarely checks more than one or two.
fn draw(
    puzzle: &CompiledPuzzle,
    state: &PoseState,
    previous: Option<&Turn>,
    avoid: &[Turn],
    rng: &mut Rng,
) -> Option<Turn> {
    for same_axis in [false, true] {
        if same_axis && previous.is_none() {
            break;
        }
        let mut candidates = Vec::new();
        for (axis, info) in puzzle.axes.iter().enumerate() {
            if previous.is_some_and(|p| (p.axis == axis) != same_axis) {
                continue;
            }
            for layers in scramble_blocks(puzzle, info.layer_count()) {
                if previous.is_some_and(|p| p.axis == axis && p.layers == layers) {
                    continue;
                }
                for amount in 1..info.order {
                    let turn = Turn {
                        axis,
                        layers: layers.clone(),
                        amount,
                    };
                    if !avoid.contains(&turn) && state.turn_pieces(puzzle, &turn).is_ok() {
                        candidates.push(turn);
                    }
                }
            }
        }
        let mut possible = Vec::new();
        while !candidates.is_empty() {
            let turn = candidates.swap_remove(rng.below(candidates.len()));
            let mut next = state.clone();
            if next.turn(puzzle, &turn).is_err() {
                continue;
            }
            if leaves_open(puzzle, &next, &turn) {
                return Some(turn);
            }
            possible.push(turn);
        }
        if !possible.is_empty() {
            return Some(possible.swap_remove(rng.below(possible.len())));
        }
    }
    None
}

/// How often a scramble may take a move back to leave a dead end (see [`scramble`]).
pub const MAX_BACKTRACKS: u32 = 200;

/// A random scramble of `length` moves, every one of them possible where it is made.
///
/// The rules of [`crate::scramble`] hold where they can (blocks from either end up to half the
/// layers, or from the tip; no axis twice in a row), and each move is drawn evenly from the blocks
/// and amounts they allow that are not blocked at that point and leave every other axis free to
/// turn (`draw`). So a scramble never jams the puzzle on the way, and ends on a
/// state any axis can turn from where it can. When only the previous move's block can turn (a
/// bandaged cube corners itself so), that move is taken back and another turn tried from where
/// it was made, up to [`MAX_BACKTRACKS`] times a scramble; it stops early only past that, or
/// when nothing at all is possible.
pub fn scramble(puzzle: &CompiledPuzzle, seed: u64, length: u32) -> Vec<Move> {
    let mut rng = Rng::new(seed);
    let mut state = PoseState::solved(puzzle);
    let mut moves = Vec::with_capacity(length as usize);
    let mut turns: Vec<Turn> = Vec::with_capacity(length as usize);
    // Per state on the way (solved first), the turns found to lead only into dead ends from it.
    let mut dead: Vec<Vec<Turn>> = vec![Vec::new()];
    let mut backtracks = 0;
    while moves.len() < length as usize {
        let avoid = dead.last().expect("a list per state");
        let Some(turn) = draw(puzzle, &state, turns.last(), avoid, &mut rng) else {
            // Cornered: a bandaged cube can reach states where only the block just turned can
            // turn, by any amount. The move is taken back and another tried from where it was
            // made, which reaches the full length unless dead ends are everywhere.
            backtracks += 1;
            let Some(last) = turns.pop().filter(|_| backtracks <= MAX_BACKTRACKS) else {
                break;
            };
            moves.pop();
            dead.pop();
            let order = puzzle.axes[last.axis].order;
            let back = Turn {
                axis: last.axis,
                layers: last.layers.clone(),
                amount: order - last.amount % order,
            };
            state
                .turn(puzzle, &back)
                .expect("a turn just made can be turned back");
            dead.last_mut()
                .expect("the state it was made from")
                .push(last);
            continue;
        };
        let Some(named) = name_turn(puzzle, &turn) else {
            break;
        };
        state
            .turn(puzzle, &turn)
            .expect("only turns that are not blocked are offered");
        moves.push(named);
        turns.push(turn);
        dead.push(Vec::new());
    }
    moves
}
