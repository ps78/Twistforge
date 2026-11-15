//! The geometry compiler: a [`PuzzleDefinition`] in, a [`CompiledPuzzle`] out.
//!
//! The compiled puzzle is the contract (design.md, "The central idea"): stickers, pieces, orbits
//! and moves, derived once from geometry and consumed by everything else. Nothing in here knows
//! which family a definition came from.
//!
//! The steps, in order (docs/m1-plan.md has the reasoning):
//!
//! 1. each face of the solid as a polygon;
//! 2. stickers: each face polygon cut into the slabs between consecutive cuts of every axis;
//! 3. pieces: stickers grouped by the layer they lie in on each axis (their *signature*);
//! 4. layer moves: rotate every sticker of a layer by one step and find where it lands;
//! 5. orientation: a cyclic order of each piece's stickers, or a spin for one-sticker pieces;
//! 6. orbits: pieces that layer moves connect.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::fmt;

use crate::definition::{NotationTable, PuzzleDefinition, ScrambleBlocks};
use crate::geometry::{POINT_TOLERANCE, Plane, Polygon, Rotation, Vec3, signed_angle};
use crate::jam::Jamming;
use crate::perm::Permutation;

/// Spins are measured in this many units per full turn. 60 is divisible by 2, 3, 4 and 5, the
/// orders of every axis in scope, so every spin a turn can cause is a whole number of units.
pub const SPIN_UNITS: u32 = 60;

/// Half the size of the square each face starts as before it is clipped to the solid. It must
/// exceed the solid, which for every generator fits inside a ball of radius 2.
const FACE_SEED_HALF_SIZE: f64 = 16.0;

/// Why a definition does not compile. The message is for a developer or, later, the studio's
/// explanation of why a mechanism is rejected.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompileError(pub String);

/// The message alone: it already says which part of the definition is wrong.
impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Lets a compile error travel as a `dyn Error`.
impl std::error::Error for CompileError {}

/// Shorthand for failing a compile with a message.
fn error<T>(message: impl Into<String>) -> Result<T, CompileError> {
    Err(CompileError(message.into()))
}

/// A compiled puzzle: everything the rest of the engine, and the front end, needs.
#[derive(Clone, PartialEq, Debug)]
pub struct CompiledPuzzle {
    /// The definition's name.
    pub name: String,
    /// The faces of the outer solid.
    pub faces: Vec<Face>,
    /// Every sticker, indexed by sticker id.
    pub stickers: Vec<Sticker>,
    /// Every piece with at least one sticker, indexed by piece id.
    pub pieces: Vec<Piece>,
    /// The orbits: sets of positions a piece can reach.
    pub orbits: Vec<Orbit>,
    /// The axes, with their cuts sorted from the tip downwards.
    pub axes: Vec<Axis>,
    /// One quarter turn (one step of the axis's order) per axis and layer, in axis order and
    /// then layer order. [`CompiledPuzzle::layer_move`] finds one.
    pub moves: Vec<LayerMove>,
    /// The whole-puzzle rotations, as sticker permutations, the identity first. A state that
    /// shows the solved colours after one of these is solved.
    pub rotations: Vec<Permutation>,
    /// A piece whose position and orientation fix the puzzle's orientation in space (a corner of
    /// a cube). Counting states with it held still counts rotations of the whole puzzle once.
    pub reference_piece: usize,
    /// How moves are written.
    pub notation: NotationTable,
    /// How many random moves a scramble takes (from the definition).
    pub scramble_length: u32,
    /// Which blocks of layers a scramble turns (from the definition).
    pub scramble_blocks: ScrambleBlocks,
    /// For a puzzle whose turns can jam ([`PuzzleDefinition::jamming`]), what its pieces' poses need: the rotations
    /// they can reach and where each piece lies in each. Such a puzzle has no orbits, no layer
    /// moves and only the identity among its rotations, since a turn is no permutation of fixed
    /// positions ([`crate::jam`]). `None` for every other puzzle.
    pub jamming: Option<Jamming>,
}

/// A face of the outer solid.
#[derive(Clone, PartialEq, Debug)]
pub struct Face {
    /// Its name, such as `U`.
    pub name: String,
    /// Its colour when solved, `#rrggbb`.
    pub colour: String,
    /// Its outward unit normal.
    pub normal: Vec3,
}

/// A sticker: one piece's share of one face.
#[derive(Clone, PartialEq, Debug)]
pub struct Sticker {
    /// The face it lies on, and whose colour it has when solved.
    pub face: usize,
    /// The piece it belongs to.
    pub piece: usize,
    /// Its outline, counter-clockwise seen from outside.
    pub polygon: Polygon,
    /// Its centroid, which identifies it.
    pub centroid: Vec3,
    /// Its outward normal.
    pub normal: Vec3,
    /// A unit direction in its plane, from the centroid to a vertex chosen by the sticker's shape
    /// (the first one, for a regular polygon): the frame in which its spin is measured.
    pub tangent: Vec3,
}

/// A piece: a cell of the cut solid with at least one sticker.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    /// Its stickers, counter-clockwise around the piece's outward direction, starting with the
    /// sticker on the lowest-numbered face. Orientation `o` means this list is shifted by `o`.
    pub stickers: Vec<usize>,
    /// The layer it lies in on each axis.
    pub layers: Vec<usize>,
    /// Its orbit.
    pub orbit: usize,
    /// Its index within the orbit's piece list.
    pub index_in_orbit: usize,
    /// The convex cell of the solid it occupies, face by face. This is what the renderer turns
    /// into a mesh, so that no geometry is derived outside the engine.
    pub cell: Vec<CellFace>,
}

/// One face of a piece's cell: part of the solid's surface (a sticker) or of a cut.
#[derive(Clone, PartialEq, Debug)]
pub struct CellFace {
    /// Its plane, normal pointing out of the cell.
    pub plane: Plane,
    /// Its outline, counter-clockwise seen from outside the cell.
    pub polygon: Polygon,
    /// The sticker it is, when it lies on the solid's surface.
    pub sticker: Option<usize>,
}

