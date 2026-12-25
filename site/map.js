// The page is one map. Its words lie on the map, and scrolling moves the camera over both. The map itself is /play/, the product's own page
// playing a recording, which this script leads through the `demo` object on its window. Until that has drawn, a picture of the same map
// stands in its place, under the same camera. On a screen too low for this, and without this script, the page is plain text and the picture.
import { around, between, clamp, ease, fit, follow, union, way } from "./camera.js";

// The piece of the map that each picture shows, in the map's units.
const HOME = { wide: [-131, -72, 866, 600], phone: [-110, -52, 462, 588] };

// How much of the map each topic shows at least, on a wide screen and on a phone, how large at most, and what it opens there.
const TOPICS = {
  top: { most: 1.5 },
  who: { wide: [640, 400], phone: [462, 588], most: 1.3 },
  changed: { wide: [470, 330], phone: [462, 210], most: 1.2, opens: "part" },
  break: { wide: [540, 150], phone: [462, 97], most: 1.15, opens: "change" },
  missed: { wide: [506, 326], phone: [462, 210], most: 1.05, opens: "part" },
};

// Up to this width there is no room for the map beside an open part's panel: it goes under it, if that much height is left there.
const NARROW = 1160;
const PANEL = 420;
const EDGE = 22; // how far from the map's top the player puts a panel by itself
const ROOM = 190;
const STRIP = 84; // on a phone, what opens from the foot leaves the part it is about this much under the words

// The picture follows the page this many seconds behind, which takes the jolts out of a mouse wheel. Under a finger it stays closer.
const LAG = matchMedia("(pointer: coarse)").matches ? 0.06 : 0.11;

// On a phone a map that would be drawn smaller than this runs out of the screen's foot instead, so its names stay readable.
const READABLE = 0.66;

const byId = (id) => document.getElementById(id);
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const root = document.documentElement;
const tale = byId("tale");
const stage = byId("stage");
const still = byId("still");
const whole = byId("whole");
const hold = byId("hold");
const spots = [...document.querySelectorAll(".spot")];
const last = spots.length - 1;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
// Room for the words, the map and what opens in it. Between a phone's width and a desktop's they stand above one another, and need more height.
const high = matchMedia("(min-height: 700px), (min-height: 560px) and (max-width: 639px), (min-height: 560px) and (min-width: 1000px)");
const phone = matchMedia("(max-width: 639px)");
const screen = document.createElement("i");
screen.className = "screen";
const veil = document.createElement("i"); // the page's ground, drawn over the map and its words as the page leaves them
veil.className = "veil";

let demo = null; // the live map, once it has drawn
let inside = null; // its page
const about = {}; // the parts that each topic is about
let size = [0, 0];
let tall = false; // the words stand above the map, not beside it
let cameras = [];
let words = [];
let opens = []; // what each topic opens in the map at this size
let stop = -1; // the topic that what is open belongs to: its number, or -1 on the way between two
let arriving = false; // that topic's parts have just been looked up, and what it opens comes with the next frame
let covered = false;
let shown = null; // what is on the screen, as `aim` gives it
let speeds = [];
let drawn = 0; // when the last frame was drawn, or 0 when everything stands where it belongs
let ending = false; // the page is at its end, where the map has a place on the page
let lit = null;
let travel = null;
let viewport = null;

const flying = () => root.classList.contains("fly");
const home = () => (phone.matches ? HOME.phone : HOME.wide);
// The whole map: the live one may have parts beyond the pictures' edge.
const world = () => (demo ? union([home(), ...Object.values(demo.parts())]) : home());
const end = () => tale.offsetHeight - size[1];
const place = () => clamp(scrollY / end()) * last;
// Leaving the last topic: over this stretch the map and its words dim out, almost standing still, while the rest of the page rises over them.
const leaving = () => Math.min(size[1] * 0.7, 640);
const goneAt = (past) => ease(clamp(past / leaving()));
/** How far the map and its words have been carried up by then. With reduced motion they go with the page. */
const carried = (past) => Math.max(0, past) * (calm.matches ? 1 : 0.4 * goneAt(past));

