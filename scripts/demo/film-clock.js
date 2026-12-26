// The page's whole time in one hand (spec danielrispler/plotkeeper#1608, "The film"). `film.mjs` puts these functions' source in the page before
// its own code, so each uses nothing from outside itself.

/**
 * Pauses each animation at the start of the browser's own next frame. Chrome would draw one that has just begun as running, and what it then
 * keeps shows in later pictures; whether such a frame comes before the clock takes the animation hangs on the machine (#1666).
 */
function holdAnimations() {
  const frame = window.requestAnimationFrame.bind(window);
  const hold = () => {
    for (const each of document.getAnimations()) if (each.timeline === document.timeline && each.playState === "running") each.pause();
    frame(hold);
  };
  frame(hold);
}

/**
 * Stands in for `performance.now`, the timers, the animation frames and the time of every running CSS and Web Animation. They stand still
 * until `film.to(ms)` takes them to a time, which comes back once all that was due is done and drawn. `film.drawn()` comes back once the page
 * is drawn as it is. The player's `Date` follows `performance.now`.
 */
function filmClock() {
  const real = { timeout: window.setTimeout.bind(window), frame: window.requestAnimationFrame.bind(window), json: Response.prototype.json };
  let [now, last, reading] = [0, 0, 0];
  const [timers, frames, begun] = [new Map(), new Map(), new WeakMap()];
  performance.now = () => now;
  window.setTimeout = (run, ms = 0, ...given) => { timers.set(++last, { at: now + Math.max(0, ms), run: () => run(...given) }); return last; };
  window.setInterval = (run, ms = 0, ...given) => {
    const id = ++last;
    const again = () => timers.set(id, { at: now + Math.max(1, ms), run: () => { again(); run(...given); } });
    again();
    return id;
  };
  window.clearTimeout = window.clearInterval = (id) => void timers.delete(id);
  window.requestAnimationFrame = (run) => { frames.set(++last, run); return last; };
  window.cancelAnimationFrame = (id) => void frames.delete(id);
  // The page puts its spinners in step by their start.
  Object.defineProperty(Animation.prototype, "startTime", { configurable: true, get() { return begun.get(this) ?? null; }, set(at) { begun.set(this, at); } });
  // An answer is read in the browser's own time, so the page's waits for it.
  Response.prototype.json = function () {
    reading++;
    return real.json.call(this).finally(() => { reading--; });
  };

  const attempt = (run) => { try { run(); } catch (error) { reportError(error); } };
  const drawn = async () => { do await new Promise((done) => real.frame(() => real.timeout(done))); while (reading); };
  const placeAnimations = () => {
    for (const each of document.getAnimations()) {
      if (each.timeline !== document.timeline || each.playState === "finished") continue;
      if (!begun.has(each)) begun.set(each, now);
      if (each.playState !== "paused") each.pause();
      const at = now - begun.get(each);
      if (at >= each.effect.getComputedTiming().endTime) each.finish();
      else each.currentTime = at;
    }
  };
  const next = (ms) => [...timers].filter(([, { at }]) => at <= ms).sort(([a, one], [b, other]) => one.at - other.at || a - b)[0];
  window.film = {
    drawn,
    async to(ms) {
      for (let due = next(ms); due; due = next(ms)) {
        const [id, { at, run }] = due;
        timers.delete(id);
        now = Math.max(now, at);
        attempt(run);
        // The promises it settles come before the next timer.
        for (let i = 0; i < 20; i++) await null;
      }
      now = ms;
      for (const [id, run] of [...frames]) if (frames.delete(id)) attempt(() => run(now));
      // What was asked for is read before an animation ends: else its end and the answer reach the page in either order (#1666).
      do await new Promise((done) => real.timeout(done)); while (reading);
      // Once for what is there, and once for what the drawing and the answers brought.
      for (let i = 0; i < 2; i++) {
        placeAnimations();
        await drawn();
      }
    },
  };
}

/** What runs in the page before its own code. */
export const clockScript = `(${holdAnimations})(); (${filmClock})();`;
