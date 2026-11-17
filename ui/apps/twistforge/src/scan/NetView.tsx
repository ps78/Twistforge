// The net drawn as SVG: every sticker filled with a colour (or hatched grey when it has none),
// some ringed, some faces marked. The Scan page paints on it; the camera shows its progress on a
// small one.

import type { CompiledPuzzle } from "@twistforge/engine";
import type { Net } from "./net";

/** What to draw, and what a pointer on a sticker does. */
export interface NetViewProps {
  puzzle: CompiledPuzzle;
  net: Net;
  /** Per sticker, its fill, or null for not known yet. */
  fills: (string | null)[];
  /** Stickers to ring, as a problem points at them. */
  ringed?: ReadonlySet<number>;
  /** Faces to mark: the one to take next (`"next"`) and the one to turn from (`"from"`). */
  marks?: ReadonlyMap<number, "next" | "from">;
  /** Called when a pointer goes down on a sticker, and as it moves over others while held. */
  onStroke?: (sticker: number, start: boolean) => void;
  label: string;
  className?: string;
}

/** The net, as SVG scaled to its box. */
export function NetView({ puzzle, net, fills, ringed, marks, onStroke, label, className }: NetViewProps) {
  const [minX, minY, maxX, maxY] = net.bounds;
  const pad = Math.max(maxX - minX, maxY - minY) * 0.03;
  // An outline as SVG points, the net's y turned to point down.
  const points = (outline: [number, number][]) => outline.map(([x, y]) => `${x},${-y}`).join(" ");
  return (
    <svg
      className={`net ${className ?? ""}`}
      viewBox={`${minX - pad} ${-maxY - pad} ${maxX - minX + 2 * pad} ${maxY - minY + 2 * pad}`}
      role="img"
      aria-label={label}
    >
      {net.faces.map((outline, f) => (
        <polygon key={`f${f}`} className={`net-face${marks?.get(f) ? ` ${marks.get(f)}` : ""}`} points={points(outline)} />
      ))}
      {net.stickers.map((outline, s) => {
        const fill = fills[s] ?? null;
        return (
          <polygon
            key={s}
            className={`net-sticker${fill ? "" : " empty"}${ringed?.has(s) ? " ringed" : ""}${onStroke ? " paintable" : ""}`}
            points={points(outline)}
            style={fill ? { fill } : undefined}
            onPointerDown={
              onStroke &&
              ((e) => {
                e.preventDefault();
                // Let the pointer move on to other stickers instead of staying captured by this one.
                (e.target as Element).releasePointerCapture?.(e.pointerId);
                onStroke(s, true);
              })
            }
            onPointerEnter={onStroke && ((e) => e.buttons !== 0 && onStroke(s, false))}
          />
        );
      })}
      {net.centres.map(([x, y], f) => (
        <text key={`t${f}`} className="net-name" x={x} y={-y} fontSize={Math.max(maxX - minX, maxY - minY) * 0.035}>
          {puzzle.faces[f]!.name}
        </text>
      ))}
      {marks &&
        [...marks].map(([f, kind]) => (
          <polygon key={`m${f}`} className={`net-mark ${kind}`} points={points(net.faces[f]!)} />
        ))}
    </svg>
  );
}