function measure() {
  size = [root.clientWidth, screen.offsetHeight];
  const [w, h] = size;
  tall = w < 1000;
  const parts = demo?.parts() ?? {};
  words = spots.map((el) => ({ x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight }));
  makeRoom();
  const under = !phone.matches && w < NARROW;
  opens = spots.map((el, n) => {
    const it = TOPICS[el.id].opens;
    return it === "part" && under && h - panelTop(n) - PANEL - 64 < ROOM ? undefined : it;
  });
  cameras = spots.map((el, n) => {
    const { wide, phone: narrow, most } = TOPICS[el.id];
    const open = demo ? opens[n] : null;
    const over = under && open === "part";
    const ids = (about[el.id] ?? []).filter((id) => parts[id]);
    const boxOf = (least) => (n && ids.length ? around(union(ids.map((id) => parts[id])), least, home()) : home());
    const { x, y, w: width, h: height } = words[n];
    if (tall) {
      const top = y + height + (n ? 18 : 10) + (over ? PANEL : 0);
      // A list of changed files may take all the height that a phone gives it (`makeRoom`), and then only the strip is left.
      const part = el.id === "changed" ? h : h * 0.45;
      const foot = (phone.matches ? { change: h * 0.505, part } : { change: 345 })[open] ?? 40;
      const room = Math.max(phone.matches ? STRIP - 8 : 90, h - top - foot);
      // Where little is left under the words, the part itself still stands in the middle of it.
      const least = phone.matches || over ? narrow : wide;
      const box = boxOf(phone.matches && open ? [least[0], Math.min(least[1], (room * least[0]) / (w - 28))] : least);
      return fit(box, [14, top, w - 28, room], most, phone.matches ? READABLE : 0);
    }
    const box = boxOf(over ? narrow : wide);
    const from = x + width + (n ? 44 : 22);
    const top = over ? panelTop(n) + PANEL : 70;
    const side = open === "part" && !over ? 400 : 0;
    return fit(box, [from, top, w - x + (n ? 0 : 10) - from - side, h - top - (open === "change" ? 330 : 64)], most);
  });
}

/** Where a part's panel starts: under the words where they stand above the map, else under the bar. */
const panelTop = (n) => (tall ? words[n].y + words[n].h + 10 : 56);
/** What opens in the map stands clear of the words of the topic that is on the screen. */
function makeRoom() {
  if (!inside) return;
  const [n, { x, w }] = [Math.max(0, stop), words[last]];
  inside.style.setProperty("--demo-part-top", `${panelTop(n) - EDGE}px`);
  inside.style.setProperty("--demo-open-height", phone.matches && n ? `${size[1] - words[n].y - words[n].h - 18 - STRIP}px` : "");
  inside.style.setProperty("--demo-change-start", tall ? "0px" : `${x + w + 22}px`);
}

/** Shows the map from `camera`: the live one, or its picture. */
function show(camera) {
  if (demo) return demo.camera(camera);
  const [left, top] = home();
  still.style.transform = `translate(${camera.x + left * camera.scale}px, ${camera.y + top * camera.scale}px) scale(${camera.scale})`;
  still.classList.add("led");
}

/** How much there is of topic `n`'s words when the page is at `at`. */
function seenAt(at, n) {
  const far = Math.abs(at - n);
  return calm.matches ? Number(Math.round(at) === n) : 1 - ease(clamp((far - (tall ? 0.34 : 0.16)) / (tall ? 0.16 : 0.3)));
}

/** Each topic's words, lying on the map as it moves. */
function lay(camera, at, up, gone, seen) {
  for (const [n, el] of spots.entries()) {
    const near = seen[n] > 0.004 && gone < 1;
    el.classList.toggle("near", near);
    el.style.opacity = near ? seen[n] : 0;
    if (!near) continue;
    if (tall) {
      el.style.transform = `translateY(${(calm.matches ? 0 : (n - at) * 40) - up}px)`;
      continue;
    }
    const { x, y } = words[n];
    const own = cameras[n];
    const zoom = camera.scale / own.scale;
    el.style.transform = `translate(${camera.x + (x - own.x) * zoom - x}px, ${camera.y + (y - own.y) * zoom - y}px) scale(${ending ? 1 : zoom})`;
  }
}

function cameraAt(at, area) {
  // At the page's end the whole map comes up with it.
  if (area) return fit(world(), [tall ? 14 : 28, area.top, size[0] - (tall ? 28 : 56), area.height], tall ? 1.1 : 0.9);
  const from = Math.min(last - 1, Math.floor(at));
  const t = at - from;
  // On a phone the part has only a strip, so there the camera keeps to a topic for longer.
  return between(cameras[from], cameras[from + 1], calm.matches ? Math.round(t) : tall ? way(t, 0.08, 0.03) : way(t, 0.02, 0.08), ...size);
}

