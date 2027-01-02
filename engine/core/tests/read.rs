//! Reading a state off its look ([`twistforge_core::read`]).
//!
//! The oracle: the look of a scrambled puzzle, its colours renamed to arbitrary labels and the
//! puzzle held in any orientation, reads back to a state that shows exactly those labels, and the
//! setup made from it shows them too; and each kind of fault a person makes when copying a real
//! puzzle (a sticker misread, a corner twisted, an edge flipped, two pieces swapped) is refused as
//! that fault.

use std::ops::ControlFlow;
use std::time::Instant;

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::cube::cube;
use twistforge_core::definition::PuzzleDefinition;
use twistforge_core::icosahedron::{face_icosahedron, vertex_icosahedron};
use twistforge_core::megaminx::megaminx;
use twistforge_core::notation::apply;
use twistforge_core::octahedron::{face_octahedron, vertex_octahedron};
use twistforge_core::pyraminx::pyraminx;
use twistforge_core::read::{Assembled, Problem, Reader, setup};
use twistforge_core::rng::Rng;
use twistforge_core::scramble::scramble;
use twistforge_core::skewb::skewb;
use twistforge_core::solve::Solvers;
use twistforge_core::solve::moves::apply_turns;
use twistforge_core::state::State;

/// A compiled puzzle with its reader.
struct Setup {
    puzzle: CompiledPuzzle,
    appearance: Appearance,
    reader: Reader,
}

/// Compiles `definition` and prepares reading it.
fn prepare(definition: PuzzleDefinition) -> Setup {
    let puzzle = compile(&definition).unwrap();
    let appearance = Appearance::plain(&puzzle);
    let reader = Reader::new(&puzzle, &appearance).unwrap();
    Setup {
        puzzle,
        appearance,
        reader,
    }
}

/// The look of `puzzle` after `length` random moves from `seed`, as colours per sticker.
fn scrambled_look(s: &Setup, seed: u64, length: u32) -> Vec<u16> {
    let mut state = State::solved(&s.puzzle);
    apply(&s.puzzle, &mut state, &scramble(&s.puzzle, seed, length));
    state.look(&s.puzzle, &s.appearance).colours
}

/// The colours renamed to labels by a random one-to-one renaming (labels far from the colour
/// numbers, so that a mix-up of the two shows).
fn renamed(look: &[u16], seed: u64) -> Vec<Option<u16>> {
    let colours = look.iter().map(|&c| c as usize + 1).max().unwrap();
    let mut names: Vec<u16> = (0..colours as u16).map(|c| 100 + 3 * c).collect();
    let mut rng = Rng::new(seed);
    for i in (1..names.len()).rev() {
        names.swap(i, rng.below(i + 1));
    }
    look.iter().map(|&c| Some(names[c as usize])).collect()
}

/// Reads `labels` and checks that the state shows them, through the colours the reading says
/// each label stands for.
fn reads(s: &Setup, labels: &[Option<u16>]) -> State {
    let reading = s
        .reader
        .read(&s.puzzle, labels)
        .unwrap_or_else(|p| panic!("{}: {p:?}", s.puzzle.name));
    let look = reading.state.look(&s.puzzle, &s.appearance).colours;
    let turned = s.puzzle.rotations[reading.rotation].images();
    for (sticker, &shown) in look.iter().enumerate() {
        let label = labels[turned[sticker] as usize];
        assert_eq!(
            reading.colours[label.unwrap() as usize],
            shown,
            "{}: sticker {sticker}",
            s.puzzle.name
        );
    }
    reading.state
}

/// Reads `labels`, makes the setup, and checks that the setup shows the same look up to its
/// renaming of colours.
fn reads_with_setup(s: &Setup, labels: &[Option<u16>]) {
    let state = reads(s, labels);
    let solvers = Solvers::new();
    let (turns, rename) = setup(&s.puzzle, &s.appearance, &solvers, &state, &mut |_| {
        ControlFlow::Continue(())
    })
    .unwrap();
    let mut made = State::solved(&s.puzzle);
    apply_turns(&s.puzzle, &mut made, &turns);
    let want = state.look(&s.puzzle, &s.appearance).colours;
    let have = made.look(&s.puzzle, &s.appearance).colours;
    for (h, w) in have.iter().zip(&want) {
        assert_eq!(rename[*h as usize], *w, "{}", s.puzzle.name);
    }
}

