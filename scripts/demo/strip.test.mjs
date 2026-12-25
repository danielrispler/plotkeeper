// The strip and the ring (spec #1608, "The strip" and "What shows a visitor where to press"), as one table: what the strip says and has, and
// what the ring stands on, after what was opened.
import assert from "node:assert/strict";
import { test } from "node:test";
import { pressedIn, stripOf } from "./player/model.mjs";

const part = { open: "part", by: "visitor" };
const change = { open: "change", by: "visitor" };
const none = { open: null, by: null };
const byPage = (state) => ({ ...state, by: "page" });

const press = "Press a part to see who is working there";
const explained = "This map was explained with Claude. Yours starts free, with names from your folders.";
const ready = "A change is ready: see what it could break";
const made = "We made this change for the demo. It is not a bug in excalidraw.";

test("the strip's line and the ring's place follow what is open and what was pressed", () => {
  // What was open, one after the other; the change that is ready; the line; the ring.
  for (const [what, states, number, line, ring, more] of [
    ["nothing yet", [none], null, press, "part"],
    ["nothing yet, and the change is ready", [none], 7, press, "part"],
    ["a part", [none, part], 7, explained, null],
    ["after a part, before the change is ready", [part, none], null, "", null],
    ["after a part, once the change is ready", [part, none], 7, ready, "change"],
    ["the explanation", [part, none, change], 7, made, null],
    ["after the explanation, and no part", [change, none], 7, press, "part"],
    ["after both", [part, none, change, none], 7, "", null],
    ["a part again, after both", [change, part], 7, explained, null],
    ["a part that the page around it opened", [byPage(part)], 7, explained, null],
    ["after what the page around it opened", [byPage(part), byPage(change), none], 7, press, "part"],
    ["paused", [none], 7, press, "part", { paused: true, button: "Play" }],
    ["at the end", [part, none], 7, ready, "change", { clock: "ended", button: "Play" }],
    ["out of sight, or on its way to another time", [none], 7, press, null, { clock: "waiting" }],
  ]) {
    const { clock = "playing", paused = false, button = "Pause" } = more ?? {};
    const pressed = states.reduce(pressedIn, { part: false, change: false });
    // A frame without the strip is led by the page around it, which opens the change itself.
    for (const [where, embed, strip, rings] of [["", false, true, ring], [" without the strip", false, false, ring], [" in a frame", true, true, ring], [" in a frame that is led", true, false, ring === "change" ? null : ring]]) {
      const given = { state: { clock, paused, ...states.at(-1) }, change: number, pressed, embed, strip, project: "/Users/Shared/demo/excalidraw", length: 140_000 };
      const got = stripOf(given);
      assert.deepEqual(got, { said: "Recorded session · 2 min, waits shortened", line, ring: rings, button, own: !embed, tray: number !== null && (strip || !embed) }, what + where);
      // A film points nowhere.
      assert.equal(stripOf({ ...given, film: true }).ring, null, `${what + where}, in a film`);
    }
  }
  const said = (length) => stripOf({ state: { clock: "playing", paused: false, ...none }, change: null, pressed: {}, embed: true, strip: true, project: "shop", length }).said;
  assert.deepEqual([said(360_000), said(10_000)], ["Recorded session · 6 min, waits shortened", "Recorded session · 10 s, waits shortened"]);
});