/// An orbit: the positions a piece can reach.
#[derive(Clone, PartialEq, Debug)]
pub struct Orbit {
    /// Its pieces (positions), by piece id, ascending.
    pub pieces: Vec<usize>,
    /// Stickers per piece: the same for every piece of an orbit.
    pub stickers_per_piece: usize,
    /// How many orientations a piece has here: the sticker count for several stickers, the spin
    /// order (4 for a cube centre) for one.
    pub orientations: u32,
}

/// An axis after compilation.
#[derive(Clone, PartialEq, Debug)]
pub struct Axis {
    /// Its name.
    pub name: String,
    /// Its unit direction. Layer 0 is at the tip.
    pub direction: Vec3,
    /// Steps per full rotation.
    pub order: u32,
    /// The cuts, descending: layer `i` lies between `cuts[i - 1]` and `cuts[i]`.
    pub cuts: Vec<f64>,
}

impl Axis {
    /// The number of layers: one more than the cuts.
    pub fn layer_count(&self) -> usize {
        self.cuts.len() + 1
    }
}

/// One step of one layer: clockwise by `2π / order`, seen from the axis's tip.
#[derive(Clone, PartialEq, Debug)]
pub struct LayerMove {
    /// The axis.
    pub axis: usize,
    /// The layer, counted from the tip.
    pub layer: usize,
    /// Where each sticker goes.
    pub stickers: Permutation,
    /// How far each sticker turns in its own plane, in [`SPIN_UNITS`] per turn. Zero for
    /// stickers the move leaves alone.
    pub spins: Vec<u8>,
    /// The same move per orbit, on positions and orientations: what states are made of.
    pub orbits: Vec<OrbitTransform>,
    /// The orbits the move changes, so applying it can skip the rest.
    pub touched_orbits: Vec<usize>,
}

/// What a move does to one orbit: the piece at position `i` goes to position `targets[i]` and
/// its orientation grows by `twists[i]` (modulo the orbit's orientation count).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OrbitTransform {
    /// The destination of each position.
    pub targets: Vec<u32>,
    /// The orientation change of each position's piece.
    pub twists: Vec<u8>,
    /// The positions the move changes, as cycles (`targets[c[i]] == c[i + 1]`, the last back to
    /// the first). A position that only twists in place is a cycle of one. Applying a move walks
    /// these in place, so it allocates nothing.
    pub cycles: Vec<Vec<u32>>,
}

impl OrbitTransform {
    /// A transform from its targets and twists, with its cycles worked out.
    pub fn new(targets: Vec<u32>, twists: Vec<u8>) -> Self {
        let mut seen = vec![false; targets.len()];
        let mut cycles = Vec::new();
        for start in 0..targets.len() {
            if seen[start] || (targets[start] as usize == start && twists[start] == 0) {
                continue;
            }
            let mut cycle = Vec::new();
            let mut p = start;
            while !seen[p] {
                seen[p] = true;
                cycle.push(p as u32);
                p = targets[p] as usize;
            }
            cycles.push(cycle);
        }
        Self {
            targets,
            twists,
            cycles,
        }
    }

    /// Whether the move leaves this orbit alone.
    pub fn is_identity(&self) -> bool {
        self.twists.iter().all(|&t| t == 0)
            && self
                .targets
                .iter()
                .enumerate()
                .all(|(i, &t)| t as usize == i)
    }
}

impl CompiledPuzzle {
    /// The quarter turn of `layer` on `axis`.
    pub fn layer_move(&self, axis: usize, layer: usize) -> &LayerMove {
        let offset: usize = self.axes[..axis].iter().map(Axis::layer_count).sum();
        &self.moves[offset + layer]
    }

    /// The layer moves that leave the reference piece alone. They generate every state of the
    /// puzzle with its orientation in space held fixed, which is what group orders count.
    pub fn fixed_reference_moves(&self) -> Vec<&LayerMove> {
        let reference = &self.pieces[self.reference_piece];
        self.moves
            .iter()
            .filter(|m| reference.layers[m.axis] != m.layer)
            .collect()
    }
}