/**
 * Where the page wants everything: the camera, the way along the topics, how far that is carried up and how far dimmed, how much there is of what is
 * open in the map, and of each text. What a topic has opened goes as soon as the page leaves it.
 */
function aim(at, past, area) {
  const { x, y, scale } = cameraAt(at, area);
  const over = goneAt(past) === 1; // the topics lie behind the page
  const open = !over && (stop < 0 ? Boolean(stage.dataset.open) : Math.abs(at - stop) < 0.18);
  return [x, y, scale, at, area ? 0 : carried(past), area ? 0 : goneAt(past), Number(open), ...spots.map((_, n) => (over ? 0 : seenAt(at, n)))];
}
const OPEN = 6;

/** How far on the screen the map still has to go, in pixels: at its middle, and by the zoom at a third of the screen from there. */
function ahead([x, y, scale], [gx, gy, goal]) {
  const [mx, my] = [(size[0] / 2 - gx) / goal, (size[1] / 2 - gy) / goal];
  return Math.hypot(gx - x + mx * (goal - scale), gy - y + my * (goal - scale)) + (Math.abs(goal / scale - 1) * size[0]) / 3;
}

/** Out of sight, the map rests. */
function cover(away) {
  if (!demo || away === covered) return;
  covered = away;
  demo.covered(covered);
}

/** One frame. The camera, the words and what is open go a piece of their way together, so none of them comes before the others. */
function draw(now = 0) {
  if (!flying()) return cover(true);
  if (root.clientWidth !== size[0]) shown = null;
  if (!cameras.length || !shown) measure();
  const past = scrollY - end();
  const area = whole.getBoundingClientRect();
  const wasEnding = ending;
  ending = area.top < size[1] * 1.15;
  const goals = aim(place(), past, ending ? area : null);
  // The end's map has its place on the page, which the browser moves by itself.
  if (shown && !ending && !wasEnding && !calm.matches) {
    const step = follow(shown, speeds, goals, drawn ? Math.min(0.05, (now - drawn) / 1000) : 1 / 60, LAG);
    [shown, speeds] = [step.values, step.speeds];
  } else shown = null;
  const far = shown ? ahead(shown, goals) : 0;
  const moving = far > 0.15 || (shown?.some((v, i) => i > 2 && i !== 4 && Math.abs(v - goals[i]) > 0.002) ?? false);
  if (!moving) [shown, speeds] = [goals, goals.map(() => 0)];
  drawn = moving ? now : 0;

  const [x, y, scale, at, up, gone, open, ...seen] = shown;
  const camera = { x, y: y - up, scale };
  lay(camera, at, up, gone, seen);
  show(camera);
  veil.style.opacity = gone;
  stage.classList.toggle("gone", gone > 0.5);
  root.classList.toggle("at-top", at < 0.4);
  root.classList.toggle("in-story", at >= 0.4 && past <= 40);
  root.classList.toggle("in-flow", past > 40);
  root.classList.toggle("in-end", area.top < size[1] * 0.5);
  mark(at, camera);
  fade(open);
  meet(at, past, open, far);
  cover(gone === 1);
  if (moving) redraw();
}

/** The small map in the corner, and the list beside it. */
function mark(at, { x, y, scale }) {
  for (const [n, a] of [...byId("ways").children].entries()) {
    if (n + 1 === Math.round(at)) a.setAttribute("aria-current", "true");
    else a.removeAttribute("aria-current");
  }
  const seen = { x: -x / scale, y: -y / scale, width: size[0] / scale, height: size[1] / scale };
  for (const [name, value] of Object.entries(seen)) viewport?.setAttribute(name, value);
}

/**
 * What a topic is about opens as the camera arrives there, which is one movement to the eye, and fades as the camera leaves. It is closed once nobody
 * sees it, so a turn back on the way finds it as it was.
 */
