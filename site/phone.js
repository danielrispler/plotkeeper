// The phone's page. It scrolls as pages do: nothing here listens to the scroll, and every picture but the first moves once, when it is first seen.

const byId = (id) => document.getElementById(id);
const make = (tag, className, text) => Object.assign(document.createElement(tag), { className: className ?? "", textContent: text ?? "" });
const calm = matchMedia("(prefers-reduced-motion: reduce)");

/** Runs `then` once, when `share` of `el` is on the screen. */
function whenSeen(el, share, then) {
  const eye = new IntersectionObserver(
    ([{ isIntersecting }]) => {
      if (!isIntersecting) return;
      eye.disconnect();
      then();
    },
    { threshold: share },
  );
  eye.observe(el);
}

// The first screen's loop. It plays only on the screen, and is fetched only to be played: with reduced motion, when somebody presses its button.
const loop = byId("loop");
const hold = byId("loop-hold");
let held = calm.matches;
let onScreen = false;
function run() {
  hold.classList.toggle("held", held);
  hold.setAttribute("aria-label", held ? "Play the moving picture" : "Pause the moving picture");
  if (held || !onScreen) return loop.pause();
  if (!loop.childElementCount) {
    const files = { "phone/loop.av1.mp4": 'video/mp4; codecs="av01.0.09M.10"', "phone/loop.mp4": "video/mp4" };
    for (const [src, type] of Object.entries(files)) loop.append(Object.assign(document.createElement("source"), { src, type }));
    loop.load();
  }
  loop.play().catch(({ name }) => {
    if (name !== "NotAllowedError") return; // paused again before it began
    held = true; // refused, to save power: the button offers it
    run();
  });
}
hold.addEventListener("click", () => {
  held = !held;
  run();
});
new IntersectionObserver(
  ([{ isIntersecting }]) => {
    onScreen = isIntersecting;
    run();
  },
  { threshold: 0.2 },
).observe(loop);

// The film, over the whole screen where the browser can do that, else in the page. Without this script its link goes to the film's own page.
const film = byId("film-video");
byId("film-link").addEventListener("click", (event) => {
  event.preventDefault();
  byId("film").hidden = false;
  film.play().catch(() => {});
  if (film.requestFullscreen) film.requestFullscreen().catch(() => film.scrollIntoView({ block: "center" }));
  else if (film.readyState) film.webkitEnterFullscreen?.();
  else film.addEventListener("loadedmetadata", () => film.webkitEnterFullscreen?.(), { once: true });
});
document.addEventListener("fullscreenchange", () => document.fullscreenElement || film.pause());
onPhone.addEventListener("change", () => onPhone.matches || film.pause());

// The small map: ten parts of the recorded session as they were at 11:28, with some of its tasks' names shortened. `more` counts further files.
const PARTS = {
  sloppy: {
    name: "Hand-drawn look",
    does: "Draws rough shapes",
    crew: [{ agent: "agy", state: "editing", task: "Add tests for the hand-drawn shapes", files: ["dotFiller.ts", "generator.ts"], more: 6 }],
  },
  "excalidraw-app": {
    name: "Web app",
    does: "Saving and sharing",
    crew: [
      { agent: "claude", state: "editing", task: "Say when storage is full", files: ["App.tsx", "StorageFullNotice.tsx"], more: 2 },
      { agent: "claude", state: "finished", task: "Forget deleted shapes after 5 minutes", files: ["app_constants.ts"] },
    ],
  },
  math: {
    name: "Geometry",
    does: "2D points and shapes",
    crew: [{ agent: "codex", state: "editing", task: "Check whether a curve crosses a line", files: ["curve.ts", "curveIntersectLineSegment.test.ts"] }],
  },
  common: {
    name: "Common helpers",
    does: "Shared constants, types",
    crew: [{ agent: "codex", state: "editing", task: "Split up utils.ts", files: ["appEventBus.ts", "assertions.ts"], more: 24 }],
  },
  excalidraw: {
    name: "Editor",
    does: "The drawing editor",
    crew: [
      { agent: "claude", state: "waits", task: "Make arrows snap to diamond corners" },
      { agent: "codex", state: "editing", task: "Export big drawings faster", files: ["image.ts", "global.d.ts"], more: 3 },
    ],
  },
  history: { name: "Undo and redo", does: "Tracks every change" },
  utils: { name: "Utilities", does: "Export helpers" },
  element: { name: "Shapes", does: "Creates and draws shapes", note: "2 commits this week." },
  "laser-pointer": { name: "Laser pointer", does: "Turns points to strokes", note: "2 commits this week." },
  "fractional-indexing": { name: "Layer order", does: "Keys that keep the order", note: "It glows: 1 change since you caught up.", glows: true },
};
const LINKS = {
  common: ["math", "element", "excalidraw", "excalidraw-app", "history"],
  element: ["fractional-indexing", "laser-pointer", "math", "sloppy", "excalidraw", "excalidraw-app", "history", "utils"],
  excalidraw: ["history", "laser-pointer", "math", "sloppy", "excalidraw-app", "utils"],
  math: ["excalidraw-app", "sloppy"],
};
const AGENTS = { claude: "Claude Code", codex: "Codex", agy: "Antigravity CLI" };
const STATES = { editing: "Editing", finished: "Finished", waits: "Needs you" };
const SVG = "http://www.w3.org/2000/svg";

