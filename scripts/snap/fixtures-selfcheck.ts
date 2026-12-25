// The self-check `snap:all` renders before the real fixtures (#1579): one page for each way a fixture can fail, which must be reported as
// failed with its own reason, and three that must pass. The two `held` pages have their time stopped and started again. The errors come after the script's end, and the two `reloaded` pages fail on their second load only. A run whose self-check goes wrong stops there, since its other results prove nothing.

import { base, type Fixture } from "./base.ts";

const page = (snapScript: string, more: Partial<Fixture> = {}): Fixture => ({ ...base, snapScript, ...more });
// Puts one element on the page, where every check can reach it.
const put = (html: string) => `document.querySelector("main").insertAdjacentHTML("beforeend", ${JSON.stringify(html)});`;
const hinted = `<span id="selfcheck-hint" hidden>Says more</span>`;
// A script that does its work on a second load, which comes once the first has ended.
const again = (work: string) => `if (!sessionStorage.getItem("again")) { sessionStorage.setItem("again", "1"); setTimeout(() => location.reload(), 50); return; } ${work}`;
// Two pages that write the same key: each must find its own value there, and nothing that only the other one wrote.
const alone = (own: string, other: string) =>
  page(
    `await new Promise((done) => setTimeout(done, 300));
    if (localStorage.getItem("selfcheck") !== "${own}") log("snap:fail another page's value is in the storage: " + localStorage.getItem("selfcheck"));
    if (localStorage.getItem("selfcheck-${other}") !== null) log("snap:fail another page's key is in the storage");
    log("storage ok");`,
    { storage: { selfcheck: own, [`selfcheck-${own}`]: own }, snapDone: "storage ok" },
  );

/** Each page, and the reason it must fail for; null is a page that must pass. */
export const selfCheck: Record<string, { fixture: () => Fixture; reason: RegExp | null }> = {
  failLine: { fixture: () => page(`log("snap:fail on purpose");`), reason: /^snap:fail on purpose$/ },
  failLineBroken: { fixture: () => page(`log("snap:fail on purpose,\\nover two lines");`), reason: /^snap:fail on purpose,\nover two lines$/ },
  uncaughtError: { fixture: () => page(`setTimeout(() => { throw new Error("thrown on purpose"); }, 300);`), reason: /^Uncaught Error: thrown on purpose/ },
  rejectedPromise: { fixture: () => page(`await new Promise((done) => requestAnimationFrame(done)); void Promise.reject(new Error("rejected on purpose"));`), reason: /^Uncaught \(in promise\) Error: rejected on purpose/ },
  rejectedOnTheClock: { fixture: () => page(`void Promise.reject(new Error("rejected on purpose"));`, { realTime: "the wait after the last line is the real clock's" }), reason: /^Uncaught \(in promise\) Error: rejected on purpose/ },
  neverReady: { fixture: () => page(`log("ran");`, { realTime: "only a page on the real clock is waited for", readyWithin: 500, snapSetup: `const again = () => setTimeout(again, 100); addEventListener("DOMContentLoaded", again);` }), reason: /^snap:fail the page was not ready 0\.5 s after its load: .*a timer of 100 ms/ },
  neverEnds: { fixture: () => page(`await new Promise(() => {});`), reason: /^the page never reached its end/ },
  noLastLine: { fixture: () => page(`return;`, { snapDone: "all looked at" }), reason: /^the script never logged its last line, "all looked at"/ },
  lowContrast: { fixture: () => page(put(`<p style="position: fixed; top: 200px; left: 500px; z-index: 99; background: #fff; color: #ddd">Hard to read</p>`), { contrast: true }), reason: /^snap:fail contrast: .*Hard to read/ },
  noHint: { fixture: () => page(put(`<button>Says nothing on hover</button>`)), reason: /^snap:fail hover: no hover on button/ },
  noName: { fixture: () => page(put(`<button data-hint="selfcheck-hint"></button>${hinted}`)), reason: /^snap:fail a11y: no accessible name on button/ },
  reloaded: { fixture: () => page(again(`${put(`<button data-hint="selfcheck-hint"></button>${hinted}`)} log("loaded again");`), { snapDone: "loaded again" }), reason: /^snap:fail a11y: no accessible name on button/ },
  reloadedNeverEnds: { fixture: () => page(again(`await new Promise(() => {});`)), reason: /^the page never reached its end/ },
  // The error comes 50 ms after the last line, which itself comes only in the drawn frames after the page's time.
  heldError: { fixture: () => page(`await __snapKey("Tab"); for (let i = 0; i < 6; i++) await new Promise((done) => requestAnimationFrame(done)); setTimeout(() => { throw new Error("late on purpose"); }, 50); log("frames ok");`, { realKeys: true, heldAnswer: true, snapDone: "frames ok" }), reason: /^Uncaught Error: late on purpose/ },
  heldReload: { fixture: () => page(`await __snapKey("Tab"); ${again(`log("loaded again");`).replace("setTimeout(() => location.reload(), 50)", "location.reload()")}`, { realKeys: true, heldAnswer: true, snapDone: "loaded again" }), reason: null },
  ownStorageOne: { fixture: () => alone("one", "two"), reason: null },
  ownStorageTwo: { fixture: () => alone("two", "one"), reason: null },
};