/// Compiles a definition.
pub fn compile(definition: &PuzzleDefinition) -> Result<CompiledPuzzle, CompileError> {
    if definition.jamming {
        return compile_jamming(definition);
    }
    if !definition.regions.is_empty() {
        return error("regions are only for a jamming puzzle");
    }
    if !definition.bandages.is_empty() {
        return error("bandages are only for a jamming puzzle");
    }
    if !definition.offsets.is_empty() {
        return error("layers off the grid are only for a jamming puzzle");
    }
    if !definition.paints.is_empty() {
        return error("paints are only for a jamming puzzle");
    }
    let axes = compile_axes(definition)?;
    let faces: Vec<Face> = definition
        .faces
        .iter()
        .map(|f| Face {
            name: f.name.clone(),
            colour: f.colour.clone(),
            normal: f.plane.normal,
        })
        .collect();
    let face_polygons = face_polygons(definition)?;

    // Stickers and their signatures.
    let mut stickers = Vec::new();
    let mut signatures: Vec<Vec<usize>> = Vec::new();
    for (face, polygon) in face_polygons.iter().enumerate() {
        cut_face(
            polygon,
            &axes,
            0,
            &mut Vec::new(),
            &mut |polygon, signature| {
                let polygon = polygon.deduplicated();
                let centroid = polygon.centroid();
                let first = frame_vertex(&polygon, faces[face].normal);
                let tangent = (polygon.vertices[first] - centroid).normalized();
                stickers.push(Sticker {
                    face,
                    piece: usize::MAX,
                    polygon,
                    centroid,
                    normal: faces[face].normal,
                    tangent,
                });
                signatures.push(signature.to_vec());
            },
        );
    }

    // Pieces, by signature, in order of first appearance.
    let mut piece_of_signature: HashMap<Vec<usize>, usize> = HashMap::new();
    let mut piece_stickers: Vec<Vec<usize>> = Vec::new();
    let mut piece_layers: Vec<Vec<usize>> = Vec::new();
    for (id, signature) in signatures.iter().enumerate() {
        let piece = *piece_of_signature
            .entry(signature.clone())
            .or_insert_with(|| {
                piece_stickers.push(Vec::new());
                piece_layers.push(signature.clone());
                piece_stickers.len() - 1
            });
        piece_stickers[piece].push(id);
        stickers[id].piece = piece;
    }
    for list in &mut piece_stickers {
        order_stickers(list, &stickers)?;
    }

    // Layer moves on stickers. A spin only means something for a piece with one sticker; the
    // odd shapes of a piece's several stickers (a kite, a trapezoid) have no spin, and their first
    // vertices need not correspond. A lone sticker's first vertex is chosen by its shape
    // ([`frame_vertex`]), so the spin of one that cannot turn onto itself always comes out 0.
    let alone: Vec<bool> = stickers
        .iter()
        .map(|s| piece_stickers[s.piece].len() == 1)
        .collect();
    let mut sticker_moves = Vec::new();
    for (axis_id, axis) in axes.iter().enumerate() {
        for layer in 0..axis.layer_count() {
            let (perm, spins) = sticker_move(axis, axis_id, layer, &stickers, &signatures, &alone)?;
            sticker_moves.push((axis_id, layer, perm, spins));
        }
    }

    let orbit_of_piece = find_orbits(&piece_stickers, &stickers, &sticker_moves);
    let orbit_count = orbit_of_piece.iter().max().map_or(0, |&o| o + 1);
    let mut orbits: Vec<Orbit> = (0..orbit_count)
        .map(|_| Orbit {
            pieces: Vec::new(),
            stickers_per_piece: 0,
            orientations: 1,
        })
        .collect();
    let mut pieces: Vec<Piece> = Vec::with_capacity(piece_stickers.len());
    for (id, list) in piece_stickers.into_iter().enumerate() {
        let orbit = orbit_of_piece[id];
        let index_in_orbit = orbits[orbit].pieces.len();
        orbits[orbit].pieces.push(id);
        if orbits[orbit].stickers_per_piece == 0 {
            orbits[orbit].stickers_per_piece = list.len();
        } else if orbits[orbit].stickers_per_piece != list.len() {
            return error("an orbit holds pieces with different numbers of stickers");
        }
        let cell = piece_cell(definition, &axes, &piece_layers[id], &list, &stickers)?;
        pieces.push(Piece {
            stickers: list,
            layers: piece_layers[id].clone(),
            orbit,
            index_in_orbit,
            cell,
        });
    }

    align_frames(&mut stickers, &pieces, &orbits, &mut sticker_moves);

    // Spin orders of one-sticker orbits: the subgroup of Z_60 the spins generate.
    let mut spin_gcd = vec![SPIN_UNITS; orbits.len()];
    for (_, _, _, spins) in &sticker_moves {
        for (sticker, &spin) in spins.iter().enumerate() {
            let orbit = pieces[stickers[sticker].piece].orbit;
            if orbits[orbit].stickers_per_piece == 1 {
                spin_gcd[orbit] = gcd(spin_gcd[orbit], u32::from(spin));
            }
        }
    }
    for (orbit, info) in orbits.iter_mut().enumerate() {
        info.orientations = if info.stickers_per_piece == 1 {
            SPIN_UNITS / spin_gcd[orbit]
        } else {
            info.stickers_per_piece as u32
        };
    }

    let mut moves = Vec::with_capacity(sticker_moves.len());
    for (axis, layer, perm, spins) in sticker_moves {
        let transforms = orbit_transforms(&perm, &spins, &pieces, &orbits, &stickers, &spin_gcd)?;
        let order = u64::from(axes[axis].order);
        if order % perm.order() != 0 {
            return error(format!(
                "a turn of layer {layer} of axis {} does not have order {order}",
                axes[axis].name
            ));
        }
        let touched_orbits = (0..transforms.len())
            .filter(|&o| !transforms[o].is_identity())
            .collect();
        moves.push(LayerMove {
            axis,
            layer,
            stickers: perm,
            spins,
            orbits: transforms,
            touched_orbits,
        });
    }

    let reference_piece = reference_piece(&pieces, &orbits)?;
    let mut puzzle = CompiledPuzzle {
        name: definition.name.clone(),
        faces,
        stickers,
        pieces,
        orbits,
        axes,
        moves,
        rotations: Vec::new(),
        reference_piece,
        notation: definition.notation.clone(),
        scramble_length: definition.scramble_length,
        scramble_blocks: definition.scramble_blocks,
        jamming: None,
    };
    puzzle.rotations = whole_rotations(&puzzle);
    Ok(puzzle)
}

/// The most cells a jamming puzzle may have: every combination of layers is looked at
/// once, so this bounds the work as well as the size.
const MAX_JAMMING_CELLS: usize = 20_000;

/// A cell as the planes that bound it, each tagged with the solid's face it lies on, if any.
type CellPlanes = Vec<(Plane, Option<usize>)>;

