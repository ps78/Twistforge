//! The compiler's oracle (AGENTS.md): state counts against independent closed formulas.
//!
//! The engine finds these numbers by Schreier–Sims on the compiled moves, knowing nothing about
//! cubes or any other family. The formulas below count the same thing by hand, orbit by orbit,
//! the way the published figures are derived. A wrong cut, a missed orientation or a wrong move
//! changes the number.

use std::ops::ControlFlow;

use twistforge_core::appearance::Appearance;
use twistforge_core::bigint::BigUint;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::count::{StateCount, count_states};
use twistforge_core::cube::cube;
use twistforge_core::definition::PuzzleDefinition;
use twistforge_core::group::DEFAULT_SEED;
use twistforge_core::icosahedron::{
    MAX_FACE_ICOSAHEDRON_SIZE, MAX_VERTEX_ICOSAHEDRON_SIZE, MIN_FACE_ICOSAHEDRON_SIZE,
    MIN_VERTEX_ICOSAHEDRON_SIZE, face_icosahedron, vertex_icosahedron,
};
use twistforge_core::megaminx::megaminx;
use twistforge_core::octahedron::{
    MAX_FACE_OCTAHEDRON_SIZE, MAX_VERTEX_OCTAHEDRON_SIZE, MIN_FACE_OCTAHEDRON_SIZE,
    MIN_VERTEX_OCTAHEDRON_SIZE, face_octahedron, vertex_octahedron,
};
use twistforge_core::pyraminx::pyraminx;

/// Counts the states of the `n`-cube as `appearance` sees it.
fn count(n: u32, appearance: fn(&CompiledPuzzle) -> Appearance) -> StateCount {
    count_definition(&cube(n).unwrap(), appearance)
}

/// Compiles a definition and counts its states as `appearance` sees it.
fn count_definition(
    definition: &PuzzleDefinition,
    appearance: fn(&CompiledPuzzle) -> Appearance,
) -> StateCount {
    let puzzle = compile(definition).unwrap();
    count_states(&puzzle, &appearance(&puzzle), DEFAULT_SEED, |_| {
        ControlFlow::Continue(())
    })
    .unwrap()
}

/// Shorthand for a big integer from a machine one.
fn big(n: u64) -> BigUint {
    BigUint::from(n)
}

/// `value / divisor^times`, where the division is known to be exact.
fn divide(mut value: BigUint, divisor: u32, times: u32) -> BigUint {
    for _ in 0..times {
        let (q, r) = value.div_small(divisor);
        assert_eq!(r, 0, "the formula divides exactly");
        value = q;
    }
    value
}

/// 24! / (4!)⁶: one big-cube centre orbit, four alike centres of each colour.
fn centre_orbit() -> BigUint {
    (0..6).fold(BigUint::factorial(24), |acc, _| acc.div_small(24).0)
}

/// The number of distinct-looking states of an n×n×n, cube rotations counted once.
///
/// Even n: corners 7!·3⁶, (n−2)/2 wing orbits of 24!, ((n−2)/2)² centre orbits.
/// Odd n: corners 8!·3⁷ and middle edges 12!·2¹⁰ (parities and twists already divided out),
/// (n−3)/2 wing orbits, (n−1)(n−3)/4 centre orbits.
fn published(n: u32) -> BigUint {
    let (base, wings, centres) = if n % 2 == 0 {
        let k = (n - 2) / 2;
        (BigUint::factorial(7).mul(&big(3).pow(6)), k, k * k)
    } else {
        let corners = BigUint::factorial(8).mul(&big(3).pow(7));
        let edges = BigUint::factorial(12).mul(&big(2).pow(10));
        (corners.mul(&edges), (n - 3) / 2, (n - 1) * (n - 3) / 4)
    };
    base.mul(&BigUint::factorial(24).pow(wings))
        .mul(&centre_orbit().pow(centres))
}

