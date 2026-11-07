//! The octahedra and icosahedra, each turned about its faces or its vertices, through the whole
//! engine for every size offered: shapes, move algebra, notation, scrambles, the generators' cut
//! rules and the solvers. As for the Pyraminx and the Megaminx (`families.rs`), none of the four
//! families has code of its own outside its generator.
//!
//! `cargo test --release -p twistforge-core --test polyhedra -- --include-ignored --nocapture`
//! prints the solution lengths and times that docs/m4-plan.md records.

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::definition::PuzzleDefinition;
use twistforge_core::icosahedron::{
    MAX_FACE_ICOSAHEDRON_SIZE, MAX_VERTEX_ICOSAHEDRON_SIZE, MIN_FACE_ICOSAHEDRON_SIZE,
    MIN_VERTEX_ICOSAHEDRON_SIZE, face_icosahedron, vertex_icosahedron,
};
use twistforge_core::megaminx::megaminx;
use twistforge_core::notation::{self, Move, MoveKind};
use twistforge_core::octahedron::{
    MAX_FACE_OCTAHEDRON_SIZE, MAX_VERTEX_OCTAHEDRON_SIZE, MIN_FACE_OCTAHEDRON_SIZE,
    MIN_VERTEX_OCTAHEDRON_SIZE, face_octahedron, vertex_octahedron,
};
use twistforge_core::rng::Rng;
use twistforge_core::scramble::scramble;
use twistforge_core::solve::moves::apply_turns;
use twistforge_core::solve::{Method, SolveError, Solvers};
use twistforge_core::state::{SolvedLooks, State};

type Generator = fn(u32) -> Result<PuzzleDefinition, String>;

/// Every family with the sizes it offers.
fn families() -> Vec<(Generator, Vec<u32>)> {
    vec![
        (
            face_octahedron,
            (MIN_FACE_OCTAHEDRON_SIZE..=MAX_FACE_OCTAHEDRON_SIZE).collect(),
        ),
        (
            vertex_octahedron,
            (MIN_VERTEX_OCTAHEDRON_SIZE..=MAX_VERTEX_OCTAHEDRON_SIZE)
                .step_by(2)
                .collect(),
        ),
        (
            face_icosahedron,
            (MIN_FACE_ICOSAHEDRON_SIZE..=MAX_FACE_ICOSAHEDRON_SIZE).collect(),
        ),
        (
            vertex_icosahedron,
            (MIN_VERTEX_ICOSAHEDRON_SIZE..=MAX_VERTEX_ICOSAHEDRON_SIZE).collect(),
        ),
    ]
}

fn every_size() -> Vec<CompiledPuzzle> {
    families()
        .into_iter()
        .flat_map(|(generate, sizes)| sizes.into_iter().map(move |n| generate(n).unwrap()))
        .map(|d| compile(&d).unwrap())
        .collect()
}

/// (pieces, stickers per piece, orientations) of every orbit, sorted.
fn shape(p: &CompiledPuzzle) -> Vec<(usize, usize, u32)> {
    let mut s: Vec<(usize, usize, u32)> = p
        .orbits
        .iter()
        .map(|o| (o.pieces.len(), o.stickers_per_piece, o.orientations))
        .collect();
    s.sort();
    s
}

