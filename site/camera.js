// The camera's sums. A camera is { x, y, scale }: a place [px, py] of the map stands on screen at x + px * scale, y + py * scale.
// A box is [left, top, width, height].

export const clamp = (v, least = 0, most = 1) => Math.min(most, Math.max(least, v));
export const ease = (t) => t * t * (3 - 2 * t);

/** `t` with a rest at both ends: over the first and the last `hold` of the way nothing moves. */
export const rest = (t, hold) => ease(clamp((t - hold) / (1 - 2 * hold)));

/** The camera that shows the map's `box` whole, in the middle of the screen's `view`. */
export function fit([bx, by, bw, bh], [vx, vy, vw, vh], most) {
  const scale = Math.min(vw / bw, vh / bh, most);
  return { scale, x: vx + vw / 2 - (bx + bw / 2) * scale, y: vy + vh / 2 - (by + bh / 2) * scale };
}

/** Between two cameras on a screen of w by h: the zoom goes by its logarithm and the middle of the view with it, so a move never swings. */
export function between(a, b, t, w, h) {
  const scale = a.scale * (b.scale / a.scale) ** t;
  const middle = ({ x, y, scale: s }) => [(w / 2 - x) / s, (h / 2 - y) / s];
  const [ax, ay] = middle(a);
  const [bx, by] = middle(b);
  const zooms = Math.abs(a.scale - b.scale) > 0.001;
  const k = zooms ? (1 / scale - 1 / a.scale) / (1 / b.scale - 1 / a.scale) : t;
  return { scale, x: w / 2 - (ax + (bx - ax) * k) * scale, y: h / 2 - (ay + (by - ay) * k) * scale };
}

/** The piece of the map around some parts' boxes, at least `w` by `h`, and inside `home` as far as it fits there. */
export function around(boxes, [w, h], home) {
  if (!boxes.length) return home;
  const left = Math.min(...boxes.map((b) => b[0]));
  const top = Math.min(...boxes.map((b) => b[1]));
  const width = Math.max(w, Math.max(...boxes.map((b) => b[0] + b[2])) - left + 24);
  const height = Math.max(h, Math.max(...boxes.map((b) => b[1] + b[3])) - top + 24);
  const centre = (from, size, side) => from + size / 2 - side / 2;
  const span = Math.max(...boxes.map((b) => b[0] + b[2])) - left;
  const drop = Math.max(...boxes.map((b) => b[1] + b[3])) - top;
  const inside = (at, side, from, size) => clamp(at, from, Math.max(from, from + size - side));
  return [inside(centre(left, span, width), width, home[0], home[2]), inside(centre(top, drop, height), height, home[1], home[3]), width, height];
}
