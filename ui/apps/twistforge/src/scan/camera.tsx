// The camera, as both ways of capturing use it: starting it, choosing among several, its light, and
// what to say when there is none.

import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";

/** The camera's state. */
export type Camera =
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
export function smallJpeg(source: HTMLCanvasElement, long: number): Promise<Blob | null> {
  const scale = Math.min(1, long / Math.max(source.width, source.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(source.width * scale);
  canvas.height = Math.round(source.height * scale);
  canvas.getContext("2d")!.drawImage(source, 0, 0, canvas.width, canvas.height);
  return new Promise((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.82));
}

/** What to say over the picture while there is none. */
export function CameraNote({ camera }: { camera: Camera }) {
  if (camera.state === "on") return null;
  return <p className={camera.state === "failed" ? "error camera-note" : "hint camera-note"}>{camera.state === "failed" ? camera.message : "Starting the camera…"}</p>;
}

/**
 * The camera while the component using it is on the page: `video` goes on the element that shows
 * it, `controls` are its light and the choice of camera, where there are any.
 */
export function useCamera(): { video: RefObject<HTMLVideoElement | null>; camera: Camera; controls: ReactNode } {
  const video = useRef<HTMLVideoElement>(null);
  const [camera, setCamera] = useState<Camera>({ state: "starting" });
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([]);
  const [deviceId, setDeviceId] = useState<string | null>(null);
  const [torch, setTorch] = useState<boolean | null>(null);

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

  const controls = (
    <>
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
      {devices.length > 1 && (
        <select aria-label="Camera" value={deviceId ?? ""} onChange={(e) => setDeviceId(e.target.value || null)}>
          <option value="">Default camera</option>
          {devices.map((d, i) => (
            <option key={d.deviceId} value={d.deviceId}>
              {d.label || `Camera ${i + 1}`}
            </option>
          ))}
        </select>
      )}
    </>
  );
  return { video, camera, controls };
}