function meet(at, past, open, far) {
  if (!demo) return;
  if (stop >= 0) {
    if (open > 0.02) return;
    stop = -1;
    demo.close();
    subjects();
    return redraw();
  }
  const near = Math.round(at);
  // A page that is still rolling is on its way past, even where the camera only creeps.
  const rolls = (Math.abs(place() - at) / last) * end();
  const here = Math.abs(at - near) < 0.14 && goneAt(past) < 0.5 && far < 14 && rolls < 14;
  if (here && !arriving) {
    // Its parts may be others by now, and then the camera goes on to those first.
    subjects();
    redraw();
  }
  if (!here || !arriving) {
    arriving = here;
    return;
  }
  arriving = false;
  stop = near;
  if (travel?.to === near) void arrive();
  makeRoom();
  demo.close();
  shown[OPEN] = 1;
  fade(1);
  if (opens[near] === "change") demo.openChange("last");
  else if (opens[near] && about[spots[near].id].length) demo.open(about[spots[near].id][0]);
}
/** How much there is of what is open in the map. */
function fade(open) {
  for (const id of demo ? ["map-side", "map-brief"] : []) inside.ownerDocument.getElementById(id).style.filter = open < 1 ? `opacity(${open})` : "";
}

let asked = false;
function redraw() {
  if (asked) return;
  asked = true;
  requestAnimationFrame((now) => {
    asked = false;
    draw(now);
  });
}
function again() {
  cameras = [];
  redraw();
}

// Going to a topic, and the four phrases that point at its parts: with a mouse over it, with the keyboard's focus on it, and for a finger by a
// press, which shows the parts first and then goes there.
function go(n) {
  scrollTo({ top: (n / last) * end(), behavior: calm.matches ? "instant" : "smooth" });
}
function light(kind) {
  if (!demo || kind === lit) return;
  lit = kind;
  demo.light(kind);
}
async function leave(to, kind, keys) {
  const mine = { to, keys };
  travel = mine;
  const seen = lit === kind || !demo;
  light(kind);
  if (!seen) await wait(650);
  if (travel !== mine) return;
  go(to);
  if (!demo) void arrive();
  await wait(3000);
  if (travel === mine) stopTravel();
}
function stopTravel() {
  travel = null;
  light(null);
}
async function arrive() {
  const { to, keys } = travel;
  travel = null;
  if (keys) spots[to].focus({ preventScroll: true });
  await wait(500);
  if (!travel) light(null);
}
for (const type of ["wheel", "touchstart"]) addEventListener(type, () => travel && stopTravel(), { passive: true });
for (const a of document.querySelectorAll("[data-light]")) {
  const { light: kind } = a.dataset;
  const off = () => travel || light(null);
  a.addEventListener("pointerenter", (e) => e.pointerType === "mouse" && light(kind));
  a.addEventListener("pointerleave", off);
  a.addEventListener("focus", () => a.matches(":focus-visible") && light(kind));
  a.addEventListener("blur", off);
}
document.addEventListener("click", (e) => {
  const a = e.target.closest('a[href^="#"]');
  const n = spots.findIndex(({ id }) => a?.hash === `#${id}`);
  if (n < 0 || !flying() || e.metaKey || e.ctrlKey || e.shiftKey) return;
  e.preventDefault();
  if (a.dataset.light) return void leave(n, a.dataset.light, a.matches(":focus-visible"));
  go(n);
  if (a.matches(".skip")) spots[n].focus({ preventScroll: true });
});

// The keyboard: what takes the focus comes into view, on the page and in the map, and from a topic's words Tab goes on into what is open there.
document.addEventListener("focusin", ({ target }) => {
  const n = spots.findIndex((el) => el.contains(target));
  if (flying() && n >= 0 && Math.abs(place() - n) > 0.3 && target.matches(":focus-visible")) go(n);
});
document.addEventListener("keydown", (e) => {
  if (e.key !== "Tab" || e.shiftKey || !demo?.state().open || spots.indexOf(document.activeElement) < 1) return;
  e.preventDefault();
  demo.focusOpen();
});
function inMap({ target }) {
  if (!target.matches(":focus-visible")) return;
  const { left, top, right, bottom } = target.getBoundingClientRect();
  const { x, y, w, h } = words[Math.max(0, stop)];
  const hidden = stop > 0 && (tall ? top < y + h : left < x + w);
  const past = scrollY - end();
  if (hidden || goneAt(past) === 1 || left < 0 || top < 50 || right > size[0] || bottom > size[1]) go(0);
  else if (past > 0) go(last);
}

