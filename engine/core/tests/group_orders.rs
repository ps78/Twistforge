//! The compiler's oracle (AGENTS.md): state counts against independent closed formulas.
//!
//! The engine finds these numbers by Schreier–Sims on the compiled moves, knowing nothing about
//! cubes. The formulas below count the same thing by hand, orbit by orbit, the way the published
//! figures are derived. A wrong cut, a missed orientation or a wrong move changes the number.

use std::ops::ControlFlow;

use twistforge_core::appearance::Appearance;
use twistforge_core::bigint::BigUint;
use twistforge_core::compile::{CompiledPuzzle, compile};
use twistforge_core::count::{StateCount, count_states};
use twistforge_core::cube::cube;
use twistforge_core::definition::PuzzleDefinition;
use twistforge_core::group::DEFAULT_SEED;
use twistforge_core::megaminx::megaminx;
use twistforge_core::pyraminx::pyraminx;

fn count(n: u32, appearance: fn(&CompiledPuzzle) -> Appearance) -> StateCount {
    count_definition(&cube(n).unwrap(), appearance)
}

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
