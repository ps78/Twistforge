//! Meffert's Pocket Cube through the engine: the shape, the paints, the turns the big cubes
//! block, the solved check and the distance-table solver.
//!
//! The oracle is the bandaged 3×3×3 it is (docs/m4-plan.md, "Meffert's Pocket Cube, built"): its
//! big cubes are fused groups of the 3×3×3's pieces, the same mechanism in a centred cube with a
//! colour per face. The three big cubes fused from two cells look alike on the Pocket Cube and
//! are told apart there, so the Pocket Cube has exactly a sixth of its states; painted apart, it
//! has exactly as many.

use std::ops::ControlFlow;

use twistforge_core::bandaged::bandaged_cube;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::definition::{Paint, PuzzleDefinition};
use twistforge_core::enumerate::Progress;
use twistforge_core::geometry::{Plane, Vec3};
use twistforge_core::jam::{self, PoseState, Why};
use twistforge_core::notation::{self, Turn};
use twistforge_core::pocket::{POCKET_PURPLE, POCKET_SMALL, POCKET_UNIT, pocket_cube};
use twistforge_core::rng::Rng;
use twistforge_core::solve::poses::PoseTable;
use twistforge_core::solve::{Method, Solvers};

/// The compiled Pocket Cube.
fn pocket() -> CompiledPuzzle {
    compile(&pocket_cube()).unwrap()
}

/// A progress callback that never cancels.
fn keep_going(_: Progress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

/// The bandaged 3×3×3 with the Pocket Cube's groups, by the cube's face letters: on each of `L`,
/// `D` and `B` the 2×2 block round its centre towards `UFR` (four cells), and the edge and corner
/// below `L`'s, behind it and behind `D`'s (two cells); the `DBL` corner alone.
const AS_A_BANDAGED_CUBE: [&str; 6] = [
    "L+UL+FL+UFL",
    "D+DR+DF+DFR",
    "B+UB+BR+UBR",
    "DL+DFL",
    "BL+UBL",
    "DB+DBR",
];

/// The Pocket Cube with each big cube fused from two cells painted a colour of its own, on every
/// face it shows at home: what tells them apart where the 4-colour edition does not.
fn painted_apart() -> PuzzleDefinition {
    let mut d = pocket_cube();
    let edge = POCKET_UNIT / 2.0;
    let unit = |k: usize, sign: f64| {
        let mut v = [0.0; 3];
        v[k] = sign;
        Vec3::new(v[0], v[1], v[2])
    };
    for (n, small) in (0..3).enumerate() {
        // Thick along the two other axes (below the cut at -s/2), past it along `small`.
        let mut within: Vec<Plane> = (0..3)
            .filter(|&k| k != small)
            .map(|k| Plane::new(unit(k, 1.0), -edge))
            .collect();
        within.push(Plane::new(unit(small, -1.0), edge));
        for (k, sign) in [(0, -1.0), (1, -1.0), (2, -1.0), (small, 1.0)] {
            if k == small && sign < 0.0 {
                continue;
            }
            let face = d
                .faces
                .iter()
                .position(|f| f.plane.normal.close_to(unit(k, sign)))
                .unwrap();
            d.paints.push(Paint {
                name: format!("two-cell {n} on {}", d.faces[face].name),
                face,
                colour: ["#ff0000", "#00c0c0", "#ff8800"][n].to_owned(),
                within: within.clone(),
            });
        }
    }
    d
}

/// Every turn of the mechanism: each block short of a whole axis, by each amount.
fn every_turn() -> Vec<Turn> {
    let mut turns = Vec::new();
    for axis in 0..3 {
        for (low, high) in [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2)] {
            for amount in 1..4 {
                turns.push(Turn {
                    axis,
                    layers: low..=high,
                    amount,
                });
            }
        }
    }
    turns
}

/// The state `text` reaches from solved, as a hand makes the moves.
fn after(p: &CompiledPuzzle, text: &str) -> PoseState {
    let mut state = PoseState::solved(p);
    jam::apply_moves(p, &mut state, &notation::parse(p, text).unwrap()).unwrap();
    state
}

/// How far the pieces of `state` reach along `axis`, all together: the outline's two sides,
/// rounded to a millionth, past the rounding of the turns' rotations.
fn reach(p: &CompiledPuzzle, state: &PoseState, axis: usize) -> (f64, f64) {
    let jam = p.jamming.as_ref().unwrap();
    let round = |v: f64| (v * 1e6).round() / 1e6;
    let (low, high) =
        (0..p.pieces.len()).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), piece| {
            let (a, b) = jam.extent(piece, state.poses[piece], axis);
            (l.min(a), h.max(b))
        });
    (round(low), round(high))
}

