// The worker that looks for a face in each camera picture, so that the page stays smooth. One
// picture at a time: the page sends the next when this one is answered, and drops those between.

import { findFace, type FoundFace } from "./detect";

/** A picture to look at: its pixels (handed over, not copied), the cube's size, and the edge level to use. */
export interface LookRequest {
  data: Uint8ClampedArray<ArrayBuffer>;
  width: number;
  height: number;
  n: number;
  edge: number;
}

/** What was found in it. */
export interface LookAnswer {
  face: FoundFace | null;
}

addEventListener("message", ({ data: { data, width, height, n, edge } }: MessageEvent<LookRequest>) => {
  postMessage({ face: findFace({ data, width, height }, n, edge) } satisfies LookAnswer);
});
