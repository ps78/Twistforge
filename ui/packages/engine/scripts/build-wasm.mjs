// Builds the engine to WebAssembly and generates its JS glue into ../pkg.
//
// Two steps, both from the repository's Rust workspace: `cargo build` for the wasm32 target, then
// `wasm-bindgen --target web`, which writes an ES module that loads the .wasm by URL, the form
// Vite bundles and a module worker can import. The wasm-bindgen CLI must match the crate's pinned
// `wasm-bindgen` version (engine/wasm/Cargo.toml).
//
// `--debug` builds the dev profile instead, which is quicker to compile and slower to run.

import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../../../..");
const out = resolve(here, "../pkg");
const debug = process.argv.includes("--debug");
const profile = debug ? "debug" : "release";

const run = (command, args) => execFileSync(command, args, { cwd: repo, stdio: "inherit" });

run("cargo", [
  "build",
  "-p",
  "twistforge-wasm",
  "--target",
  "wasm32-unknown-unknown",
  ...(debug ? [] : ["--release"]),
]);
run("wasm-bindgen", [
  "--target",
  "web",
  "--out-dir",
  out,
  join(repo, "target", "wasm32-unknown-unknown", profile, "twistforge_wasm.wasm"),
]);
console.log(`engine wasm (${profile}) written to ${out}`);