#[test]
fn the_formula_matches_the_figures_everyone_quotes() {
    assert_eq!(published(2).to_string(), "3674160");
    assert_eq!(published(3).to_string(), "43252003274489856000");
    assert_eq!(
        published(4).to_string(),
        "7401196841564901869874093974498574336000000000"
    );
    assert_eq!(
        published(5).to_string(),
        "282870942277741856536180333107150328293127731985672134721536000000000000000"
    );
    assert_eq!(
        published(6).to_string(),
        "157152858401024063281013959519483771508510790313968742344694684829502629887168573442107637760000000000000000000000000"
    );
}

#[test]
fn small_cubes_have_the_published_number_of_states() {
    for n in 2..=5 {
        let c = count(n, Appearance::plain);
        assert_eq!(c.distinct, Some(published(n)), "{n}×{n}×{n}");
    }
}

#[test]
fn big_cubes_have_the_published_number_of_states() {
    for n in 6..=10 {
        let c = count(n, Appearance::plain);
        assert_eq!(c.distinct, Some(published(n)), "{n}×{n}×{n}");
    }
}

#[test]
fn telling_every_centre_apart_counts_each_arrangement() {
    // A 4×4 with numbered centres: each centre orbit is a full 24!, but the centre parity is tied
    // to the rest, which halves the total.
    let c = count(4, Appearance::plain);
    let expected = BigUint::factorial(7)
        .mul(&big(3).pow(6))
        .mul(&BigUint::factorial(24).pow(2))
        .div_small(2)
        .0;
    assert_eq!(c.order, expected);
}

#[test]
fn the_supercube_counts_centre_spins() {
    // With every centre's spin visible: 4⁶ spins, of which half are reachable.
    let c = count(3, Appearance::with_visible_spins);
    let expected = published(3).mul(&big(4).pow(6)).div_small(2).0;
    assert_eq!(c.order, expected);
    assert_eq!(c.order.to_string(), "88580102706155225088000");
    // Every piece is distinguishable, so the two counts agree.
    assert_eq!(c.distinct, Some(c.order));
}

/// The Pyraminx family as Michael Gottlieb published it ("Number of Positions of Generalized
/// Twisty Polyhedra", 2008), with `g = n − 2` twistable slices and the corners held still:
///
/// `6! · 2^(5 − g − ((g−1)² mod 3)) · 3⁴ · 12!^(g − 1 + ⌊(g−1)²/3⌋) · 3!^(−4⌊(g−1)²/3⌋) ·
/// 4!^((g−1)² mod 3)`
///
/// and the four tips on top, 3⁴. Orbit by orbit: corners (the axial pieces) twist, 3⁴; six middle
/// edges, 6!/2 · 2⁵; `g − 1` orbits of 12 wings, 12!/2 each; ⌊(g−1)²/3⌋ orbits of 12 centres,
/// three alike of each colour, 12!/3!⁴; and an orbit of four centres where `(g−1)² mod 3` is 1,
/// 4!/2. Every turn is a 3-cycle, so every orbit's permutation is even on its own.
fn pyraminx_states(n: u32) -> BigUint {
    let g = n - 2;
    let rest = (g - 1).pow(2) % 3;
    let twelves = (g - 1).pow(2) / 3;
    let numerator = BigUint::factorial(6)
        .mul(&big(3).pow(4))
        .mul(&BigUint::factorial(12).pow(g - 1 + twelves))
        .mul(&BigUint::factorial(4).pow(rest))
        .mul(&big(3).pow(4));
    // 2^(5 − g − rest), which is negative from g = 5.
    let two = 5 - i64::from(g) - i64::from(rest);
    let numerator = if two >= 0 {
        numerator.mul(&big(2).pow(two as u32))
    } else {
        divide(numerator, 2, (-two) as u32)
    };
    divide(numerator, 6, 4 * twelves)
}

