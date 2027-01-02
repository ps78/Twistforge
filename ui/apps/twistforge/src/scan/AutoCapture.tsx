// Automatic capture (docs/m6-plan.md, "Automatic capture"): the user turns the puzzle before the
// camera any way they like, and the faces are found, collected and put together by themselves.
//
// Each picture goes, small, to a worker that looks for a face (`detect.worker.ts`); what it finds
// is gathered (`collect.ts`); and once there are as many faces as the puzzle has, the engine is
// asked whether they make one. It ends by itself when they do. While they do not, one of them is
// misread, and looking on corrects it. Nothing leaves the device.

import { useEffect, useRef, useState } from "react";
import type { CompiledPuzzle, PuzzleSpec } from "@twistforge/engine";
import { solver } from "../engine/solver";
import { CameraNote, smallJpeg, useCamera } from "./camera";
import type { Classified, Rgb } from "./classify";
import { arranged, Collector, putTogether, sidesOf, type Collected, type PutTogether } from "./collect";
import { EDGE_LEVELS, type FoundFace } from "./detect";
import type { LookAnswer, LookRequest } from "./detect.worker";
import type { Net } from "./net";

/** A puzzle read automatically: per sticker its colour and label, and per face a small picture. */
export interface AutoScan {
  samples: Rgb[];
  classified: Classified;
  photos: (Blob | null)[];
}

/** How long, in milliseconds, without a face before the user is told how to hold the puzzle. */
const LOST = 2500;
/** How often, in milliseconds, faces that do not fit yet are tried again. */
const RETRY = 1200;

/** The long side of the pictures looked at: larger where the stickers are small. */
const lookSize = (n: number) => (n >= 5 ? 640 : 480);

/** A collected face, small, as a button that forgets it. */
function FaceTile({ face, n, onDrop }: { face: Collected | undefined; n: number; onDrop: (id: number) => void }) {
  if (!face) return <span className="face-tile" />;
  return (
    <button className="face-tile taken" title="Take this side again" aria-label={`Side ${face.id}: take it again`} onClick={() => onDrop(face.id)}>
      <svg viewBox={`0 0 ${n} ${n}`} aria-hidden="true">
        {face.cells.map((c, i) => (
          <rect key={i} x={(i % n) + 0.06} y={Math.floor(i / n) + 0.06} width={0.88} height={0.88} rx={0.12} fill={`rgb(${c.map(Math.round).join(" ")})`} />
        ))}
      </svg>
    </button>
  );
}

/**
 * Finds and collects the faces of `puzzle`, an `n`×`n`×`n` cube. `onDone` gets every way they fit
 * together (usually one); `onManual` changes to taking them one by one, `onCancel` gives up.
 */
