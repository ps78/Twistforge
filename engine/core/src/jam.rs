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
//! "Solved" is still decided by look ([`Jamming::looks_solved`]): every piece that shows where
//! some piece that looks the same was at home, with the same stickers facing the same way, all
//! of it up to one rotation of the whole puzzle. Pieces wholly inside are never seen, and count
//! for nothing.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt;
use std::ops::{Range, RangeInclusive};

use crate::compile::{Axis, CompileError, CompiledPuzzle, Face, Piece, Sticker};
use crate::definition::{BareFaces, ScrambleBlocks};
use crate::geometry::{POINT_TOLERANCE, Rotation, Vec3};
use crate::notation::{Move, Turn, name_turn};
use crate::rng::Rng;

/// The most poses the axes may generate as a group: the 60 rotations of an icosahedron. Axes
/// that generate more (an infinite group, in practice) need a fine axis ([`MAX_FINE_POSES`]).
pub const MAX_POSES: usize = 60;

/// The most poses a puzzle with a *fine* axis may have. A ghost puzzle's free axis turns by a
/// tenth of a quarter, which with the other axes' quarter turns generates no finite group. But
/// the other axes can only turn while that axis's layers sit on the grid, so the poses a piece
/// can reach are a turn of the fine axis after a rotation of the group the rest generate: 9 · 24
/// for the Ghost Hedgehog. Below [`NO_POSE`], so that every index fits a byte.
pub const MAX_FINE_POSES: usize = 254;

/// No pose: what `compose` holds where a product of two poses is not one of them (a quarter turn
/// of an axis applied to a piece turned off the grid by the fine one). A turn that would give a
/// piece no pose is blocked: that piece lies across the turn's cuts.
pub const NO_POSE: u8 = u8::MAX;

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

/// The group the given rotations generate, the identity first, or `None` past `limit`.
fn closure(generators: &[Matrix], limit: usize) -> Option<Vec<Matrix>> {
    let find = |list: &[Matrix], m: &Matrix| list.iter().any(|p| close(p, m));
    let mut poses = vec![IDENTITY];
    let mut next = 0;
    while next < poses.len() {
        let pose = poses[next];
        next += 1;
        for g in generators {
            let child = product(g, &pose);
            if !find(&poses, &child) {
                if poses.len() == limit {
                    return None;
                }
                poses.push(child);
            }
        }
    }
    Some(poses)
}

/// Every pose a piece can have, the identity first.
///
/// Usually the group the axes' steps generate. Where that is infinite, one axis may be *fine*:
/// its step is a fraction of what the others need to stay a finite group (a ghost puzzle's free
/// axis, turned by a tenth of a quarter to bring its layers onto the grid). The others turn only
/// while it is on the grid, so the poses are its turns after the group the rest generate with
/// its coarse step: `F^j · g`. The product of two of them may then be none ([`NO_POSE`]).
fn pose_list(
    step_matrices: &[Matrix],
    axes: &[Axis],
) -> Result<(Vec<Matrix>, Option<Fine>), CompileError> {
    if let Some(poses) = closure(step_matrices, MAX_POSES) {
        return Ok((poses, None));
    }
    for (fine, axis) in axes.iter().enumerate() {
        // The smallest power of its step with which the axes still generate a finite group.
        let coarse = (2..axis.order)
            .filter(|m| axis.order % m == 0)
            .find_map(|m| {
                let rotation =
                    Rotation::about(axis.direction, -TAU * f64::from(m) / f64::from(axis.order));
                let mut generators = step_matrices.to_vec();
                generators[fine] = matrix_of(&rotation);
                closure(&generators, MAX_POSES).map(|group| (m, group))
            });
        let Some((m, group)) = coarse else {
            continue;
        };
        let mut poses: Vec<Matrix> = Vec::new();
        let mut turn = IDENTITY;
        for _ in 0..m {
            for g in &group {
                let pose = product(&turn, g);
                if !poses.iter().any(|p| close(p, &pose)) {
                    poses.push(pose);
                }
            }
            turn = product(&step_matrices[fine], &turn);
        }
        if poses.len() > MAX_FINE_POSES || poses.len() != m as usize * group.len() {
            break;
        }
        let fine = Fine {
            axis: fine,
            coarse: m,
            group: group.len(),
        };
        return Ok((poses, Some(fine)));
    }
    Err(CompileError(format!(
        "the axes turn pieces into more than {MAX_POSES} orientations, and no one axis is a fine \
         turn of the rest"
    )))
}

