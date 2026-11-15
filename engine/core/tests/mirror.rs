//! Mirror Blocks through the engine: the shape, turns that never jam, the solved check and the
//! solver.
//!
//! The oracle is the 3×3×3 it is (docs/m4-plan.md, "Order"): the same mechanism in a centred
//! cube, compiled as a jamming cuboid so that both carry poses. Every turn of the one is a turn of
//! the other, so after the same turns every piece must have the same pose on both, and the Mirror
//! must look solved exactly when the coloured 3×3×3 does, since its pieces' sizes tell it as much
//! as the 3×3×3's colours (a centre spun in place shows on neither).

use std::ops::ControlFlow;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cuboid::cuboid;
use twistforge_core::jam::{self, PoseState};
use twistforge_core::mirror::{MIRROR_GOLD, MIRROR_LAYERS, mirror_blocks, mirror_offsets};
use twistforge_core::notation::{self, Turn};
use twistforge_core::rng::Rng;
use twistforge_core::solve::shapes::ShapeSolver;
use twistforge_core::solve::{Method, Solvers};

/// The compiled Mirror Blocks.
fn mirror() -> CompiledPuzzle {
    compile(&mirror_blocks()).unwrap()
}

/// The 3×3×3 as a jamming puzzle: the Mirror's mechanism in a centred cube, in colours.
fn cube() -> CompiledPuzzle {
    compile(&cuboid(3, 3, 3).unwrap()).unwrap()
}