#[test]
fn it_is_a_two_by_two_by_two_with_a_corner_of_eight_small_cubes() {
    let p = pocket();
    let jam = p.jamming.as_ref().unwrap();
    // The 3×3×3's 27 cells; the core, inside the small corner, has no sticker.
    assert_eq!(p.pieces.len(), 27);
    assert_eq!(p.stickers.len(), 54);
    assert_eq!(p.pieces.iter().filter(|q| q.stickers.is_empty()).count(), 1);
    // Along each axis the layers are s, s and 2s, in a cube of side 4s = 2 round them.
    for axis in &p.axes {
        assert_eq!(axis.cuts, [POCKET_UNIT / 2.0, -POCKET_UNIT / 2.0]);
    }
    for k in 0..3 {
        assert_eq!(reach(&p, &PoseState::solved(&p), k), (-1.25, 0.75));
    }
    // Each fused group fills a cube of side 2s; the cells in no group are the LDB big cube and
    // the eight small cubes of side s.
    let side = |pieces: &[usize]| {
        (0..3)
            .map(|k| {
                let low = pieces
                    .iter()
                    .map(|&q| jam.extent(q, 0, k).0)
                    .fold(9.0, f64::min);
                let high = pieces
                    .iter()
                    .map(|&q| jam.extent(q, 0, k).1)
                    .fold(-9.0, f64::max);
                high - low
            })
            .collect::<Vec<f64>>()
    };
    let mut sizes: Vec<usize> = jam.bandages.iter().map(Vec::len).collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [2, 2, 2, 4, 4, 4]);
    for group in &jam.bandages {
        assert_eq!(side(group), [1.0; 3]);
    }
    let loose: Vec<usize> = (0..p.pieces.len())
        .filter(|q| !jam.bandages.iter().any(|g| g.contains(q)))
        .collect();
    let mut sides: Vec<f64> = loose.iter().map(|&q| side(&[q])[0]).collect();
    sides.sort_by(f64::total_cmp);
    assert_eq!(sides, [0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 1.0]);
    assert!(
        loose
            .iter()
            .all(|&q| side(&[q]).iter().all(|&s| s == side(&[q])[0]))
    );
}

#[test]
fn the_big_cubes_are_purple_and_the_small_ones_a_colour_per_direction() {
    let p = pocket();
    let colour = |s: usize| p.faces[p.stickers[s].face].colour.as_str();
    let purple = (0..p.stickers.len()).filter(|&s| colour(s) == POCKET_PURPLE);
    // Three faces of 3×3 cells with the small corner's 2×2 taken off, three whole ones.
    assert_eq!(purple.count(), 3 * 5 + 3 * 9);
    for (k, &small) in POCKET_SMALL.iter().enumerate() {
        let stickers: Vec<usize> = (0..p.stickers.len())
            .filter(|&s| colour(s) == small)
            .collect();
        assert_eq!(stickers.len(), 4);
        for s in stickers {
            let st = &p.stickers[s];
            let normal = [st.normal.x, st.normal.y, st.normal.z];
            assert_eq!(normal[k], 1.0, "{small} looks along axis {k}");
            // On a small cube: past the thick layers along both other axes.
            let at = [st.centroid.x, st.centroid.y, st.centroid.z];
            assert!((0..3).all(|j| at[j] > -POCKET_UNIT / 2.0));
        }
    }
}

#[test]
fn at_home_only_the_thick_layers_turn() {
    let p = pocket();
    let home = PoseState::solved(&p);
    let mut possible: Vec<(usize, usize, usize)> = Vec::new();
    for t in every_turn() {
        match home.clone().turn(&p, &t) {
            Ok(()) => possible.push((t.axis, *t.layers.start(), *t.layers.end())),
            Err(blocked) => assert_eq!(blocked.why, Why::Fused, "{t:?}"),
        }
    }
    // L, D, B (the last layer from each tip) and the rest beyond each, by every amount: every
    // other block holds part of a big cube beside the small corner.
    let mut expected = Vec::new();
    for axis in 0..3 {
        expected.extend([(axis, 2, 2); 3]);
        expected.extend([(axis, 0, 1); 3]);
    }
    expected.sort_unstable();
    possible.sort_unstable();
    assert_eq!(possible, expected);
}

