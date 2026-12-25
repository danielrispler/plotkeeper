// Plays a recording to the product's own page, by a visitor's rules (spec #1608, "The player" and "How it plays"). It stands in for the page's
// server and its clock, and only then loads the page's own module. `player`, for the modules beside this one, says what is open and how it
// plays; `demo`, on the window, is for the page around a frame.
import { clockOf } from "./clock.mjs";
import { startInput } from "./input.mjs";
import { lightsOf } from "./lights.mjs";
import { answersOf, asPlayed, changesIn, explanationAt, later, playedAt } from "./model.mjs";
import { replies } from "./replies.mjs";

const options = new URLSearchParams(location.search);
const embed = options.has("embed");
// A film's presses come at times of its own (`film.mjs`), so nothing that is open holds its clock.
const film = options.has("film");
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
const [recording, layouts] = await Promise.all(["recording.json", "layouts.json"].map(async (name) => (await fetch(new URL(`../${name}`, import.meta.url))).json()));
const { project, from, to } = recording;
const lines = recording.lines.sort((a, b) => a.at - b.at);
const { answer } = answersOf(lines);
const changes = changesIn(lines);

const root = document.documentElement;
const { focus } = HTMLElement.prototype;
const frames = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
// The page's own modules, once they run.
let page;

// ---- What the page hears.

// The page keeps each of these answers until something of its own makes it ask again, and time that stood still or jumped can have given it an
// older one. So whatever it was told before, it reads each anew once a newer one is there.
const readMap = () => page.map.reloadMap().catch(() => {});
const anew = {
  map_state: readMap,
  map_draft: readMap,
  map_week: () => page.week.refreshWeek(),
  // The page asks for a path once. The answers it holds are given their new value, and drawn.
  map_place() {
    const placed = page.agents.currentPlacement();
    for (const path of Object.keys(placed)) placed[path] = answer("map_place", { groups: { [path]: [path] } }, clock.recorded()).body?.[path] ?? placed[path];
    void page.agents.refreshAgents();
  },
  // A part's panel stays open in a film while time passes.
  map_history() {
    const strip = document.querySelector("#map-sheet .hist");
    if (strip) page.history.drawStrip(page.map.currentMap(), page.sheet.sheetPlate(), strip.parentElement, strip.scrollTop);
  },
};
async function readAnew(names) {
  // The page doesn't ask for its week beside a question that is still on its way.
  await frames();
  for (const read of new Set(names.map((name) => anew[name]))) read();
}

// What the clock comes to: each event, and each newer answer to what the page keeps.
const news = lines.filter(({ kind, name }) => kind === "event" || Object.hasOwn(anew, name));
let [source, told, toldAt, asking] = [null, 0, from, 0];
// The questions whose answer is still to come, each with its recorded time, and whether an older answer is there.
let coming = [];
// How often the page has read its map.
let mapReads = 0;
/** What the page asked for and the recording has no answer to. */
const misses = [];

const clock = clockOf(recording, {
  next: () => Math.min(news[told]?.at ?? Infinity, changes.find(({ at }) => at > clock.recorded())?.at ?? Infinity, ...coming.map(({ at }) => at)),
  due() {
    const now = clock.recorded();
    let sessions = null;
    const newer = [];
    for (; news[told]?.at <= now; told++) {
      const { kind, name, at } = news[told];
      if (kind === "reply") {
        newer.push(name);
        continue;
      }
      toldAt = at;
      // Of several lists that are due at once, only the last still counts.
      if (name === "sessions") sessions = news[told];
      else tell(news[told]);
    }
    if (sessions) tell(sessions);
    comes(({ at }) => at <= now);
    if (newer.length) void readAnew(newer);
    if (clock.ended()) atEnd();
    // The change can have become ready.
    else rest();
  },
});
const tell = ({ name, data }) => source?.dispatchEvent(new MessageEvent(name, { data: JSON.stringify(later(data, clock.later())) }));
function comes(has) {
  const arrived = coming.filter(has);
  coming = coming.filter((each) => !has(each));
  for (const { ask } of arrived) ask();
}

