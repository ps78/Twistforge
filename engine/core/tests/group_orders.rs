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
use twistforge_core::group::DEFAULT_SEED;

fn count(n: u32, appearance: fn(&CompiledPuzzle) -> Appearance) -> StateCount {
    let puzzle = compile(&cube(n).unwrap()).unwrap();
    count_states(&puzzle, &appearance(&puzzle), DEFAULT_SEED, |_| {
        ControlFlow::Continue(())
    })
    .unwrap()
}

fn big(n: u64) -> BigUint {
    BigUint::from(n)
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
