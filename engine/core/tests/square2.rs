//! The Square-2: its cells, its turns (the slice never jams, the outline changes), its group
//! against Jaap Scherphuis's count, and its solver.

use std::ops::ControlFlow;

use twistforge_core::bigint::BigUint;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::enumerate::Progress;
use twistforge_core::group::StabiliserChain;
use twistforge_core::jam::{self, PoseState, Why};
use twistforge_core::notation::{self, Turn};
use twistforge_core::rng::Rng;
use twistforge_core::solve::square::SquareParts;
use twistforge_core::solve::{Method, Solvers};
use twistforge_core::square2::square_two;

/// The compiled Square-2.
fn puzzle() -> CompiledPuzzle {
    compile(&square_two()).expect("the Square-2 compiles")
}

/// A turn of `U` (`layer` 0) or `D` (`layer` 2) by `amount` twelfths seen from above, or the
/// slice (`layer` 3).
fn turn(layer: usize, amount: u32) -> Turn {
    if layer == 3 {
        Turn {
            axis: 1,
            layers: 0..=0,
            amount: 1,
        }
    } else {
        Turn {
            axis: 0,
            layers: layer..=layer,
            amount,
        }
    }
}

/// How many of a layer's wedges reach a corner of the cube's top or bottom square at home:
/// the half corners.
fn half_corners(puzzle: &CompiledPuzzle, layer: usize) -> usize {
    puzzle
        .pieces
        .iter()
        .filter(|p| p.layers[0] == layer)
        .filter(|p| {
            p.cell.iter().any(|f| {
                f.polygon
                    .vertices
                    .iter()
                    .any(|v| (v.x.abs() - 1.0).abs() < 1e-9 && (v.z.abs() - 1.0).abs() < 1e-9)
            })
        })
        .count()
}

/// Never stops.
fn keep_going(_: Progress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

#[test]
fn twelve_wedges_on_top_and_below_round_a_middle_of_two_halves() {
    let p = puzzle();
    assert_eq!(p.pieces.len(), 26);
    assert_eq!(p.stickers.len(), 54);
    assert_eq!(p.jamming.as_ref().unwrap().poses.len(), 24);
    for layer in [0, 2] {
        let wedges: Vec<_> = p.pieces.iter().filter(|q| q.layers[0] == layer).collect();
        assert_eq!(wedges.len(), 12);
        assert!(wedges.iter().all(|w| w.stickers.len() == 2));
        assert_eq!(half_corners(&p, layer), 8, "four edges, eight half corners");
    }
    let middle: Vec<_> = p.pieces.iter().filter(|q| q.layers[0] == 1).collect();
    assert_eq!(middle.len(), 2);
    assert!(middle.iter().all(|m| m.stickers.len() == 3));
}

#[test]
fn the_slice_never_jams_and_the_outline_changes() {
    let p = puzzle();
    let mut state = PoseState::solved(&p);
    let mut rng = Rng::new(11);
    for _ in 0..2_000 {
        let layer = [0, 2, 3][rng.below(3)];
        let t = turn(layer, 1 + rng.below(11) as u32);
        state.turn(&p, &t).expect("U, D and the slice always turn");
    }
    // A slice after a twelfth of U brings an edge down where a half corner was: no longer a cube.
    let mut state = PoseState::solved(&p);
    state.turn(&p, &turn(0, 1)).unwrap();
    state.turn(&p, &turn(3, 1)).unwrap();
    assert!(!state.is_solved(&p));
    state.turn(&p, &turn(3, 1)).unwrap();
    state.turn(&p, &turn(0, 11)).unwrap();
    assert!(state.is_solved(&p));
}

#[test]
fn the_middle_layer_out_of_line_blocks_the_slice() {
    let p = puzzle();
    let mut state = PoseState::solved(&p);
    state
        .turn(&p, &turn(1, 1))
        .expect("the middle layer turns alone");
    let blocked = state.turn(&p, &turn(3, 1)).unwrap_err();
    assert_eq!(blocked.why, Why::Across);
    // A quarter of a whole turn of it does not line it up either; a half does.
    state.turn(&p, &turn(1, 2)).unwrap();
    assert!(state.turn(&p, &turn(3, 1)).is_err());
    state.turn(&p, &turn(1, 3)).unwrap();
    state
        .turn(&p, &turn(3, 1))
        .expect("lined up again, turned by a half");
}

#[test]
fn the_slice_trades_six_wedges_between_top_and_bottom() {
    let p = puzzle();
    let jam = p.jamming.as_ref().unwrap();
    let mut state = PoseState::solved(&p);
    state.turn(&p, &turn(3, 1)).unwrap();
    // A wedge that came from the top now reaches below the middle.
    let moved = (0..p.pieces.len())
        .filter(|&q| p.pieces[q].layers[0] == 0)
        .filter(|&q| jam.extent(q, state.poses[q], 0).1 < 0.0)
        .count();
    assert_eq!(moved, 6);
}

#[test]
fn jaaps_notation_reads_and_prints_back() {
    let p = puzzle();
    let moves = notation::parse(&p, "U6 D5' R U' D2 y").unwrap();
    assert_eq!(notation::format(&p, &moves), "U6 D5' R U' D2 y");
    let mut state = PoseState::solved(&p);
    let made = jam::apply_moves(&p, &mut state, &moves).unwrap();
    assert_eq!(made, moves);
}

#[test]
fn a_scramble_turns_u_d_and_the_right_half_only() {
    let p = puzzle();
    let moves = jam::scramble(&p, 5, 36);
    assert_eq!(moves.len(), 36);
    let text = notation::format(&p, &moves);
    assert!(
        text.split(' ').all(|m| m.starts_with(['U', 'D', 'R'])),
        "{text}"
    );
}

#[test]
fn the_wedges_and_the_flip_make_two_times_24_factorial_states() {
    let p = puzzle();
    let parts = SquareParts::build(&p).unwrap();
    let generators = parts.generators();
    let base: Vec<u16> = (0..26).collect();
    let chain = StabiliserChain::build(26, &generators, &base, 1, 32, keep_going).unwrap();
    assert_eq!(chain.order(), BigUint::factorial(24).mul_small(2));
}

#[test]
fn every_state_comes_home_by_the_solver_and_the_look_check() {
    let p = puzzle();
    let solvers = Solvers::new();
    let mut rng = Rng::new(3);
    for _ in 0..40 {
        // Any turn of any block, the middle layer and whole-puzzle turns too.
        let mut state = PoseState::solved(&p);
        for _ in 0..60 {
            let axis = rng.below(2);
            let n = p.axes[axis].layer_count();
            let low = rng.below(n);
            let high = low + rng.below(n - low);
            let t = Turn {
                axis,
                layers: low..=high,
                amount: 1 + rng.below(p.axes[axis].order as usize - 1) as u32,
            };
            let _ = state.turn(&p, &t);
        }
        let solution = solvers
            .solve_poses(&p, &state, Method::Auto, &mut keep_going)
            .expect("solved");
        assert_eq!(solution.method, Method::Commutator);
        assert!(solution.turns.len() < 300, "{}", solution.turns.len());
    }
    let solved = solvers
        .solve_poses(&p, &PoseState::solved(&p), Method::Auto, &mut keep_going)
        .unwrap();
    assert!(solved.turns.is_empty());
}