#[test]
fn the_classic_sizes_have_the_right_shape() {
    // The Skewb Diamond: six corners of four stickers, eight face centres in two sets of four.
    let p = compile(&face_octahedron(2).unwrap()).unwrap();
    assert_eq!(p.name, "Skewb Diamond");
    assert_eq!(p.stickers.len(), 32);
    assert_eq!(shape(&p), [(4, 1, 3), (4, 1, 3), (6, 4, 4)]);
    // Only the turns' rotations count: the twelve of a tetrahedron, not the octahedron's 24.
    assert_eq!(p.rotations.len(), 12);
    // The FTO: nine triangles a face; corners, twelve edges and two sets of twelve centres.
    let p = compile(&face_octahedron(3).unwrap()).unwrap();
    assert_eq!(p.name, "Face-Turning Octahedron");
    assert_eq!(p.stickers.len(), 72);
    assert_eq!(shape(&p), [(6, 4, 4), (12, 1, 1), (12, 1, 1), (12, 2, 2)]);
    // Trajber's Octahedron: a 3×3×3's pieces, its corners now the face centres.
    let p = compile(&vertex_octahedron(3).unwrap()).unwrap();
    assert_eq!(p.name, "Trajber's Octahedron");
    assert_eq!(p.stickers.len(), 56);
    assert_eq!(shape(&p), [(6, 4, 4), (8, 1, 3), (12, 2, 2)]);
    assert_eq!(p.rotations.len(), 24);
    // The face-turning icosahedron of three layers: 16 stickers a face.
    let p = compile(&face_icosahedron(3).unwrap()).unwrap();
    assert_eq!(p.stickers.len(), 320);
    assert_eq!(
        shape(&p),
        [(12, 5, 5), (20, 1, 3), (30, 2, 2), (60, 1, 1), (60, 2, 2)]
    );
    assert_eq!(p.rotations.len(), 60);
    // The vertex-turning icosahedron of three layers has the Megaminx's pieces: its tips are the
    // Megaminx's centres, its face centres the Megaminx's corners.
    let p = compile(&vertex_icosahedron(3).unwrap()).unwrap();
    let m = compile(&megaminx(3).unwrap()).unwrap();
    assert_eq!(p.stickers.len(), 140);
    assert_eq!(shape(&p), [(12, 5, 5), (20, 1, 3), (30, 2, 2)]);
    assert_eq!(p.pieces.len(), m.pieces.len());
    assert_eq!(p.moves.len(), m.moves.len());
}

#[test]
fn the_vertex_turning_icosahedra_have_the_megaminx_family_pieces() {
    for n in [3, 5, 7, 9] {
        let ico = compile(&vertex_icosahedron(n).unwrap()).unwrap();
        let mega = compile(&megaminx(n).unwrap()).unwrap();
        assert_eq!(ico.pieces.len(), mega.pieces.len(), "{n}");
        let sizes = |p: &CompiledPuzzle| {
            let mut s: Vec<usize> = p.orbits.iter().map(|o| o.pieces.len()).collect();
            s.sort();
            s
        };
        assert_eq!(sizes(&ico), sizes(&mega), "{n}");
    }
}

#[test]
fn face_turning_octahedra_have_a_triangular_grid() {
    for n in MIN_FACE_OCTAHEDRON_SIZE..=MAX_FACE_OCTAHEDRON_SIZE {
        let p = compile(&face_octahedron(n).unwrap()).unwrap();
        assert_eq!(p.stickers.len() as u32, 8 * n * n, "{}", p.name);
        assert_eq!(p.moves.len() as u32, 4 * n, "{}", p.name);
    }
}

#[test]
fn sizes_out_of_range_are_rejected() {
    for n in [0, 1, MAX_FACE_OCTAHEDRON_SIZE + 1] {
        assert!(face_octahedron(n).is_err(), "{n}");
    }
    // Even vertex-turning octahedra would cut along every edge of the solid.
    for n in [1, 2, 4, 6, 8, 10, 11] {
        assert!(vertex_octahedron(n).is_err(), "{n}");
    }
    for n in [0, 1, MAX_FACE_ICOSAHEDRON_SIZE + 1] {
        assert!(face_icosahedron(n).is_err(), "{n}");
    }
    for n in [0, 1, MAX_VERTEX_ICOSAHEDRON_SIZE + 1] {
        assert!(vertex_icosahedron(n).is_err(), "{n}");
    }
}

/// The cut rules leave no coincidences: moving every cut a little changes no sticker and no
/// piece. Where three cut lines met in one point, or a cut passed through a vertex, a sticker
/// would be a point, and one side or the other of the nudge would show it. (The first rule for the
/// vertex-turning icosahedron put the 8-layer puzzle's first cut at `t = 3/4`, where it did.)
///
/// The face-turning octahedron is left out on purpose: its equal slabs make the triangular grid
/// of the FTO, in which three lines meet at every grid point, as on a Pyraminx. A cut through the
/// centre is left where it is: it lies there by symmetry.
#[test]
fn nudging_the_cuts_changes_nothing() {
    let nudged: Vec<(Generator, Vec<u32>)> = families().into_iter().skip(1).collect();
    for (generate, sizes) in nudged {
        for n in sizes {
            let base = compile(&generate(n).unwrap()).unwrap();
            for factor in [0.997, 1.003] {
                let mut d = generate(n).unwrap();
                for axis in &mut d.axes {
                    for cut in &mut axis.cuts {
                        *cut *= factor;
                    }
                }
                let p = compile(&d).unwrap();
                assert_eq!(
                    (p.stickers.len(), p.pieces.len()),
                    (base.stickers.len(), base.pieces.len()),
                    "{} nudged by {factor}",
                    base.name
                );
            }
        }
    }
}