/// Compiles a puzzle whose turns can jam ([`PuzzleDefinition::jamming`]).
///
/// Every cell of the cut solid becomes a piece, those inside without stickers: the inside of a
/// 3×3×5 is solid, and once layers turn out of line, a piece inside can lie across a cut and
/// block a turn, or come to the surface and show its plastic. A [region](crate::definition::Region)
/// replaces the cells it is made of by its own pieces. A piece's stickers are its cell's faces on
/// the solid's surface. No layer moves are made, since a turn moves whatever pieces lie in its
/// layers at the time; [`Jamming`] holds what deciding that takes.
fn compile_jamming(definition: &PuzzleDefinition) -> Result<CompiledPuzzle, CompileError> {
    let axes = compile_axes(definition)?;
    let mut faces: Vec<Face> = definition
        .faces
        .iter()
        .map(|f| Face {
            name: f.name.clone(),
            colour: f.colour.clone(),
            normal: f.plane.normal,
        })
        .collect();
    // Each paint is a face of its own on its face's plane, after the solid's faces.
    for paint in &definition.paints {
        let Some(on) = definition.faces.get(paint.face) else {
            return error(format!("paint {}: no face {}", paint.name, paint.face));
        };
        faces.push(Face {
            name: paint.name.clone(),
            colour: paint.colour.clone(),
            normal: on.plane.normal,
        });
    }
    let mut painted = vec![false; definition.paints.len()];
    // The face a sticker on `face` centred at `centroid` takes: the first paint on that face
    // holding the centre, else the face itself.
    let mut paint_of = |face: usize, centroid: Vec3| {
        let paint = definition.paints.iter().position(|p| {
            p.face == face
                && p.within
                    .iter()
                    .all(|b| b.signed_distance(centroid) < -POINT_TOLERANCE)
        });
        paint.map_or(face, |p| {
            painted[p] = true;
            definition.faces.len() + p
        })
    };
    face_polygons(definition)?;
    let solid: CellPlanes = definition
        .faces
        .iter()
        .enumerate()
        .map(|(face, f)| (f.plane, Some(face)))
        .collect();
    // Layers off the grid when solved: their cells are cut from the solid turned back onto the
    // grid, the inverse of the layer's solved turn (a positive step is clockwise from the tip).
    let offsets = &definition.offsets;
    if let Some(first) = offsets.first() {
        if offsets.iter().any(|o| o.axis != first.axis) {
            return error("layers off the grid lie on one axis");
        }
        let Some(axis) = axes.get(first.axis) else {
            return error(format!(
                "no axis {} to turn layers off the grid",
                first.axis
            ));
        };
        if offsets.iter().any(|o| o.layer >= axis.layer_count()) {
            return error(format!(
                "axis {} has no such layer to turn off the grid",
                axis.name
            ));
        }
        if !definition.regions.is_empty() {
            return error("layers off the grid and regions do not go together");
        }
    }
    let solid_of = |layers: &[usize]| -> CellPlanes {
        let Some(offset) = offsets.iter().find(|o| layers[o.axis] == o.layer) else {
            return solid.clone();
        };
        let axis = &axes[offset.axis];
        let back = Rotation::about(
            axis.direction,
            TAU * f64::from(offset.steps) / f64::from(axis.order),
        );
        solid
            .iter()
            .map(|&(plane, face)| (Plane::new(back.apply(plane.normal), plane.offset), face))
            .collect()
    };
    let count: usize = axes.iter().map(Axis::layer_count).product();
    if count > MAX_JAMMING_CELLS {
        return error(format!(
            "a jamming puzzle has at most {MAX_JAMMING_CELLS} cells, not {count}"
        ));
    }
    let inside = |vertices: &[Vec3], region: &crate::definition::Region| {
        vertices.iter().all(|&v| {
            region
                .bounds
                .iter()
                .all(|b| b.signed_distance(v) <= POINT_TOLERANCE)
        })
    };
    let regions = &definition.regions;
    let mut used = vec![false; regions.len()];
    let mut cells: Vec<(Vec<usize>, CellPlanes)> = Vec::new();
    for index in 0..count {
        let mut rest = index;
        let layers: Vec<usize> = axes
            .iter()
            .map(|a| {
                let layer = rest % a.layer_count();
                rest /= a.layer_count();
                layer
            })
            .collect();
        let mut planes = solid_of(&layers);
        for (axis, &layer) in axes.iter().zip(&layers) {
            planes.extend(slab_planes(axis, layer).map(|p| (p, None)));
        }
        let vertices = cell_vertices(&planes);
        if vertices.is_empty() {
            continue;
        }
        if let Some(r) = regions.iter().position(|r| inside(&vertices, r)) {
            used[r] = true;
            continue;
        }
        let centre = mean(&vertices);
        if regions.iter().any(|r| {
            r.bounds
                .iter()
                .all(|b| b.signed_distance(centre) < -POINT_TOLERANCE)
        }) {
            return error("a region must be made of whole cells of the turning cuts");
        }
        cells.push((layers, planes));
    }
    for (r, region) in regions.iter().enumerate() {
        if !used[r] {
            return error(format!("region {r} holds no whole cell"));
        }
        let mut whole = solid.clone();
        whole.extend(region.bounds.iter().map(|&b| (b, None)));
        let mut parts = vec![whole];
        for cut in &region.cuts {
            let mut next = Vec::with_capacity(parts.len() * 2);
            for part in parts {
                let vertices = cell_vertices(&part);
                let above = vertices
                    .iter()
                    .any(|&v| cut.signed_distance(v) > POINT_TOLERANCE);
                let below = vertices
                    .iter()
                    .any(|&v| cut.signed_distance(v) < -POINT_TOLERANCE);
                if above && below {
                    let mut lower = part.clone();
                    lower.push((*cut, None));
                    let mut upper = part;
                    upper.push((Plane::new(-cut.normal, -cut.offset), None));
                    next.push(lower);
                    next.push(upper);
                } else {
                    next.push(part);
                }
            }
            parts = next;
        }
        for part in parts {
            let vertices = cell_vertices(&part);
            if vertices.is_empty() {
                continue;
            }
            let centre = mean(&vertices);
            let layers = axes.iter().map(|a| layer_at(a, centre)).collect();
            cells.push((layers, part));
        }
    }

    let mut stickers = Vec::new();
    let mut pieces: Vec<Piece> = Vec::with_capacity(cells.len());
    for (layers, planes) in cells {
        let id = pieces.len();
        let mut cell = Vec::new();
        let mut list = Vec::new();
        for (plane, polygon, face) in cell_polygons(&planes) {
            let sticker = face.map(|face| {
                let centroid = polygon.centroid();
                // The plane's own normal: the face's, unless the layer is off the grid when
                // solved and its cells were cut from the solid turned back.
                let first = frame_vertex(&polygon, plane.normal);
                let tangent = (polygon.vertices[first] - centroid).normalized();
                stickers.push(Sticker {
                    face: paint_of(face, centroid),
                    piece: id,
                    polygon: polygon.clone(),
                    centroid,
                    normal: plane.normal,
                    tangent,
                });
                list.push(stickers.len() - 1);
                stickers.len() - 1
            });
            cell.push(CellFace {
                plane,
                polygon,
                sticker,
            });
        }
        order_stickers(&mut list, &stickers)?;
        pieces.push(Piece {
            stickers: list,
            layers,
            orbit: 0,
            index_in_orbit: id,
            cell,
        });
    }

    if let Some(p) = painted.iter().position(|&used| !used) {
        return error(format!(
            "paint {} covers no sticker",
            definition.paints[p].name
        ));
    }
    let bandages = fused_pieces(&definition.bandages, &pieces)?;
    let jamming = Jamming::new(
        &axes,
        &pieces,
        &stickers,
        &faces,
        bandages,
        definition.bare_faces,
        &offsets
            .iter()
            .map(|o| (o.axis, o.layer, o.steps))
            .collect::<Vec<_>>(),
    )?;
    Ok(CompiledPuzzle {
        name: definition.name.clone(),
        rotations: vec![Permutation::identity(stickers.len())],
        faces,
        stickers,
        pieces,
        orbits: Vec::new(),
        axes,
        moves: Vec::new(),
        reference_piece: 0,
        notation: definition.notation.clone(),
        scramble_length: definition.scramble_length,
        scramble_blocks: definition.scramble_blocks,
        jamming: Some(jamming),
    })
}