async function answered(name, args) {
  if (!replies.kept.includes(name)) return { ok: true, body: replies.empty[name] ?? null };
  if (name === "map_state") mapReads++;
  asking++;
  try {
    for (;;) {
      const now = clock.recorded();
      let found = answer(name, args, now, toldAt);
      const older = found?.from ? answer(name, args, now) : null;
      // Only while time passes can the page wait for what an event made the recorded page ask.
      if (found?.from && !older.from && !clock.runs()) found = older;
      if (found?.from) {
        // Someone reads what a press opened, and time stands still for it: it would never come.
        if (drawn && !jumping && !clock.runs()) misses.push(`${name} ${JSON.stringify({ ...args, map: undefined })}, before its answer`);
        asking--;
        await new Promise((ask) => {
          coming.push({ at: found.from, ask, older: !older.from });
          clock.wake();
        });
        asking++;
        continue;
      }
      if (!found || found.missed) misses.push(`${name} ${found ? found.missed.join(" ") : JSON.stringify({ ...args, map: undefined })}`);
      return found ? { ok: found.ok, body: asPlayed(name, later(found.body, clock.later()), layoutNow()) } : { ok: true, body: replies.empty[name] ?? null };
    }
  } finally {
    asking--;
  }
}

function standIn() {
  const own = window.Date;
  window.Date = class extends own {
    constructor(...given) {
      if (given.length) super(...given);
      else super(clock.recorded() + clock.later());
    }
    static now() { return Math.floor(clock.recorded() + clock.later()); }
  };
  window.fetch = async (url, init) => {
    const name = /\/api\/(\w+)$/.exec(String(url))?.[1];
    if (!name) throw TypeError(`the playable asks nothing of ${url}`);
    const { ok, body } = await answered(name, JSON.parse(init?.body ?? "{}"));
    return Response.json(body, { status: ok ? 200 : 500 });
  };
  // It never says that it opened: the page would read everything a second time.
  window.EventSource = class extends EventTarget {
    readyState = 1;
    constructor() {
      super();
      source = this;
    }
    close() { this.readyState = 2; }
  };
  const kept = new Map();
  const memory = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, String(value)), removeItem: (key) => void kept.delete(key) };
  for (const [name, value] of [["localStorage", memory], ["Notification", undefined]]) Object.defineProperty(window, name, { configurable: true, value });
  // What the page around the frame opens never takes the keyboard's focus into it. Once a visitor acts in here, it goes where it does in the
  // product.
  HTMLElement.prototype.focus = function (...given) {
    if (document.hasFocus() && !(leading || (shown.by === byPage && !acted))) focus.apply(this, given);
  };
  for (const type of ["keydown", "pointerdown"]) addEventListener(type, ({ isTrusted }) => { acted ||= isTrusted; }, true);
  // A jump hides the page from itself (`redraw`).
  const hidden = Object.getOwnPropertyDescriptor(Document.prototype, "hidden").get;
  Object.defineProperty(document, "hidden", { configurable: true, get: () => away || hidden.call(document) });
}

// ---- Where the parts stand.

const layoutName = () => options.get("layout") ?? (innerWidth < 640 ? "phone" : "wide");
const layoutNow = () => layouts[layoutName()];
let [laidOut, laying] = [layoutName(), 0];
// Another width can ask for another arrangement. The page around the frame keeps its camera, and hears when it can measure the parts again.
async function layOut() {
  const name = layoutName();
  if (!drawn || name === laidOut) return;
  laidOut = name;
  const mine = ++laying;
  // The page drops a read once a newer one is asked for, and that one may still be on its way.
  let read;
  do {
    read = mapReads + 1;
    await page.map.reloadMap();
    // The width has changed again meanwhile. Of two that go on, each would drop the other's read, for ever.
    if (mine !== laying) return;
  } while (read !== mapReads);
  if (leads()) lend(false);
  else page.map.fitMap();
  say("arranged");
}
// Tells the page around the frame.
const say = (name) => embed && window.frameElement?.dispatchEvent(new Event(name));