#[test]
fn a_thick_layer_turns_about_the_mechanisms_centre_and_stands_out() {
    let p = pocket();
    // L2 turns the layer from y in [-2.5s, 1.5s] to [-1.5s, 2.5s]: it stands s above the top and
    // leaves a step of s below. Neither is refused: the bare sides show.
    let l2 = after(&p, "L2");
    assert_eq!(reach(&p, &l2, 1), (-1.25, 1.25));
    assert_eq!(reach(&p, &l2, 2), (-1.25, 1.25));
    assert!(!l2.is_solved(&p));
    // The L big cube now reaches from the D layer into the middle one, so D is blocked.
    let d = notation::parse(&p, "D").unwrap()[0].turn(&p);
    assert_eq!(l2.clone().turn(&p, &d).unwrap_err().why, Why::Fused);
    // A quarter turn stands out on one side only: L carries B to U (z to -y), so the layer's
    // back, 2.5s behind the centre, comes up to 2.5s above it, while its front and top, both
    // 1.5s out, go down and to the front, inside the outline. Four of them come home.
    let l = after(&p, "L");
    assert_eq!(reach(&p, &l, 1), (-1.25, 1.25));
    assert_eq!(reach(&p, &l, 2), (-1.25, 0.75));
    assert!(after(&p, "L L L L").is_solved(&p));
    assert!(after(&p, "B D D' B'").is_solved(&p));
    // Two thick turns move the big cubes off the thin U layer, which then turns alone.
    let opened = after(&p, "L B'");
    let u = notation::parse(&p, "U").unwrap()[0].turn(&p);
    assert_eq!(
        PoseState::solved(&p).turn(&p, &u).unwrap_err().why,
        Why::Fused
    );
    assert!(opened.clone().turn(&p, &u).is_ok());
}

#[test]
fn a_hand_turns_a_face_with_the_big_cubes_fused_across_its_cut() {
    let p = pocket();
    // The names a hand's turns come back as, from solved.
    let made = |text: &str| {
        let mut state = PoseState::solved(&p);
        jam::apply_moves(&p, &mut state, &notation::parse(&p, text).unwrap())
            .map(|moves| notation::format(&p, &moves))
            .map_err(|(index, blocked)| (index, blocked.why))
    };
    // At home R, U and F turn the half of the cube that holds every small cube, as a 2×2×2's
    // faces turn; the thick faces turn alone.
    for (face, half) in [("R", "Rw"), ("U", "Uw"), ("F", "Fw"), ("R'", "Rw'")] {
        assert_eq!(made(face), Ok(half.to_owned()));
    }
    for face in ["L", "D", "B"] {
        assert_eq!(made(face), Ok(face.to_owned()));
    }
    // After L B' the front half, small cubes and all, still turns by F.
    assert_eq!(made("L B' F"), Ok("L B' Fw".to_owned()));
    // R would take in big cubes that reach every layer: the mechanism holds it, and so does
    // the hand.
    assert_eq!(made("L B' R"), Err((2, Why::Fused)));
}

/// Each piece's place in the mechanism at home: the side of the two cuts its centre lies on
/// along each axis, -1, 0 or 1. A turn carries these places as it carries the pieces, whatever
/// the outline does.
fn mechanism_places(p: &CompiledPuzzle) -> Vec<[f64; 3]> {
    let cut = POCKET_UNIT / 2.0;
    let side = |v: f64| {
        if v > cut + 1e-6 {
            1.0
        } else if v < -cut - 1e-6 {
            -1.0
        } else {
            0.0
        }
    };
    p.pieces
        .iter()
        .map(|piece| {
            let points: Vec<Vec3> = piece
                .cell
                .iter()
                .flat_map(|f| f.polygon.vertices.iter().copied())
                .collect();
            let n = points.len() as f64;
            let sum = points
                .iter()
                .fold([0.0; 3], |a, v| [a[0] + v.x, a[1] + v.y, a[2] + v.z]);
            sum.map(|c| side(c / n))
        })
        .collect()
}

#[test]
fn a_block_turns_exactly_when_the_mechanism_lets_it() {
    // The oracle is the bandaged 3×3×3 by places alone: a block of layers turns unless a fused
    // group has pieces both in it and out of it. Checked on every block, by a quarter, at every
    // step of a long random walk.
    let p = pocket();
    let jam = p.jamming.as_ref().unwrap();
    let homes = mechanism_places(&p);
    let blocks: Vec<Turn> = (0..3)
        .flat_map(|axis| {
            [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2)].map(|(low, high)| Turn {
                axis,
                layers: low..=high,
                amount: 1,
            })
        })
        .collect();
    let mut rng = Rng::new(7);
    let mut state = PoseState::solved(&p);
    for _ in 0..2_000 {
        let mut open = Vec::new();
        for block in &blocks {
            let direction = p.axes[block.axis].direction;
            // The layer a piece's place is in now: 0 at the axis's tip.
            let layer = |piece: usize| {
                let m = jam.poses[state.poses[piece] as usize];
                let h = homes[piece];
                let place = [0, 1, 2].map(|i| m[i][0] * h[0] + m[i][1] * h[1] + m[i][2] * h[2]);
                let along =
                    place[0] * direction.x + place[1] * direction.y + place[2] * direction.z;
                if along > 0.5 {
                    0
                } else if along < -0.5 {
                    2
                } else {
                    1
                }
            };
            let splits = jam.bandages.iter().any(|group| {
                let inside = group
                    .iter()
                    .filter(|&&piece| block.layers.contains(&layer(piece)))
                    .count();
                inside > 0 && inside < group.len()
            });
            let mut next = state.clone();
            let made = next.turn(&p, block);
            assert_eq!(made.is_ok(), !splits, "{block:?} from {:?}", state.poses);
            if made.is_ok() {
                open.push(next);
            }
        }
        state = open.swap_remove(rng.below(open.len()));
    }
}