/// A fine axis ([`pose_list`]): the poses are `F^j · g`, listed `j` first, so pose `p` is
/// turned `p / group` steps off the grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fine {
    /// The fine axis.
    pub axis: usize,
    /// The steps of it that make a turn the other axes can follow: a quarter, for a ghost
    /// puzzle whose fine axis turns by tenths of a quarter.
    pub coarse: u32,
    /// How many poses lie on the grid: the group the axes generate with the coarse step.
    pub group: usize,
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
    /// The piece whose centre is at each place when the puzzle is solved.
    home: HashMap<[i64; 3], usize>,
    /// Each piece's pose when the puzzle is solved: the identity, but on a puzzle whose solved
    /// state has layers turned off the grid (a ghost puzzle's, where the compiled cells are the
    /// grid's), the turn of its layer. What "solved" is compared against, and where a fresh
    /// state starts.
    pub solved: Vec<u8>,
    /// The piece whose centre is at each place in the grid state, every pose zero: the same as
    /// `home` but on a puzzle solved off the grid.
    grid_home: HashMap<[i64; 3], usize>,
    /// The layers turned off the grid when solved, as `(axis, layer, steps)`: the turns that
    /// take the grid state to the solved one. Usually none.
    pub offsets: Vec<(usize, usize, u32)>,
    /// The fine axis, if the axes' steps generate no finite group ([`pose_list`]).
    pub fine: Option<Fine>,
    /// Groups of pieces fused together, by piece id (a bandaged puzzle); usually none.
    pub bandages: Vec<Vec<usize>>,
    /// Where a face without a sticker may show ([`BareFaces`]): checked after every turn only
    /// for [`BareFaces::OnSides`].
    pub bare_faces: BareFaces,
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
        bare_faces: BareFaces,
        offsets: &[(usize, usize, u32)],
    ) -> Result<Self, CompileError> {
        let step_matrices: Vec<Matrix> = axes
            .iter()
            .map(|a| matrix_of(&Rotation::about(a.direction, -TAU / f64::from(a.order))))
            .collect();
        let (poses, fine) = pose_list(&step_matrices, axes)?;
        let find = |list: &[Matrix], m: &Matrix| list.iter().position(|p| close(p, m));
        let index = |m: &Matrix| find(&poses, m).map_or(NO_POSE, |i| i as u8);
        let compose: Vec<Vec<u8>> = poses
            .iter()
            .map(|a| poses.iter().map(|b| index(&product(a, b))).collect())
            .collect();
        let inverse: Vec<u8> = (0..poses.len())
            .map(|a| {
                (0..poses.len())
                    .find(|&b| compose[a][b] == 0)
                    .map_or(NO_POSE, |b| b as u8)
            })
            .collect();
        let index = |m: &Matrix| -> Result<u8, CompileError> {
            find(&poses, m)
                .map(|i| i as u8)
                .ok_or_else(|| CompileError("a step is not a pose".into()))
        };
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
        for piece in pieces {
            let vertices = unique_vertices(piece);
            let sum = vertices.iter().fold(Vec3::default(), |acc, &v| acc + v);
            let centre = sum * (1.0 / vertices.len() as f64);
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
        // Each piece's solved pose: its layer's turn off the grid, if any.
        let solved: Vec<u8> = pieces
            .iter()
            .map(|piece| {
                offsets
                    .iter()
                    .find(|&&(axis, layer, _)| piece.layers[axis] == layer)
                    .map_or(Ok(0), |&(axis, _, amount)| {
                        let pose = (0..amount).fold(0u8, |p, _| {
                            if p == NO_POSE {
                                p
                            } else {
                                compose[steps[axis] as usize][p as usize]
                            }
                        });
                        if pose == NO_POSE {
                            Err(CompileError("a layer's solved turn is not a pose".into()))
                        } else {
                            Ok(pose)
                        }
                    })
            })
            .collect::<Result<_, _>>()?;
        let grid_home: HashMap<[i64; 3], usize> = centres
            .iter()
            .enumerate()
            .map(|(id, &c)| (key(c), id))
            .collect();
        for (id, &centre) in centres.iter().enumerate() {
            let at = apply(&poses[solved[id] as usize], centre);
            if home.insert(key(at), id).is_some() {
                return Err(CompileError("two pieces share a centre".into()));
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
            solved,
            grid_home,
            offsets: offsets.to_vec(),
            fine,
            bandages,
            bare_faces,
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
        // A piece turned off the grid by a fine axis cannot take a quarter turn of another: in
        // the hand it lies across that turn's cuts.
        let rotation = self.turn_pose(axis_id, amount) as usize;
        if let Some(&piece) = moved
            .iter()
            .find(|&&piece| self.compose[rotation][poses[piece] as usize] == NO_POSE)
        {
            return Err(Blocked {
                piece,
                why: Why::Across,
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
    /// Never one on a puzzle whose bare faces may show anywhere ([`BareFaces::Anywhere`]).
    pub fn shows_inside(&self, poses: &[u8]) -> Option<usize> {
        if self.bare_faces == BareFaces::Anywhere {
            return None;
        }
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

    /// The pairs of pieces that touch face to face at home, both with stickers and not fused
    /// together, each once (lower id first): what a scramble has to break apart. Two pieces
    /// keep their home arrangement exactly while their poses are equal, since every turn is a
    /// rotation about the centre, so a pair with equal poses after a scramble was never pulled
    /// apart (or came back together). Empty for a puzzle without a grid.
    pub fn bonds(&self) -> Vec<(usize, usize)> {
        let Some(grid) = &self.grid else {
            return Vec::new();
        };
        let [sx, sy, sz] = grid.size;
        let cells = self.fill(grid, &vec![0; self.centres.len()]);
        let at = |x: usize, y: usize, z: usize| cells[(x * sy + y) * sz + z];
        let fused = |a: usize, b: usize| {
            self.bandages
                .iter()
                .any(|g| g.contains(&a) && g.contains(&b))
        };
        let mut bonds = Vec::new();
        for x in 0..sx {
            for y in 0..sy {
                for z in 0..sz {
                    let here = at(x, y, z);
                    let next = [
                        (x + 1 < sx).then(|| at(x + 1, y, z)),
                        (y + 1 < sy).then(|| at(x, y + 1, z)),
                        (z + 1 < sz).then(|| at(x, y, z + 1)),
                    ];
                    for there in next.into_iter().flatten() {
                        if here == EMPTY || there == EMPTY || here == there {
                            continue;
                        }
                        let (a, b) = (here.min(there) as usize, here.max(there) as usize);
                        if !self.looks[a].is_empty() && !self.looks[b].is_empty() && !fused(a, b) {
                            bonds.push((a, b));
                        }
                    }
                }
            }
        }
        bonds.sort_unstable();
        bonds.dedup();
        bonds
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
        if crossing
            .iter()
            .any(|&i| self.compose[rotation][poses[i] as usize] == NO_POSE)
        {
            return false;
        }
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
    /// way: each piece with a sticker where a piece that looks like it was at home, reaching as
    /// far along each axis, with the same colours facing the same ways. Pieces without one are
    /// left out: no one sees them.
    pub fn looks_solved(&self, poses: &[u8]) -> bool {
        self.looks_like(poses, &self.home, &self.solved)
    }

    /// Whether the pieces in these poses look like the grid state (every pose zero), turned as a
    /// whole in some way: the same as [`Self::looks_solved`] but on a puzzle solved with layers
    /// off the grid, where the solvers bring the puzzle to the grid state first.
    pub fn looks_like_grid(&self, poses: &[u8]) -> bool {
        self.looks_like(poses, &self.grid_home, &vec![0; poses.len()])
    }

    /// Whether the pieces in these poses look like the reference state, turned as a whole: the
    /// piece whose centre is at each place there (`home`) and every piece's pose there.
    fn looks_like(&self, poses: &[u8], home: &HashMap<[i64; 3], usize>, reference: &[u8]) -> bool {
        'whole: for whole in 0..self.poses.len() {
            // The whole turn taken off: its inverse is its transpose.
            let back = transpose(&self.poses[whole]);
            for (piece, &pose) in poses.iter().enumerate() {
                // A piece wholly inside, with no sticker, is never seen: a 3×3×9's core may lie
                // across the thin layers once a slice has turned it, and the puzzle still
                // looks solved. The pieces that show fill the solid round it as at home.
                if self.looks[piece].is_empty() {
                    continue;
                }
                let turned = product(&back, &self.poses[pose as usize]);
                let Some(&there) = home.get(&key(apply(&turned, self.centres[piece]))) else {
                    continue 'whole;
                };
                let (mine, theirs) = (&self.looks[piece], &self.looks[there]);
                if mine.len() != theirs.len() {
                    continue 'whole;
                }
                // Where the piece there faces when solved.
                let solved = &self.poses[reference[there] as usize];
                let same_sticker = |&(normal, colour): &(Vec3, usize)| {
                    let normal = apply(&turned, normal);
                    theirs
                        .iter()
                        .any(|&(n, c)| c == colour && apply(solved, n).close_to(normal))
                };
                if !mine.iter().all(same_sticker) {
                    continue 'whole;
                }
                let theirs_pose = self.compose[whole][reference[there] as usize];
                if theirs_pose == NO_POSE {
                    continue 'whole;
                }
                for axis in 0..self.axis_count {
                    let (a, b) = (
                        self.extent(piece, pose, axis),
                        self.extent(there, theirs_pose, axis),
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

/// The transpose of a matrix: for a rotation, its inverse.
fn transpose(m: &Matrix) -> Matrix {
    let mut t = [[0.0; 3]; 3];
    for (r, row) in m.iter().enumerate() {
        for (c, &entry) in row.iter().enumerate() {
            t[c][r] = entry;
        }
    }
    t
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
    /// Every piece at home: the solved state, whose poses are the identity but on a puzzle
    /// with layers turned off the grid when solved ([`Jamming::solved`]).
    pub fn solved(puzzle: &CompiledPuzzle) -> Self {
        Self {
            poses: data(puzzle).solved.clone(),
        }
    }

    /// Every piece in the compiled frame, pose zero: the solved state too, except on a puzzle
    /// solved with layers off the grid (a ghost puzzle), where this is the state on the grid.
    pub fn grid(puzzle: &CompiledPuzzle) -> Self {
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
    /// A turn refused because it would split a fused group is widened too, the other way: a
    /// hand that turns a layer turns whatever is fused to it, and with it the layers those pieces
    /// lie in ([`PoseState::whole_groups`]). On Meffert's Pocket Cube, `R` with a big cube across
    /// its cut turns the half that holds every small cube.
    ///
    /// Scrambles use [`PoseState::turn`] instead: a widened block is a turn of its own there.
    pub fn make(&mut self, puzzle: &CompiledPuzzle, turn: &Turn) -> Result<Turn, Blocked> {
        let blocked = match self.turn(puzzle, turn) {
            Ok(()) => return Ok(turn.clone()),
            // Nothing a hand does widens a turn past a piece across its cut.
            Err(blocked) if blocked.why == Why::Across => return Err(blocked),
            Err(blocked) if blocked.why == Why::Fused => {
                let Some(wider) = self.whole_groups(puzzle, turn) else {
                    return Err(blocked);
                };
                let mut next = self.clone();
                return match next.turn(puzzle, &wider) {
                    Ok(()) => {
                        *self = next;
                        Ok(wider)
                    }
                    Err(_) => Err(blocked),
                };
            }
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

    /// The smallest block round `turn`'s that takes every fused group it touches whole, short
    /// of the whole axis, if that block has no piece across its cuts: the turn a hand makes when
    /// it turns a layer that a fused group reaches out of. Grown until nothing more joins, since a
    /// group taken in may bring layers that touch another.
    fn whole_groups(&self, puzzle: &CompiledPuzzle, turn: &Turn) -> Option<Turn> {
        let jam = data(puzzle);
        let axis = &puzzle.axes[turn.axis];
        let last = axis.layer_count() - 1;
        let (mut low, mut high) = (*turn.layers.start(), *turn.layers.end());
        let spans: Vec<(usize, usize)> = (0..puzzle.pieces.len())
            .map(|piece| layer_span(axis, jam.extent(piece, self.poses[piece], turn.axis)))
            .collect();
        loop {
            let mut grown = (low, high);
            for group in &jam.bandages {
                if group
                    .iter()
                    .any(|&p| spans[p].0 <= high && spans[p].1 >= low)
                {
                    for &p in group {
                        grown = (grown.0.min(spans[p].0), grown.1.max(spans[p].1));
                    }
                }
            }
            if grown == (low, high) {
                break;
            }
            (low, high) = grown;
        }
        if (low, high) == (*turn.layers.start(), *turn.layers.end()) || (low == 0 && high == last) {
            return None;
        }
        let wider = Turn {
            axis: turn.axis,
            layers: low..=high,
            amount: turn.amount,
        };
        self.turn_pieces(puzzle, &wider).ok().map(|_| wider)
    }

    /// Whether the puzzle is still one thing: every piece joined to the rest face to face.
    pub fn holds_together(&self, puzzle: &CompiledPuzzle) -> bool {
        data(puzzle).holds_together(&self.poses)
    }

    /// Whether the puzzle looks solved.
    pub fn is_solved(&self, puzzle: &CompiledPuzzle) -> bool {
        data(puzzle).looks_solved(&self.poses)
    }

    /// Whether the puzzle looks like its grid state ([`PoseState::grid`]): solved, but on a
    /// puzzle solved with layers off the grid, where the solvers aim for the grid state.
    pub fn looks_like_grid(&self, puzzle: &CompiledPuzzle) -> bool {
        data(puzzle).looks_like_grid(&self.poses)
    }

    /// The turns of the fine axis's layers that bring every piece onto the grid, where every
    /// axis can turn: each layer turned on by what it lacks of a whole coarse step. None on a
    /// puzzle without a fine axis, or with every layer on the grid already.
    pub fn onto_grid(&self, puzzle: &CompiledPuzzle) -> Vec<Turn> {
        let jam = data(puzzle);
        let Some(fine) = jam.fine else {
            return Vec::new();
        };
        let axis = &puzzle.axes[fine.axis];
        (0..axis.layer_count())
            .filter_map(|layer| {
                let turn = Turn {
                    axis: fine.axis,
                    layers: layer..=layer,
                    amount: fine.coarse,
                };
                let pieces = self.turn_pieces(puzzle, &turn).ok()?;
                let off = pieces
                    .iter()
                    .map(|&p| (self.poses[p] as usize / fine.group) as u32)
                    .find(|&j| j != 0)?;
                // Back, or on to the next step of the grid, whichever is shorter.
                let amount = if 2 * off <= fine.coarse {
                    axis.order - off
                } else {
                    fine.coarse - off
                };
                Some(Turn { amount, ..turn })
            })
            .collect()
    }

    /// The turns that take the grid state to the solved one: each layer off the grid turned out
    /// by its steps. None on almost every puzzle.
    pub fn grid_to_solved(puzzle: &CompiledPuzzle) -> Vec<Turn> {
        data(puzzle)
            .offsets
            .iter()
            .map(|&(axis, layer, steps)| Turn {
                axis,
                layers: layer..=layer,
                amount: steps,
            })
            .collect()
    }
}

/// The layers of `axis` a piece reaching from `low` to `high` along it lies in, first and last.
/// Cuts run from the tip down, so layer `k` lies below `cuts[k - 1]` and above `cuts[k]`.
fn layer_span(axis: &Axis, (low, high): (f64, f64)) -> (usize, usize) {
    let first = axis
        .cuts
        .iter()
        .filter(|&&cut| high <= cut + POINT_TOLERANCE)
        .count();
    let last = axis
        .cuts
        .iter()
        .position(|&cut| low >= cut - POINT_TOLERANCE)
        .unwrap_or(axis.cuts.len());
    (first, last.max(first))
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

/// The blocks of layers a scramble turns on `axis`, of `n` layers ([`ScrambleBlocks`]).
fn scramble_blocks(puzzle: &CompiledPuzzle, axis: usize, n: usize) -> Vec<RangeInclusive<usize>> {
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
        ScrambleBlocks::FaceLetters => {
            for t in puzzle.notation.faces.iter().filter(|t| t.axis == axis) {
                let layer = if t.from_tip { 0 } else { n - 1 };
                if !blocks.contains(&(layer..=layer)) {
                    blocks.push(layer..=layer);
                }
            }
        }
    }
    blocks
}

/// The blocks the search for unbroken bonds may turn on `axis`, of `n` layers: the scramble's
/// own, and every single layer too. A middle slice is often the only way to carry pieces where
/// other layers can split them: a 3×3×9 II's top centre reaches the thin middle layers only by
/// a quarter turn of the slice through it, which no block from an end makes.
fn search_blocks(puzzle: &CompiledPuzzle, axis: usize, n: usize) -> Vec<RangeInclusive<usize>> {
    let mut blocks = scramble_blocks(puzzle, axis, n);
    if n > 1 {
        for layer in 0..n {
            if !blocks.contains(&(layer..=layer)) {
                blocks.push(layer..=layer);
            }
        }
    }
    blocks
}

/// Per axis and scramble block (in order), whether some amount of it can turn now, judged by
/// what lies across its cuts and fused groups alone ([`PoseState::turn_pieces`]). What a
/// scramble keeps open while it mixes: once a turn closes a block, the pieces it would have mixed
/// wait. The scramble's blocks are enough to tell: from either end, every cut bounds one.
fn open_blocks(puzzle: &CompiledPuzzle, state: &PoseState) -> Vec<bool> {
    block_list(puzzle, false)
        .iter()
        .map(|(axis, layers)| is_open(puzzle, state, *axis, layers))
        .collect()
}

/// Every block of every axis: the search blocks ([`search_blocks`]) with `search`, else the
/// scramble's own ([`scramble_blocks`]), which is what [`open_blocks`] lists.
fn block_list(puzzle: &CompiledPuzzle, search: bool) -> Vec<(usize, RangeInclusive<usize>)> {
    puzzle
        .axes
        .iter()
        .enumerate()
        .flat_map(|(axis, info)| {
            let n = info.layer_count();
            let blocks = if search {
                search_blocks(puzzle, axis, n)
            } else {
                scramble_blocks(puzzle, axis, n)
            };
            blocks.into_iter().map(move |layers| (axis, layers))
        })
        .collect()
}

/// The amounts a scramble turns `axis` by: every one, but a fine axis only by whole coarse steps
/// (a ghost puzzle's free axis by quarters), so that its layers stay on the grid and every axis
/// keeps turning.
fn scramble_amounts(puzzle: &CompiledPuzzle, axis: usize) -> impl Iterator<Item = u32> {
    let coarse = data(puzzle)
        .fine
        .filter(|f| f.axis == axis)
        .map_or(1, |f| f.coarse);
    (1..puzzle.axes[axis].order).filter(move |a| a % coarse == 0)
}

/// Whether some amount of the block can turn in `state` ([`open_blocks`]).
fn is_open(
    puzzle: &CompiledPuzzle,
    state: &PoseState,
    axis: usize,
    layers: &RangeInclusive<usize>,
) -> bool {
    (1..puzzle.axes[axis].order).any(|amount| {
        let probe = Turn {
            axis,
            layers: layers.clone(),
            amount,
        };
        state.turn_pieces(puzzle, &probe).is_ok()
    })
}

/// Whether every block `open` before is still open in `after`: [`open_blocks`] compared, but
/// stopping at the first block closed, and never probing one that was closed already.
fn keeps_open(puzzle: &CompiledPuzzle, open: &[bool], after: &PoseState) -> bool {
    block_list(puzzle, false)
        .iter()
        .zip(open)
        .all(|((axis, layers), &was)| !was || is_open(puzzle, after, *axis, layers))
}

/// Whether, after `turn`, every other axis still has a block a scramble could turn. A quarter turn
/// of a layer whose sides differ in parity fails this: it locks the other axes until its own axis
/// brings it back in line, so a scramble that made it would only shuffle that axis for a while.
fn leaves_open(puzzle: &CompiledPuzzle, next: &PoseState, turn: &Turn) -> bool {
    puzzle.axes.iter().enumerate().all(|(axis, info)| {
        axis == turn.axis
            || scramble_blocks(puzzle, axis, info.layer_count())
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
/// drawn (the same block by another amount still may be). With `keep`, the blocks open now
/// ([`open_blocks`]), only turns that close none of them are drawn at all.
///
/// Candidates that nothing lies across are drawn at random and only then checked in full (holding
/// together is the dearest test); one that fails is dropped and another drawn. That is still an
/// even draw among the turns that pass, and it rarely checks more than one or two.
fn draw(
    puzzle: &CompiledPuzzle,
    state: &PoseState,
    previous: Option<&Turn>,
    avoid: &[Turn],
    keep: Option<&[bool]>,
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
            for layers in scramble_blocks(puzzle, axis, info.layer_count()) {
                if previous.is_some_and(|p| p.axis == axis && p.layers == layers) {
                    continue;
                }
                for amount in scramble_amounts(puzzle, axis) {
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
            if keep.is_some_and(|open| !keeps_open(puzzle, open, &next)) {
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

/// The best runs found by the search for unbroken bonds ([`Walk::break_bonds`]), each with its
/// rate (bonds broken per move) and where it ends: those of the highest rate among the runs that
/// close none of the blocks `open` now, and `true`; or, when every run closes one, those of the
/// highest rate overall, and `false`. Looked through from the highest rate down, since telling
/// what stays open is the dearer test.
fn best_runs(
    puzzle: &CompiledPuzzle,
    open: &[bool],
    found: &mut [(usize, Vec<Turn>, PoseState)],
) -> (Vec<Vec<Turn>>, bool) {
    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    for group in found.chunk_by(|a, b| a.0 == b.0) {
        let kept: Vec<Vec<Turn>> = group
            .iter()
            .filter(|(_, _, end)| keeps_open(puzzle, open, end))
            .map(|(_, run, _)| run.clone())
            .collect();
        if !kept.is_empty() {
            return (kept, true);
        }
    }
    let top = found
        .chunk_by(|a, b| a.0 == b.0)
        .next()
        .map(|group| group.iter().map(|(_, run, _)| run.clone()).collect())
        .unwrap_or_default();
    (top, false)
}

/// How often a scramble may take a move back to leave a dead end (see [`scramble`]).
pub const MAX_BACKTRACKS: u32 = 200;

/// What the rate of a run in the search for unbroken bonds ([`Walk::break_bonds`]) is scaled by,
/// so that bonds broken per move compare exactly for runs of one, two and three turns.
const RATE_SCALE: usize = 6;

/// How many mixing moves the search for unbroken bonds may add to get pieces in reach of a
/// split when no run of its own breaks a bond ([`Walk::break_bonds`]).
const MAX_STIRS: u32 = 3;

/// A scramble on its way: the state reached, the moves made, and what backing out of dead ends
/// needs.
struct Walk<'a> {
    /// The puzzle being scrambled.
    puzzle: &'a CompiledPuzzle,
    /// Where the moves so far have taken it.
    state: PoseState,
    /// The moves so far, named.
    moves: Vec<Move>,
    /// The same moves as turns.
    turns: Vec<Turn>,
    /// Per state on the way (solved first), the turns found to lead only into dead ends from it.
    dead: Vec<Vec<Turn>>,
    /// How often a move has been taken back so far.
    backtracks: u32,
    /// The scramble's random numbers.
    rng: Rng,
}

impl<'a> Walk<'a> {
    /// A walk from solved. On a puzzle solved with layers off the grid (a ghost puzzle, where
    /// nothing else turns until they are back), it starts by turning them onto the grid.
    fn new(puzzle: &'a CompiledPuzzle, seed: u64) -> Self {
        let mut walk = Self {
            puzzle,
            state: PoseState::solved(puzzle),
            moves: Vec::new(),
            turns: Vec::new(),
            dead: vec![Vec::new()],
            backtracks: 0,
            rng: Rng::new(seed),
        };
        for turn in walk.state.onto_grid(puzzle) {
            walk.push(turn);
        }
        walk
    }

    /// Makes `turn`, known to be possible, and records it; `false` (and nothing made) if the
    /// notation has no name for it.
    fn push(&mut self, turn: Turn) -> bool {
        let Some(named) = name_turn(self.puzzle, &turn) else {
            return false;
        };
        self.state
            .turn(self.puzzle, &turn)
            .expect("only turns that are not blocked are made");
        self.moves.push(named);
        self.turns.push(turn);
        self.dead.push(Vec::new());
        true
    }

    /// Adds `count` drawn moves ([`draw`]). With `keep_open`, each move is drawn first among the
    /// turns that close no block open before it, and only when there is none among all turns.
    /// When nothing at all can be drawn (a bandaged cube corners itself so, where only the block
    /// just turned can turn), the last move is taken back and another tried from where it was
    /// made, up to [`MAX_BACKTRACKS`] times a scramble. That may reach back past the moves of
    /// this call, into those before it, which are then made again here: a bandaged cube can
    /// corner itself a few moves into any part.
    fn extend(&mut self, count: usize, keep_open: bool) {
        let target = self.turns.len() + count;
        while self.turns.len() < target {
            let avoid = self.dead.last().expect("a list per state");
            let previous = self.turns.last();
            let kept = keep_open.then(|| open_blocks(self.puzzle, &self.state));
            let drawn = kept
                .as_deref()
                .and_then(|open| {
                    let (state, rng) = (&self.state, &mut self.rng);
                    draw(self.puzzle, state, previous, avoid, Some(open), rng)
                })
                .or_else(|| {
                    draw(
                        self.puzzle,
                        &self.state,
                        previous,
                        avoid,
                        None,
                        &mut self.rng,
                    )
                });
            let Some(turn) = drawn else {
                self.backtracks += 1;
                if self.backtracks > MAX_BACKTRACKS {
                    return;
                }
                let Some(last) = self.turns.pop() else {
                    return;
                };
                self.moves.pop();
                self.dead.pop();
                let order = self.puzzle.axes[last.axis].order;
                let back = Turn {
                    axis: last.axis,
                    layers: last.layers.clone(),
                    amount: order - last.amount % order,
                };
                self.state
                    .turn(self.puzzle, &back)
                    .expect("a turn just made can be turned back");
                self.dead
                    .last_mut()
                    .expect("the state it was made from")
                    .push(last);
                continue;
            };
            if !self.push(turn) {
                return;
            }
        }
    }

    /// Pulls apart pieces that were neighbours at home and still sit as they did
    /// ([`Jamming::bonds`]), with at most `budget` more moves. Each round looks at the runs of
    /// turns of the search blocks ([`search_blocks`]): one turn; and, when no single turn
    /// breaks a bond while closing nothing, two turns, and two turns with the first taken back
    /// after them (a setup, a split, the setup undone). It makes one of the runs that break the
    /// most bonds per move, drawn at random among them; runs that close no block open now come
    /// first, so that the next round still has room. It stops when no run breaks a bond.
    ///
    /// A random walk leaves such pairs where the blocks that would split them are seldom open
    /// while the pieces are in their reach: the strips of a 3×3×9 II's top centre stay together
    /// until a slice carries them into the thin middle layers, and a walk of blocks from the
    /// ends never turns a slice. The slice, a thin layer and the slice back split one and leave
    /// open everything that was.
    fn break_bonds(&mut self, budget: usize, hard_only: bool) {
        let puzzle = self.puzzle;
        // Only the bonds no move so far has broken: a pair that came back together by chance
        // is as mixed as a random state leaves one pair in some dozens, and chasing those would
        // spend the moves that the pairs never split need.
        let mut bonds = data(puzzle).bonds();
        let mut replay = PoseState::solved(puzzle);
        for turn in &self.turns {
            replay
                .turn(puzzle, turn)
                .expect("the walk's own turns can be made again");
            bonds.retain(|&(a, b)| replay.poses[a] == replay.poses[b]);
        }
        if bonds.is_empty() {
            return;
        }
        let jam = data(puzzle);
        let blocks = block_list(puzzle, true);
        // Each block's turns, every amount.
        let turns_of = |(axis, layers): &(usize, RangeInclusive<usize>)| -> Vec<Turn> {
            (1..puzzle.axes[*axis].order)
                .map(|amount| Turn {
                    axis: *axis,
                    layers: layers.clone(),
                    amount,
                })
                .collect()
        };
        if hard_only {
            // Only the bonds no single turn from here breaks.
            for turn in blocks.iter().flat_map(turns_of) {
                if let Ok((next, _)) = self.state.turned(puzzle, &turn) {
                    bonds.retain(|&(a, b)| next.poses[a] == next.poses[b]);
                }
            }
            if bonds.is_empty() {
                return;
            }
        }
        let mut used = 0;
        let mut stirs = 0;
        while used < budget && !bonds.is_empty() {
            let now = bonds.len();
            let intact = |s: &PoseState| {
                bonds
                    .iter()
                    .filter(|&&(a, b)| s.poses[a] == s.poses[b])
                    .count()
            };
            // Every run that breaks a bond: bonds broken per move (scaled by the longest run, so
            // that runs compare exactly), the run, and where it ends.
            let mut found: Vec<(usize, Vec<Turn>, PoseState)> = Vec::new();
            let consider = |found: &mut Vec<_>, run: &[Turn], end: &PoseState| {
                let broken = now.saturating_sub(intact(end));
                if broken > 0 {
                    found.push((broken * RATE_SCALE / run.len(), run.to_vec(), end.clone()));
                }
            };
            let open = open_blocks(puzzle, &self.state);
            let mut ones = Vec::new();
            // As a drawn move, a run does not start on the axis just turned.
            let last_axis = self.turns.last().map(|t| t.axis);
            for first in blocks
                .iter()
                .filter(|(axis, _)| Some(*axis) != last_axis)
                .flat_map(turns_of)
            {
                // Only what lies across the cuts, as for every turn of a run: whether the
                // puzzle still holds together and shows no face from inside is checked for the
                // run chosen, which is far cheaper on a big puzzle than for every run looked at.
                let Ok((one, _)) = self.state.turned(puzzle, &first) else {
                    continue;
                };
                consider(&mut found, std::slice::from_ref(&first), &one);
                ones.push((first, one));
            }
            let (mut best, kept) = best_runs(puzzle, &open, &mut found);
            // Runs of two only when no single turn breaks a bond and closes nothing: they cost
            // some sixty times as much to look through, and are needed only where one turn
            // cannot reach (a slice that carries pieces where a thin layer splits them).
            if !kept && used + 2 <= budget {
                let mut moves = vec![false; self.state.poses.len()];
                for (first, one) in &ones {
                    // A second turn that breaks nothing the first left whole makes a run no
                    // better than the first alone; it is told by the pieces the block moves,
                    // before any amount of it is made.
                    let whole: Vec<(usize, usize)> = bonds
                        .iter()
                        .copied()
                        .filter(|&(a, b)| one.poses[a] == one.poses[b])
                        .collect();
                    for block in blocks.iter().filter(|(axis, _)| *axis != first.axis) {
                        let mut checked = false;
                        for second in turns_of(block) {
                            // A block lying across a cut may still turn by an amount that
                            // carries a column onto itself, so each amount is asked.
                            let Ok(pieces) = one.turn_pieces(puzzle, &second) else {
                                continue;
                            };
                            if !checked {
                                pieces.iter().for_each(|&p| moves[p] = true);
                                let splits = whole.iter().any(|&(a, b)| moves[a] != moves[b]);
                                pieces.iter().for_each(|&p| moves[p] = false);
                                if !splits {
                                    break;
                                }
                                checked = true;
                            }
                            let order = puzzle.axes[second.axis].order;
                            let rotation = jam.turn_pose(second.axis, second.amount % order);
                            let mut two = one.clone();
                            for &piece in &pieces {
                                two.poses[piece] =
                                    jam.compose[rotation as usize][two.poses[piece] as usize];
                            }
                            // The setup taken back: whatever the first turn closed may open again.
                            let back = Turn {
                                amount: puzzle.axes[first.axis].order - first.amount,
                                ..first.clone()
                            };
                            if used + 3 <= budget {
                                if let Ok((three, _)) = two.turned(puzzle, &back) {
                                    let run = [first.clone(), second.clone(), back];
                                    consider(&mut found, &run, &three);
                                }
                            }
                            consider(&mut found, &[first.clone(), second], &two);
                        }
                    }
                }
                best = best_runs(puzzle, &open, &mut found).0;
            }
            // A run is made only once every turn of it passes the full rules and has a name.
            let made = loop {
                if best.is_empty() {
                    break false;
                }
                let run = best.swap_remove(self.rng.below(best.len()));
                let mut check = self.state.clone();
                let fine = run
                    .iter()
                    .all(|t| check.turn(puzzle, t).is_ok() && name_turn(puzzle, t).is_some());
                if fine {
                    used += run.len();
                    for t in run {
                        self.push(t);
                        let poses = &self.state.poses;
                        bonds.retain(|&(a, b)| poses[a] == poses[b]);
                    }
                    break true;
                }
            };
            if made {
                continue;
            }
            // Nothing in reach breaks a bond from here: one more mixing move, and look again.
            // The pieces still joined may only be out of line with the blocks that would split
            // them (a 3×3×9 II's top centre turned a quarter by the top layers, its bottom one
            // not, so that no slice brings both to the thin middle layers at once).
            stirs += 1;
            if hard_only || stirs > MAX_STIRS || used >= budget {
                return;
            }
            let open = open_blocks(puzzle, &self.state);
            let previous = self.turns.last();
            let avoid = self.dead.last().expect("a list per state");
            let Some(turn) = draw(
                puzzle,
                &self.state,
                previous,
                avoid,
                Some(&open),
                &mut self.rng,
            ) else {
                return;
            };
            if !self.push(turn) {
                return;
            }
            used += 1;
            let poses = &self.state.poses;
            bonds.retain(|&(a, b)| poses[a] == poses[b]);
        }
    }
}

/// A random scramble of about `length` moves, every one of them possible where it is made.
///
/// The rules of [`crate::scramble`] hold where they can (blocks from either end up to half the
/// layers, or from the tip; no axis twice in a row), and each drawn move is drawn evenly from the
/// blocks and amounts they allow that are not blocked at that point and leave every other axis
/// free to turn (`draw`). So a scramble never jams the puzzle on the way. It goes in three parts:
///
/// 1. **Mixing**, `length` less a third: moves that close no block open before them, where there
///    are any. A side's quarter turn on a 3×3×9 blocks the thin layers until the side comes back
///    in line, so a scramble that took them freely mixed the thin layers only now and then;
///    kept open, they mix with the rest.
/// 2. **Breaking bonds** ([`Walk::break_bonds`]): up to a quarter of `length` more, found by a
///    short search, that pull apart neighbours the mixing left together. A slice may turn here.
/// 3. **Shape**, a third of `length`: moves drawn from every turn possible, so that a
///    shape-shifting puzzle ends in a random shape and a 3×3×9 with its sides out of line.
///
/// When only the previous move's block can turn (a bandaged cube corners itself so), that move is
/// taken back and another turn tried from where it was made, up to [`MAX_BACKTRACKS`] times a
/// scramble; a part stops early only past that, or when nothing at all is possible.
pub fn scramble(puzzle: &CompiledPuzzle, seed: u64, length: u32) -> Vec<Move> {
    let length = length as usize;
    let shape = length / 3;
    let mut walk = Walk::new(puzzle, seed);
    walk.break_bonds(length / 4, true);
    walk.extend(length - shape, true);
    walk.break_bonds(length / 2, false);
    walk.extend(shape, false);
    walk.moves
}
