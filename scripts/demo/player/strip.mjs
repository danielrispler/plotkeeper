// What stands around the map for a visitor (spec #1608, "The strip" and "What shows a visitor where to press"): the strip, the ring that shows
// where to press, and the row of the change once it is ready. `stripOf` says what they hold; `player.css` says how they look.
import { pressedIn, stripOf } from "./model.mjs";
import { player } from "./player.mjs";

const options = new URLSearchParams(location.search);
const embed = options.has("embed");
const strip = options.get("strip") !== "off";
const film = options.has("film");

// A film says "whole" here, and shows a part's panel as the product does.
document.documentElement.dataset.demoSheet ??= "short";

const node = (tag, className, words = "", more = {}) => Object.assign(document.createElement(tag), { className, textContent: words, ...more });
const button = (className, words, press) => {
  const made = node("button", className, words, { type: "button" });
  made.addEventListener("click", press);
  return made;
};

// The map takes the keyboard for the product's shortcuts, which aren't here: Tab goes on to its parts.
const body = document.getElementById("map-body");
const skipCanvas = () => {
  for (const canvas of body.querySelectorAll(".map-canvas")) canvas.tabIndex = -1;
};
new MutationObserver(skipCanvas).observe(body, { childList: true });
skipCanvas();

let pressed = { part: false, change: false };
// What a visitor missed is read from a part, and is not the change that is ready.
const state = () => (player.readsMissed() ? { ...player.state(), open: "part" } : player.state());
const now = () => stripOf({ state: state(), change: player.change(), pressed, embed, strip, film, project: player.project, length: player.length });

// ---- The strip.

const line = node("p", "demo-line", "", { role: "status" });
const pause = button("demo-pause", "Pause", () => {
  const { clock, paused } = player.state();
  if (clock === "ended") player.replay();
  else if (paused) player.play();
  else player.pause();
});

const command = "npx plotkeeper";
let copied;
const copy = button("demo-copy", command, async () => {
  // A page that isn't served securely has no clipboard.
  const done = await navigator.clipboard?.writeText(command).then(() => true, () => false);
  clearTimeout(copied);
  told.textContent = done ? "Copied" : "Copy failed";
  copied = setTimeout(() => { told.textContent = ""; }, 2000);
});
Object.assign(copy, { ariaLabel: `Copy ${command}`, translate: false });
const told = node("span", "demo-told", "", { role: "status" });

function drawStrip() {
  const { said, own } = now();
  const box = node("aside", "demo-strip", "", { ariaLabel: "Recorded session" });
  const play = node("div", "demo-play");
  play.append(pause, button("demo-replay", "Replay", player.replay));
  box.append(node("p", "demo-said", said), line, play);
  if (own) {
    const more = node("div", "demo-own");
    more.append(copy, told, node("a", "", "plotkeeper.dev", { href: "../" }));
    box.append(more);
  }
  document.body.append(box);
}

// ---- The ring and the row. The page draws its map anew at any time, so both hang on what a node is and not on the node.

const [row, ring] = [node("style", ""), node("style", "")];
document.head.append(row, ring);
let [place, timer] = [null, undefined];
const rung = new Set();

// While its explanation is open, the change isn't offered again.
const show = (number) => {
  row.textContent = number === null ? "" : `body:not(.brief-open) .map-tray:has([data-pr="${number}"]) { display: flex !important } .tray-row:not([data-pr="${number}"]) { display: none !important }`;
};

// Whether all of a node is in view, also of the page around a frame, and nothing stands over it.
const inView = (nodes) => new Promise((done) => {
  if (!nodes.length) return done([]);
  const watch = new IntersectionObserver((seen) => {
    watch.disconnect();
    done(seen.filter(({ intersectionRatio }) => intersectionRatio > 0.99).map(({ target }) => target).filter((target) => {
      const { left, top, right, bottom } = target.getBoundingClientRect();
      return [[left + 9, top + 9], [right - 9, top + 9], [left + 9, bottom - 9], [right - 9, bottom - 9]].every(([x, y]) => target.contains(document.elementFromPoint(x, y)));
    }));
  });
  for (const each of nodes) watch.observe(each);
});

async function stand() {
  const mine = place;
  const targets = await inView([...document.querySelectorAll(mine === "part" ? "#map .plate:has([data-on-plate])" : ".map-tray")]);
  if (mine !== place) return;
  // A part where someone is at work says more than one where an agent waits.
  const target = targets.find((node) => node.querySelector('.avatar:is([data-look="editing"], [data-look="reading"])')) ?? targets[0];
  // An agent comes, or the visitor scrolls on.
  if (!target) return wait();
  const on = mine === "part" ? `.plate[data-id=${JSON.stringify(target.dataset.id)}]` : ".map-tray";
  const [x, y] = [target.offsetWidth, target.offsetHeight].map((size) => 1 + 32 / size);
  // It grows by a transform, which costs the page nothing while the recording plays.
  ring.textContent = `@media (prefers-reduced-motion: no-preference) {
      ${on}::after { content: ""; position: absolute; inset: 0; border: 2px solid var(--demo-ring, var(--ring-warm)); border-radius: inherit; pointer-events: none; opacity: 0; --demo-ring-to: ${x}, ${y}; animation: demo-ring 1.5s ease-out 3; }
    }
    @media (prefers-reduced-motion: reduce) { ${on} { outline: 2px solid var(--demo-ring, var(--ring-warm)); outline-offset: 4px } }`;
}
function wait() {
  clearTimeout(timer);
  if (place && !ring.textContent && !rung.has(place)) timer = setTimeout(stand, place === "part" ? 3000 : 300);
}
// Three seconds without a press.
addEventListener("pointerdown", wait, true);
document.addEventListener("animationend", ({ animationName }) => {
  if (animationName !== "demo-ring") return;
  rung.add(place);
  ring.textContent = "";
});

function draw() {
  pressed = pressedIn(pressed, state());
  const is = now();
  if (line.textContent !== is.line) line.textContent = is.line;
  pause.textContent = is.button;
  // In a film the row stays as the product draws it.
  if (film) row.textContent = ".map-tray:not(:empty) { display: flex !important }";
  else show(is.tray ? player.change() : null);
  if (is.ring === place) return;
  place = is.ring;
  ring.textContent = "";
  wait();
}

if (strip) drawStrip();
player.onState(draw);
draw();
