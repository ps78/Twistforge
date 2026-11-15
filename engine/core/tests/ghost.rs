//! Meffert's Ghost Hedgehog through the engine: the cylinder, the solved state off the grid that
//! only one axis can turn, the grid state where every layer turns, and the solver.
//!
//! The owner's description is the oracle (docs/decisions.md): a plain 3×3×3 core; in the solved
//! state the planes do not line up and only three parallel layers turn; turning two of them by
//! about 10° and 30° brings the puzzle to the 3×3×3 state where all nine layers turn.

use std::ops::ControlFlow;

use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::ghost::{FREE_ORDER, GHOST_OFFSETS, ghost_hedgehog};
use twistforge_core::jam::{self, NO_POSE, PoseState};
use twistforge_core::notation::{Turn, parse};
use twistforge_core::rng::Rng;
use twistforge_core::solve::{Method, Solvers};

/// The compiled Ghost Hedgehog.
fn ghost() -> CompiledPuzzle {
    compile(&ghost_hedgehog()).unwrap()
}

/// A quarter turn of each single layer of each axis, `x`, `y`, `z` in order: which can be made.
fn open_quarters(p: &CompiledPuzzle, state: &PoseState) -> Vec<bool> {
    let mut open = Vec::new();
    for (axis, info) in p.axes.iter().enumerate() {
        for layer in 0..3 {
            let turn = Turn {
                axis,
                layers: layer..=layer,
                amount: info.order / 4,
            };
            open.push(state.clone().turn(p, &turn).is_ok());
        }
    }
    open
}

/// The grid state: the solved state with its two outer `y` layers turned back onto the grid.
fn on_grid(p: &CompiledPuzzle) -> PoseState {
    let mut state = PoseState::solved(p);
    for t in state.onto_grid(p) {
        state.turn(p, &t).unwrap();
    }
    state
}