#[test]
fn every_layer_move_has_the_order_of_its_axis() {
    for puzzle in every_size() {
        for m in &puzzle.moves {
            let order = puzzle.axes[m.axis].order;
            assert_eq!(m.stickers.order(), u64::from(order), "{}", puzzle.name);
        }
    }
}

#[test]
fn a_random_sequence_and_its_inverse_cancel() {
    let mut rng = Rng::new(11);
    for puzzle in every_size() {
        let appearance = Appearance::plain(&puzzle);
        let solved = SolvedLooks::new(&puzzle, &appearance);
        let letters: Vec<char> = puzzle.notation.faces.iter().map(|t| t.letter).collect();
        let layers = puzzle.axes[0].layer_count() as u32;
        let moves: Vec<Move> = (0..60)
            .map(|_| {
                let first = 1 + rng.below(layers as usize) as u32;
                let last = first + rng.below((layers + 1 - first) as usize) as u32;
                Move {
                    kind: MoveKind::Face,
                    letter: letters[rng.below(letters.len())],
                    first,
                    last,
                    amount: 1 + rng.below(puzzle.axes[0].order as usize - 1) as u32,
                }
            })
            .collect();
        let text = notation::format(&puzzle, &moves);
        assert_eq!(
            notation::parse(&puzzle, &text).unwrap(),
            moves,
            "{}: {text}",
            puzzle.name
        );
        let mut state = State::solved(&puzzle);
        notation::apply(&puzzle, &mut state, &moves);
        assert!(!solved.is_solved(&state, &puzzle, &appearance), "{text}");
        notation::apply(&puzzle, &mut state, &notation::invert(&puzzle, &moves));
        assert_eq!(state, State::solved(&puzzle), "{text}");
    }
}

#[test]
fn every_face_has_a_letter_and_opposite_faces_share_an_axis() {
    for puzzle in every_size() {
        let letters: Vec<char> = puzzle.notation.faces.iter().map(|t| t.letter).collect();
        let mut unique = letters.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), letters.len(), "{}", puzzle.name);
        assert_eq!(letters.len(), 2 * puzzle.axes.len(), "{}", puzzle.name);
        // Three turns of a face axis, or five of a vertex axis, are no turn at all.
        let appearance = Appearance::plain(&puzzle);
        let solved = SolvedLooks::new(&puzzle, &appearance);
        for t in &puzzle.notation.faces {
            let order = puzzle.axes[t.axis].order as usize;
            let text = vec![t.letter.to_string(); order].join(" ");
            let mut s = State::solved(&puzzle);
            notation::apply(&puzzle, &mut s, &notation::parse(&puzzle, &text).unwrap());
            assert!(solved.is_solved(&s, &puzzle, &appearance), "{text}");
        }
    }
}

#[test]
fn the_fto_reads_its_usual_face_names() {
    let p = compile(&face_octahedron(3).unwrap()).unwrap();
    let names: Vec<&str> = p.faces.iter().map(|f| f.name.as_str()).collect();
    for name in ["U", "F", "BR", "BL", "D", "B", "L", "R"] {
        assert!(names.contains(&name), "{name}");
    }
    let read = |text: &str| notation::format(&p, &notation::parse(&p, text).unwrap());
    // BR and BL are typed G and H, as on the Megaminx.
    assert_eq!(read("U F' G H' D B' L R"), "U F' G H' D B' L R");
    // Opposite faces turn the same axis from either end.
    let turn = |text: &str| notation::parse(&p, text).unwrap()[0].turn(&p);
    assert_eq!(turn("U").axis, turn("D").axis);
    assert_eq!(turn("F").axis, turn("B").axis);
    assert_eq!(turn("G").axis, turn("L").axis);
    assert_eq!(turn("H").axis, turn("R").axis);
}

