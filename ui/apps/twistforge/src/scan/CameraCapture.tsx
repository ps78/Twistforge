// Guided capture (docs/m6-plan.md, step 4): the camera, one face of the net laid over it, and the
// faces taken one after another in the net's order, each found from one taken before it.
//
// Nothing leaves the device: each frame is read in this page, sticker by sticker, and only the
// colours read (and, for the test set, a small copy of the picture the owner chooses to keep)
// are passed on. The preview is not mirrored: the overlay is laid on the picture as the camera
// sees it, which is the face as seen from outside.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { CompiledPuzzle } from "@twistforge/engine";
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

/** The camera's state. */
type Camera =
  | { state: "starting" }
  | { state: "on"; stream: MediaStream; width: number; height: number }
  | { state: "failed"; message: string };

/** What a refusal or a missing camera means, in words. */
function cameraError(e: unknown): string {
  if (!navigator.mediaDevices?.getUserMedia) return "The camera needs a secure page: open the app over https (or on localhost).";
  const name = e instanceof DOMException ? e.name : "";
  if (name === "NotAllowedError") return "Camera access was refused. Allow it for this site in the browser, then try again.";
  if (name === "NotFoundError" || name === "OverconstrainedError") return "No camera was found.";
  if (name === "NotReadableError") return "The camera is in use by another app.";
  return `The camera could not start: ${String(e)}`;
}