const map = byId("map");
const panel = byId("panel");
const wires = document.createElementNS(SVG, "svg");
const plates = {};
let lines = [];
let theirs = false; // the visitor has tapped a part

const colour = ({ agent }) => `var(--${agent})`;
const editor = (crew = []) => crew.find(({ state }) => state === "editing");

function disc(one) {
  const el = make("i", `disc ${one.state}`);
  el.style.setProperty("--c", colour(one));
  el.innerHTML = `<svg aria-hidden="true"><use href="phone/agents.svg#${one.agent}"/></svg>`;
  return el;
}

function plate(id, n) {
  const { name, crew = [], glows } = PARTS[id];
  const el = make("button", "plate");
  el.type = "button";
  for (const [key, value] of Object.entries({ "--row": Math.floor(n / 2), "--column": n % 2, "--late": `${n * 0.06}s` })) el.style.setProperty(key, value);
  el.append(make("span", "", name));
  el.classList.toggle("glows", Boolean(glows));
  const by = editor(crew);
  if (by) {
    el.classList.add("lit");
    el.style.setProperty("--c", colour(by));
  }
  const files = crew.reduce((sum, { files: named = [], more = 0 }) => sum + named.length + more, 0);
  if (files) {
    const squares = make("span", "files");
    squares.setAttribute("aria-hidden", "true");
    squares.append(...Array.from({ length: Math.min(8, files) }, () => make("i")));
    if (files > 8) squares.append(make("small", "", `+${files - 8}`));
    el.append(squares);
  }
  if (crew.length) {
    const discs = make("span", "crew");
    discs.append(...crew.map(disc));
    el.append(discs);
  }
  el.addEventListener("click", () => {
    theirs = true;
    open(id);
    panel.scrollIntoView({ block: "nearest", behavior: calm.matches ? "instant" : "smooth" });
  });
  return el;
}

/** The lines between the parts, from middle to middle. */
function wire() {
  const middle = ({ offsetLeft: x, offsetTop: y, offsetWidth: w, offsetHeight: h }) => [x + w / 2, y + h / 2];
  lines = Object.entries(LINKS).flatMap(([from, all]) => all.map((to) => ({ from, to, el: document.createElementNS(SVG, "line") })));
  for (const { from, to, el } of lines) {
    const [[x1, y1], [x2, y2]] = [middle(plates[from]), middle(plates[to])];
    for (const [key, value] of Object.entries({ x1, y1, x2, y2 })) el.setAttribute(key, value);
  }
  wires.replaceChildren(...lines.map(({ el }) => el));
  light();
}
function light() {
  for (const { from, to, el } of lines) el.classList.toggle("on", [plates[from], plates[to]].some((p) => p.getAttribute("aria-pressed") === "true"));
}

