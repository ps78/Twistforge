//! Move algebra on every cube size (design.md, "Testing strategy").
//!
//! The compiled puzzle describes each move twice: as a sticker permutation (for the renderer)
//! and as per-orbit transforms (for states and solvers). These tests check that the two always
//! agree, that every layer move has its axis's order, and that a sequence followed by its
//! inverse is nothing.

use twistforge_core::appearance::Appearance;
use twistforge_core::compile::compile;
use twistforge_core::cube::cube;
use twistforge_core::notation::{self, Move, MoveKind};
use twistforge_core::perm::Permutation;
use twistforge_core::rng::Rng;
use twistforge_core::state::{SolvedLooks, State};

#[test]
fn both_views_of_a_move_agree_on_random_sequences() {
    let mut rng = Rng::new(2026);
    for n in 2..=10 {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        let appearance = Appearance::plain(&puzzle);
        let mut state = State::solved(&puzzle);
        let mut stickers = Permutation::identity(puzzle.stickers.len());
        for _ in 0..200 {
            let m = &puzzle.moves[rng.below(puzzle.moves.len())];
            state.apply_layer(&puzzle, m);
            stickers = stickers.then(&m.stickers);
        }
        let look = state.look(&puzzle, &appearance);
        for (sticker, &position) in stickers.images().iter().enumerate() {
            assert_eq!(
                look.colours[position as usize], appearance.colours[sticker],
                "{n}×{n}×{n}, sticker {sticker}"
            );
        }
    }
}

#[test]
fn every_layer_move_has_the_order_of_its_axis() {
    for n in 2..=10 {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        for m in &puzzle.moves {
            assert_eq!(m.stickers.order(), 4, "{n}×{n}×{n}");
            let mut state = State::solved(&puzzle);
            for _ in 0..4 {
                state.apply_layer(&puzzle, m);
            }
            assert_eq!(
                state,
                State::solved(&puzzle),
                "{n}×{n}×{n}: four turns of a layer"
            );
        }
    }
}

#[test]
fn a_random_sequence_and_its_inverse_cancel() {
    let mut rng = Rng::new(7);
    for n in 2..=10 {
        let puzzle = compile(&cube(n).unwrap()).unwrap();
        let appearance = Appearance::plain(&puzzle);
        let solved = SolvedLooks::new(&puzzle, &appearance);
        let faces = ['R', 'L', 'U', 'D', 'F', 'B'];
        let moves: Vec<Move> = (0..60)
            .map(|_| {
                let first = 1 + rng.below(n as usize) as u32;
                let last = first + rng.below((n + 1 - first) as usize) as u32;
                Move {
                    kind: MoveKind::Face,
                    letter: faces[rng.below(6)],
                    first,
                    last,
                    amount: 1 + rng.below(3) as u32,
                }
            })
            .collect();
        // Printing and parsing back gives the same moves.
        let text = notation::format(&puzzle, &moves);
        assert_eq!(notation::parse(&puzzle, &text).unwrap(), moves, "{text}");

        let mut state = State::solved(&puzzle);
        notation::apply(&puzzle, &mut state, &moves);
        assert!(!solved.is_solved(&state, &puzzle, &appearance), "{text}");
        notation::apply(&puzzle, &mut state, &notation::invert(&puzzle, &moves));
        assert_eq!(state, State::solved(&puzzle), "{text}");

        // Simplifying never changes what a sequence does.
        let mut plain = State::solved(&puzzle);
        notation::apply(&puzzle, &mut plain, &moves);
        let mut simple = State::solved(&puzzle);
        notation::apply(&puzzle, &mut simple, &notation::simplify(&puzzle, &moves));
        assert_eq!(plain, simple, "{text}");
    }
}

#[test]
fn the_notation_guide_names_each_move_a_person_reads_the_notation_by() {
    use twistforge_core::cuboid::{CubeShaped, cube_shaped};
    let names = |p: &twistforge_core::compile::CompiledPuzzle| -> Vec<String> {
        notation::guide(p).iter().map(|m| m.format(p)).collect()
    };
    let three = compile(&cube(3).unwrap()).unwrap();
    assert_eq!(
        names(&three),
        ["R", "L", "U", "D", "F", "B", "M", "E", "S", "x", "y", "z"]
    );
    let five = compile(&cube(5).unwrap()).unwrap();
    assert_eq!(&names(&five)[..3], ["R", "2R", "Rw"]);
    let nine = compile(&cube(9).unwrap()).unwrap();
    assert_eq!(&names(&nine)[..4], ["R", "2R", "Rw", "3Rw"]);
    // The 3×3×5 cube: U is the thin top slice, Uw the regular top third; the sides are a 3×3×3's.
    let p = compile(&cube_shaped(CubeShaped::ThreeByThreeByFive)).unwrap();
    let guide = notation::guide(&p);
    let named = |text: &str| {
        let m = guide.iter().find(|m| m.format(&p) == text).expect(text);
        let t = m.turn(&p);
        (t.axis, *t.layers.start(), *t.layers.end(), t.amount)
    };
    assert_eq!(named("U"), (1, 0, 0, 1));
    assert_eq!(named("2U"), (1, 1, 1, 1));
    assert_eq!(named("Uw"), (1, 0, 1, 1));
    assert_eq!(named("Dw"), (1, 3, 4, 3));
    assert_eq!(named("R"), (0, 0, 0, 1));
    assert!(guide.iter().all(|m| m.format(&p) != "2R"));
    // Every name in the guide reads back as itself.
    for m in &guide {
        assert_eq!(notation::parse(&p, &m.format(&p)).unwrap(), [*m]);
    }
}

#[test]
fn every_family_names_its_guide_moves_so_they_read_back() {
    use twistforge_core::cuboid::cuboid;
    use twistforge_core::icosahedron::{face_icosahedron, vertex_icosahedron};
    use twistforge_core::megaminx::megaminx;
    use twistforge_core::octahedron::{face_octahedron, vertex_octahedron};
    use twistforge_core::pyraminx::pyraminx;
    let definitions = [
        pyraminx(3).unwrap(),
        pyraminx(6).unwrap(),
        megaminx(3).unwrap(),
        megaminx(7).unwrap(),
        face_octahedron(3).unwrap(),
        vertex_octahedron(5).unwrap(),
        face_icosahedron(2).unwrap(),
        vertex_icosahedron(3).unwrap(),
        cuboid(2, 3, 4).unwrap(),
    ];
    for definition in definitions {
        let p = compile(&definition).unwrap();
        let guide = notation::guide(&p);
        assert!(!guide.is_empty(), "{}", p.name);
        for m in &guide {
            let text = m.format(&p);
            let read =
                notation::parse(&p, &text).unwrap_or_else(|e| panic!("{}: {text}: {e:?}", p.name));
            assert_eq!(read.len(), 1, "{}: {text}", p.name);
            assert_eq!(read[0].turn(&p), m.turn(&p), "{}: {text}", p.name);
        }
    }
    let p = compile(&pyraminx(3).unwrap()).unwrap();
    let names: Vec<String> = notation::guide(&p).iter().map(|m| m.format(&p)).collect();
    assert!(
        names.contains(&"R".to_owned()) && names.contains(&"r".to_owned()),
        "{names:?}"
    );
}
