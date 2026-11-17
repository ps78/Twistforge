// The classifier's test set (docs/m6-plan.md, step 7; the owner's decision of 2026-11-17: photos
// are kept in the repository, downscaled). A scan the engine accepted is kept as the colours
// sampled per sticker, the labels it was checked with (the truth), the labels the classifier gave
// (to see what correcting cost), and each face's photo at 640 pixels.
//
// Only the development server takes these (`vite.config.ts`, `/__scans`), writing them into
// `src/scan/fixtures/` on the owner's machine; the built app has no such endpoint and sends
// nothing.

import type { PuzzleSpec } from "@twistforge/engine";
import type { Rgb } from "./classify";
import { scanKey } from "./puzzles";

/** One kept scan, as stored in `fixtures/<name>.json`. */
export interface TestScan {
  puzzle: PuzzleSpec;
  /** Per sticker, the colour sampled. */
  samples: Rgb[];
  /** Per sticker, the label it has in the accepted state. */
  truth: number[];
  /** Per sticker, the label the classifier gave before any correction. */
  classified: number[];
  /** Per face, its photo's file name beside the JSON, or null. */
  photos: (string | null)[];
}

/** Sends one file to the development server's test set; it refuses to overwrite. */
async function put(name: string, body: Blob | string, type: string): Promise<void> {
  const response = await fetch(`/__scans/${name}`, { method: "POST", headers: { "Content-Type": type }, body });
  if (!response.ok) throw new Error(`${name}: ${response.status} ${await response.text()}`);
}

/** Keeps a scan in the test set and returns the name it was kept under. */
export async function saveToTestSet(
  puzzle: PuzzleSpec,
  samples: Rgb[],
  truth: number[],
  classified: number[],
  photos: (Blob | null)[],
): Promise<string> {
  const stamp = new Date().toISOString().replace(/[-:]/g, "").replace(/\..*/, "").replace("T", "-");
  const name = `${scanKey(puzzle).replace(/[^a-z0-9]+/gi, "-").toLowerCase()}-${stamp}`;
  const files = await Promise.all(
    photos.map(async (photo, face) => {
      if (!photo) return null;
      const file = `${name}-face${face}.jpg`;
      await put(file, photo, "image/jpeg");
      return file;
    }),
  );
  const scan: TestScan = { puzzle, samples, truth, classified, photos: files };
  await put(`${name}.json`, JSON.stringify(scan, null, 1), "application/json");
  return name;
}