export function AutoCapture({
  spec,
  puzzle,
  net,
  n,
  onDone,
  onManual,
  onCancel,
}: {
  spec: PuzzleSpec;
  puzzle: CompiledPuzzle;
  net: Net;
  n: number;
  onDone: (ways: AutoScan[]) => void;
  onManual: () => void;
  onCancel: () => void;
}) {
  const { video, camera, controls } = useCamera();
  const [collector] = useState(() => new Collector(n));
  const photos = useRef(new Map<number, Blob | null>());
  const [faces, setFaces] = useState<Collected[]>([]);
  /** What the last picture showed: the face's outline, whether it is counted, and the picture's size. */
  const [view, setView] = useState<{ face: FoundFace | null; counted: boolean; width: number; height: number } | null>(null);
  const [lost, setLost] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The latest callback, so that a new one does not restart the camera's loop.
  const done = useRef(onDone);
  done.current = onDone;
  const on = camera.state === "on";

  useEffect(() => {
    if (!on) return;
    let current = true;
    const worker = new Worker(new URL("./detect.worker.ts", import.meta.url), { type: "module" });
    const canvas = document.createElement("canvas");
    const context = canvas.getContext("2d", { willReadFrequently: true })!;
    const count = puzzle.faces.length;
    let busy = false;
    let asking = false;
    let pictures = 0;
    let lastSeen = performance.now();
    let lastAsked = -Infinity;
    let frame = 0;

    /** Hands over the puzzle, each way the faces fit. */
    const finish = (found: PutTogether) => {
      navigator.vibrate?.([60, 60, 60]);
      const per = n * n;
      done.current(
        found.ways.map((way) => ({
          ...arranged(found, way),
          // Each face's picture is that of the collected face which lies there.
          photos: puzzle.faces.map((_, f) => {
            const sticker = puzzle.stickers.findIndex((s) => s.face === f);
            return photos.current.get(found.faces[Math.floor(way[sticker]! / per)]!.id) ?? null;
          }),
        })),
      );
    };

    /** Asks whether the faces collected make the puzzle. */
    const attempt = async () => {
      asking = true;
      lastAsked = performance.now();
      try {
        const found = await putTogether(collector.collected(), puzzle, net, n, (f, scheme) =>
          // Once the capture is closed the solver is someone else's: a new job would cancel theirs.
          current ? solver.result({ kind: "assembleFaces", puzzle: spec, faces: f, scheme }, "assembleFaces") : Promise.reject(new Error("closed")),
        );
        if (found && current) finish(found);
      } catch (e) {
        if (current) setError(String(e instanceof Error ? e.message : e));
      } finally {
        asking = false;
      }
    };

    worker.onmessage = ({ data: { face } }: MessageEvent<LookAnswer>) => {
      if (!current) return;
      busy = false;
      const now = performance.now();
      if (face) lastSeen = now;
      setLost(now - lastSeen > LOST);
      const sighting = collector.add(face, now);
      const counted = sighting.kind === "known" || sighting.kind === "new";
      setView({ face, counted, width: canvas.width, height: canvas.height });
      if (counted) {
        // The canvas still holds the picture just looked at: the next is drawn after this.
        if (sighting.kind === "new" || sighting.better) void smallJpeg(canvas, 640).then((photo) => photos.current.set(sighting.id, photo));
        setFaces(collector.collected());
      }
      if (sighting.kind === "new") navigator.vibrate?.(40);
      if (!asking && collector.collected().length >= count && (sighting.kind === "new" || now - lastAsked > RETRY)) void attempt();
    };
    worker.onerror = (e) => current && setError(`The picture could not be read: ${e.message}`);

    /** Sends the camera's picture to the worker, when it is free. */
    const look = () => {
      frame = requestAnimationFrame(look);
      const v = video.current;
      if (busy || !v || v.readyState < v.HAVE_CURRENT_DATA || v.videoWidth === 0) return;
      const scale = Math.min(1, lookSize(n) / Math.max(v.videoWidth, v.videoHeight));
      const [width, height] = [Math.round(v.videoWidth * scale), Math.round(v.videoHeight * scale)];
      if (canvas.width !== width || canvas.height !== height) [canvas.width, canvas.height] = [width, height];
      context.drawImage(v, 0, 0, width, height);
      const { data } = context.getImageData(0, 0, width, height);
      busy = true;
      worker.postMessage({ data, width, height, n, edge: EDGE_LEVELS[pictures++ % EDGE_LEVELS.length]! } satisfies LookRequest, [data.buffer]);
    };
    look();
    return () => {
      current = false;
      cancelAnimationFrame(frame);
      worker.terminate();
    };
  }, [on, collector, puzzle, spec, net, n, video]);

  const count = puzzle.faces.length;
  // As the user sees them: one tile a side, and never more than the puzzle has. What else was taken
  // for a side is kept for trying, but seen least.
  const sides = sidesOf(faces, count, n);
  const least = sides.map((s) => s[0]!.seen).sort((a, b) => b - a)[count - 1] ?? 0;
  const shown = sides.filter((s) => s[0]!.seen >= least).slice(0, count);

  /** Forgets a side, every reading of it, to be looked at again. */
  const drop = (id: number) => {
    for (const face of sides.find((s) => s[0]!.id === id) ?? []) {
      collector.drop(face.id);
      photos.current.delete(face.id);
    }
    setFaces(collector.collected());
  };

  const prompt =
    error ??
    (shown.length >= count
      ? "These sides do not fit together yet. Keep turning: every look makes the colours surer. Tap a side that looks wrong to take it again."
      : lost
        ? "No side found. Turn one side to the camera, all of it in the picture, in good light and with few fingers on it."
        : "Turn the puzzle slowly, until every side has faced the camera. The scan finishes by itself.");

  return (
    <div className="capture">
      <div className="capture-picture">
        <video ref={video} playsInline muted aria-label="Camera" />
        {view?.face && on && (
          <svg className="camera-overlay" viewBox={`0 0 ${view.width} ${view.height}`} aria-hidden="true">
            <polygon className={`found-face${view.counted ? " counted" : ""}`} points={view.face.corners.map((p) => p.join(",")).join(" ")} />
          </svg>
        )}
        <CameraNote camera={camera} />
      </div>

      <div className="capture-controls automatic">
        <div className="capture-top">
          <h2 aria-live="polite">
            {shown.length} of {count} sides found
          </h2>
          {controls}
        </div>
        <p className={`capture-prompt${error ? " error" : ""}`}>{prompt}</p>
        <div className="face-tiles">
          {[...Array(count).keys()].map((i) => (
            <FaceTile key={shown[i]?.[0]!.id ?? `empty-${i}`} face={shown[i]?.[0]} n={n} onDrop={drop} />
          ))}
        </div>
        <div className="capture-nav">
          <button onClick={onManual}>Side by side</button>
          <button onClick={onCancel}>Cancel</button>
        </div>
      </div>
    </div>
  );
}