/// A progress callback that never cancels.
fn keep_going(_: twistforge_core::enumerate::Progress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

#[test]
fn the_cylinder_is_a_three_by_three_by_three_in_one_colour() {
    let p = ghost();
    assert_eq!(p.pieces.len(), 27);
    // The core alone shows nothing.
    assert_eq!(p.pieces.iter().filter(|q| q.stickers.is_empty()).count(), 1);
    assert!(p.faces.iter().all(|f| f.colour == p.faces[0].colour));
    // `y` turns by tenths of a quarter; its poses are those turns after the cube's 24.
    assert_eq!(p.axes[1].order, FREE_ORDER);
    let jam = p.jamming.as_ref().unwrap();
    assert_eq!(jam.poses.len(), 9 * 24);
    // Solved, the outer `y` layers are turned off the grid, the middle one is not.
    for piece in &p.pieces {
        let pose = jam.solved[p.pieces.iter().position(|q| q == piece).unwrap()];
        assert_eq!(pose == 0, piece.layers[1] == 1, "{:?}", piece.layers);
    }
    assert!(PoseState::solved(&p).is_solved(&p));
}

#[test]
fn solved_only_the_free_axis_turns() {
    let p = ghost();
    let solved = PoseState::solved(&p);
    assert_eq!(
        open_quarters(&p, &solved),
        [false, false, false, true, true, true, false, false, false]
    );
    // One of the two layers back on the grid is not enough.
    let mut half = solved.clone();
    half.turn(
        &p,
        &Turn {
            axis: 1,
            layers: 0..=0,
            amount: FREE_ORDER - GHOST_OFFSETS[0],
        },
    )
    .unwrap();
    assert_eq!(
        open_quarters(&p, &half),
        [false, false, false, true, true, true, false, false, false]
    );
}

#[test]
fn on_the_grid_every_layer_turns_and_the_grid_is_not_solved() {
    let p = ghost();
    let solved = PoseState::solved(&p);
    // Back by 10° and 30°, the short way round: `U` and `D3'` in tenths.
    let back = solved.onto_grid(&p);
    assert_eq!(
        back,
        vec![
            Turn {
                axis: 1,
                layers: 0..=0,
                amount: FREE_ORDER - GHOST_OFFSETS[0]
            },
            Turn {
                axis: 1,
                layers: 2..=2,
                amount: FREE_ORDER - GHOST_OFFSETS[1]
            },
        ]
    );
    let grid = on_grid(&p);
    assert_eq!(grid, PoseState::grid(&p));
    assert!(open_quarters(&p, &grid).iter().all(|&o| o));
    assert!(!grid.is_solved(&p));
    assert!(grid.looks_like_grid(&p));
    // And out again.
    let mut out = grid.clone();
    for t in PoseState::grid_to_solved(&p) {
        out.turn(&p, &t).unwrap();
    }
    assert!(out.is_solved(&p));
}

#[test]
fn quarter_turns_on_the_grid_never_jam_and_tenths_lock_the_other_axes() {
    let p = ghost();
    let jam = p.jamming.as_ref().unwrap();
    let mut rng = Rng::new(7);
    let mut state = on_grid(&p);
    for _ in 0..2_000 {
        let axis = rng.below(3);
        let (a, b) = (rng.below(3), rng.below(3));
        let quarter = p.axes[axis].order / 4;
        let turn = Turn {
            axis,
            layers: a.min(b)..=a.max(b),
            amount: quarter * (1 + rng.below(3) as u32),
        };
        state.turn(&p, &turn).unwrap();
        assert!(state.poses.iter().all(|&q| q != NO_POSE));
    }
    // A tenth of `y`'s middle layer locks `x` and `z`, which no piece's pose can follow.
    let mut off = state.clone();
    off.turn(
        &p,
        &Turn {
            axis: 1,
            layers: 1..=1,
            amount: 1,
        },
    )
    .unwrap();
    assert!(off.onto_grid(&p).len() == 1);
    let open = open_quarters(&p, &off);
    assert!(open[3..6].iter().all(|&o| o));
    assert!(!open[0..3].iter().any(|&o| o) && !open[6..9].iter().any(|&o| o));
    let _ = jam;
}

#[test]
fn every_piece_shows_its_turn_on_the_grid() {
    let p = ghost();
    let grid = on_grid(&p);
    // Single quarter turns and half turns of each layer, `y`'s by quarters: none looks like the
    // grid state, since every piece has its own shape, the centres too.
    for axis in 0..3 {
        let quarter = p.axes[axis].order / 4;
        for layer in 0..3 {
            for k in 1..4 {
                let mut s = grid.clone();
                s.turn(
                    &p,
                    &Turn {
                        axis,
                        layers: layer..=layer,
                        amount: k * quarter,
                    },
                )
                .unwrap();
                assert!(!s.looks_like_grid(&p), "axis {axis} layer {layer} by {k}");
            }
        }
    }
}

#[test]
fn notation_reads_tenths_of_the_free_axis() {
    let p = ghost();
    let mut state = PoseState::solved(&p);
    // `R` is blocked when solved; after `U D3'` (tenths) it turns.
    assert!(jam::apply_moves(&p, &mut state, &parse(&p, "R").unwrap()).is_err());
    let moves = parse(&p, "U D3' R U9 F'").unwrap();
    jam::apply_moves(&p, &mut state, &moves).unwrap();
    assert!(!state.is_solved(&p));
}

#[test]
fn scrambles_start_onto_the_grid_and_are_solved() {
    let p = ghost();
    let solvers = Solvers::new();
    for seed in 0..3 {
        let scramble = jam::scramble(&p, seed, p.scramble_length);
        // The first two moves bring the layers onto the grid; then the free axis turns by
        // quarters, so the rest are moves of a 3×3×3.
        let mut state = PoseState::solved(&p);
        let made = jam::apply_moves(&p, &mut state, &scramble).unwrap();
        assert_eq!(made.len(), scramble.len());
        assert!(state.onto_grid(&p).is_empty(), "seed {seed}");
        let solution = solvers
            .solve_poses(&p, &state, Method::Auto, &mut keep_going)
            .unwrap();
        assert_eq!(solution.method, Method::Shape);
        // The solution is checked by look before it is returned; made again here.
        for t in &solution.turns {
            state.turn(&p, t).unwrap();
        }
        assert!(state.is_solved(&p), "seed {seed}");
        // Two-phase with the centres' spins, and the two layers turned out.
        assert!(solution.turns.len() <= 34, "{} turns", solution.turns.len());
    }
}
