// The time of a recording (spec #1608, "The player"): it runs, waits and starts over, and tells `due` when something is. A round is the same
// recording with every time later by one constant, so the page's time never goes back.
import { playedAt, recordedAt } from "./model.mjs";

/** The clock of `{ from, to, pairs }`, standing at its start. `due` is called when the clock comes to a time that `next` gave, recorded, or to the end. */
export function clockOf({ from, to, pairs }, { next, due }) {
  const length = pairs.at(-1)[1];
  let [round, stood, since, timer] = [0, 0, null, undefined];
  const played = () => (since === null ? stood : Math.min(length, stood + performance.now() - since));
  const recorded = () => recordedAt(pairs, played());
  const wake = () => {
    clearTimeout(timer);
    if (since === null) return;
    timer = setTimeout(() => {
      due();
      wake();
    }, Math.max(1, playedAt(pairs, Math.min(to, next())) - played()));
  };
  return {
    played, recorded, wake,
    /** What the round adds to a recorded time. */
    later: () => round * (to - from),
    runs: () => since !== null,
    ended: () => played() >= length,
    run(on) {
      if (on === (since !== null)) return;
      stood = played();
      since = on ? performance.now() : null;
      wake();
    },
    /** Goes to a played time; an earlier one is the next round's. */
    go(there) {
      if (there < played()) round++;
      stood = there;
      if (since !== null) since = performance.now();
      wake();
    },
  };
}
