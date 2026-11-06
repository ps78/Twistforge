//! The Twistforge puzzle engine.
//!
//! Everything that knows what a puzzle *is* lives here, with no dependency on the web, the
//! browser or the solver service, so it can be built to WebAssembly and natively from the same
//! code and tested on its own.
//!
//! As of milestone M0 the engine holds only what the bridges need to prove themselves: a
//! permutation type and one long-running operation, [`enumerate::enumerate_group`], which is
//! real engine work with progress and cancellation. The geometry compiler arrives in M1.
//!
//! The JSON that crosses a bridge is defined in [`protocol`] and nowhere else, so the WASM
//! exports and the solver service speak exactly the same format.

pub mod enumerate;
pub mod perm;
pub mod protocol;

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
