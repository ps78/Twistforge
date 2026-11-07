//! Smoke tests run against the real WebAssembly build (`wasm-bindgen-test`, in Node), so a
//! broken browser bridge fails CI rather than the app. The engine itself is tested natively in
//! `core`; these only prove the seam.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

const S4: &str = r#"{"kind":"enumerate","generators":[[1,2,3,0],[1,0,2,3]]}"#;

#[wasm_bindgen_test]
fn reports_engine_info() {
    let info: serde_json::Value = serde_json::from_str(&twistforge_wasm::engine_info()).unwrap();
    assert_eq!(info["name"], "twistforge-engine");
}

#[wasm_bindgen_test]
fn runs_a_job_with_progress() {
    let progress = js_sys::Array::new();
    let sink = progress.clone();
    let callback = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        sink.push(&event);
    });

    let done = twistforge_wasm::run_job(S4, callback.as_ref().unchecked_ref());
    let done: serde_json::Value = serde_json::from_str(&done).unwrap();
    assert_eq!(done["type"], "done");
    assert_eq!(done["result"]["order"], 24);

    let first: serde_json::Value =
        serde_json::from_str(&progress.get(0).as_string().unwrap()).unwrap();
    assert_eq!(first["type"], "progress");
    assert!(first["elapsedMs"].is_u64());
}

#[wasm_bindgen_test]
fn counts_and_compiles_a_cube() {
    let callback = Closure::<dyn FnMut(JsValue)>::new(|_| {});
    let count = r#"{"kind":"countStates","puzzle":{"family":"cube","size":3}}"#;
    let done: serde_json::Value = serde_json::from_str(&twistforge_wasm::run_job(
        count,
        callback.as_ref().unchecked_ref(),
    ))
    .unwrap();
    assert_eq!(done["result"]["distinct"], "43252003274489856000");

    let compile = r#"{"kind":"compile","puzzle":{"family":"cube","size":2}}"#;
    let done: serde_json::Value = serde_json::from_str(&twistforge_wasm::run_job(
        compile,
        callback.as_ref().unchecked_ref(),
    ))
    .unwrap();
    assert_eq!(done["result"]["stickers"].as_array().unwrap().len(), 24);
}

#[wasm_bindgen_test]
fn counts_a_pyraminx_and_a_megaminx() {
    let callback = Closure::<dyn FnMut(JsValue)>::new(|_| {});
    let run = |request: &str| -> serde_json::Value {
        serde_json::from_str(&twistforge_wasm::run_job(
            request,
            callback.as_ref().unchecked_ref(),
        ))
        .unwrap()
    };
    let pyraminx = run(r#"{"kind":"countStates","puzzle":{"family":"pyraminx","size":3}}"#);
    assert_eq!(pyraminx["result"]["distinct"], "75582720");
    let solved =
        run(r#"{"kind":"solve","puzzle":{"family":"pyraminx","size":3},"moves":"U L' r"}"#);
    assert_eq!(solved["result"]["method"], "optimal");
    let megaminx = run(r#"{"kind":"countStates","puzzle":{"family":"megaminx","size":3}}"#);
    assert_eq!(
        megaminx["result"]["distinct"],
        "100669616553523347122516032313645505168688116411019768627200000000000"
    );
    // The Master Pyraminx: counted, and solved by commutators.
    let master = run(r#"{"kind":"countStates","puzzle":{"family":"pyraminx","size":4}}"#);
    assert_eq!(master["result"]["distinct"], "217225462874112000");
    let solved =
        run(r#"{"kind":"solve","puzzle":{"family":"pyraminx","size":4},"moves":"U 2R' b 3L"}"#);
    assert_eq!(solved["result"]["method"], "commutator");
}

#[wasm_bindgen_test]
fn returning_false_cancels() {
    let callback = Closure::<dyn FnMut(JsValue) -> bool>::new(|_| false);
    let event = twistforge_wasm::run_job(S4, callback.as_ref().unchecked_ref());
    assert_eq!(event, r#"{"type":"cancelled"}"#);
}

#[wasm_bindgen_test]
fn solves_small_cubes() {
    let callback = Closure::<dyn FnMut(JsValue)>::new(|_| {});
    let run = |request: &str| -> serde_json::Value {
        serde_json::from_str(&twistforge_wasm::run_job(
            request,
            callback.as_ref().unchecked_ref(),
        ))
        .unwrap()
    };
    let two = run(r#"{"kind":"solve","puzzle":{"family":"cube","size":2},"moves":"R U F"}"#);
    assert_eq!(two["result"]["method"], "optimal");
    assert_eq!(two["result"]["metrics"]["htm"], 3);
    let three = run(r#"{"kind":"solve","puzzle":{"family":"cube","size":3},"moves":"R U F"}"#);
    assert_eq!(three["result"]["method"], "twoPhase");
    let scramble = run(r#"{"kind":"scramble","puzzle":{"family":"cube","size":3},"seed":1}"#);
    assert_eq!(scramble["result"]["randomState"], true);
}