#[test]
fn big_cubes_that_look_alike_may_trade_places() {
    let p = pocket();
    let jam = p.jamming.as_ref().unwrap();
    // A third of a turn about the LDB-UFR diagonal carries each big cube of two cells onto the
    // next one; nothing else moves.
    let third = jam.compose[jam.steps[1] as usize][jam.steps[0] as usize];
    let mut traded = PoseState::solved(&p);
    for group in jam.bandages.iter().filter(|g| g.len() == 2) {
        for &piece in group {
            traded.poses[piece] = third;
        }
    }
    assert!(traded.is_solved(&p));
    let apart = compile(&painted_apart()).unwrap();
    let mut traded_apart = PoseState::solved(&apart);
    for group in apart.jamming.as_ref().unwrap().bandages.iter() {
        if group.len() == 2 {
            for &piece in group {
                traded_apart.poses[piece] = third;
            }
        }
    }
    assert!(!traded_apart.is_solved(&apart));
}

#[test]
fn the_compiler_checks_the_paints() {
    let mut on_nothing = pocket_cube();
    on_nothing.paints[0]
        .within
        .push(Plane::new(Vec3::new(1.0, 0.0, 0.0), -5.0));
    assert!(
        compile(&on_nothing)
            .unwrap_err()
            .0
            .contains("covers no sticker")
    );
    let mut no_face = pocket_cube();
    no_face.paints[0].face = 99;
    assert!(compile(&no_face).unwrap_err().0.contains("no face"));
    let mut plain = twistforge_core::cube::cube(3).unwrap();
    plain.paints = pocket_cube().paints;
    assert!(
        compile(&plain)
            .unwrap_err()
            .0
            .contains("only for a jamming puzzle")
    );
}

#[test]
fn it_has_a_sixth_of_the_bandaged_cubes_states() {
    let p = pocket();
    let table = PoseTable::build(&p, &mut keep_going).unwrap();
    assert_eq!(table.len(), 41_760);
    assert!(table.optimal);
}

#[test]
#[ignore = "builds two tables of 250 560 states: run in release"]
fn painted_apart_it_has_the_bandaged_cubes_states() {
    let cube =
        compile(&bandaged_cube("Pocket Cube as a bandaged 3×3×3", &AS_A_BANDAGED_CUBE).unwrap())
            .unwrap();
    let bandaged = PoseTable::build(&cube, &mut keep_going).unwrap();
    assert_eq!(bandaged.len(), 250_560);
    let apart = compile(&painted_apart()).unwrap();
    let painted = PoseTable::build(&apart, &mut keep_going).unwrap();
    assert_eq!(painted.len(), bandaged.len());
    // 3! ways to place the three that look alike.
    assert_eq!(painted.len(), 6 * 41_760);
}

#[test]
fn scrambles_are_possible_and_solved_optimally() {
    let p = pocket();
    let solvers = Solvers::new();
    for seed in 0..10 {
        let moves = jam::scramble(&p, seed, p.scramble_length);
        let mut state = PoseState::solved(&p);
        jam::apply_moves(&p, &mut state, &moves).unwrap();
        assert!(!state.is_solved(&p), "seed {seed}");
        let solution = solvers
            .solve_poses(&p, &state, Method::Auto, &mut keep_going)
            .unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        assert_eq!(solution.method, Method::Optimal);
        assert!(solution.optimal);
        assert!(solution.turns.len() <= moves.len(), "seed {seed}");
        // Every move of the solution is made with the full rules, and the last one solves it.
        for (i, t) in solution.turns.iter().enumerate() {
            assert!(!state.is_solved(&p), "seed {seed}: solved before move {i}");
            state.turn(&p, t).unwrap();
        }
        assert!(state.is_solved(&p), "seed {seed}");
    }
}
