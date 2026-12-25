// The recorder's second tab (spec danielrispler/plotkeeper#1608, "The recorder"): it presses what a visitor can press, so the answers are on the
// tape from the moment they were true. The tap in it sends nothing but reads.
import { setTimeout as delay } from "node:timers/promises";
import { until } from "./chrome.mjs";

const plateOf = (id) => `#map .plate[data-id=${JSON.stringify(id)}]`;

// One walk over the map in `tab`, noted in `did`.
function walkOver(tab, did, trouble) {
  const settled = () => until("the page's answers", () => tab.js("demoTab.idle()"));
  const idsOf = (selector) => tab.js(`[...document.querySelectorAll(${JSON.stringify(selector)})].map(({ dataset }) => dataset.id)`);
  // Presses the first `selector` there is; whether there was one.
  const press = async (selector) => {
    const pressed = await tab.js(`(() => { const found = document.querySelector(${JSON.stringify(selector)}); found?.click(); return !!found; })()`);
    if (pressed) await settled();
    return pressed;
  };
  // Reads the explanation that `selector` opens to its last step. A step that asks something is answered, right or wrong, since it holds the
  // next one; the answer is the page's own and isn't sent.
  const readSteps = async (name) => {
    const next = () => tab.js(`(({ textContent, disabled }) => disabled ? "asks" : textContent)(document.getElementById("brief-next"))`);
    for (let presses = 0, now = await next(); now !== "Done"; now = await next()) {
      if (++presses > 200 || !(await press(now === "asks" ? "#map-brief .brief-opt, #map .plate.pick:not(.picked)" : "#brief-next"))) throw Error("it does not go on");
    }
    did.explained.add(name);
  };
  const readThrough = async (selector, name) => {
    await press(selector);
    // One that can't be read doesn't keep the walk from the parts.
    if (await tab.js(`!!document.querySelector("#map-brief.open #brief-next")`)) await readSteps(name).catch((error) => trouble(`the explanation of ${name}: ${error.message}`));
    await press(".brief-leave");
    await press("#map-panel .panel-close");
  };
  // A visitor sees the changes that the tray shows, and no more.
  const readReady = async (seen) => {
    for (const number of await tab.js("demoTab.explained()")) {
      if (seen.has(number)) continue;
      seen.add(number);
      if (await press(`.tray-row[data-pr="${number}"]`)) await readThrough("#map-panel .pr-continue", `#${number}`);
    }
  };
  return async () => {
    // The map is read again when it landed.
    await delay(300);
    await settled();
    const seen = new Set();
    await readReady(seen);
    // A closed zone's parts are on the map only once it is open.
    for (const zone of await idsOf("#map .plate.zone")) await press(`${plateOf(zone)} .zone-toggle`);
    for (const part of await idsOf("#map .plate:not(.zone)")) {
      if (!(await press(`${plateOf(part)} .plate-open`))) continue;
      did.parts.add(part);
      if (await tab.js(`demoTab.told().includes(${JSON.stringify(part)})`)) await readThrough("#map-sheet .sheet-catch-up", `the change ${part} has unread`);
      // One that became ready meanwhile doesn't wait for the rest of the parts.
      await readReady(seen);
    }
    await press("#map-sheet .sheet-close");
    did.walks++;
  };
}

/** Walks the map in `tab` once, then again after each `landed()`. `trouble` is told what went wrong; `did` says how far it came. */
export function startWalk(tab, trouble) {
  const did = { walks: 0, parts: new Set(), explained: new Set() };
  const walk = walkOver(tab, did, trouble);
  let again = true;
  let wake = () => {};
  const loop = async () => {
    for (;;) {
      if (!again) await new Promise((done) => { wake = done; });
      again = false;
      try {
        await walk();
      } catch (error) {
        // The first tab records on either way.
        trouble(`a walk stopped halfway, and starts again: ${error.message}`);
        await delay(5000);
        again = true;
      }
    }
  };
  void loop();
  return { did, landed: () => { again = true; wake(); } };
}