function holds() {
  const { clock, paused, open } = demo.state();
  hold.textContent = clock === "ended" ? "Replay" : paused ? "Play" : "Pause";
  if (open) stage.dataset.open = open;
  else delete stage.dataset.open;
  redraw();
}
hold.addEventListener("click", () => {
  const { clock, paused } = demo.state();
  if (clock === "ended") demo.replay();
  else if (paused) demo.play();
  else demo.pause();
});

let beat;
function drawMini() {
  clearInterval(beat);
  byId("mini").replaceChildren();
  const make = (tag, attrs, into) => {
    const el = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(attrs)) el.setAttribute(name, value);
    into.append(el);
    return el;
  };
  const [x, y, w, h] = world();
  const svg = make("svg", { viewBox: `${x - 36} ${y - 36} ${w + 94} ${h + 90}`, width: 128, height: 92 }, byId("mini"));
  for (const [px, py, width, height] of Object.values(demo.parts())) make("rect", { class: "part", x: px, y: py, width, height, rx: 10 }, svg);
  viewport = make("rect", { class: "view", rx: 16 }, svg);
  const dots = new Map();
  beat = setInterval(() => {
    if (document.hidden || covered) return;
    const parts = demo.parts();
    const here = new Set();
    for (const { session, part, colour } of demo.agents()) {
      if (!parts[part]) continue;
      if (!dots.has(session)) dots.set(session, make("circle", { r: 24, fill: colour }, svg));
      here.add(session);
      dots.get(session).setAttribute("style", `translate: ${parts[part][0] + parts[part][2] - 14}px ${parts[part][1]}px`);
    }
    for (const [session, dot] of dots) dot.toggleAttribute("hidden", !here.has(session));
  }, 400);
}

/** The parts each topic is about: the first ones the recording has for it, for as long as they are still that. */
function subjects() {
  const [working, changed, risk, unread] = ["working", "changed", "risk", "unread"].map((kind) => demo.light(kind));
  demo.light(lit);
  // A part's panel lists its changed files only while an agent is on it. Better one that no other topic is about.
  const listed = changed.filter((id) => working.includes(id));
  const plain = listed.filter((id) => !unread.includes(id));
  const own = plain.find((id) => !risk.includes(id)) ?? plain[0] ?? listed[0] ?? changed[0];
  const quiet = unread.find((id) => !working.includes(id)) ?? unread[0];
  const found = { who: working, changed: own ? [own] : [], break: risk, missed: quiet ? [quiet] : [] };
  const holds = { changed: listed.length ? listed : changed, break: risk, missed: unread };
  const before = JSON.stringify(about);
  for (const [topic, ids] of Object.entries(found)) {
    const same = topic === "who" ? about.who?.length : about[topic]?.some((id) => holds[topic].includes(id));
    if (!same) about[topic] = ids;
  }
  if (JSON.stringify(about) !== before) again();
}

function ready(frame) {
  demo = frame.contentWindow.demo;
  inside = frame.contentDocument.documentElement;
  subjects();
  drawMini();
  holds();
  hold.hidden = false;
  frame.addEventListener("state", holds);
  // After a change of width its parts may stand elsewhere.
  frame.addEventListener("arranged", () => {
    drawMini();
    again();
  });
  frame.contentDocument.addEventListener("focusin", inMap);
  stage.classList.add("live");
}
async function start() {
  if (stage.querySelector("iframe") || !flying()) return;
  const frame = document.createElement("iframe");
  frame.title = "The plotkeeper map of Excalidraw’s code, with coding agents working on it: a recording you can press";
  frame.addEventListener("ready", () => ready(frame), { once: true });
  frame.src = "/play/?embed&strip=off";
  await still.decode().catch(() => {}); // the picture first: the map may take its time
  stage.append(frame);
}

function arrange() {
  root.classList.toggle("fly", high.matches);
  if (!high.matches) for (const el of [...spots, still]) el.removeAttribute("style");
  again();
  void start();
}
root.append(screen);
tale.append(veil);
addEventListener("scroll", redraw, { passive: true });
addEventListener("resize", again);
high.addEventListener("change", arrange);
document.fonts.ready.then(again);
arrange();
draw();
const asks = spots.findIndex(({ id }) => location.hash === `#${id}`);
if (asks > 0 && flying()) scrollTo({ top: (asks / last) * end(), behavior: "instant" });
