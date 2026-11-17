//! The Twistforge puzzle engine.
//!
//! Everything that knows what a puzzle *is* lives here, with no dependency on the web, the
//! browser or the solver service, so it can be built to WebAssembly and natively from the same
//! code and tested on its own.
//!
//! The path through it, as of milestone M1: a generator ([`cube::cube`]) describes a puzzle as a
//! [`definition::PuzzleDefinition`]; the geometry compiler ([`compile::compile`]) turns that into
//! the [`compile::CompiledPuzzle`] everything else consumes; [`state::State`] and
//! [`notation`] apply and name moves; [`appearance`] decides what "solved" means; and
//! [`count::count_states`] checks the whole chain against the published state counts with
//! Schreier–Sims ([`group`]). Since M2 the compiled puzzle also carries each piece's cell, which
//! the renderer meshes, and [`scramble`] makes random-move scrambles. The M0 enumeration
//! ([`enumerate`]) stays as a brute-force reference.
//! Since M4 the Pyraminx ([`pyraminx`]) and the Megaminx ([`megaminx`]) are generators beside the
//! cube, and nothing downstream knows the difference; so are the octahedra ([`octahedron`]) and
//! icosahedra ([`icosahedron`]), each turned about its faces or its vertices. The cuboids
//! ([`cuboid`]) are the first jamming puzzles: their turns change the outline, so their
//! pieces carry their own poses and a turn can be blocked ([`jam`]). Bandaged cubes
//! ([`bandaged`]) are jamming puzzles too: a turn that would split a fused group is blocked.
//! The Skewbs ([`skewb`]) are one mechanism, four corner axes cut through the centre, in a cube
//! and in a dodecahedron. Mirror Blocks ([`mirror`]) are the 3×3×3's mechanism in a cube off its
//! centre: a jamming puzzle that never jams, told apart by the sizes of its pieces. Meffert's
//! Pocket Cube ([`pocket`]) is the same mechanism off its centre with its cells fused into big
//! cubes round a corner of small ones. The Square-2 ([`square2`]) is the first Square-1-type
//! puzzle: twelve wedges on top and below that turn by twelfths, and a slice that never jams.
//! Since M6, [`read`] turns what a puzzle looks like (one colour label per sticker, from a camera
//! scan or a hand-painted net) back into a state, or says what is wrong with it.
//!
//! The JSON that crosses a bridge is defined in [`protocol`] and nowhere else, so the WASM
//! exports and the solver service speak exactly the same format.

pub mod appearance;
pub mod bandaged;
pub mod bigint;
pub mod compile;
pub mod count;
pub mod cube;
pub mod cuboid;
pub mod definition;
pub mod enumerate;
pub mod geometry;
pub mod ghost;
pub mod group;
pub mod icosahedron;
pub mod jam;
pub mod megaminx;
pub mod mirror;
pub mod notation;
pub mod octahedron;
pub mod perm;
pub mod pocket;
pub mod protocol;
pub mod pyraminx;
pub mod read;
pub mod rng;
pub mod scramble;
pub mod skewb;
pub mod solve;
pub mod square2;
pub mod state;

/// The engine's name and version, as reported by every bridge.
///
/// Both the browser and the service report this, so a page can tell at a glance whether the
/// engine in its worker and the one on the server were built from the same code.
pub fn engine_info() -> protocol::EngineInfo {
    protocol::EngineInfo {
        name: "twistforge-engine".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}