// ---- What is open, and whether time passes.

const byVisitor = "visitor";
const byPage = "page";
let shown = { open: null, subject: null, by: null };
// Whether a visitor has opened anything: from then on the recording ends.
let read = false;
let paused = reduced ? "motion" : null;
let [drawn, jumping, unseen, covered, away] = [false, false, false, false, false];
// Whether a command of the page around it runs just now.
let leading = false;
// Whether a visitor has done anything in here since that page last opened or closed something.
let acted = false;
// The last wish for an explanation, and the one that is on its way: it opens only if its `mine` is still the last.
let [wish, opening] = [0, null];
// How many explanations were left within the last 200 ms.
let leaving = 0;

const nobody = () => unseen || covered || document.hidden;
const isOpen = () => (page?.brief.player.current() ? "change" : page?.sheet.sheetPlate() ? "part" : null);
const subjectOf = (open) => (open === "change" ? String(page.brief.player.current().pr) : open && page.sheet.sheetPlate());
function leaveChange() {
  document.querySelector("#map-brief .brief-leave")?.click();
}

// The page frames an explanation's step 130 ms after it opened it (`show`, `ui/map-brief.ts`), also when it is closed by then: that camera is
// given back at once.
function left() {
  leaving++;
  setTimeout(() => { leaving--; }, 200);
}
function onLent() {
  if (lending) return;
  const reads = page.brief.player.current();
  if (led && (reads ? opening?.by === byPage : leaving)) lend(false);
  else if (!reads && leaving) page.map.giveCameraBack();
}

// Something may have opened or closed.
function look() {
  const open = isOpen();
  const subject = subjectOf(open);
  if (open === shown.open && subject === shown.subject) return;
  if (open === "change" && opening && opening.mine !== wish) {
    left();
    return leaveChange();
  }
  const before = shown;
  const by = open === "change" ? opening?.by ?? byVisitor : leading ? byPage : byVisitor;
  shown = { open, subject, by: open && by };
  if (open && by === byVisitor) {
    read = true;
    if (open === "part") wish++;
  }
  if (before.open === "change" && open !== "change") {
    left();
    if (led) lend(true);
  }
  // The page moved the map so that a panel didn't cover its part, and Fit isn't here to bring the others back.
  if (!open && !led && !steered && !film) page.map.fitMap();
  rest();
}

const state = () => ({
  clock: clock.ended() && !jumping ? "ended" : !drawn || jumping || (shown.open && !film) || nobody() ? "waiting" : "playing",
  paused: paused !== null, open: shown.open, by: shown.by,
});
const hooks = [];
let [said, saidChange] = ["", null];
function rest() {
  const now = state();
  clock.run(now.clock === "playing" && !now.paused);
  if (!clock.runs()) comes(({ older }) => older);
  standStill();
  // `player.css` shows the card's button by it.
  root.toggleAttribute("data-demo-missed", missed() !== null);
  const words = JSON.stringify(now);
  const change = drawn ? changeNow() : null;
  if (words === said && change === saidChange) return;
  const differs = words !== said;
  [said, saidChange] = [words, change];
  if (differs && drawn) say("state");
  for (const hook of hooks) hook();
}

// While time stands still, so does what never ends on the map; what is on its way, and a panel that opens, still arrives. While nobody sees it,
// nothing runs.
const stilled = new Set();
function standStill() {
  const holds = ({ effect }) => nobody() || (!clock.runs() && effect?.getComputedTiming().iterations === Infinity && effect.target?.closest(".map-canvas"));
  for (const each of stilled) {
    if (holds(each)) continue;
    stilled.delete(each);
    if (each.playState === "paused") each.play();
  }
  if (clock.runs()) return;
  for (const each of document.getAnimations()) {
    if (each.playState !== "running" || !holds(each)) continue;
    each.pause();
    stilled.add(each);
  }
}