/// The whole look seen with the puzzle turned in space by each of its rotations: the colour at
/// sticker `r(s)` is the one that was at `s`.
fn rotated_looks(s: &Setup, look: &[u16]) -> Vec<Vec<u16>> {
    s.puzzle
        .rotations
        .iter()
        .map(|r| {
            let mut out = vec![0; look.len()];
            for (from, &to) in r.images().iter().enumerate() {
                out[to as usize] = look[from];
            }
            out
        })
        .collect()
}

/// The stickers of each piece of an orbit whose pieces have `stickers` stickers, leaving out the
/// reference piece.
fn pieces_with(s: &Setup, stickers: usize) -> Vec<Vec<usize>> {
    s.puzzle
        .orbits
        .iter()
        .filter(|o| o.stickers_per_piece == stickers)
        .flat_map(|o| o.pieces.iter())
        .filter(|&&p| p != s.puzzle.reference_piece)
        .map(|&p| s.puzzle.pieces[p].stickers.clone())
        .collect()
}

/// Rotates the labels of one piece's stickers by one step.
fn twist(labels: &mut [Option<u16>], stickers: &[usize]) {
    let first = labels[stickers[0]];
    for w in 0..stickers.len() - 1 {
        labels[stickers[w]] = labels[stickers[w + 1]];
    }
    labels[*stickers.last().unwrap()] = first;
}

#[test]
fn scrambled_puzzles_of_every_group_family_read_back() {
    let mut definitions = vec![];
    for n in 2..=7 {
        definitions.push(cube(n).unwrap());
    }
    for n in 3..=5 {
        definitions.push(pyraminx(n).unwrap());
    }
    definitions.push(megaminx(3).unwrap());
    definitions.push(megaminx(5).unwrap());
    definitions.push(face_octahedron(3).unwrap());
    definitions.push(vertex_octahedron(3).unwrap());
    definitions.push(face_icosahedron(2).unwrap());
    definitions.push(vertex_icosahedron(3).unwrap());
    definitions.push(skewb());
    for definition in definitions {
        let started = Instant::now();
        let s = prepare(definition);
        let prepared = started.elapsed();
        for seed in 0..4 {
            let look = scrambled_look(&s, seed, 200);
            reads(&s, &renamed(&look, seed));
        }
        println!(
            "{}: reader {:.0?}, four reads {:.0?}",
            s.puzzle.name,
            prepared,
            started.elapsed() - prepared
        );
    }
}

#[test]
fn big_cubes_read_back() {
    for n in [8, 10] {
        let started = Instant::now();
        let s = prepare(cube(n).unwrap());
        let look = scrambled_look(&s, 7, 400);
        reads(&s, &renamed(&look, 7));
        println!("{n}×{n}×{n}: {:.0?}", started.elapsed());
    }
}

#[test]
fn a_puzzle_held_in_any_orientation_reads() {
    for definition in [cube(3).unwrap(), cube(4).unwrap(), megaminx(3).unwrap()] {
        let s = prepare(definition);
        let look = scrambled_look(&s, 11, 100);
        for (i, turned) in rotated_looks(&s, &look).iter().enumerate() {
            reads(&s, &renamed(turned, i as u64));
        }
    }
}

#[test]
fn the_setup_shows_what_was_read() {
    for definition in [
        cube(2).unwrap(),
        cube(3).unwrap(),
        cube(4).unwrap(),
        pyraminx(3).unwrap(),
    ] {
        let s = prepare(definition);
        for seed in 0..3 {
            let look = scrambled_look(&s, seed, 60);
            for turned in rotated_looks(&s, &look).iter().step_by(5) {
                reads_with_setup(&s, &renamed(turned, seed));
            }
        }
    }
}

