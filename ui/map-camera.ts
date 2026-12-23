// The Map view's camera (spec #380, ticket #383; spec #548 Group 4), as pure logic. Split from `map-model.ts` by concern.

import type { Point, Rect } from "./map-model.js";
import type { Camera, CameraMode } from "./types.js";

// ---- The map's camera (spec #380, ticket #383): pan and zoom applied to the world, in place of a scrolling box. A point `p` of the world
// lands at `p * scale + (x, y)` in the map area, as with `briefCamera`.

// A manual view (including one saved before modes) is stored relative to the top of the Map view.
// Add the head height on save and subtract it on restore. Fit and following always reframe on open.
export function offsetManualView(camera: Camera, dy: number): Camera {
  return camera.mode === "fitted" || camera.mode === "following" ? camera : { ...camera, y: camera.y + dy };
}

const zoomLimits = { min: 0.4, max: 2 };
/** Zooms `camera` by `factor` around the area's point (px, py), which keeps the world point under it; the scale is held to `zoomLimits`. */
export function zoomAt(camera: Camera, factor: number, px: number, py: number): Camera {
  const floor = Math.min(zoomLimits.min, camera.scale); // Fit may have framed the map below the manual zoom floor.
  const scale = Math.min(zoomLimits.max, Math.max(floor, camera.scale * factor));
  const r = scale / camera.scale;
  return { scale, x: px - (px - camera.x) * r, y: py - (py - camera.y) * r };
}
/** The camera a drag of the empty background gives: `start` moved by the pointer's travel from `from` to `at`, at the same scale. */
export const panTo = (start: Camera, from: Point, at: Point): Camera => ({ scale: start.scale, x: start.x + at.x - from.x, y: start.y + at.y - from.y });
/**
 * The camera that fits `box` (the whole map) into an area `area` large with `gutter` kept around it, centred; never above 125 % (a small map is
 * not blown up).
 */
export function fitCamera(box: Rect, area: { w: number; h: number }, gutter: number): Camera {
  const room = { w: Math.max(1, area.w - 2 * gutter), h: Math.max(1, area.h - 2 * gutter) };
  const scale = Math.min(room.w / Math.max(1, box.x1 - box.x0), room.h / Math.max(1, box.y1 - box.y0), 1.25);
  return { scale, x: area.w / 2 - ((box.x0 + box.x1) / 2) * scale, y: area.h / 2 - ((box.y0 + box.y1) / 2) * scale };
}
/** The first frame keeps titles legible even when the whole map cannot fit. */
export function firstCamera(box: Rect, area: { w: number; h: number }, gutter: number): Camera {
  const fitted = fitCamera(box, area, gutter);
  return fitted.scale >= 0.5 ? fitted : { scale: 0.5, x: gutter - box.x0 * 0.5, y: gutter - box.y0 * 0.5 };
}

// 12 px over `--size-small` (12.5px) and `--size` (14px) in tokens.css.
// The last band holds each name to one line: two would reach the next plate, or an open zone's header sooner (#1452).
export function zoomBand(scale: number, zoneOpen: boolean) {
  if (scale >= 12 / 12.5) return "detail";
  if (scale >= 12 / 14) return "captions";
  if (scale >= 0.65) return "overview-near";
  if (scale >= 0.5) return "overview-middle";
  return scale >= (zoneOpen ? 0.4 : 0.33) ? "overview-far" : "overview-far-line";
}

/**
 * Reveals plates spanning `left` to `right` of the world by panning just enough to bring them, with `wanted` gutter, inside the visible band of
 * the area (from the panel's right edge to the sheet's left edge, in area coordinates). The gutter shrinks to the room the band has; a span
 * wider than the band is left where it is. Only the camera moves: no position is written.
 */
export function revealPan(camera: Camera, left: number, right: number, band: { left: number; right: number }, wanted: number): Camera {
  const [lo, hi] = [left * camera.scale + camera.x, right * camera.scale + camera.x];
  const gutter = Math.min(wanted, (band.right - band.left - (hi - lo)) / 2);
  if (gutter < 0) return camera;
  if (hi + gutter > band.right) return { ...camera, x: camera.x + band.right - (hi + gutter) };
  if (lo - gutter < band.left) return { ...camera, x: camera.x + band.left - (lo - gutter) };
  return camera;
}
export type CanvasArea = Point & { w: number; h: number; windowWidth: number; windowHeight: number };

/**
 * The map's one camera, shared by Daniel's view and a PR brief's: a brief borrows it with `lend` while it plays (each step may lend again),
 * and `giveBack` shows Daniel's view as the brief found it. While lent, Daniel's moves are refused (`move` says false), so his view is never
 * the brief's.
 */
export type CameraRig = {
  shown: () => Camera;
  user: () => Camera;
  lent: () => boolean;
  move: (to: Camera, mode?: CameraMode) => boolean;
  resize: (before: CanvasArea, after: CanvasArea, fit: () => Camera) => void;
  setUser: (saved: Camera) => void;
  lend: (to: Camera) => void;
  giveBack: () => Camera;
};
export function cameraRig(start: Camera): CameraRig {
  let user = start;
  let borrowed: Camera | null = null;
  return {
    shown: () => borrowed ?? user,
    user: () => user,
    lent: () => borrowed !== null,
    move: (to, mode = "yours") => {
      if (borrowed) return false;
      user = { ...to, mode };
      return true;
    },
    resize: (before, after, fit) => {
      const windowChanged = before.windowWidth !== after.windowWidth || before.windowHeight !== after.windowHeight;
      if (windowChanged && (user.mode === "following" || user.mode === "fitted")) {
        user = { ...fit(), mode: user.mode };
        return;
      }
      // With the same window only the canvas origin matters (the head can grow or shrink).
      const dx = windowChanged ? (after.w - before.w) / 2 : before.x - after.x;
      const dy = windowChanged ? (after.h - before.h) / 2 : before.y - after.y;
      if (dx || dy) user = { ...user, x: user.x + dx, y: user.y + dy };
    },
    // A layout committed while a brief is playing updates the camera returned when it ends.
    setUser: (saved) => { user = saved; },
    lend: (to) => {
      borrowed = to;
    },
    giveBack: () => {
      borrowed = null;
      return user;
    },
  };
}
