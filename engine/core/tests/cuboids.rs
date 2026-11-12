//! The shape-shifting cuboids through the engine: shape, poses, blocked turns, the solved check
//! and scrambles.
//!
//! A jamming puzzle has no group order to check the compiler against. The oracle instead is
//! the cube: a cuboid with three equal sides never changes shape, so turned by the pose model it
//! must show exactly what the cube of that size, turned by its layer moves, shows, sticker for
//! sticker. The rest are properties that follow from the geometry by hand: which turns a quarter
//! turn of a 2×3×4's `R` blocks, that half turns and square faces never block, and that a whole
//! cuboid turned over still looks solved.

use std::collections::HashMap;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cube::cube;
use twistforge_core::cuboid::{CubeShaped, MAX_CUBOID_SIDE, MIN_CUBOID_SIDE, cube_shaped, cuboid};
use twistforge_core::geometry::Vec3;
use twistforge_core::jam::{self, PoseState};
use twistforge_core::notation::{self, Turn};
use twistforge_core::protocol::{JobEvent, run_job_json};
use twistforge_core::rng::Rng;
use twistforge_core::state::State;

/// The compiled shape-shifting `x`×`y`×`z` cuboid.
fn shifting(x: u32, y: u32, z: u32) -> CompiledPuzzle {
    compile(&cuboid(x, y, z).unwrap()).unwrap()
}

/// Parses moves that must be valid notation for `p`.
fn moves(p: &CompiledPuzzle, text: &str) -> Vec<notation::Move> {
    notation::parse(p, text).unwrap()
}

/// The state `text` reaches from solved, or the index of the first blocked move.
fn after(p: &CompiledPuzzle, text: &str) -> Result<PoseState, usize> {
    let mut state = PoseState::solved(p);
    jam::apply_moves(p, &mut state, &moves(p, text)).map_err(|(i, _)| i)?;
    Ok(state)
}