#[test]
fn the_pyraminx_formula_matches_the_figures_quoted() {
    // 6!/2 edge arrangements, 2⁵ flips, 3⁴ axial twists: 933 120. The four tips twist freely.
    assert_eq!(pyraminx_states(3).to_string(), "75582720");
    // The Master Pyraminx: "2.68 × 10¹⁵" without its tips, 2.17 × 10¹⁷ with them.
    let master = pyraminx_states(4);
    assert_eq!(master.to_string(), "217225462874112000");
    assert_eq!(divide(master, 3, 4).to_string(), "2681795837952000");
}

#[test]
fn every_pyraminx_has_the_published_number_of_states() {
    for n in 3..=10 {
        let c = count_definition(&pyraminx(n).unwrap(), Appearance::plain);
        assert_eq!(c.distinct, Some(pyraminx_states(n)), "Pyraminx {n}");
    }
    // Until centres come three alike, every piece can be told apart.
    let c = count_definition(&pyraminx(4).unwrap(), Appearance::plain);
    assert_eq!(c.distinct, Some(c.order));
}

/// A Megaminx turns corners and edges by 5-cycles, which are even, so each orbit's permutation
/// is even on its own: 20!/2 · 3¹⁹ for the corners, 30!/2 · 2²⁹ for the edges. Centres never
/// change place relative to each other.
fn megaminx_states() -> BigUint {
    let corners = BigUint::factorial(20).div_small(2).0.mul(&big(3).pow(19));
    let edges = BigUint::factorial(30).div_small(2).0.mul(&big(2).pow(29));
    corners.mul(&edges)
}

#[test]
fn the_formula_matches_the_megaminx_figure_everyone_quotes() {
    assert_eq!(
        megaminx_states().to_string(),
        "100669616553523347122516032313645505168688116411019768627200000000000"
    );
}

#[test]
fn the_megaminx_has_the_published_number_of_states() {
    let c = count_definition(&megaminx(3).unwrap(), Appearance::plain);
    assert_eq!(c.order, megaminx_states());
    assert_eq!(c.distinct, Some(megaminx_states()));
}

/// The Megaminx family as Michael Gottlieb published it (2008), with `g = (n − 1)/2` cuts below
/// each face and the centres held still:
///
/// `30! · 20! · 60!^(g² − 1) · 5!^(−12g² + 12g) · 2^(28 − g) · 3¹⁹`
///
/// Orbit by orbit: the Megaminx's corners and edges; `g − 1` orbits of 60 wings, 60!/2 each; and
/// `g² − g` orbits of 60 centres, five alike of each colour, 60!/5!¹² each.
fn megaminx_family_states(n: u32) -> BigUint {
    let g = (n - 1) / 2;
    let numerator = BigUint::factorial(30)
        .mul(&BigUint::factorial(20))
        .mul(&BigUint::factorial(60).pow(g * g - 1))
        .mul(&big(2).pow(28 - g))
        .mul(&big(3).pow(19));
    divide(numerator, 120, 12 * g * (g - 1))
}

#[test]
fn the_megaminx_family_formula_matches_the_figures_quoted() {
    assert_eq!(megaminx_family_states(3), megaminx_states());
    // The Gigaminx: 3.648 × 10²⁶³.
    let giga = megaminx_family_states(5).to_string();
    assert_eq!((&giga[..4], giga.len()), ("3647", 264));
}

#[test]
fn the_gigaminx_has_the_published_number_of_states() {
    let c = count_definition(&megaminx(5).unwrap(), Appearance::plain);
    assert_eq!(c.distinct, Some(megaminx_family_states(5)));
}

#[test]
fn the_teraminx_and_petaminx_have_the_published_number_of_states() {
    for n in [7, 9] {
        let c = count_definition(&megaminx(n).unwrap(), Appearance::plain);
        assert_eq!(c.distinct, Some(megaminx_family_states(n)), "Megaminx {n}");
    }
}