/** A frame scaled down to at most `long` pixels on its long side, as a JPEG. */
function smallJpeg(source: HTMLCanvasElement, long: number): Promise<Blob | null> {
  const scale = Math.min(1, long / Math.max(source.width, source.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(source.width * scale);
  canvas.height = Math.round(source.height * scale);
  canvas.getContext("2d")!.drawImage(source, 0, 0, canvas.width, canvas.height);
  return new Promise((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.82));
}

/** Guided capture of every face of `puzzle`; `onDone` gets the colours, `onCancel` gives up. */
export function CameraCapture({
  puzzle,
  net,
  onDone,
  onCancel,
}: {
  puzzle: CompiledPuzzle;
  net: Net;
  onDone: (captured: Captured) => void;
  onCancel: () => void;
}) {
  const video = useRef<HTMLVideoElement>(null);
  const [camera, setCamera] = useState<Camera>({ state: "starting" });
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([]);
  const [deviceId, setDeviceId] = useState<string | null>(null);
  const [torch, setTorch] = useState<boolean | null>(null);
  const [step, setStep] = useState(0);
  const [samples, setSamples] = useState<(Rgb | null)[]>(() => puzzle.stickers.map(() => null));
  const photos = useRef<(Blob | null)[]>(puzzle.faces.map(() => null));
  const faceOfSticker = useMemo(() => puzzle.stickers.map((s) => s.face), [puzzle]);

  // Starts the camera (again, when another one is picked) and stops it when done.
  useEffect(() => {
    let stream: MediaStream | null = null;
    let current = true;
    setCamera({ state: "starting" });
    const constraints: MediaStreamConstraints = {
      audio: false,
      video: deviceId
        ? { deviceId: { exact: deviceId }, width: { ideal: 1280 }, height: { ideal: 720 } }
        : { facingMode: { ideal: "environment" }, width: { ideal: 1280 }, height: { ideal: 720 } },
    };
    (async () => {
      try {
        if (!navigator.mediaDevices?.getUserMedia) throw new Error("insecure");
        stream = await navigator.mediaDevices.getUserMedia(constraints);
        if (!current) return stream.getTracks().forEach((t) => t.stop());
        const v = video.current!;
        v.srcObject = stream;
        // The picture's size can change after it starts (a phone turned, a stream's first real
        // frame): the overlay follows it.
        v.onresize = () =>
          setCamera((c) => (c.state === "on" && (c.width !== v.videoWidth || c.height !== v.videoHeight) ? { ...c, width: v.videoWidth, height: v.videoHeight } : c));
        await v.play();
        const track = stream.getVideoTracks()[0];
        const caps = (track?.getCapabilities?.() ?? {}) as MediaTrackCapabilities & { torch?: boolean };
        setTorch(caps.torch ? false : null);
        setCamera({ state: "on", stream, width: v.videoWidth, height: v.videoHeight });
        const all = await navigator.mediaDevices.enumerateDevices();
        if (current) setDevices(all.filter((d) => d.kind === "videoinput"));
      } catch (e) {
        if (current) setCamera({ state: "failed", message: cameraError(e) });
      }
    })();
    return () => {
      current = false;
      stream?.getTracks().forEach((t) => t.stop());
    };
  }, [deviceId]);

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

  const parent = net.parent[face]!;
  const fills = samples.map((c) => (c ? `rgb(${c[0]}, ${c[1]}, ${c[2]})` : null));
  const marks = new Map<number, "next" | "from">([[face, "next"]]);
  if (step > 0 && parent >= 0) marks.set(parent, "from");
  const toward = parent >= 0 ? direction(net.centres[parent]!, net.centres[face]!) : null;

  return (
    <>
      <div className="camera-stage">
        <div className="camera-frame" style={camera.state === "on" ? { aspectRatio: `${camera.width} / ${camera.height}` } : undefined}>
          <video ref={video} playsInline muted aria-label="Camera" />
          {overlay && camera.state === "on" && (
            <svg className="camera-overlay" viewBox={`0 0 ${camera.width} ${camera.height}`} aria-hidden="true">
              <polygon className="overlay-face" points={overlay.outline.map((p) => p.join(",")).join(" ")} />
              {overlay.outlines.map((o, k) => (
                <polygon key={k} className="overlay-sticker" points={o.map((p) => p.join(",")).join(" ")} />
              ))}
            </svg>
          )}
          {camera.state !== "on" && (
            <p className={camera.state === "failed" ? "error camera-note" : "hint camera-note"}>
              {camera.state === "failed" ? camera.message : "Starting the camera…"}
            </p>
          )}
        </div>
      </div>
      <aside className="panel">
        <h2>
          Scan · face {step + 1} of {net.order.length}
        </h2>
        <p>
          {step === 0
            ? "Hold any face of the puzzle to the camera so that it fills the outline, its stickers in the squares. Keep in mind which side is on top: the next faces are found from this one."
            : toward
              ? `Hold the puzzle as when you took the face marked “from”, then turn it so that the face ${toward} it comes to the front, and fill the outline with it.`
              : "Hold the next face to the camera so that it fills the outline."}
        </p>
        <NetView
          puzzle={puzzle}
          net={net}
          fills={fills}
          marks={marks}
          label="Faces taken so far, the next one marked"
          className="mini"
        />
        <div className="row">
          <button className="primary" onClick={() => void capture()} disabled={camera.state !== "on"}>
            Take this face
          </button>
          <button onClick={() => setStep((s) => Math.max(0, s - 1))} disabled={step === 0}>
            Back
          </button>
          <button onClick={onCancel}>Cancel</button>
        </div>
        {devices.length > 1 && (
          <label className="row">
            Camera
            <select value={deviceId ?? ""} onChange={(e) => setDeviceId(e.target.value || null)}>
              <option value="">Default</option>
              {devices.map((d, i) => (
                <option key={d.deviceId} value={d.deviceId}>
                  {d.label || `Camera ${i + 1}`}
                </option>
              ))}
            </select>
          </label>
        )}
        {torch !== null && camera.state === "on" && (
          <button
            onClick={() => {
              const track = camera.stream.getVideoTracks()[0];
              void track?.applyConstraints({ advanced: [{ torch: !torch } as MediaTrackConstraintSet] }).then(() => setTorch(!torch));
            }}
          >
            {torch ? "Light off" : "Light on"}
          </button>
        )}
        <p className="hint">The pictures are read here, on this device, and are not sent anywhere.</p>
      </aside>
    </>
  );
}