/// The pieces of each fused group, found by the points that name them: each point must lie
/// inside exactly one piece's cell, each group must hold two pieces or more, and no piece may be
/// fused twice.
fn fused_pieces(groups: &[Vec<Vec3>], pieces: &[Piece]) -> Result<Vec<Vec<usize>>, CompileError> {
    let mut fused = vec![false; pieces.len()];
    let mut out = Vec::with_capacity(groups.len());
    for (g, group) in groups.iter().enumerate() {
        let mut members = Vec::with_capacity(group.len());
        for &point in group {
            let mut holding = pieces.iter().enumerate().filter(|(_, piece)| {
                piece
                    .cell
                    .iter()
                    .all(|f| f.plane.signed_distance(point) < -POINT_TOLERANCE)
            });
            let (Some((id, _)), None) = (holding.next(), holding.next()) else {
                return error(format!(
                    "bandage {g}: a point lies inside no piece, or on a cut"
                ));
            };
            if fused[id] {
                return error(format!("bandage {g}: piece {id} is fused twice"));
            }
            fused[id] = true;
            members.push(id);
        }
        if members.len() < 2 {
            return error(format!("bandage {g} fuses fewer than two pieces"));
        }
        out.push(members);
    }
    Ok(out)
}

/// Each bounding plane's face of a cell: a big square in the plane clipped by all the others.
/// Planes that do not touch the cell are left out.
fn cell_polygons(planes: &[(Plane, Option<usize>)]) -> Vec<(Plane, Polygon, Option<usize>)> {
    let mut out = Vec::new();
    for (i, &(plane, face)) in planes.iter().enumerate() {
        let mut polygon = Polygon::square_in(&plane, FACE_SEED_HALF_SIZE);
        for (j, (other, _)) in planes.iter().enumerate() {
            if i != j {
                polygon = polygon.clip(other);
            }
        }
        if !polygon.is_empty() {
            out.push((plane, polygon.deduplicated(), face));
        }
    }
    out
}

/// A cell's vertices, each once; none when the planes leave no solid.
fn cell_vertices(planes: &[(Plane, Option<usize>)]) -> Vec<Vec3> {
    let polygons = cell_polygons(planes);
    if polygons.len() < 4 {
        return Vec::new();
    }
    let mut vertices: Vec<Vec3> = Vec::new();
    for (_, polygon, _) in &polygons {
        for &v in &polygon.vertices {
            if !vertices.iter().any(|w| w.close_to(v)) {
                vertices.push(v);
            }
        }
    }
    vertices
}

/// The centroid of a set of points, such as a polygon's corners.
fn mean(points: &[Vec3]) -> Vec3 {
    points.iter().fold(Vec3::default(), |acc, &p| acc + p) * (1.0 / points.len() as f64)
}

/// The layer of `axis` that holds `point`.
fn layer_at(axis: &Axis, point: Vec3) -> usize {
    let along = point.dot(axis.direction);
    axis.cuts.iter().take_while(|&&c| along < c).count()
}

/// Checks and normalises the definition's axes: an order that divides [`SPIN_UNITS`], a
/// direction that is not zero, and cuts sorted from the top down with no two in one place.
fn compile_axes(definition: &PuzzleDefinition) -> Result<Vec<Axis>, CompileError> {
    let mut axes = Vec::with_capacity(definition.axes.len());
    for axis in &definition.axes {
        // Spins are measured in whole units only on a puzzle whose turns are permutations; a
        // jamming puzzle's pieces carry poses instead, so any order a pose table holds will do
        // (a ghost puzzle's free axis turns by tenths of a quarter).
        if axis.order < 2 || (!definition.jamming && SPIN_UNITS % axis.order != 0) {
            return error(format!(
                "axis {} has order {}; supported orders divide {SPIN_UNITS}",
                axis.name, axis.order
            ));
        }
        if axis.direction.length() < POINT_TOLERANCE {
            return error(format!("axis {} has no direction", axis.name));
        }
        let mut cuts = axis.cuts.clone();
        cuts.sort_by(|a, b| b.total_cmp(a));
        if cuts.windows(2).any(|w| w[0] - w[1] < POINT_TOLERANCE) {
            return error(format!("axis {} has two cuts in one place", axis.name));
        }
        axes.push(Axis {
            name: axis.name.clone(),
            direction: axis.direction.normalized(),
            order: axis.order,
            cuts,
        });
    }
    Ok(axes)
}

/// Each face's polygon: a big square in its plane clipped by every other face.
fn face_polygons(definition: &PuzzleDefinition) -> Result<Vec<Polygon>, CompileError> {
    let mut polygons = Vec::with_capacity(definition.faces.len());
    for (i, face) in definition.faces.iter().enumerate() {
        let mut polygon = Polygon::square_in(&face.plane, FACE_SEED_HALF_SIZE);
        for (j, other) in definition.faces.iter().enumerate() {
            if i != j {
                polygon = polygon.clip(&other.plane);
            }
        }
        if polygon.is_empty() {
            return error(format!("face {} is not part of the solid", face.name));
        }
        polygons.push(polygon.deduplicated());
    }
    Ok(polygons)
}

/// The planes that bound the slab of `layer` on `axis`: below the cut above it and above the cut
/// below it. The outer layers have only one; the solid's faces close them.
fn slab_planes(axis: &Axis, layer: usize) -> impl Iterator<Item = Plane> {
    let above = (layer > 0).then(|| Plane {
        normal: axis.direction,
        offset: axis.cuts[layer - 1],
    });
    let below = (layer < axis.cuts.len()).then(|| Plane {
        normal: -axis.direction,
        offset: -axis.cuts[layer],
    });
    above.into_iter().chain(below)
}