/// `n! / k!^m`: an orbit of `n` one-sticker pieces, `k` alike of each of `m` colours. Swapping
/// two alike pieces changes nothing that shows, so the orbit's parity is free.
fn alike(n: u32, k: u32, m: u32) -> BigUint {
    divide(BigUint::factorial(n), (1..=k).product(), m)
}

/// `n!/2`: an orbit whose permutation is always even (every turn of an axis of order 3 or 5 is a
/// product of 3- or 5-cycles on it).
fn even(n: u32) -> BigUint {
    BigUint::factorial(n).div_small(2).0
}

/// The face-turning octahedron of `n` layers, turned about its four face axes of order 3, the
/// whole puzzle's 12 rotations counted once. Every turn is a product of 3-cycles on every orbit,
/// so each orbit's permutation is even by itself. Orbit by orbit:
///
/// - the 6 corners, four stickers each: 6!/2, and 2⁵ twists. A turn's rotations about a corner
///   are half turns, so a corner shows two of its four orientations, and an even number of
///   corners is turned over;
/// - `n − 2` orbits of 12 edge pieces, which never flip: 12!/2 each;
/// - `c₄` orbits of four centres on the face axes, one per face of one of the two sets of four
///   faces that never share an edge: 4!/2 each. They exist where `n` is not a multiple of 3, two
///   orbits then;
/// - `c₁₂` orbits of 12 centres, three alike on each face of one set: 12!/3!⁴ each.
///
/// Each face has `n²` triangles: 3 corners, `3(n − 2)` edge stickers and `n² − 3n + 3` centres,
/// so `12 c₁₂ + 4 c₄ = 8(n² − 3n + 3)`. For `n = 3` this is Jaap Scherphuis's
/// `6! · 2³ · 11! · 12!² / 3!⁸` for the FTO.
fn face_octahedron_states(n: u32) -> BigUint {
    let c4 = if n % 3 == 0 { 0 } else { 2 };
    let c12 = (2 * (n * n + 3 - 3 * n) - c4) / 3;
    let all = even(6)
        .mul(&big(2).pow(5))
        .mul(&even(12).pow(n - 2))
        .mul(&alike(12, 3, 4).pow(c12))
        .mul(&even(4).pow(c4));
    divide(all, 12, 1)
}

#[test]
fn the_face_turning_octahedron_formula_matches_the_published_figures() {
    // Jaap's Puzzle Page: the Skewb Diamond and the Face-Turning Octahedron.
    assert_eq!(face_octahedron_states(2).to_string(), "138240");
    assert_eq!(
        face_octahedron_states(3).to_string(),
        "31408133379194880000000"
    );
    let jaap = BigUint::factorial(6)
        .mul(&big(2).pow(3))
        .mul(&BigUint::factorial(11))
        .mul(&BigUint::factorial(12).pow(2));
    assert_eq!(divide(jaap, 6, 8), face_octahedron_states(3));
}

#[test]
fn every_face_turning_octahedron_has_the_formula_number_of_states() {
    for n in MIN_FACE_OCTAHEDRON_SIZE..=MAX_FACE_OCTAHEDRON_SIZE {
        let c = count_definition(&face_octahedron(n).unwrap(), Appearance::plain);
        assert_eq!(c.distinct, Some(face_octahedron_states(n)), "FTO {n}");
    }
}

