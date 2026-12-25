// The camera's sums. A camera is { x, y, scale }: a place [px, py] of the map stands on screen at x + px * scale, y + py * scale.
// A box is [left, top, width, height].

export const clamp = (v, least = 0, most = 1) => Math.min(most, Math.max(least, v));
export const ease = (t) => t * t * (3 - 2 * t);

/**
 * How far the camera is between two topics when the page is `t` of the way: it gathers speed over a third of the way, keeps it, and slows down over
 * a third. For the first and the last `hold` it only creeps, by `creep` of the page's own pace, so it never stands still under a scroll.
 */
export function way(t, hold, creep) {
  const ramp = 0.34;
  const start = (u) => (u - (ramp / Math.PI) * Math.sin((Math.PI * u) / ramp)) / 2;
  const u = clamp((t - hold) / (1 - 2 * hold));
  const gone = u < ramp ? start(u) : u > 1 - ramp ? 1 - ramp - start(1 - u) : u - ramp / 2;
  return creep * t + ((1 - creep) * gone) / (1 - ramp);
}

/**
 * `values` after `dt` seconds on their way to `goals`, with their new `speeds`. Each starts and stops softly, never swings past its goal, keeps its
 * speed when the goal moves or turns back, and is `lag` seconds behind one that moves on steadily.
 */
export function follow(values, speeds, goals, dt, lag) {
  const pull = 2 / lag;
  const left = Math.exp(-pull * dt);
  const pushes = values.map((v, i) => (speeds[i] + pull * (v - goals[i])) * dt);
  return {
    values: goals.map((goal, i) => goal + (values[i] - goal + pushes[i]) * left),
    speeds: speeds.map((speed, i) => (speed - pull * pushes[i]) * left),
  };
}

/**
 * The camera that shows the map's `box` whole, in the middle of the screen's `view`. A box that would be smaller than `least` runs out of the
 * view's foot instead.
 */
export function fit([bx, by, bw, bh], [vx, vy, vw, vh], most, least = 0) {
  const scale = Math.max(least, Math.min(vw / bw, vh / bh, most));
  const above = Math.max(0, vh - bh * scale) / 2;
  return { scale, x: vx + vw / 2 - (bx + bw / 2) * scale, y: vy + above - by * scale };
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

/** The smallest box around `boxes`. */
export function union(boxes) {
  const left = Math.min(...boxes.map((b) => b[0]));
  const top = Math.min(...boxes.map((b) => b[1]));
  return [left, top, Math.max(...boxes.map((b) => b[0] + b[2])) - left, Math.max(...boxes.map((b) => b[1] + b[3])) - top];
}

/** The piece of the map with `box` in its middle, at least `w` by `h`, and inside `home` as far as it fits there. */
export function around([left, top, width, height], [w, h], home) {
  const side = [Math.max(w, width + 24), Math.max(h, height + 24)];
  const start = (from, size, long, home0, homeSize) => clamp(from + size / 2 - long / 2, home0, Math.max(home0, home0 + homeSize - long));
  return [start(left, width, side[0], home[0], home[2]), start(top, height, side[1], home[1], home[3]), ...side];
}