function row(one) {
  const { agent, state, task, files = [], more } = one;
  const did = make("div", "did");
  did.append(make("em", "", STATES[state]));
  if (files.length) did.append(make("code", "", files.join(", ")));
  if (more) did.append(make("span", "", `+${more}`));
  const words = make("div");
  words.append(make("span", "said", `${AGENTS[agent]}:`), make("b", "", task), did);
  const el = make("li");
  el.append(disc(one), words);
  return el;
}

function open(id) {
  const { name, does, crew, note } = PARTS[id];
  for (const [key, el] of Object.entries(plates)) el.setAttribute("aria-pressed", key === id);
  light();
  const by = editor(crew);
  panel.style.setProperty("--c", by ? colour(by) : "#ffffff40");
  const rows = crew ? make("ul") : make("p", "nobody", ["Nobody is working here right now.", note].filter(Boolean).join(" "));
  if (crew) rows.append(...crew.map(row));
  panel.replaceChildren(make("h3", "", name), make("p", "", does), rows);
}

wires.setAttribute("aria-hidden", "true");
const finger = make("i", "finger");
for (const [n, id] of Object.keys(PARTS).entries()) plates[id] = plate(id, n);
map.replaceChildren(wires, ...Object.values(plates), finger);
new ResizeObserver(wire).observe(map);
open("sloppy"); // so that the panel is never empty
whenSeen(map, 0.6, () => {
  map.classList.add("seen");
  if (calm.matches) return open("excalidraw-app");
  // It shows once what a tap does, unless the visitor is first.
  setTimeout(() => {
    if (theirs) return;
    const { offsetLeft, offsetTop, offsetWidth } = plates["excalidraw-app"];
    finger.style.left = `${offsetLeft + offsetWidth * 0.6}px`;
    finger.style.top = `${offsetTop + 24}px`;
    finger.classList.add("press");
    setTimeout(() => theirs || open("excalidraw-app"), 400);
  }, 1100);
});

const quote = byId("quote");
quote.classList.add("unread");
whenSeen(quote, 0.8, () => quote.classList.remove("unread"));

const night = byId("night");
const news = byId("news");
const caughtUp = byId("caught-up");
let done = false;
whenSeen(night, 0.7, () => setTimeout(() => night.classList.toggle("glowing", !done), calm.matches ? 0 : 350));
caughtUp.addEventListener("click", () => {
  done = !done;
  night.classList.toggle("glowing", !done);
  news.classList.toggle("done", done);
  news.querySelector("small").textContent = done ? "Caught up" : "1 change since you caught up";
  caughtUp.textContent = done ? "Make it glow again" : "Mark as caught up";
});

// The buttons in the thumb's reach: from where the first ones have left the screen, to where the last ones come.
const away = new Map();
const ends = new IntersectionObserver(
  (all) => {
    for (const { target, isIntersecting, boundingClientRect } of all) away.set(target.id, !isIntersecting && (target.id === "run" || boundingClientRect.top < 0));
    byId("dock").classList.toggle("up", Boolean(away.get("first-acts") && away.get("run")));
  },
  { threshold: 0.05 },
);
for (const id of ["first-acts", "run"]) ends.observe(byId(id));

// A phone that is turned keeps on its screen what was in the middle of it, and turned back at once it has the same again.
let middle = null;
let kept = null;
const line = new IntersectionObserver(
  (all) => {
    for (const { target, isIntersecting } of all) if (isIntersecting) middle = target;
  },
  { rootMargin: "-50% 0px" },
);
for (const el of document.querySelectorAll(".hero, .topic > *, .run > :first-child > *, details")) line.observe(el);
addEventListener("pointerdown", () => {
  kept = null;
});
matchMedia("(orientation: landscape)").addEventListener("change", () => {
  if (!onPhone.matches || document.fullscreenElement) return;
  kept ??= middle;
  kept?.scrollIntoView({ block: kept.matches(".hero") ? "start" : "center", behavior: "instant" });
});