/// The vertex-turning octahedron of odd `n` layers: an `n×n×n` cube's mechanism, so the odd
/// cube's count with what shows changed.
///
/// - The cube's 8 corners are the face centres, one sticker each: 8!, no twist shows.
/// - Its 12 middle edges: 12! · 2¹¹. An outer quarter turn is a 4-cycle of corners and one of
///   middle edges, so their parities are equal: /2.
/// - Its 6 middle centres are the vertex pieces, four stickers each, so their quarter turns show:
///   4⁶, half of them reachable (their sum is odd exactly when the corners' parity is). They
///   never move apart and hold the frame.
/// - `(n − 3)/2` orbits of 24 wings: 24! each (slice turns make them odd on their own).
/// - `(n − 1)(n − 3)/4` orbits of 24 centres, three alike on each of the eight faces: 24!/3!⁸.
///
/// For `n = 3`, `12! · 8! · 2⁹ · 4⁶`, Jaap Scherphuis's figure for Trajber's Octahedron.
fn vertex_octahedron_states(n: u32) -> BigUint {
    let wings = (n - 3) / 2;
    let centres = (n - 1) * (n - 3) / 4;
    BigUint::factorial(8)
        .mul(&BigUint::factorial(12))
        .mul(&big(2).pow(11))
        .mul(&big(4).pow(6))
        .div_small(4)
        .0
        .mul(&BigUint::factorial(24).pow(wings))
        .mul(&alike(24, 3, 8).pow(centres))
}

#[test]
fn the_vertex_turning_octahedron_formula_matches_trajbers() {
    assert_eq!(
        vertex_octahedron_states(3).to_string(),
        "40503019070029824000"
    );
}

#[test]
fn every_vertex_turning_octahedron_has_the_formula_number_of_states() {
    for n in (MIN_VERTEX_OCTAHEDRON_SIZE..=MAX_VERTEX_OCTAHEDRON_SIZE).step_by(2) {
        let c = count_definition(&vertex_octahedron(n).unwrap(), Appearance::plain);
        assert_eq!(
            c.distinct,
            Some(vertex_octahedron_states(n)),
            "octahedron {n}"
        );
    }
}

/// What the two icosahedra have in common, orbit by orbit: for odd `n`, 30 middle edges (30!/2 ·
/// 2²⁹, flips even); `wings` orbits of 60 pieces with two stickers (60!/2 each: the two on one
/// edge look alike but sit mirrored, so swapping them shows); and `centres` orbits of 60 centres,
/// three alike on each of the twenty faces (60!/3!²⁰ each).
fn icosahedron_common(n: u32, wings: u32, centres: u32) -> BigUint {
    let edges = if n % 2 == 1 {
        even(30).mul(&big(2).pow(29))
    } else {
        BigUint::one()
    };
    edges
        .mul(&even(60).pow(wings))
        .mul(&alike(60, 3, 20).pow(centres))
}

/// The face-turning icosahedron of `n` layers, turned about its ten face axes of order 3.
///
/// - The 12 corners, five stickers each: 12!/2 · 5¹¹.
/// - Middle edges, wings and centres as in [`icosahedron_common`]. How many of each a face shows
///   follows from where the cuts cross it (stickers per face: 3 corners, 3 middle edges for odd
///   `n`, 6 per wing orbit, 3 per centre orbit, and the face centre): 2 layers, 10 stickers, one
///   wing orbit; 3 layers, 16, one of each; 4 layers, 37, three wing and five centre orbits;
///   5 layers, 49, three and eight.
/// - The 20 face centres. One lies at `√5/3` of the inradius along each of its three edge
///   neighbours' axes. With three layers that is inside their middle slab, which turns as the
///   whole puzzle less its two caps, so the face centres hold the frame. With any other number it
///   is in a slab of its own, so they move as pieces (20!/2), and the whole puzzle's 60 rotations
///   are counted once instead.
fn face_icosahedron_states(n: u32) -> BigUint {
    let (wings, centres) = match n {
        2 => (1, 0),
        3 => (1, 1),
        4 => (3, 5),
        5 => (3, 8),
        _ => unreachable!("sizes 2 to 5"),
    };
    let rest = even(12)
        .mul(&big(5).pow(11))
        .mul(&icosahedron_common(n, wings, centres));
    if n == 3 {
        rest
    } else {
        divide(rest.mul(&even(20)), 60, 1)
    }
}

