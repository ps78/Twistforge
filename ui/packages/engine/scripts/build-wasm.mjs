// Builds the engine to WebAssembly and generates its JS glue into ../pkg.
//
// Two steps, both from the repository's Rust workspace: `cargo build` for the wasm32 target, then
// `wasm-bindgen --target web`, which writes an ES module that loads the .wasm by URL, the form
// Vite bundles and a module worker can import. The wasm-bindgen CLI must match the crate's pinned
// `wasm-bindgen` version (engine/wasm/Cargo.toml).
//
// `--if-stale` does nothing when the engine's sources are no newer than what was built last. The
// dev server starts with it (`pnpm dev`): ../pkg is not in git, so after a pull the page would
// otherwise run against an old engine and fail on requests that one does not know.
//
// `--debug` builds the dev profile instead, which is quicker to compile and slower to run.

import { execFileSync } from "node:child_process";
import { readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../../../..");
const out = resolve(here, "../pkg");
const debug = process.argv.includes("--debug");
const profile = debug ? "debug" : "release";

/** When the newest file in `path`, a file or a folder, was written. */
function newest(path) {
  const stat = statSync(path);
  return stat.isDirectory() ? Math.max(0, ...readdirSync(path).map((name) => newest(join(path, name)))) : stat.mtimeMs;
}

if (process.argv.includes("--if-stale")) {
  const built = statSync(join(out, "twistforge_wasm_bg.wasm"), { throwIfNoEntry: false })?.mtimeMs ?? 0;
  const sources = ["engine/core/src", "engine/core/Cargo.toml", "engine/wasm/src", "engine/wasm/Cargo.toml", "Cargo.toml", "Cargo.lock"];
  if (sources.every((path) => newest(join(repo, path)) <= built)) process.exit(0);
  console.log("The engine has changed since it was last built: building it.");
}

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