/// A piece's cell: the solid intersected with its slab on every axis. Each bounding plane's face
/// is a big square clipped by all the other planes, as for the solid itself; planes that do not
/// touch the cell leave nothing and are dropped. A face on one of the solid's faces is the piece's
/// sticker there.
fn piece_cell(
    definition: &PuzzleDefinition,
    axes: &[Axis],
    layers: &[usize],
    piece_stickers: &[usize],
    stickers: &[Sticker],
) -> Result<Vec<CellFace>, CompileError> {
    let cell = cell_faces(definition, axes, layers, piece_stickers, stickers)?;
    if cell.len() < 4 {
        return error("a piece's cell is not a solid");
    }
    Ok(cell)
}

/// The faces of the cell at `layers`, as [`piece_cell`] describes; fewer than four when the
/// layers do not meet inside the solid.
fn cell_faces(
    definition: &PuzzleDefinition,
    axes: &[Axis],
    layers: &[usize],
    piece_stickers: &[usize],
    stickers: &[Sticker],
) -> Result<Vec<CellFace>, CompileError> {
    let mut planes: CellPlanes = definition
        .faces
        .iter()
        .enumerate()
        .map(|(face, f)| (f.plane, Some(face)))
        .collect();
    for (axis, &layer) in axes.iter().zip(layers) {
        planes.extend(slab_planes(axis, layer).map(|p| (p, None)));
    }
    let mut cell = Vec::new();
    for (plane, polygon, face) in cell_polygons(&planes) {
        let sticker = match face {
            None => None,
            Some(face) => Some(
                piece_stickers
                    .iter()
                    .copied()
                    .find(|&s| stickers[s].face == face)
                    .ok_or_else(|| {
                        CompileError(format!(
                            "a piece touches face {} but has no sticker there",
                            definition.faces[face].name
                        ))
                    })?,
            ),
        };
        cell.push(CellFace {
            plane,
            polygon,
            sticker,
        });
    }
    Ok(cell)
}

/// Cuts `polygon` into the slabs of `axes[axis..]`, calling `found` with each non-empty part and
/// its layer on every axis.
fn cut_face(
    polygon: &Polygon,
    axes: &[Axis],
    axis: usize,
    signature: &mut Vec<usize>,
    found: &mut impl FnMut(&Polygon, &[usize]),
) {
    if axis == axes.len() {
        found(polygon, signature);
        return;
    }
    let a = &axes[axis];
    for layer in 0..a.layer_count() {
        let part = slab_planes(a, layer).fold(polygon.clone(), |part, plane| part.clip(&plane));
        if part.is_empty() {
            continue;
        }
        signature.push(layer);
        cut_face(&part, axes, axis + 1, signature, found);
        signature.pop();
    }
}

/// Puts a piece's stickers in counter-clockwise order around the piece's outward direction,
/// starting with the one on the lowest-numbered face. A rotation keeps that cyclic order, so a
/// turn shifts the list, and the shift is the orientation change.
fn order_stickers(list: &mut [usize], stickers: &[Sticker]) -> Result<(), CompileError> {
    if list.len() >= 3 {
        let outward = list
            .iter()
            .fold(Vec3::default(), |acc, &s| acc + stickers[s].normal);
        if outward.length() < POINT_TOLERANCE {
            return error(
                "a piece's stickers face in opposite directions; its orientation is not cyclic",
            );
        }
        let outward = outward.normalized();
        let u = outward.any_perpendicular();
        let v = outward.cross(u);
        let angle = |s: usize| {
            let n = stickers[s].normal;
            n.dot(v).atan2(n.dot(u))
        };
        list.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
    }
    let first = (0..list.len())
        .min_by_key(|&i| (stickers[list[i]].face, list[i]))
        .unwrap_or(0);
    list.rotate_left(first);
    Ok(())
}

/// The vertex a sticker's spin is measured from: the one where its outline, read around from
/// there, comes first (side lengths and corner angles, compared with a tolerance), the lowest
/// index on a tie.
///
/// The choice depends on the shape alone, so congruent stickers get corresponding vertices, and
/// a turn that carries one onto another spins it by a symmetry of the shape: by nothing for a
/// shape without turn symmetry (a Gigaminx's kite- and parallelogram-shaped centres), by a whole
/// step of the polygon for a regular one. Regular polygons tie everywhere, so they keep vertex 0.
fn frame_vertex(polygon: &Polygon, normal: Vec3) -> usize {
    let v = &polygon.vertices;
    let n = v.len();
    // Side length from each vertex to the next, and the turn of the outline at each vertex.
    let reading: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let side = v[(i + 1) % n] - v[i];
            let before = v[i] - v[(i + n - 1) % n];
            (side.length(), signed_angle(before, side, normal))
        })
        .collect();
    let tolerance = 1e-7;
    let compare = |a: usize, b: usize| {
        for k in 0..n {
            let (x, y) = (reading[(a + k) % n], reading[(b + k) % n]);
            for (p, q) in [(x.0, y.0), (x.1, y.1)] {
                if (p - q).abs() > tolerance {
                    return p.total_cmp(&q);
                }
            }
        }
        std::cmp::Ordering::Equal
    };
    (1..n).fold(0, |best, i| if compare(i, best).is_lt() { i } else { best })
}