function pause(by) {
  if (paused !== byVisitor) paused = by;
  rest();
}
// A visitor's own Pause is a visitor's to end.
const goesOn = (by) => { if (paused !== byVisitor || by === byVisitor) paused = null; };
function play(by) {
  goesOn(by);
  rest();
}

// ---- Rounds and jumps.

const stage = () => document.querySelector(".map-canvas");
// Null when there is none, since nobody would see it.
const fade = (opacity) => (reduced || nobody() ? null : stage()?.animate({ opacity }, { duration: 150, fill: "forwards" }).finished.catch(() => {}));
// The fade before holds the map at nothing until another one, or its own end.
function unveil() {
  if (!fade(1)) for (const each of stage()?.getAnimations() ?? []) each.cancel();
}
async function settled() {
  do await frames(); while (asking);
}

// The map as it is at the time now playing. The page is hidden from itself meanwhile, and so puts every agent where it is instead of moving it
// there.
async function redraw() {
  const mine = jumps;
  const seen = (hide) => {
    away = hide;
    document.dispatchEvent(new Event("visibilitychange"));
  };
  const now = clock.recorded();
  told = news.findIndex(({ at }) => at > now);
  if (told < 0) told = news.length;
  seen(true);
  // At the start a reply can be all that has listed them.
  const sessions = answer("sessions", {}, now);
  if (sessions?.ok) tell({ name: "sessions", data: sessions.body });
  comes(() => true);
  // A page that is seen draws the sessions it was told, and asks for the places of those alone.
  seen(false);
  seen(true);
  await readMap();
  await readAnew(["map_week", "map_place"]);
  await settled();
  // The next jump shows it again.
  if (mine !== jumps) return;
  seen(false);
  // The next event moves them again.
  void page.agents.refreshAgents();
}

let jumps = 0;
// To a played time, behind a fade.
async function jump(played) {
  const mine = ++jumps;
  jumping = true;
  rest();
  await fade(0);
  if (mine !== jumps) return;
  clock.go(played);
  await redraw();
  if (mine !== jumps) return;
  jumping = false;
  unveil();
  rest();
}
function atEnd() {
  if (!read && !shown.open && !jumping) void jump(0);
  else rest();
}
function replay(by) {
  closeAll();
  goesOn(by);
  return jump(0);
}

// ---- The change that is ready.

const changeNow = () => changes.findLast(({ at }) => at <= clock.recorded())?.number ?? null;
// The one that is ready first, from now on.
const changeNext = () => changes.find(({ at, number }) => at > clock.recorded() && number !== null);
// The steps of the explanation of the change that is ready, or of the next one that will be: the one there now, else its first.
function stepsToRead() {
  const number = changeNow() ?? changeNext()?.number;
  const told = lines.filter(({ name, args, body }) => name === "pr_brief" && args.number === number && body?.brief);
  return (told.findLast(({ at }) => at <= clock.recorded()) ?? told[0])?.body.brief.brief.chapters[0].steps ?? [];
}

// Opens the explanation at its first step, or at its last. The page remembers the step where a reader left, so that is what is set.
async function openChange(by, last) {
  if (shown.open === "change" && shown.by === byVisitor) return;
  const ahead = changeNow() === null ? changeNext() : null;
  if (ahead === undefined) return;
  closeAll();
  const mine = wish;
  if (ahead !== null) {
    await jump(playedAt(recording.pairs, ahead.at));
    if (mine !== wish) return;
  }
  const number = changeNow();
  const { player: steps } = page.brief;
  steps.forget(project, number);
  opening = { mine, by };
  if (last) {
    const { body } = await answered("pr_brief", { project, number, full: true });
    if (mine !== wish) return;
    steps.open(project, number, 0, body.since ?? "", `${body.landed ?? ""}@${body.brief.written_at}`);
    // Past the end is the last one, once it is drawn.
    steps.go(1e6, Infinity);
    steps.close();
  }
  await page.story.openBriefOf(project, number, 0, true);
}