#[test]
fn scrambles_mix_every_size() {
    for puzzle in every_size() {
        let appearance = Appearance::plain(&puzzle);
        let solved = SolvedLooks::new(&puzzle, &appearance);
        let a = scramble(&puzzle, 5, puzzle.scramble_length);
        assert_eq!(a.len(), puzzle.scramble_length as usize, "{}", puzzle.name);
        let mut s = State::solved(&puzzle);
        notation::apply(&puzzle, &mut s, &a);
        assert!(
            !solved.is_solved(&s, &puzzle, &appearance),
            "{}",
            puzzle.name
        );
    }
}

fn solve_all(p: &CompiledPuzzle, count: u64) -> Vec<usize> {
    let look = Appearance::plain(p);
    let looks = SolvedLooks::new(p, &look);
    let solvers = Solvers::new();
    let started = Instant::now();
    let mut first = None;
    let mut lengths = Vec::new();
    for seed in 0..count {
        let mut state = State::solved(p);
        notation::apply(p, &mut state, &scramble(p, 1000 + seed, p.scramble_length));
        let t = Instant::now();
        let solution = solvers
            .solve(p, &look, &state, Method::Auto, &mut |_| {
                ControlFlow::Continue(())
            })
            .unwrap_or_else(|e| panic!("{} seed {seed}: {e:?}", p.name));
        first.get_or_insert(t.elapsed());
        assert_eq!(solution.method, Method::Commutator);
        let mut s = state.clone();
        apply_turns(p, &mut s, &solution.turns);
        assert!(looks.is_solved(&s, p, &look), "{} seed {seed}", p.name);
        lengths.push(solution.turns.len());
    }
    println!(
        "{}: mean {:.1} turns, max {}, first {:.0?}, all {count} in {:.0?}",
        p.name,
        lengths.iter().sum::<usize>() as f64 / lengths.len() as f64,
        lengths.iter().max().unwrap(),
        first.unwrap(),
        started.elapsed()
    );
    lengths
}

#[test]
fn the_skewb_diamond_fto_and_trajbers_octahedron_are_solved() {
    for d in [face_octahedron(2), face_octahedron(3), vertex_octahedron(3)] {
        solve_all(&compile(&d.unwrap()).unwrap(), 3);
    }
}

/// Every bigger octahedron, solved and checked. The 4-layer FTO needs the parity stage in
/// stages (its corners and two sets of on-axis centres have no pure 3-cycles); searched
/// together they took about 20 s. Slow in debug builds, so this runs with `--ignored` (CI runs
/// it in release).
#[test]
#[ignore]
fn every_bigger_octahedron_is_solved() {
    for n in 4..=MAX_FACE_OCTAHEDRON_SIZE {
        solve_all(&compile(&face_octahedron(n).unwrap()).unwrap(), 3);
    }
    for n in (5..=MAX_VERTEX_OCTAHEDRON_SIZE).step_by(2) {
        solve_all(&compile(&vertex_octahedron(n).unwrap()).unwrap(), 3);
    }
}

/// The icosahedra are not solved yet, and say so at once rather than search in vain. Their
/// corners (face-turning) and tips (vertex-turning) show five orientations and have no pure
/// 3-cycle or lone twist of the forms the commutator library finds; neither do several of the
/// face-turning puzzle's edge and centre orbits. When a stronger solver arrives, this test turns
/// into the solving test above.
#[test]
fn the_icosahedra_say_they_need_a_stronger_solver() {
    for d in [face_icosahedron(3), vertex_icosahedron(3)] {
        let p = compile(&d.unwrap()).unwrap();
        let look = Appearance::plain(&p);
        let mut state = State::solved(&p);
        notation::apply(&p, &mut state, &scramble(&p, 1, 20));
        let started = Instant::now();
        let answer = Solvers::new().solve(&p, &look, &state, Method::Auto, &mut |_| {
            ControlFlow::Continue(())
        });
        match answer {
            Err(SolveError::Unavailable(message)) => {
                assert!(message.contains("stronger solver"), "{}: {message}", p.name)
            }
            other => panic!("{}: {other:?}", p.name),
        }
        // The 3-cycle library is built first; the parity stage then gives up without searching.
        assert!(started.elapsed().as_secs() < 30, "{}", p.name);
    }
}
