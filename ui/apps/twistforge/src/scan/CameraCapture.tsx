// Guided capture (docs/m6-plan.md, step 4): the camera, one face of the net laid over it, and the
// faces taken one after another in the net's order, each found from one taken before it.
//
// Nothing leaves the device: each frame is read in this page, sticker by sticker, and only the
// colours read (and, for the test set, a small copy of the picture the owner chooses to keep)
// are passed on. The preview is not mirrored: the overlay is laid on the picture as the camera
// sees it, which is the face as seen from outside.
//
// The capture covers the whole window and never scrolls: the controls take the room they need
// and the picture what is left, so the picture and the button that takes it are always in view
// together, on a phone held either way as on a laptop.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CompiledPuzzle } from "@twistforge/engine";
import { CameraNote, smallJpeg, useCamera } from "./camera";
import { direction, overlayFor, sampleFace, type Overlay } from "./capture";
import type { Rgb } from "./classify";
import type { Net } from "./net";
import { NetView } from "./NetView";

/** What a finished capture hands back: per sticker its colour, and per face a small picture. */
export interface Captured {
  samples: Rgb[];
  /** Per face, a JPEG of the frame it was read from, at most 640 pixels on its long side. */
  photos: (Blob | null)[];
}

/**
 * Guided capture of every face of `puzzle`; `onDone` gets the colours, `onCancel` gives up, and
 * `onAutomatic`, where the puzzle allows it, changes to capture that finds the faces itself.
 */
export function CameraCapture({
  puzzle,
  net,
  onDone,
  onCancel,
  onAutomatic,
}: {
  puzzle: CompiledPuzzle;
  net: Net;
  onDone: (captured: Captured) => void;
  onCancel: () => void;
  onAutomatic?: () => void;
}) {
  const { video, camera, controls } = useCamera();
  const [step, setStep] = useState(0);
  const [samples, setSamples] = useState<(Rgb | null)[]>(() => puzzle.stickers.map(() => null));
  const photos = useRef<(Blob | null)[]>(puzzle.faces.map(() => null));
  const faceOfSticker = useMemo(() => puzzle.stickers.map((s) => s.face), [puzzle]);

  const face = net.order[step]!;
  const overlay: Overlay | null = useMemo(
    () => (camera.state === "on" ? overlayFor(net, face, faceOfSticker, camera.width, camera.height) : null),
    [camera, net, face, faceOfSticker],
  );

  /** Reads the face in the overlay off the current frame and moves on to the next. */
  const capture = useCallback(async () => {
    const v = video.current;
    if (!v || !overlay || camera.state !== "on") return;
    const canvas = document.createElement("canvas");
    canvas.width = camera.width;
    canvas.height = camera.height;
    const context = canvas.getContext("2d", { willReadFrequently: true })!;
    context.drawImage(v, 0, 0, canvas.width, canvas.height);
    const read = sampleFace(context.getImageData(0, 0, canvas.width, canvas.height), overlay);
    const next = [...samples];
    overlay.stickers.forEach((s, k) => (next[s] = read[k]!));
    setSamples(next);
    photos.current[face] = await smallJpeg(canvas, 640);
    if (step + 1 < net.order.length) setStep(step + 1);
    else onDone({ samples: next.map((c) => c ?? [128, 128, 128]), photos: photos.current });
  }, [overlay, camera, samples, face, step, net, onDone]);

  // The shutter has the focus once the camera runs, so at a laptop space or Enter takes a face
  // while the hands hold the puzzle.
  const shutter = useRef<HTMLButtonElement>(null);
  const on = camera.state === "on";
  useEffect(() => {
    if (on) shutter.current?.focus({ preventScroll: true });
  }, [on]);

  const parent = net.parent[face]!;
  const fills = samples.map((c) => (c ? `rgb(${c[0]}, ${c[1]}, ${c[2]})` : null));
  const marks = new Map<number, "next" | "from">([[face, "next"]]);
  if (step > 0 && parent >= 0) marks.set(parent, "from");
  const toward = parent >= 0 ? direction(net.centres[parent]!, net.centres[face]!) : null;

  return (
    <div className="capture">
      <div className="capture-picture">
        <video ref={video} playsInline muted aria-label="Camera" />
        {overlay && camera.state === "on" && (
          <svg className="camera-overlay" viewBox={`0 0 ${camera.width} ${camera.height}`} aria-hidden="true">
            <polygon className="overlay-face" points={overlay.outline.map((p) => p.join(",")).join(" ")} />
            {overlay.outlines.map((o, k) => (
              <polygon key={k} className="overlay-sticker" points={o.map((p) => p.join(",")).join(" ")} />
            ))}
          </svg>
        )}
        <CameraNote camera={camera} />
      </div>

      <div className="capture-controls">
        <div className="capture-top">
          <h2>
            Face {step + 1} of {net.order.length}
          </h2>
          {controls}
        </div>
        <p className="capture-prompt" aria-live="polite">
          {step === 0
            ? "Fill the outline with any face. Remember which side is on top."
            : toward
              ? `From the dashed face, turn the puzzle so that the face ${toward} it comes to the front.`
              : "Fill the outline with the next face."}
        </p>
        <NetView
          puzzle={puzzle}
          net={net}
          fills={fills}
          marks={marks}
          label="Faces taken so far, the next one marked"
          className="mini"
        />
        <button ref={shutter} className="primary shutter" onClick={() => void capture()} disabled={!on}>
          Take this face
        </button>
        <div className="capture-nav">
          <button onClick={() => setStep((s) => Math.max(0, s - 1))} disabled={step === 0}>
            Back
          </button>
          {onAutomatic && <button onClick={onAutomatic}>Automatic</button>}
          <button onClick={onCancel}>Cancel</button>
        </div>
      </div>
    </div>
  );
}