// The explanation of the merged change that the open part's card offers, once the recording has it at the time now playing.
function missed() {
  const state = shown.open === "part" ? page.map.currentMap()?.state : null;
  const offer = state?.catch_ups[shown.subject];
  const landed = state?.unread[shown.subject]?.commits[0]?.commit;
  if (offer?.kind !== "chapter" || !landed) return null;
  const brief = explanationAt(answer, { project, number: offer.pr, landed }, clock.recorded());
  return brief && { ...offer, brief: { ...later(brief, clock.later()), landed } };
}
// Opens it as the product does beside its PR panel, which isn't here. The button goes with its panel, so a keyboard goes on in the explanation.
async function openMissed(byKey) {
  const found = missed();
  if (!found) return;
  closeAll();
  page.brief.player.forget(project, found.pr);
  const mine = wish;
  opening = { mine, by: byVisitor };
  await page.story.playStoredBrief(project, found.pr, found.chapter, found.brief);
  if (byKey && mine === wish) focusOpen();
}

// Moves the focus to the first control of what is open, past what else keeps it out of the frame.
function focusOpen() {
  const open = isOpen();
  if (!open) return;
  const controls = document.querySelectorAll(`${open === "change" ? "#map-brief" : "#map-sheet"} :is(a, button, summary)`);
  const first = [...controls].find((control) => !control.disabled && control.checkVisibility());
  if (!first) return;
  acted = true;
  window.focus();
  focus.call(first, { focusVisible: true });
}

function closeAll() {
  wish++;
  leaveChange();
  page.sheet.closeSheet();
}

// ---- The camera of the page around it.

let [led, lending] = [null, false];
// Whether a visitor has moved the map by hand.
let steered = false;
// It leads but while a visitor reads the explanation, which frames its own parts.
const leads = () => led !== null && !(shown.open === "change" && shown.by === byVisitor);
// `glide` as the page's own camera does; one that follows a scroll is there at once.
function lend(glide) {
  const canvas = stage();
  if (!canvas) return;
  const { left, top } = canvas.getBoundingClientRect();
  lending = true;
  page.map.lendCamera({ scale: led.scale, x: led.x - left, y: led.y - top });
  lending = false;
  if (!glide) canvas.firstElementChild.classList.remove("glide");
}

// A part's box in the map's own units, a closed zone's for the parts in it.
function boxOf(view, id) {
  const at = page.model.drawnAs(view.zoneOf, id, view.open);
  const { w, h } = page.model.sizeOf(view.sizes, at);
  const { x, y } = view.positions[at];
  return [x - w / 2, y - h / 2, w, h];
}
const colourOf = (session) => getComputedStyle(root).getPropertyValue(/--[\w-]+/.exec(page.logos.agentColours(page.logos.logoKey(session)).disc)[0]).trim();

// What that page points at, and once the map is drawn what lights it (`lights.mjs`).
let [pointed, light] = [null, () => []];

// Runs a command of the page around it, whose doing is not a visitor's.
function lead(run) {
  if (!drawn) return;
  [leading, acted] = [true, false];
  try {
    run();
    look();
  } finally {
    leading = false;
  }
}