/// Turns the frames of one-sticker pieces so that a spin counts only what a piece can come back
/// to its place with.
///
/// Spins are measured against each sticker's own frame, and the frames of two places are only
/// comparable up to the shape's symmetry (a parallelogram's two sharp corners look the same). So,
/// per orbit, the places are walked from its first piece along the moves, and each newly reached
/// place has its frame turned so that the move reaching it spins nothing. The spins left over
/// are the ones a piece carries round a loop back to where it started: a cube's centre turned in
/// place, but nothing for a Gigaminx's centres, which never return turned. This changes no
/// group, only how its twists are written.
fn align_frames(
    stickers: &mut [Sticker],
    pieces: &[Piece],
    orbits: &[Orbit],
    moves: &mut [(usize, usize, Permutation, Vec<u8>)],
) {
    let units = SPIN_UNITS as i64;
    // The turn of each lone sticker's frame, in spin units.
    let mut frame: Vec<Option<i64>> = vec![None; stickers.len()];
    for orbit in orbits.iter().filter(|o| o.stickers_per_piece == 1) {
        let root = pieces[orbit.pieces[0]].stickers[0];
        frame[root] = Some(0);
        let mut queue = std::collections::VecDeque::from([root]);
        while let Some(s) = queue.pop_front() {
            let here = frame[s].expect("queued stickers have a frame");
            for (_, _, perm, spins) in moves.iter() {
                let t = perm.images()[s] as usize;
                if frame[t].is_none() {
                    frame[t] = Some((here + i64::from(spins[s])).rem_euclid(units));
                    queue.push_back(t);
                }
            }
        }
    }
    for (_, _, perm, spins) in moves.iter_mut() {
        for (s, spin) in spins.iter_mut().enumerate() {
            if let Some(from) = frame[s] {
                let to = frame[perm.images()[s] as usize].expect("an orbit is closed");
                *spin = (i64::from(*spin) + from - to).rem_euclid(units) as u8;
            }
        }
    }
    for (sticker, turn) in stickers.iter_mut().zip(&frame) {
        if let Some(turn) = turn.filter(|&t| t != 0) {
            let angle = TAU * turn as f64 / f64::from(SPIN_UNITS);
            sticker.tangent = Rotation::about(sticker.normal, angle).apply(sticker.tangent);
        }
    }
}

/// One step of one layer as a sticker permutation, with each sticker's spin.
fn sticker_move(
    axis: &Axis,
    axis_id: usize,
    layer: usize,
    stickers: &[Sticker],
    signatures: &[Vec<usize>],
    alone: &[bool],
) -> Result<(Permutation, Vec<u8>), CompileError> {
    let rotation = Rotation::about(axis.direction, -TAU / f64::from(axis.order));
    let in_layer: Vec<usize> = (0..stickers.len())
        .filter(|&s| signatures[s][axis_id] == layer)
        .collect();
    let mut images: Vec<u32> = (0..stickers.len() as u32).collect();
    let mut spins = vec![0u8; stickers.len()];
    for &s in &in_layer {
        let centroid = rotation.apply(stickers[s].centroid);
        let normal = rotation.apply(stickers[s].normal);
        let Some(&target) = in_layer.iter().find(|&&t| {
            stickers[t].centroid.close_to(centroid) && stickers[t].normal.close_to(normal)
        }) else {
            return error(format!(
                "turning layer {layer} of axis {} moves a sticker to where there is none: \
                 the turn is not a symmetry of the cut solid",
                axis.name
            ));
        };
        images[s] = target as u32;
        if !alone[s] {
            continue;
        }
        let turned = rotation.apply(stickers[s].tangent);
        let angle = signed_angle(stickers[target].tangent, turned, stickers[target].normal);
        let units = angle / TAU * f64::from(SPIN_UNITS);
        let rounded = units.round();
        if (units - rounded).abs() > 1e-6 {
            return error(format!(
                "a turn of axis {} spins a sticker by a fraction of a unit",
                axis.name
            ));
        }
        spins[s] = rounded.rem_euclid(f64::from(SPIN_UNITS)) as u8;
    }
    let perm = Permutation::from_images(images).map_err(|e| {
        CompileError(format!(
            "turning layer {layer} of axis {} sends two stickers to one place ({e})",
            axis.name
        ))
    })?;
    Ok((perm, spins))
}