/// A progress callback that never cancels.
fn keep_going(_: twistforge_core::enumerate::Progress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// A random turn of any block of layers on any axis, by any amount.
fn random_turn(rng: &mut Rng) -> Turn {
    let (a, b) = (rng.below(3), rng.below(3));
    Turn {
        axis: rng.below(3),
        layers: a.min(b)..=a.max(b),
        amount: 1 + rng.below(3) as u32,
    }
}

/// For each piece of `a`, the piece of `b` in the same layers: the two compilers number cells
/// the same way only by accident, so pieces are matched by where they sit.
fn matching(a: &CompiledPuzzle, b: &CompiledPuzzle) -> Vec<usize> {
    a.pieces
        .iter()
        .map(|p| {
            b.pieces
                .iter()
                .position(|q| q.layers == p.layers)
                .expect("a piece in the same layers")
        })
        .collect()
}

#[test]
fn the_shape_is_a_three_by_three_by_three_off_its_centre() {
    let p = mirror();
    assert_eq!(p.pieces.len(), 27);
    assert_eq!(p.stickers.len(), 54);
    assert_eq!(p.pieces.iter().filter(|q| q.stickers.is_empty()).count(), 1);
    // One colour: gold.
    assert!(p.faces.iter().all(|f| f.colour == MIRROR_GOLD));
    // The owner's puzzle: 57 mm each way round a 19 mm centre, the layers at the positive ends
    // (`R`, `U`, `F`) the thick ones, no two outer layers alike.
    assert_eq!(MIRROR_LAYERS[0], [12.0, 19.0, 26.0]);
    assert_eq!(MIRROR_LAYERS[1], [9.0, 19.0, 29.0]);
    assert_eq!(MIRROR_LAYERS[2], [17.0, 19.0, 21.0]);
    for (k, layers) in MIRROR_LAYERS.iter().enumerate() {
        assert_eq!(layers.iter().sum::<f64>(), 57.0, "axis {k}");
        assert!(layers[0] > 0.0 && layers[2] > layers[0], "axis {k}");
    }
    let outer: Vec<f64> = MIRROR_LAYERS.iter().flat_map(|l| [l[0], l[2]]).collect();
    for (i, a) in outer.iter().enumerate() {
        assert!(outer[i + 1..].iter().all(|b| (a - b).abs() > 1e-9));
    }
    // The compiled faces stand where those layers put them: the centre layer is two thirds of
    // a unit (19 mm), so a face is half a centre and one outer layer from the middle.
    let mm = (2.0 / 3.0) / 19.0;
    for (k, [low, centre, high]) in MIRROR_LAYERS.iter().enumerate() {
        for (sign, layer) in [(1.0, high), (-1.0, low)] {
            let face = mirror_blocks()
                .faces
                .into_iter()
                .find(|f| {
                    let n = f.plane.normal;
                    ([n.x, n.y, n.z][k] - sign).abs() < 1e-9
                })
                .expect("a face at each end of each axis");
            assert!((face.plane.offset - (centre / 2.0 + layer) * mm).abs() < 1e-9);
        }
        assert!((mirror_offsets()[k] - (high - low) / 2.0 / centre).abs() < 1e-12);
    }
    let solved = PoseState::solved(&p);
    assert!(solved.is_solved(&p));
}

#[test]
fn no_turn_ever_jams() {
    let p = mirror();
    let mut rng = Rng::new(7);
    for round in 0..20 {
        let mut state = PoseState::solved(&p);
        for i in 0..100 {
            let turn = random_turn(&mut rng);
            state
                .turn(&p, &turn)
                .unwrap_or_else(|b| panic!("round {round} turn {i} {turn:?}: {b}"));
        }
        assert!(state.holds_together(&p));
    }
}

#[test]
fn every_piece_turns_as_on_the_three_by_three_by_three() {
    let (m, c) = (mirror(), cube());
    let to_cube = matching(&m, &c);
    let mut rng = Rng::new(11);
    for _ in 0..20 {
        let (mut a, mut b) = (PoseState::solved(&m), PoseState::solved(&c));
        for _ in 0..40 {
            let turn = random_turn(&mut rng);
            a.turn(&m, &turn).unwrap();
            b.turn(&c, &turn).unwrap();
            for (piece, &there) in to_cube.iter().enumerate() {
                assert_eq!(a.poses[piece], b.poses[there]);
            }
        }
    }
}

#[test]
fn it_looks_solved_exactly_when_the_three_by_three_by_three_does() {
    let (m, c) = (mirror(), cube());
    // Every sequence of up to three single-layer turns: whole-puzzle turns made of layers
    // (`R M' L'`), turns undone, and everything near solved that is not.
    let turns: Vec<Turn> = (0..3)
        .flat_map(|axis| {
            (0..3).flat_map(move |layer| {
                (1..4).map(move |amount| Turn {
                    axis,
                    layers: layer..=layer,
                    amount,
                })
            })
        })
        .collect();
    let mut solved = 0;
    for x in &turns {
        for y in &turns {
            for z in &turns {
                let (mut a, mut b) = (PoseState::solved(&m), PoseState::solved(&c));
                for t in [x, y, z] {
                    a.turn(&m, t).unwrap();
                    b.turn(&c, t).unwrap();
                }
                assert_eq!(a.is_solved(&m), b.is_solved(&c), "{x:?} {y:?} {z:?}");
                solved += usize::from(a.is_solved(&m));
            }
        }
    }
    assert!(solved > 0);
    // A centre spun in place is not seen, and a corner turned about its own diagonal is: the
    // states are set directly, since sequences that make them are long.
    let pose_of = |p: &CompiledPuzzle, piece: usize, pose: u8| {
        let mut s = PoseState::solved(p);
        s.poses[piece] = pose;
        s.is_solved(p)
    };
    // Layers are numbered from the tip of each axis: the U centre is in layer 0 of y and the
    // middle of x and z; the UFR corner in layer 0 of all three.
    let u_centre = m.pieces.iter().position(|q| q.layers == [1, 0, 1]).unwrap();
    let quarter_y = m.jamming.as_ref().unwrap().steps[1];
    assert!(pose_of(&m, u_centre, quarter_y));
    assert!(pose_of(&c, matching(&m, &c)[u_centre], quarter_y));
    let corner = m.pieces.iter().position(|q| q.layers == [0, 0, 0]).unwrap();
    let jam = m.jamming.as_ref().unwrap();
    // x then y: 120° about the (1, 1, 1) diagonal, the UFR corner's own.
    let twist = jam.compose[jam.steps[1] as usize][jam.steps[0] as usize];
    assert!(!pose_of(&m, corner, twist));
}

#[test]
fn moves_read_as_on_a_cube() {
    let p = mirror();
    let mut state = PoseState::solved(&p);
    let made = jam::apply_moves(
        &p,
        &mut state,
        &notation::parse(&p, "R U2 Fw' M x").unwrap(),
    );
    assert!(made.is_ok());
    assert!(!state.is_solved(&p));
}

#[test]
fn the_free_turns_are_the_supercube_and_its_rotations() {
    let p = mirror();
    let solver = ShapeSolver::build(&p, &mut keep_going).unwrap();
    let free = solver.free_group().expect("every turn is free");
    // The 3×3×3 with its centres' turns told apart (43 252 003 274 489 856 000 · 4⁶ / 2), times
    // the 24 ways to hold it.
    assert_eq!(free.order().to_string(), "2125922464947725402112000");
}

#[test]
fn scrambles_are_solved_in_about_twenty_turns() {
    let p = mirror();
    let solvers = Solvers::new();
    for seed in 0..5 {
        let mut state = PoseState::solved(&p);
        jam::apply_moves(&p, &mut state, &jam::scramble(&p, seed, p.scramble_length)).unwrap();
        assert!(!state.is_solved(&p), "seed {seed}");
        let solution = solvers
            .solve_poses(&p, &state, Method::Auto, &mut keep_going)
            .unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        for t in &solution.turns {
            state.turn(&p, t).unwrap();
        }
        assert!(state.is_solved(&p), "seed {seed}");
        assert!(
            solution.turns.len() <= 30,
            "seed {seed}: {}",
            solution.turns.len()
        );
    }
}