const demo = {
  camera({ x, y, scale }) {
    led = { x, y, scale };
    if (drawn && leads()) lend(false);
  },
  parts: () => {
    const view = page?.map.currentMap();
    return view ? Object.fromEntries(view.doc.parts.map(({ id }) => [id, boxOf(view, id)])) : {};
  },
  agents: () => (page?.map.currentMap()?.doc.parts ?? []).flatMap(({ id }) => page.agents.agentsHere([id]).map(({ session }) => ({ session: session.id, part: id, colour: colourOf(session) }))),
  open: (part) => lead(() => {
    wish++;
    leaveChange();
    const view = page.map.currentMap();
    if (view?.zoneOf[part] !== undefined) page.map.openZone(view.zoneOf[part]);
    if (page.sheet.sheetPlate() !== part) document.querySelector(`#map .plate[data-id="${CSS.escape(part)}"] .plate-open`)?.click();
  }),
  openChange: (step) => lead(() => void openChange(byPage, step === "last")),
  close: () => lead(closeAll),
  focusOpen,
  light(kind) {
    pointed = kind;
    return light(kind);
  },
  play: () => play(byPage),
  pause: () => pause(byPage),
  replay: () => lead(() => void replay(byPage)),
  covered(is) {
    covered = is;
    rest();
  },
  state,
};

/** For the modules beside this one: a visitor's own Pause, Play and Replay, and what they show. */
export const player = {
  state,
  /** The number of the change that is ready for review at the time now playing, null with none. */
  change: () => (drawn ? changeNow() : null),
  /** Whether the explanation that is open is a merged change's, which a part's panel offers. */
  readsMissed: () => !!page?.brief.playingBrief()?.landed,
  /** Runs `hook` after each change of `state()` or `change()`. */
  onState: (hook) => void hooks.push(hook),
  pause: () => pause(byVisitor),
  play: () => play(byVisitor),
  replay: () => void replay(byVisitor),
  /** The recorded project's folder. */
  project,
  /** How long the recording really was, in milliseconds. */
  length: to - from,
  /** The recorded time now playing. */
  recorded: clock.recorded,
  misses,
  drawn: null,
};

async function start() {
  standIn();
  startInput({ embed, openChange: () => void openChange(byVisitor, false), openMissed });
  const own = (name) => import(new URL(`../${name}.js`, import.meta.url));
  await own("main");
  const [map, surface, model, agents, sheet, history, week, brief, story, logos] = await Promise.all(["map", "map-surface", "map-model", "map-agents", "map-sheet", "map-history", "map-week", "map-brief-player", "map-brief", "logos"].map(own));
  page = { map, model, agents, sheet, history, week, brief, story, logos };
  map.onCamera(onLent);
  map.onCamera(() => { steered ||= stage()?.matches(".panning") ?? false; });
  // In a frame the wheel never gets here (`input.mjs`).
  addEventListener("wheel", ({ target }) => { steered ||= stage()?.contains(target) ?? false; }, { capture: true, passive: true });
  const watch = new MutationObserver(look);
  watch.observe(document.getElementById("map-sheet"), { childList: true });
  watch.observe(document.getElementById("map-brief"), { attributes: true, childList: true });
  document.addEventListener("visibilitychange", () => { if (!jumping) rest(); });
  document.addEventListener("animationstart", standStill, true);
  addEventListener("resize", () => void layOut());
  new IntersectionObserver((seen) => {
    unseen = !seen.at(-1).isIntersecting;
    rest();
  }).observe(root);
  // The free map, too, which a film shows.
  do await settled(); while (!surface.currentSurface());
  drawn = true;
  // A line that comes or goes above the map moves its canvas, and a redraw can bring another canvas. In the next frame: when the
  // observer itself leads the camera, Safari's engine reports a "ResizeObserver loop" error.
  const sized = new ResizeObserver(() => requestAnimationFrame(() => { if (leads()) lend(false); }));
  sized.observe(stage());
  surface.onSurface(() => {
    sized.disconnect();
    if (stage()) sized.observe(stage());
  });
  if (leads()) lend(false);
  light = lightsOf(page, stepsToRead);
  light(pointed);
  // What the open part's card offers can be drawn anew.
  map.onDraw(rest);
  say("ready");
  // The width can have changed while it loaded.
  void layOut();
  rest();
}
window.demo = demo;
player.drawn = start();