#[test]
fn the_solved_puzzle_reads_as_solved() {
    let s = prepare(cube(3).unwrap());
    let look = State::solved(&s.puzzle)
        .look(&s.puzzle, &s.appearance)
        .colours;
    let state = reads(&s, &renamed(&look, 3));
    assert_eq!(state, State::solved(&s.puzzle));
}

#[test]
fn a_sticker_not_seen_is_reported() {
    let s = prepare(cube(3).unwrap());
    let mut labels = renamed(&scrambled_look(&s, 1, 30), 1);
    labels[5] = None;
    labels[17] = None;
    assert_eq!(
        s.reader.read(&s.puzzle, &labels),
        Err(vec![Problem::Unreadable {
            stickers: vec![5, 17]
        }])
    );
}

#[test]
fn a_misread_sticker_is_a_count_problem() {
    let s = prepare(cube(3).unwrap());
    let mut labels = renamed(&scrambled_look(&s, 2, 30), 2);
    let other = labels.iter().find(|&&l| l != labels[0]).copied().unwrap();
    labels[0] = other;
    match s.reader.read(&s.puzzle, &labels).unwrap_err().as_slice() {
        [Problem::Counts { stickers }] => {
            assert!(stickers.contains(&0));
            assert_eq!(
                stickers.len(),
                9 + 9,
                "the label seen too often and the one too rarely"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_swapped_stickers_of_different_pieces_are_piece_problems() {
    let s = prepare(cube(3).unwrap());
    let mut labels = renamed(&scrambled_look(&s, 3, 30), 3);
    let edges = pieces_with(&s, 2);
    let (a, b) = (edges[0][0], edges[3][1]);
    assert_ne!(labels[a], labels[b]);
    labels.swap(a, b);
    let problems = s.reader.read(&s.puzzle, &labels).unwrap_err();
    assert!(
        problems
            .iter()
            .all(|p| matches!(p, Problem::Piece { .. } | Problem::Duplicate { .. })),
        "{problems:?}"
    );
    let rung: Vec<usize> = problems
        .iter()
        .flat_map(|p| match p {
            Problem::Piece { stickers } | Problem::Duplicate { stickers } => stickers.clone(),
            _ => vec![],
        })
        .collect();
    assert!(rung.contains(&a) || rung.contains(&b), "{problems:?}");
}

#[test]
fn a_twisted_corner_is_an_orientation_problem() {
    let s = prepare(cube(3).unwrap());
    let mut labels = renamed(&scrambled_look(&s, 4, 30), 4);
    let corner = &pieces_with(&s, 3)[2];
    twist(&mut labels, corner);
    match s.reader.read(&s.puzzle, &labels).unwrap_err().as_slice() {
        [Problem::Orientation { stickers }] => {
            assert_eq!(stickers.len(), 24);
            assert!(stickers.contains(&corner[0]));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_flipped_edge_is_an_orientation_problem() {
    let s = prepare(cube(3).unwrap());
    let mut labels = renamed(&scrambled_look(&s, 5, 30), 5);
    twist(&mut labels, &pieces_with(&s, 2)[4]);
    match s.reader.read(&s.puzzle, &labels).unwrap_err().as_slice() {
        [Problem::Orientation { stickers }] => assert_eq!(stickers.len(), 24),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_swapped_edges_are_a_parity_problem() {
    let s = prepare(cube(3).unwrap());
    let mut labels = renamed(&scrambled_look(&s, 6, 30), 6);
    let edges = pieces_with(&s, 2);
    for j in 0..2 {
        labels.swap(edges[1][j], edges[5][j]);
    }
    match s.reader.read(&s.puzzle, &labels).unwrap_err().as_slice() {
        [Problem::Parity { stickers }] => assert_eq!(stickers.len(), 24 + 24),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_colour_scheme_other_than_the_apps_reads() {
    // Swapping the colours of two opposite faces gives the mirror-image scheme; labels are
    // matched to colours by the pieces, so it reads like any other.
    let s = prepare(cube(3).unwrap());
    let look = scrambled_look(&s, 8, 30);
    let opposite = opposite_face(&s, 0);
    let swapped: Vec<u16> = look
        .iter()
        .map(|&c| match c {
            0 => opposite,
            c if c == opposite => 0,
            c => c,
        })
        .collect();
    reads(&s, &renamed(&swapped, 8));
}

#[test]
fn stickers_in_mirror_image_read_as_the_mirror_image() {
    // A scan taken in a mirrored order cannot be told from a real puzzle: the mirror image of a
    // state, with two opposite colours swapped, is a state, and labels are matched to colours by
    // the pieces. So it reads; what is shown is the mirror image.
    let s = prepare(cube(3).unwrap());
    let look = scrambled_look(&s, 9, 30);
    let stickers = &s.puzzle.stickers;
    let mut mirrored = vec![0; look.len()];
    for (from, a) in stickers.iter().enumerate() {
        let distance = |k: usize| {
            let b = stickers[k].centroid;
            (b.x + a.centroid.x).powi(2)
                + (b.y - a.centroid.y).powi(2)
                + (b.z - a.centroid.z).powi(2)
        };
        let to = (0..stickers.len())
            .min_by(|&i, &j| distance(i).total_cmp(&distance(j)))
            .unwrap();
        mirrored[to] = look[from];
    }
    reads(&s, &renamed(&mirrored, 9));
}

/// The face opposite face `f`.
fn opposite_face(s: &Setup, f: usize) -> u16 {
    let faces = &s.puzzle.faces;
    (0..faces.len())
        .find(|&g| {
            let (a, b) = (faces[f].normal, faces[g].normal);
            a.x * b.x + a.y * b.y + a.z * b.z < -0.99
        })
        .unwrap() as u16
}

#[test]
fn jamming_puzzles_are_refused() {
    let p = compile(&twistforge_core::cuboid::cuboid(2, 3, 4).unwrap()).unwrap();
    assert!(Reader::new(&p, &Appearance::plain(&p)).is_err());
}

/// A look taken apart as a camera sees it: each face's labels in the order of face 0's stickers,
/// the faces in a random order and each held a random way round.
fn taken_apart(s: &Setup, labels: &[Option<u16>], seed: u64) -> Vec<Vec<u16>> {
    let first: Vec<usize> = (0..labels.len())
        .filter(|&t| s.puzzle.stickers[t].face == 0)
        .collect();
    let mut rng = Rng::new(seed);
    let mut faces: Vec<Vec<u16>> = (0..s.puzzle.faces.len())
        .map(|f| {
            let onto: Vec<_> = s
                .puzzle
                .rotations
                .iter()
                .filter(|r| s.puzzle.stickers[r.images()[first[0]] as usize].face == f)
                .collect();
            let r = onto[rng.below(onto.len())];
            first
                .iter()
                .map(|&t| labels[r.images()[t] as usize].unwrap())
                .collect()
        })
        .collect();
    for i in (1..faces.len()).rev() {
        faces.swap(i, rng.below(i + 1));
    }
    faces
}

/// The label of each face of the solved puzzle under [`renamed`] with the same seed.
fn scheme_of(s: &Setup, seed: u64) -> Vec<u16> {
    let solved = renamed(&s.appearance.colours, seed);
    (0..s.puzzle.faces.len())
        .map(|f| {
            let t = (0..solved.len())
                .find(|&t| s.puzzle.stickers[t].face == f)
                .unwrap();
            solved[t].unwrap()
        })
        .collect()
}

/// The look of each way found, as one label per sticker.
fn looks_of(found: &Assembled, faces: &[Vec<u16>]) -> Vec<Vec<u16>> {
    let seen = faces.concat();
    found
        .ways
        .iter()
        .map(|way| way.iter().map(|&i| seen[i]).collect())
        .collect()
}

/// Whether two looks are one puzzle turned whole.
fn same_puzzle(s: &Setup, a: &[u16], b: &[Option<u16>]) -> bool {
    s.puzzle
        .rotations
        .iter()
        .any(|r| (0..a.len()).all(|t| Some(a[r.images()[t] as usize]) == b[t]))
}

#[test]
fn puts_scrambled_faces_together_nearly_always_in_one_way() {
    for size in 2..=7 {
        let s = prepare(cube(size).unwrap());
        let mut ways = Vec::new();
        let mut slowest = std::time::Duration::ZERO;
        for seed in 0..40 {
            let labels = renamed(&scrambled_look(&s, seed, 60), seed + 1);
            let faces = taken_apart(&s, &labels, seed + 2);
            let start = Instant::now();
            let found = s
                .reader
                .assemble(&s.puzzle, &faces, Some(&scheme_of(&s, seed + 1)), 8)
                .unwrap();
            assert!(found.complete, "{size} seed {seed}");
            assert!(
                looks_of(&found, &faces)
                    .iter()
                    .any(|l| same_puzzle(&s, l, &labels)),
                "{size} seed {seed}: {} ways, none the puzzle",
                found.ways.len()
            );
            slowest = slowest.max(start.elapsed());
            assert!(found.in_scheme, "{size} seed {seed}");
            ways.push(found.ways.len());
        }
        println!("cube {size}: ways {ways:?}, slowest {slowest:?}");
    }
}

#[test]
fn a_misread_sticker_fits_nowhere() {
    let s = prepare(cube(3).unwrap());
    for seed in 0..20 {
        let labels = renamed(&scrambled_look(&s, seed, 40), seed);
        let mut faces = taken_apart(&s, &labels, seed);
        // Two stickers of different colours on different faces trade places.
        let (a, b) = (0..9)
            .flat_map(|a| (0..9).map(move |b| (a, b)))
            .find(|&(a, b)| faces[0][a] != faces[1][b])
            .unwrap();
        let (x, y) = (faces[0][a], faces[1][b]);
        faces[0][a] = y;
        faces[1][b] = x;
        let found = s
            .reader
            .assemble(&s.puzzle, &faces, Some(&scheme_of(&s, seed)), 8)
            .unwrap();
        assert!(found.ways.is_empty(), "seed {seed}");
    }
}

#[test]
fn a_solved_cube_fits_in_every_order_of_its_faces() {
    let s = prepare(cube(3).unwrap());
    let labels = renamed(&s.appearance.colours, 3);
    let found = s
        .reader
        .assemble(&s.puzzle, &taken_apart(&s, &labels, 4), None, 100)
        .unwrap();
    assert!(!found.in_scheme);
    // Six colours on six faces, up to the 24 ways to hold a cube.
    assert_eq!(found.ways.len(), 720 / 24);
    // Knowing its colours leaves one.
    let found = s
        .reader
        .assemble(
            &s.puzzle,
            &taken_apart(&s, &labels, 4),
            Some(&scheme_of(&s, 3)),
            100,
        )
        .unwrap();
    assert!(found.in_scheme);
    assert_eq!(found.ways.len(), 1);
}

/// How often the faces alone leave a choice late in a solve: printed, with the one thing that
/// must hold, that the puzzle itself is always among the ways.
#[test]
fn nearly_solved_cubes_are_among_the_ways_found() {
    let s = prepare(cube(3).unwrap());
    for alg in [
        "R",
        "R U",
        "R U R' U'",
        "R U R' U R U2 R'",
        "R U R' U' R' F R2 U' R' U' R U R' F'",
        "F R U R' U' F'",
        "M2 U M2 U2 M2 U M2",
        "R2 L2 U2 D2 F2 B2",
    ] {
        let mut state = State::solved(&s.puzzle);
        let moves = twistforge_core::notation::parse(&s.puzzle, alg).unwrap();
        apply(&s.puzzle, &mut state, &moves);
        let labels = renamed(&state.look(&s.puzzle, &s.appearance).colours, 5);
        let faces = taken_apart(&s, &labels, 6);
        let start = Instant::now();
        let found = s
            .reader
            .assemble(&s.puzzle, &faces, Some(&scheme_of(&s, 5)), 100)
            .unwrap();
        println!("{alg}: {} ways, {:?}", found.ways.len(), start.elapsed());
        assert!(
            looks_of(&found, &faces)
                .iter()
                .any(|l| same_puzzle(&s, l, &labels))
        );
    }
}