/// The vertex-turning icosahedron of `n` layers: the Megaminx's six axes of order 5, with
/// `m = ⌊n/2⌋`.
///
/// - The 20 face centres, one sticker each: 20!/2 (a Megaminx's corners, whose twist does not
///   show here).
/// - Middle edges, `m − 1` wing orbits and `m(m − 1)` centre orbits, as in
///   [`icosahedron_common`].
/// - The 12 tips, five stickers each, whose turns show. For odd `n` they never leave their
///   vertices and hold the frame; each one's twist is the number of turns of its cap, and the
///   rest of the puzzle's group is perfect (every element a product of commutators), so all 5¹²
///   twists occur. For even `n` the cut through the middle carries the tips round: 12!/2 · 5¹²,
///   the whole puzzle's 60 rotations counted once.
///
/// For `n = 3` that is the Megaminx's count with the corners' 3¹⁹ twists hidden and the centres'
/// 5¹² shown.
fn vertex_icosahedron_states(n: u32) -> BigUint {
    let m = n / 2;
    let rest = even(20).mul(&icosahedron_common(n, m - 1, m * (m - 1)));
    if n % 2 == 1 {
        rest.mul(&big(5).pow(12))
    } else {
        divide(rest.mul(&even(12)).mul(&big(5).pow(12)), 60, 1)
    }
}

#[test]
fn the_vertex_turning_icosahedron_is_a_megaminx_shown_differently() {
    let megaminx_shown_here = divide(megaminx_states(), 3, 19).mul(&big(5).pow(12));
    assert_eq!(vertex_icosahedron_states(3), megaminx_shown_here);
}

#[test]
fn every_icosahedron_has_the_formula_number_of_states() {
    for n in MIN_FACE_ICOSAHEDRON_SIZE..=MAX_FACE_ICOSAHEDRON_SIZE {
        let c = count_definition(&face_icosahedron(n).unwrap(), Appearance::plain);
        assert_eq!(c.distinct, Some(face_icosahedron_states(n)), "face {n}");
    }
    for n in MIN_VERTEX_ICOSAHEDRON_SIZE..=MAX_VERTEX_ICOSAHEDRON_SIZE {
        let c = count_definition(&vertex_icosahedron(n).unwrap(), Appearance::plain);
        assert_eq!(c.distinct, Some(vertex_icosahedron_states(n)), "vertex {n}");
    }
}

/// The Skewb: Jaap Scherphuis's `6!/2 · 3⁸ · (4!/2) / 3²`, 3 149 280. Holding one tetrad of
/// corners still (the four that are never turned), the six centres make even permutations, the
/// other four corners even permutations too, and of the eight twists two follow from the rest.
fn skewb_states() -> BigUint {
    divide(even(6).mul(&big(3).pow(8)).mul(&even(4)), 3, 2)
}

/// The Skewb Ultimate: `6! · 2⁵ · 4! · 3⁶ / 4`, 100 776 960 (Jaap Scherphuis). The Skewb's six
/// centres lie on two faces each, so a half turn of one in place shows: 2⁵, the last fixed.
fn skewb_ultimate_states() -> BigUint {
    let all = BigUint::factorial(6)
        .mul(&big(2).pow(5))
        .mul(&BigUint::factorial(4))
        .mul(&big(3).pow(6));
    divide(all, 4, 1)
}

#[test]
fn the_skewb_formulas_match_the_published_figures() {
    assert_eq!(skewb_states().to_string(), "3149280");
    assert_eq!(skewb_ultimate_states().to_string(), "100776960");
}

#[test]
fn the_skewb_has_the_published_number_of_states() {
    let c = count_definition(&twistforge_core::skewb::skewb(), Appearance::plain);
    assert_eq!(c.distinct, Some(skewb_states()));
}

#[test]
fn the_skewb_ultimate_has_the_published_number_of_states() {
    let c = count_definition(&twistforge_core::skewb::skewb_ultimate(), Appearance::plain);
    assert_eq!(c.distinct, Some(skewb_ultimate_states()));
}