/// Groups pieces into orbits: union-find over "a layer move takes this piece there".
fn find_orbits(
    piece_stickers: &[Vec<usize>],
    stickers: &[Sticker],
    moves: &[(usize, usize, Permutation, Vec<u8>)],
) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..piece_stickers.len()).collect();
    /// Union–find lookup with path halving: the representative of piece `x`'s orbit.
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for (_, _, perm, _) in moves {
        for (piece, list) in piece_stickers.iter().enumerate() {
            let target = stickers[perm.images()[list[0]] as usize].piece;
            let (a, b) = (root(&mut parent, piece), root(&mut parent, target));
            if a != b {
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    // Number orbits in order of their lowest piece.
    let mut number: HashMap<usize, usize> = HashMap::new();
    (0..piece_stickers.len())
        .map(|piece| {
            let r = root(&mut parent, piece);
            let next = number.len();
            *number.entry(r).or_insert(next)
        })
        .collect()
}

/// A sticker move restated per orbit, as position targets and orientation twists.
fn orbit_transforms(
    perm: &Permutation,
    spins: &[u8],
    pieces: &[Piece],
    orbits: &[Orbit],
    stickers: &[Sticker],
    spin_gcd: &[u32],
) -> Result<Vec<OrbitTransform>, CompileError> {
    let mut transforms = Vec::with_capacity(orbits.len());
    for (orbit_id, orbit) in orbits.iter().enumerate() {
        let mut targets = Vec::with_capacity(orbit.pieces.len());
        let mut twists = Vec::with_capacity(orbit.pieces.len());
        for &piece in &orbit.pieces {
            let list = &pieces[piece].stickers;
            let first_image = perm.images()[list[0]] as usize;
            let target = stickers[first_image].piece;
            let target_list = &pieces[target].stickers;
            let shift = target_list
                .iter()
                .position(|&s| s == first_image)
                .expect("a sticker belongs to its piece");
            let len = list.len();
            for (i, &s) in list.iter().enumerate() {
                if perm.images()[s] as usize != target_list[(i + shift) % len] {
                    return error("a turn breaks a piece apart or mirrors it");
                }
            }
            let twist = if len == 1 {
                u32::from(spins[list[0]]) / spin_gcd[orbit_id]
            } else {
                shift as u32
            };
            targets.push(pieces[target].index_in_orbit as u32);
            twists.push(twist as u8);
        }
        transforms.push(OrbitTransform::new(targets, twists));
    }
    Ok(transforms)
}

/// The first piece with the most stickers and more than one orientation: on a cube, a corner.
fn reference_piece(pieces: &[Piece], orbits: &[Orbit]) -> Result<usize, CompileError> {
    let most = pieces.iter().map(|p| p.stickers.len()).max().unwrap_or(0);
    pieces
        .iter()
        .position(|p| p.stickers.len() == most && orbits[p.orbit].orientations > 1)
        .or_else(|| (!pieces.is_empty()).then_some(0))
        .ok_or_else(|| CompileError("the puzzle has no pieces".into()))
}

/// The group of whole-puzzle rotations, as sticker permutations: the closure of turning every
/// layer of each axis at once. The identity comes first.
fn whole_rotations(puzzle: &CompiledPuzzle) -> Vec<Permutation> {
    let n = puzzle.stickers.len();
    let generators: Vec<Permutation> = (0..puzzle.axes.len())
        .map(|axis| {
            (0..puzzle.axes[axis].layer_count()).fold(Permutation::identity(n), |acc, layer| {
                acc.then(&puzzle.layer_move(axis, layer).stickers)
            })
        })
        .collect();
    let identity = Permutation::identity(n);
    let mut seen: HashSet<Permutation> = HashSet::from([identity.clone()]);
    let mut all = vec![identity];
    let mut next = 0;
    while next < all.len() {
        let element = all[next].clone();
        next += 1;
        for g in &generators {
            let child = element.then(g);
            if seen.insert(child.clone()) {
                all.push(child);
            }
        }
    }
    all
}

/// Greatest common divisor, by Euclid's algorithm; used to find the spin steps an orbit can show.
fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube::cube;

    /// The compiled `n`×`n`×`n` cube.
    fn compiled(n: u32) -> CompiledPuzzle {
        compile(&cube(n).unwrap()).unwrap()
    }

    #[test]
    fn a_cube_has_the_right_number_of_everything() {
        for n in 2..=6u32 {
            let p = compiled(n);
            let n = n as usize;
            assert_eq!(p.stickers.len(), 6 * n * n, "stickers of {n}");
            // Pieces on the surface: all cells minus the hidden interior.
            assert_eq!(p.pieces.len(), n.pow(3) - (n - 2).pow(3), "pieces of {n}");
            assert_eq!(p.moves.len(), 3 * n);
            assert_eq!(p.rotations.len(), 24);
            assert_eq!(p.pieces[p.reference_piece].stickers.len(), 3);
        }
    }

    #[test]
    fn a_3x3_has_corners_edges_and_fixed_centres() {
        let p = compiled(3);
        let mut shapes: Vec<(usize, usize, u32)> = p
            .orbits
            .iter()
            .map(|o| (o.pieces.len(), o.stickers_per_piece, o.orientations))
            .collect();
        shapes.sort();
        // Slice moves are layer moves too, so the six centres form one orbit; each has a
        // quarter-turn spin.
        assert_eq!(shapes, vec![(6, 1, 4), (8, 3, 3), (12, 2, 2)]);
    }

    #[test]
    fn big_cubes_have_the_known_orbits() {
        // An odd n has one corner orbit, the middle edges plus (n-3)/2 wing orbits, and
        // (n-1)(n-3)/4 centre orbits of 24 besides the six fixed centres. For n = 7: 1, 3, 6.
        let p = compiled(7);
        let corners = p
            .orbits
            .iter()
            .filter(|o| o.stickers_per_piece == 3)
            .count();
        let edges = p
            .orbits
            .iter()
            .filter(|o| o.stickers_per_piece == 2)
            .count();
        let centres_24 = p
            .orbits
            .iter()
            .filter(|o| o.stickers_per_piece == 1 && o.pieces.len() == 24)
            .count();
        assert_eq!((corners, edges, centres_24), (1, 3, 6));
    }

    #[test]
    fn every_cell_is_a_closed_box_whose_outer_faces_are_its_stickers() {
        for n in [2, 3, 5] {
            let p = compiled(n);
            let side = 2.0 / f64::from(n);
            for (id, piece) in p.pieces.iter().enumerate() {
                assert_eq!(piece.cell.len(), 6, "a cube's cells are boxes");
                // A closed surface has vector areas that sum to nothing.
                let total = piece
                    .cell
                    .iter()
                    .fold(Vec3::default(), |acc, f| acc + f.polygon.vector_area());
                assert!(total.length() < 1e-9, "cell of piece {id} is open");
                for face in &piece.cell {
                    assert!((face.polygon.area() - side * side).abs() < 1e-9);
                    let outward = face.polygon.vector_area().normalized();
                    assert!(outward.close_to(face.plane.normal), "faces wind outwards");
                }
                let mut on_surface: Vec<usize> =
                    piece.cell.iter().filter_map(|f| f.sticker).collect();
                on_surface.sort_unstable();
                let mut own = piece.stickers.clone();
                own.sort_unstable();
                assert_eq!(on_surface, own, "piece {id}");
                for face in piece.cell.iter().filter(|f| f.sticker.is_some()) {
                    let sticker = &p.stickers[face.sticker.unwrap()];
                    assert!(face.polygon.centroid().close_to(sticker.centroid));
                }
            }
        }
    }

    #[test]
    fn every_layer_move_has_order_four() {
        let p = compiled(4);
        for m in &p.moves {
            assert_eq!(m.stickers.order(), 4);
        }
    }

    /// How many corners a move twists and how many edges it flips.
    fn twisted(p: &CompiledPuzzle, m: &LayerMove) -> (usize, usize) {
        let mut counts = (0, 0);
        for (orbit, t) in p.orbits.iter().zip(&m.orbits) {
            let changed = t.twists.iter().filter(|&&x| x != 0).count();
            match orbit.stickers_per_piece {
                3 => counts.0 += changed,
                2 => counts.1 += changed,
                _ => {}
            }
        }
        counts
    }

    #[test]
    fn orientation_follows_the_usual_convention() {
        let p = compiled(3);
        assert_eq!(twisted(&p, p.layer_move(0, 0)), (4, 0), "R");
        assert_eq!(twisted(&p, p.layer_move(1, 0)), (0, 0), "U");
        assert_eq!(twisted(&p, p.layer_move(2, 0)), (4, 4), "F");
    }

    #[test]
    fn a_face_turn_spins_its_centre_by_a_quarter() {
        let p = compiled(3);
        let r = p.layer_move(0, 0);
        let centres = p
            .orbits
            .iter()
            .position(|o| o.stickers_per_piece == 1)
            .unwrap();
        let t = &r.orbits[centres];
        // R moves no centre and spins exactly one (its own) by a quarter.
        assert!(t.targets.iter().enumerate().all(|(i, &x)| x as usize == i));
        let spun: Vec<u8> = t.twists.iter().copied().filter(|&x| x != 0).collect();
        assert!(spun == [1] || spun == [3], "{spun:?}");
    }
}