/// `m · v`: a pose's rotation matrix applied to a point, as the test's own check on the engine.
fn turned(m: &[[f64; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

/// A point rounded to a hashable key, so stickers can be matched by position.
fn key(v: Vec3) -> [i64; 3] {
    [v.x, v.y, v.z].map(|c| (c * 1e4).round() as i64)
}

#[test]
fn every_size_compiles_with_a_piece_per_cube() {
    for x in MIN_CUBOID_SIDE..=MAX_CUBOID_SIDE {
        for y in MIN_CUBOID_SIDE..=MAX_CUBOID_SIDE {
            for z in [MIN_CUBOID_SIDE, 3, 7, MAX_CUBOID_SIDE] {
                let p = shifting(x, y, z);
                assert_eq!(p.name, format!("{x}×{y}×{z}"));
                assert_eq!(p.pieces.len() as u32, x * y * z, "{}", p.name);
                assert_eq!(p.stickers.len() as u32, 2 * (x * y + y * z + z * x));
                let inside = p.pieces.iter().filter(|q| q.stickers.is_empty()).count();
                let core = (x - 2) * (y - 2) * (z - 2);
                assert_eq!(inside as u32, core, "{}", p.name);
                let s = p.jamming.as_ref().unwrap();
                assert_eq!(s.poses.len(), 24, "the rotations of a cube");
                assert!(p.moves.is_empty() && p.orbits.is_empty());
                assert_eq!(
                    p.axes
                        .iter()
                        .map(|a| a.layer_count() as u32)
                        .collect::<Vec<_>>(),
                    [x, y, z]
                );
            }
        }
    }
    assert!(cuboid(1, 3, 3).is_err() && cuboid(3, 11, 3).is_err());
}

#[test]
fn a_cuboid_with_equal_sides_shows_what_the_cube_shows() {
    let mut rng = Rng::new(7);
    for n in 2..=6 {
        let block = shifting(n, n, n);
        let solid = compile(&cube(n).unwrap()).unwrap();
        let poses = &block.jamming.as_ref().unwrap().poses;
        let appearance = Appearance::plain(&solid);
        let position_of: HashMap<[i64; 3], usize> = solid
            .stickers
            .iter()
            .enumerate()
            .map(|(i, s)| (key(s.centroid), i))
            .collect();
        for round in 0..20 {
            let sequence: Vec<_> = (0..30)
                .map(|_| {
                    let axis = rng.below(3);
                    let a = rng.below(n as usize);
                    let b = rng.below(n as usize);
                    Turn {
                        axis,
                        layers: a.min(b)..=a.max(b),
                        amount: 1 + rng.below(3) as u32,
                    }
                })
                .collect();
            let mut pose = PoseState::solved(&block);
            let mut state = State::solved(&solid);
            for turn in &sequence {
                pose.turn(&block, turn).expect("a cube never blocks");
                state.apply_turn(&solid, turn.axis, turn.layers.clone(), turn.amount);
            }
            let look = state.look(&solid, &appearance);
            for (piece, &g) in pose.poses.iter().enumerate() {
                for &s in &block.pieces[piece].stickers {
                    let at = turned(&poses[g as usize], block.stickers[s].centroid);
                    let position = position_of[&key(at)];
                    assert_eq!(
                        look.colours[position], block.stickers[s].face as u16,
                        "{n}×{n}×{n}, round {round}"
                    );
                }
            }
            let solved = twistforge_core::state::SolvedLooks::new(&solid, &appearance).is_solved(
                &state,
                &solid,
                &appearance,
            );
            assert_eq!(pose.is_solved(&block), solved, "{n}×{n}×{n}, round {round}");
        }
    }
}

#[test]
fn a_quarter_turn_of_a_two_by_three_layer_blocks_the_turns_across_it() {
    // x = 2, y = 3, z = 4: R turns a 3×4 layer, whose sides differ in parity, so it comes out half
    // a cube off the grid in y and z.
    let p = shifting(2, 3, 4);
    let r = after(&p, "R").unwrap();
    assert!(!r.is_solved(&p));
    for blocked in ["U", "D", "E", "F", "B", "S", "Uw", "Fw"] {
        assert_eq!(after(&p, &format!("R {blocked}")), Err(1), "R {blocked}");
    }
    for free in ["R", "R'", "R2", "L", "L'", "x", "y", "z2"] {
        assert!(after(&p, &format!("R {free}")).is_ok(), "R {free}");
    }
    assert!(after(&p, "R R'").unwrap().is_solved(&p));
    assert_eq!(after(&p, "R R'").unwrap(), PoseState::solved(&p));
}

#[test]
fn sides_of_one_parity_never_lie_across_a_cut() {
    // When every side is even (or every side odd), every piece's centre lies on one grid, which
    // every rotation about the centre keeps, and the cuts lie between its points: no piece ever
    // lies across a cut. A 2×2×4 turned by R stands its 2×4 layer up, and U still turns.
    let p = shifting(2, 2, 4);
    let state = after(&p, "R U R2 D2 L").unwrap();
    assert!(!state.is_solved(&p));
    let back = notation::invert(&p, &moves(&p, "R U R2 D2 L"));
    let mut undone = state.clone();
    jam::apply_moves(&p, &mut undone, &back).unwrap();
    assert_eq!(undone, PoseState::solved(&p));
    let mut rng = Rng::new(3);
    for (x, y, z) in [(2, 2, 4), (2, 4, 6), (3, 5, 3), (3, 5, 9)] {
        let p = shifting(x, y, z);
        let mut state = PoseState::solved(&p);
        for _ in 0..300 {
            let turn = random_turn(&p, &mut rng);
            state
                .turn_pieces(&p, &turn)
                .expect("one parity never lies across a cut");
            // It can still be refused for an inside face it would show; then nothing changes.
            let before = state.clone();
            if state.turn(&p, &turn).is_err() {
                assert_eq!(state, before);
            }
            assert!(state.holds_together(&p), "{}", p.name);
        }
    }
}

/// Any block of layers on any axis, by any amount.
fn random_turn(p: &CompiledPuzzle, rng: &mut Rng) -> Turn {
    let axis = rng.below(3);
    let n = p.axes[axis].layer_count();
    let (a, b) = (rng.below(n), rng.below(n));
    Turn {
        axis,
        layers: a.min(b)..=a.max(b),
        amount: 1 + rng.below(3) as u32,
    }
}

#[test]
fn no_turn_leaves_pieces_hanging_free() {
    // The owner's 2×2×6 scrambled to pieces floating in the air: a block that holds only part of
    // a layer's section swung round the centre and came to rest touching nothing. Such turns are
    // refused now, mostly for the inside faces they would show (a 2×2×6's long sides turn only
    // by halves), the rest for leaving pieces hanging.
    let mut rng = Rng::new(26);
    for (x, y, z) in [(2, 2, 6), (2, 2, 4), (2, 3, 4), (3, 3, 5), (2, 4, 10)] {
        let p = shifting(x, y, z);
        let mut state = PoseState::solved(&p);
        let mut refused = 0;
        for _ in 0..1000 {
            let turn = random_turn(&p, &mut rng);
            match state.turn(&p, &turn) {
                Ok(()) => assert!(state.holds_together(&p), "{}", p.name),
                Err(blocked) => refused += usize::from(blocked.why != jam::Why::Across),
            }
        }
        assert!(refused > 0, "{} refused nothing", p.name);
        for seed in 0..5 {
            let mut scrambled = PoseState::solved(&p);
            for m in jam::scramble(&p, seed, p.scramble_length) {
                scrambled
                    .turn(&p, &m.turn(&p))
                    .expect("scramble moves are possible");
                assert!(scrambled.holds_together(&p), "{}, seed {seed}", p.name);
            }
        }
    }
}

#[test]
fn half_turns_and_square_faces_never_block_and_keep_the_shape() {
    let mut rng = Rng::new(11);
    for (x, y, z) in [(2, 3, 4), (3, 3, 5), (2, 2, 7), (4, 5, 6), (3, 10, 3)] {
        let p = shifting(x, y, z);
        let mut state = PoseState::solved(&p);
        for _ in 0..200 {
            let axis = rng.below(3);
            let n = p.axes[axis].layer_count();
            let (a, b) = (rng.below(n), rng.below(n));
            let sides: Vec<u32> = [x, y, z]
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != axis)
                .map(|(_, &s)| s)
                .collect();
            let amount = if sides[0] == sides[1] {
                1 + rng.below(3) as u32
            } else {
                2
            };
            let turn = Turn {
                axis,
                layers: a.min(b)..=a.max(b),
                amount,
            };
            state.turn(&p, &turn).expect("a shape-keeping turn");
        }
        // Every piece where a cube of the block is: the outline is the cuboid's.
        let s = p.jamming.as_ref().unwrap();
        for (piece, &g) in state.poses.iter().enumerate() {
            for axis in 0..3 {
                let (low, high) = s.extent(piece, g, axis);
                assert!(
                    -1.0 - 1e-9 <= low && high <= 1.0 + 1e-9,
                    "{}: piece {piece} reaches {low}..{high}",
                    p.name
                );
            }
        }
    }
}

#[test]
fn the_whole_cuboid_turned_over_looks_solved() {
    let p = shifting(2, 3, 4);
    for text in ["x", "y", "z", "x2 y'", "R L'", "U D' E'"] {
        assert!(after(&p, text).unwrap().is_solved(&p), "{text}");
    }
    for text in ["R", "U", "R2", "E2", "R L"] {
        assert!(!after(&p, text).unwrap().is_solved(&p), "{text}");
    }
}

/// The pose whose matrix is `m`.
fn pose_of(p: &CompiledPuzzle, m: [[f64; 3]; 3]) -> u8 {
    let poses = &p.jamming.as_ref().unwrap().poses;
    poses
        .iter()
        .position(|q| {
            q.iter()
                .flatten()
                .zip(m.iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-9)
        })
        .unwrap() as u8
}

/// The piece whose home centre is nearest `at` (in the compiled puzzle's units).
fn piece_at(p: &CompiledPuzzle, at: Vec3) -> usize {
    let centre = |piece: usize| {
        let vertices: Vec<Vec3> = p.pieces[piece]
            .cell
            .iter()
            .flat_map(|f| f.polygon.vertices.iter().copied())
            .collect();
        let sum = vertices.iter().fold(Vec3::default(), |acc, &v| acc + v);
        sum * (1.0 / vertices.len() as f64)
    };
    (0..p.pieces.len())
        .min_by(|&a, &b| centre(a).distance(at).total_cmp(&centre(b).distance(at)))
        .unwrap()
}

#[test]
fn centres_turned_in_place_still_look_solved() {
    // A 3×3×5's F face is square (3×3). Its centre spun by a half turn about z, everything else
    // home, looks solved; a corner turned the same way does not.
    let p = shifting(3, 3, 5);
    let unit = 2.0 / 5.0;
    let half_turn_about_z = pose_of(&p, [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]);
    let centre = piece_at(&p, Vec3::new(0.0, 0.0, 2.0 * unit));
    assert_eq!(p.pieces[centre].stickers.len(), 1);
    let mut state = PoseState::solved(&p);
    state.poses[centre] = half_turn_about_z;
    assert!(state.is_solved(&p));
    // The same pose on the front-right-up corner carries it to the front-left-down corner.
    let corner = piece_at(&p, Vec3::new(unit, unit, 2.0 * unit));
    let mut state = PoseState::solved(&p);
    state.poses[corner] = half_turn_about_z;
    let other = piece_at(&p, Vec3::new(-unit, -unit, 2.0 * unit));
    state.poses[other] = half_turn_about_z;
    assert!(!state.is_solved(&p));
}

#[test]
fn a_layer_off_the_centre_turns_about_the_centre() {
    // After U on a 2×3×4 (a 2×4 layer stood on end, still on the grid), F holds only the lower
    // two rows: a 2×2 layer centred half a cube below the middle. Turned about the centre, it
    // would land half a cube to the side (or, by a half turn, a cube higher) and leave the rows
    // behind it showing their bare front faces: no amount turns it.
    let p = shifting(2, 3, 4);
    let state = after(&p, "U").unwrap();
    for amount in ["F", "F'", "F2"] {
        let m = &moves(&p, amount)[0];
        let blocked = state.clone().turn(&p, &m.turn(&p)).unwrap_err();
        assert_eq!(blocked.why, jam::Why::Inside, "U {amount}");
    }
}

#[test]
fn pieces_inside_never_come_to_the_surface() {
    // A 3×3×7's middle slice turned by a quarter would stand its 3×7 section 7 high: the two ends
    // of the hidden column of five inside would reach past the slices beside it, where nothing
    // covers them. Turned by a half, it stays as it is. So the quarter turn is refused, and no
    // scramble brings a hidden piece out.
    let p = shifting(3, 3, 7);
    let m = &moves(&p, "M")[0];
    let blocked = PoseState::solved(&p).turn(&p, &m.turn(&p)).unwrap_err();
    assert_eq!(blocked.why, jam::Why::Inside);
    let state = after(
        &p,
        &jam::scramble(&p, 3, p.scramble_length)
            .iter()
            .map(|m| m.format(&p))
            .collect::<Vec<_>>()
            .join(" "),
    )
    .unwrap();
    let s = p.jamming.as_ref().unwrap();
    let unit = 2.0 / 7.0;
    let centre_of = |piece: usize| {
        let reach: Vec<(f64, f64)> = (0..3)
            .map(|a| s.extent(piece, state.poses[piece], a))
            .collect();
        Vec3::new(
            (reach[0].0 + reach[0].1) / 2.0,
            (reach[1].0 + reach[1].1) / 2.0,
            (reach[2].0 + reach[2].1) / 2.0,
        )
    };
    let occupied: Vec<Vec3> = (0..p.pieces.len()).map(centre_of).collect();
    let exposed = (0..p.pieces.len())
        .filter(|&piece| p.pieces[piece].stickers.is_empty())
        .filter(|&piece| {
            let c = occupied[piece];
            [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ]
            .into_iter()
            .flat_map(|d| [d, -d])
            .any(|d| {
                let neighbour = c + d * unit;
                !occupied.iter().any(|&o| o.close_to(neighbour))
            })
        })
        .count();
    assert_eq!(exposed, 0);
}

#[test]
fn scrambles_are_reproducible_possible_and_unsolved() {
    for (x, y, z) in [(2, 3, 4), (2, 2, 4), (3, 3, 5), (5, 7, 2), (10, 10, 9)] {
        let p = shifting(x, y, z);
        let a = jam::scramble(&p, 42, p.scramble_length);
        assert_eq!(a, jam::scramble(&p, 42, p.scramble_length));
        // The drawn moves, and at most three quarters as many again that pull neighbours apart.
        let length = p.scramble_length as usize;
        assert!((length..=length * 7 / 4).contains(&a.len()), "{}", p.name);
        let mut state = PoseState::solved(&p);
        jam::apply_moves(&p, &mut state, &a).expect("every scramble move is possible");
        assert!(!state.is_solved(&p), "{}", p.name);
        // An axis comes twice in a row only where nothing else could turn.
        let (mut walk, mut repeats) = (PoseState::solved(&p), 0);
        for pair in a.windows(2) {
            walk.turn(&p, &pair[0].turn(&p)).unwrap();
            if pair[0].axis(&p) == pair[1].axis(&p) {
                repeats += 1;
                let other_axes_blocked =
                    (0..3).filter(|&axis| axis != pair[0].axis(&p)).all(|axis| {
                        let n = p.axes[axis].layer_count();
                        // Every block a scramble draws: up to half the layers, from either end.
                        let blocks = (1..=n / 2).flat_map(|d| [0..=d - 1, n - d..=n - 1]);
                        blocks.into_iter().all(|layers| {
                            walk.turn_pieces(
                                &p,
                                &Turn {
                                    axis,
                                    layers,
                                    amount: 1,
                                },
                            )
                            .is_err()
                        })
                    });
                assert!(
                    other_axes_blocked,
                    "{}: {}",
                    p.name,
                    notation::format(&p, pair)
                );
            }
        }
        if x % 2 == y % 2 && y % 2 == z % 2 {
            assert_eq!(repeats, 0, "{}", p.name);
        }
        let text = notation::format(&p, &a);
        assert_eq!(notation::parse(&p, &text).unwrap(), a, "{text}");
    }
}

#[test]
fn the_protocol_names_blocked_moves_and_offers_no_count() {
    let event = |json: &str| run_job_json(json, |_| std::ops::ControlFlow::Continue(()));
    let puzzle = r#""puzzle":{"family":"cuboid","size":[2,3,4]}"#;
    match event(&format!(r#"{{"kind":"compile",{puzzle}}}"#)) {
        JobEvent::Done { result } => {
            let json = serde_json::to_value(&result).unwrap();
            assert_eq!(json["jamming"]["poses"].as_array().unwrap().len(), 24);
            assert_eq!(json["pieces"].as_array().unwrap().len(), 24);
            assert!(json["moves"].as_array().unwrap().is_empty());
        }
        other => panic!("{other:?}"),
    }
    match event(&format!(r#"{{"kind":"algorithm",{puzzle},"moves":"R x"}}"#)) {
        JobEvent::Done { result } => {
            let json = serde_json::to_value(&result).unwrap();
            assert_eq!(json["solved"], false);
            assert_eq!(json["poses"].as_array().unwrap().len(), 24);
        }
        other => panic!("{other:?}"),
    }
    match event(&format!(r#"{{"kind":"algorithm",{puzzle},"moves":"R U"}}"#)) {
        JobEvent::Failed { message } => {
            assert_eq!(
                message,
                "move 2 (U) is blocked: a piece lies across its cut"
            );
        }
        other => panic!("{other:?}"),
    }
    // A turn that would bare an inside face says so.
    match event(&format!(r#"{{"kind":"algorithm",{puzzle},"moves":"F"}}"#)) {
        JobEvent::Failed { message } => {
            assert_eq!(
                message,
                "move 1 (F) is blocked: it would turn an inside face outward"
            );
        }
        other => panic!("{other:?}"),
    }
    // Where the moves start matters: R U alone is blocked (above), but after an R it is R2 U.
    let from = r#""from":[{"axis":0,"layers":[0,0],"amount":1}]"#;
    match event(&format!(
        r#"{{"kind":"algorithm",{puzzle},{from},"moves":"R U"}}"#
    )) {
        JobEvent::Done { result } => {
            let json = serde_json::to_value(&result).unwrap();
            assert_eq!(json["moves"], "R U");
            assert_eq!(json["turns"].as_array().unwrap().len(), 2);
            assert_eq!(json["solved"], false);
        }
        other => panic!("{other:?}"),
    }
    // A move that carries the pieces beyond its block comes back as made: on the 2×2×4, the
    // plane behind F after R U carries the cube left in F, and is reported as Fw.
    let tower = r#""puzzle":{"family":"cuboid","size":[2,2,4]}"#;
    match event(&format!(
        r#"{{"kind":"algorithm",{tower},"moves":"R U 2F"}}"#
    )) {
        JobEvent::Done { result } => {
            let json = serde_json::to_value(&result).unwrap();
            assert_eq!(json["moves"], "R U Fw");
            assert_eq!(json["inverse"], "Fw' U' R'");
            assert_eq!(json["turns"][2]["layers"], serde_json::json!([0, 1]));
        }
        other => panic!("{other:?}"),
    }
    // No group, so no count. A solved cuboid is solved at once; a scrambled one would need a
    // distance table over all its states, which only the smallest have room for.
    assert!(matches!(
        event(&format!(r#"{{"kind":"countStates",{puzzle}}}"#)),
        JobEvent::Failed { .. }
    ));
    match event(&format!(r#"{{"kind":"solve",{puzzle}}}"#)) {
        JobEvent::Done { result } => {
            assert_eq!(serde_json::to_value(&result).unwrap()["moves"], "");
        }
        other => panic!("{other:?}"),
    }
    match event(&format!(r#"{{"kind":"scramble",{puzzle},"seed":5}}"#)) {
        JobEvent::Done { result } => {
            let json = serde_json::to_value(&result).unwrap();
            assert_eq!(json["randomState"], false);
        }
        other => panic!("{other:?}"),
    }
}

/// The compiled cube-shaped cuboid of this model.
fn shaped(model: CubeShaped) -> CompiledPuzzle {
    compile(&cube_shaped(model)).unwrap()
}

const MODELS: [CubeShaped; 3] = [
    CubeShaped::ThreeByThreeByNine,
    CubeShaped::ThreeByThreeByNineII,
    CubeShaped::ThreeByThreeByFive,
];

#[test]
fn the_cube_shaped_cuboids_have_their_pieces() {
    // (pieces, stickers, pieces inside, stickers on U)
    // The II's top and bottom centre columns are strips that reach the face: only the middle
    // third's three are hidden.
    let expected = [(81, 126, 7, 9), (81, 130, 3, 11), (45, 78, 3, 9)];
    for (model, (pieces, stickers, inside, on_u)) in MODELS.into_iter().zip(expected) {
        let p = shaped(model);
        assert_eq!(p.pieces.len(), pieces, "{}", p.name);
        assert_eq!(p.stickers.len(), stickers, "{}", p.name);
        let hidden = p.pieces.iter().filter(|q| q.stickers.is_empty()).count();
        assert_eq!(hidden, inside, "{}", p.name);
        let u = p
            .stickers
            .iter()
            .filter(|s| p.faces[s.face].name == "U")
            .count();
        assert_eq!(u, on_u, "{}", p.name);
    }
}

#[test]
fn the_cube_shaped_cuboids_turn_their_regular_layers_always() {
    // As the owner describes the real puzzles: the outline never changes, and every turn of the
    // regular layers (the sides, and the thin slices a third at a time) is always possible.
    for model in MODELS {
        let p = shaped(model);
        let n = p.axes[1].layer_count();
        let thirds: Vec<std::ops::RangeInclusive<usize>> = if n == 9 {
            vec![0..=2, 3..=5, 6..=8, 0..=5, 3..=8]
        } else {
            vec![0..=1, 2..=2, 3..=4, 0..=2, 2..=4]
        };
        let mut rng = Rng::new(17);
        let mut state = PoseState::solved(&p);
        for _ in 0..400 {
            let axis = rng.below(3);
            let layers = if axis == 1 {
                thirds[rng.below(thirds.len())].clone()
            } else {
                let layer = rng.below(3);
                layer..=layer
            };
            let turn = Turn {
                axis,
                layers,
                amount: 1 + rng.below(3) as u32,
            };
            state.turn(&p, &turn).expect("a regular layer always turns");
        }
        let s = p.jamming.as_ref().unwrap();
        for (piece, &g) in state.poses.iter().enumerate() {
            for axis in 0..3 {
                let (low, high) = s.extent(piece, g, axis);
                assert!(-1.0 - 1e-9 <= low && high <= 1.0 + 1e-9, "{}", p.name);
            }
        }
        let scramble = jam::scramble(&p, 3, p.scramble_length);
        let mut scrambled = PoseState::solved(&p);
        jam::apply_moves(&p, &mut scrambled, &scramble).unwrap();
        assert!(!scrambled.is_solved(&p), "{}", p.name);
    }
}

#[test]
fn the_cube_shaped_cuboids_block_their_thin_slices_once_scrambled() {
    for model in [
        CubeShaped::ThreeByThreeByNine,
        CubeShaped::ThreeByThreeByNineII,
    ] {
        let p = shaped(model);
        // Solved, or after turns of U and D blocks and half turns of the sides, every slice is
        // in line.
        assert!(
            after(&p, "U 2U' 3U2 Dw R2 F2 4Uw' L2").is_ok(),
            "{}",
            p.name
        );
        // A quarter turn of a side stands its thin slices upright, three regular thirds high:
        // every turn that cuts a third apart is blocked, every one along the thirds is not.
        for blocked in ["U", "2U", "Uw", "4Uw", "D", "E"] {
            assert_eq!(
                after(&p, &format!("R {blocked}")),
                Err(1),
                "{}: R {blocked}",
                p.name
            );
        }
        for free in ["3Uw", "6Uw", "3Dw", "F", "B'", "L", "M", "S2", "y"] {
            assert!(
                after(&p, &format!("R {free}")).is_ok(),
                "{}: R {free}",
                p.name
            );
        }
        assert!(after(&p, "R F R' F' U").is_err(), "{}", p.name);
        assert!(after(&p, "R F F' R' U").is_ok(), "{}", p.name);
    }
    let p = shaped(CubeShaped::ThreeByThreeByFive);
    assert_eq!(after(&p, "R U"), Err(1));
    assert!(after(&p, "R Uw").is_ok());
}

#[test]
fn the_thin_top_layers_of_the_three_by_three_by_nine_ii_turn_round_its_centre() {
    let p = shaped(CubeShaped::ThreeByThreeByNineII);
    let strips: Vec<usize> = (0..p.pieces.len())
        .filter(|&q| {
            let s = &p.pieces[q].stickers;
            s.len() == 1
                && p.faces[p.stickers[s[0]].face].name == "U"
                && p.pieces[q].cell.len() == 6
                && p.stickers[s[0]].polygon.area() < 0.2
        })
        .collect();
    assert_eq!(strips.len(), 3, "the white centre is three strips");
    // Each strip is as tall as three thin layers, so it lies across the cuts of U, 2U and Uw;
    // together they make a column round the axis, and the thin layers turn round them.
    for text in ["U", "2U'", "Uw2", "U 2U' 3U"] {
        let state = after(&p, text).unwrap_or_else(|i| panic!("{text}: move {i} blocked"));
        for &q in &strips {
            assert_eq!(state.poses[q], 0, "{text}: the strips stay");
        }
        assert!(!state.is_solved(&p), "{text}");
    }
    assert!(after(&p, "U U U U").unwrap().is_solved(&p));
    // The whole top third turns the strips with it, and then they still look solved after y.
    let turned = after(&p, "3Uw").unwrap();
    assert!(strips.iter().all(|&q| turned.poses[q] != 0));
    assert!(after(&p, "3Uw 6Dw'").unwrap().is_solved(&p));
    // After M the whole middle slice of the top third stands upright, which is no column round
    // the axis: the thin top layers are blocked, as on the plain 3×3×9.
    assert_eq!(after(&p, "M U"), Err(1));
}

#[test]
fn scrambles_of_the_cube_shaped_cuboids_pull_every_pair_of_neighbours_apart() {
    // A scramble that left two neighbours as they were at home left that part unmixed: the
    // thin layers of a 3×3×9 while its sides were out of line, the strips of the II's centres,
    // which only a slice into the thin middle layers splits. Every bond is broken at some point
    // of every scramble (it may come back together by chance, as in a random state).
    for model in MODELS {
        let p = shaped(model);
        let bonds = p.jamming.as_ref().unwrap().bonds();
        assert!(!bonds.is_empty(), "{}", p.name);
        for seed in 0..12 {
            let scramble = jam::scramble(&p, seed, p.scramble_length);
            assert!(scramble.len() >= p.scramble_length as usize, "{}", p.name);
            let mut state = PoseState::solved(&p);
            let mut whole = bonds.clone();
            for m in &scramble {
                jam::apply_moves(&p, &mut state, std::slice::from_ref(m)).unwrap();
                whole.retain(|&(a, b)| state.poses[a] == state.poses[b]);
            }
            assert_eq!(whole, [], "{} seed {seed}: never pulled apart", p.name);
        }
    }
}

#[test]
fn the_bonds_of_a_three_by_three_by_nine_ii_include_its_centre_strips() {
    let p = shaped(CubeShaped::ThreeByThreeByNineII);
    let bonds = p.jamming.as_ref().unwrap().bonds();
    // Each pair once, lower id first, both with stickers: the hidden middle of the cube is not
    // what a scramble has to mix.
    assert!(bonds.windows(2).all(|w| w[0] < w[1]));
    assert!(bonds.iter().all(|&(a, b)| a < b
        && !p.pieces[a].stickers.is_empty()
        && !p.pieces[b].stickers.is_empty()));
    // The white centre's three strips touch in a row.
    let strips: Vec<usize> = (0..p.pieces.len())
        .filter(|&q| {
            let s = &p.pieces[q].stickers;
            s.len() == 1
                && p.faces[p.stickers[s[0]].face].name == "U"
                && p.stickers[s[0]].polygon.area() < 0.2
        })
        .collect();
    assert_eq!(strips.len(), 3);
    let joined = |a: usize, b: usize| bonds.contains(&(a.min(b), a.max(b)));
    let touching = strips
        .iter()
        .flat_map(|&a| strips.iter().map(move |&b| (a, b)))
        .filter(|&(a, b)| a < b && joined(a, b))
        .count();
    assert_eq!(touching, 2, "three strips in a row");
}

/// Every face a piece shows without a sticker, in `state`: the piece, and the direction (axis and
/// sign) the face looks. Worked out here from the pieces' centres and stickers, apart from the
/// engine, on a cuboid's grid of cubes.
fn bare_faces(p: &CompiledPuzzle, state: &PoseState) -> Vec<(usize, usize, f64)> {
    let jam = p.jamming.as_ref().unwrap();
    let centre = |piece: usize| {
        [0, 1, 2].map(|a| {
            let (l, h) = jam.extent(piece, state.poses[piece], a);
            (l + h) / 2.0
        })
    };
    let unit = (0..p.pieces.len())
        .map(|i| {
            let (l, h) = jam.extent(i, 0, 0);
            h - l
        })
        .fold(f64::INFINITY, f64::min);
    let cell = |c: [f64; 3]| c.map(|v| (v / unit * 2.0).round() as i64);
    let filled: HashMap<[i64; 3], usize> =
        (0..p.pieces.len()).map(|i| (cell(centre(i)), i)).collect();
    let mut bare = Vec::new();
    for piece in 0..p.pieces.len() {
        let pose = &jam.poses[state.poses[piece] as usize];
        let normals: Vec<Vec3> = p.pieces[piece]
            .stickers
            .iter()
            .map(|&s| turned(pose, p.stickers[s].normal))
            .collect();
        for axis in 0..3 {
            for sign in [1.0, -1.0] {
                let mut next = cell(centre(piece));
                next[axis] += 2 * sign as i64;
                if filled.contains_key(&next) {
                    continue;
                }
                let along = |n: &Vec3| [n.x, n.y, n.z][axis] * sign;
                if !normals.iter().any(|n| along(n) > 0.5) {
                    bare.push((piece, axis, sign));
                }
            }
        }
    }
    bare
}

#[test]
fn inside_faces_show_only_on_the_sides_of_pieces_that_stick_out() {
    // The owner's 4×4×6 (a 6×6×6 with parts removed), scrambled by hand: no bare face ever
    // shows on an outer face. The faces that were inside show only when a piece sticks out from
    // a face, on its sides. So a bare face shows only on a piece on the surface of the smallest
    // cube round the puzzle, looking across its way out, never along it. Checked after every
    // move of scrambles and of random turns, from the pieces' centres here, not the engine's
    // grid.
    let mut rng = Rng::new(46);
    for (x, y, z) in [
        (4, 4, 6),
        (2, 2, 4),
        (3, 3, 5),
        (2, 4, 4),
        (6, 6, 8),
        (2, 2, 10),
        (3, 5, 7),
    ] {
        let p = shifting(x, y, z);
        let jam = p.jamming.as_ref().unwrap();
        let check = |state: &PoseState, what: &str| {
            for (piece, axis, sign) in bare_faces(&p, state) {
                let out: Vec<usize> = (0..3)
                    .filter(|&a| {
                        let (l, h) = jam.extent(piece, state.poses[piece], a);
                        (l + 1.0).abs() < 1e-6 || (h - 1.0).abs() < 1e-6
                    })
                    .collect();
                assert!(
                    !out.is_empty() && !out.contains(&axis),
                    "{} after {what}: piece {piece} shows a bare face along axis {axis} ({sign})",
                    p.name
                );
            }
        };
        for seed in 0..4 {
            let mut state = PoseState::solved(&p);
            for m in jam::scramble(&p, seed, p.scramble_length) {
                state.turn(&p, &m.turn(&p)).unwrap();
                check(&state, &format!("scramble {seed}"));
            }
        }
        let mut state = PoseState::solved(&p);
        for _ in 0..400 {
            if state.turn(&p, &random_turn(&p, &mut rng)).is_ok() {
                check(&state, "random turns");
            }
        }
    }
}

#[test]
fn cuboids_shape_shift_where_real_ones_do() {
    // A cuboid whose short sides are two shorter than its long side (the owner's 2×2×4 and
    // 4×4×6, a 3×3×5) turns its long sides by a quarter and changes shape. Longer towers keep
    // their shape, as real ones do: a quarter turn of a long side would bare the layer beside.
    for (x, y, z, quarter) in [
        (2, 2, 4, true),
        (4, 4, 6, true),
        (3, 3, 5, true),
        (2, 2, 6, false),
        (2, 2, 10, false),
        (3, 3, 7, false),
        (4, 4, 10, false),
    ] {
        let p = shifting(x, y, z);
        for text in ["R", "L'", "U", "D'"] {
            assert_eq!(after(&p, text).is_ok(), quarter, "{} {text}", p.name);
            let half = format!("{text}2").replace("'2", "2");
            assert!(after(&p, &half).is_ok(), "{} {half}", p.name);
        }
        assert!(
            after(&p, "F").is_ok() && after(&p, "B'").is_ok(),
            "{}",
            p.name
        );
    }
    // After R on the 4×4×6, the front layer has a column missing: turned by any amount, the gap
    // moves and leaves a core face bare.
    let p = shifting(4, 4, 6);
    let state = after(&p, "R").unwrap();
    for text in ["F", "F2", "F'"] {
        let m = &moves(&p, text)[0];
        let blocked = state.clone().turn(&p, &m.turn(&p)).unwrap_err();
        assert_eq!(blocked.why, jam::Why::Inside, "R {text}");
    }
    // After U on a 2×2×4, the front layer is two cubes of D: turned, they would bare the core.
    let p = shifting(2, 2, 4);
    let m = &moves(&p, "F")[0];
    let state = after(&p, "U").unwrap();
    assert_eq!(
        state.clone().turn(&p, &m.turn(&p)).unwrap_err().why,
        jam::Why::Inside
    );
}

#[test]
fn a_turn_carries_the_pieces_held_only_through_it() {
    // The owner's 2×2×4 after R U has one cube left in F. Turning the plane behind F alone would
    // leave that cube's bare foot showing, so it was refused; in the hand the cube rides along,
    // since nothing else holds it. The turn made is then F and the plane behind together: Fw.
    let p = shifting(2, 2, 4);
    let state = after(&p, "R U").unwrap();
    let front = Turn {
        axis: 2,
        layers: 0..=0,
        amount: 2,
    };
    assert_eq!(state.turn_pieces(&p, &front).unwrap().len(), 1);
    let slice = moves(&p, "2F")[0].turn(&p);
    let refused = state.clone().turn(&p, &slice).unwrap_err();
    assert_eq!(refused.why, jam::Why::Inside);
    let mut carried = state.clone();
    let made = carried.make(&p, &slice).unwrap();
    assert_eq!(made, moves(&p, "Fw")[0].turn(&p));
    let mut wide = state.clone();
    wide.turn(&p, &made).unwrap();
    assert_eq!(carried, wide);
    // Applying moves reports them as made, so undoing them undoes what happened.
    let mut walked = PoseState::solved(&p);
    let made = jam::apply_moves(&p, &mut walked, &moves(&p, "R U 2F")).unwrap();
    assert_eq!(notation::format(&p, &made), "R U Fw");
    jam::apply_moves(&p, &mut walked, &notation::invert(&p, &made)).unwrap();
    assert_eq!(walked, PoseState::solved(&p));
    // After R alone two cubes are left in F, and they ride along the same way.
    let mut state = after(&p, "R").unwrap();
    assert_eq!(state.make(&p, &slice).unwrap(), made[2].turn(&p));
    // An outer layer is never widened: that would only turn the whole puzzle over.
    let f = moves(&p, "F")[0].turn(&p);
    let blocked = after(&p, "U").unwrap().make(&p, &f).unwrap_err();
    assert_eq!(blocked.why, jam::Why::Inside);
}

#[test]
fn a_carried_turn_widens_one_way_only_and_is_undone_by_its_inverse() {
    // Over random turns: a turn made other than asked was refused as asked, reaches an end of
    // its axis from the block asked for, is the only widening that passes, and its inverse
    // restores the state.
    let mut rng = Rng::new(52);
    for (x, y, z) in [(2, 2, 4), (3, 3, 5), (4, 4, 6), (2, 3, 4)] {
        let p = shifting(x, y, z);
        let mut state = PoseState::solved(&p);
        let mut carried = 0;
        for _ in 0..3000 {
            let turn = random_turn(&p, &mut rng);
            let before = state.clone();
            let Ok(made) = state.make(&p, &turn) else {
                assert_eq!(state, before, "{}", p.name);
                continue;
            };
            if made == turn {
                continue;
            }
            carried += 1;
            assert!(before.clone().turn(&p, &turn).is_err(), "{}", p.name);
            let last = p.axes[turn.axis].layer_count() - 1;
            let (low, high) = (*turn.layers.start(), *turn.layers.end());
            let other = if *made.layers.start() == 0 {
                assert_eq!(*made.layers.end(), high);
                low..=last
            } else {
                assert_eq!(made.layers, low..=last);
                0..=high
            };
            let mut elsewhere = before.clone();
            let other = Turn {
                layers: other,
                ..turn.clone()
            };
            assert!(elsewhere.turn(&p, &other).is_err(), "{}: both ways", p.name);
            let mut back = state.clone();
            let order = p.axes[made.axis].order;
            let inverse = Turn {
                amount: (order - made.amount % order) % order,
                ..made.clone()
            };
            back.turn(&p, &inverse).unwrap();
            assert_eq!(back, before, "{}", p.name);
        }
        assert!(carried > 0, "{} carried nothing", p.name);
    }
}
