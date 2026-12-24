// The agents drawn on the map that shows (spec #1556, #1563): an avatar for each on its part's top edge, a count where a part has no
// room for more, the part's light in the colours of those that change it, its yellow edge while one there needs the user, and a pixel for
// each changed file on its lower edge. `drawCrew` is told who stands where (`map-agents.ts`) and compares that with what stands: an agent's
// avatar is one button that lives as long as the agent is seated, so a redraw of the map, an update and a change of seat keep it, the
// pointer on it and the keyboard's focus, and a draw that changes nothing touches nothing. An agent that comes or goes fades; one that
// moves to another part travels there (`map-trips.ts`, #1565), and lights it and its file's pixel when it arrives. A change brightens its part
// once. Its place is its seat's number and the map's size (`map-crew.css`), so a zoom writes to the canvas alone.

import { element, hint, place, pressable, text, unhint } from "./dom.js";
import { inAgentColours, logoKey, logoMark } from "./logos.js";
import { type Changers, lastChange, lastChangers, type Look, pixelsOn, SEAT_GAP, seated, seatRoom, type Seats, type Standing } from "./map-live.js";
import { clearTrips, isLaidOut, keepTrips, travel, type Trip, underWay } from "./map-trips.js";
import { lookWords } from "./words.js";
import type { MapSurface } from "./map-surface.js";
import type { Session } from "./types.js";

/**
 * Who stands on the map: the agents, the parts a plate stands for, the session the pointer or the keyboard found, and the avatar or the list's
 * row it is on (`at`). `placed`: the server has said where they stand on this map. `quiet`, while a brief plays: no light and no pixels.
 */
export type Crew = { agents: Standing[]; parts: (plate: string) => string[]; found: string | null; at: Element | null; placed: boolean; quiet: boolean };
type CrewDeps = {
  name: (session: Session) => string;
  /** The pointer or the keyboard is on an avatar of `session`, or left it (null). */
  find: (session: string | null, avatar?: Element) => void;
  open: (one: Standing) => void;
  /** The count of `plate` was pressed. */
  list: (plate: string, count: HTMLElement, event: MouseEvent) => void;
};
let deps: CrewDeps;
export const startCrew = (given: CrewDeps) => {
  deps = given;
  // The keyboard's place, for a draw that takes the focused avatar out of the page: anything else focused or pressed gives it up.
  document.addEventListener("focusin", (event) => {
    if (event.target !== focused?.node) focused = null;
  });
  document.addEventListener("pointerdown", () => (focused = null), true);
  // A redraw can take an avatar from under a resting pointer, which then never leaves it.
  document.addEventListener("pointerover", (event) => {
    if (entered && !entered.contains(event.target as Node)) leaves();
  });
  // Nobody sees a trip in a hidden window, nor wants one once motion is off: who travels is there at once, and where it is by now.
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) return;
    settle();
    // The first draw it is seen again has what it missed, there at once.
    settled = false;
  });
  motionOff().addEventListener?.("change", settle);
};
// The avatar the pointer is on.
let entered: HTMLElement | null = null;
const leaves = () => {
  entered = null;
  deps.find(null);
};

// The avatar's size on screen: a share of the median plate's width, within these (spec #1556, "Size"). A zone's +/− button and the gaps
// beside it, in the map's own pixels, are no room for a seat.
const SIZE = { share: 0.232, least: 24, most: 33 };
const ZONE_BUTTON = 36;
// The pixels a plate has room for: one each PIXEL_STEP on screen, but for the ends; never fewer than three. The "+N" takes two's room.
const PIXEL_STEP = 10;
const PIXEL_ENDS = 20;

// An agent's avatar: whom it shows as last drawn, which its listeners read, and where.
type Avatar = { node: HTMLElement; one: Standing; plate: string; seat: number };
const avatars = new Map<string, Avatar>();
// What a plate has besides its avatars: who sits where, its lights by agent colour, its file pixels by path and their row, and its count.
type OnPlate = { seats: Seats; lights: Map<string, HTMLElement>; pixels: Map<string, HTMLElement>; row: HTMLElement | null; count: HTMLElement | null };
const plates = new Map<string, OnPlate>();
// Where an agent was last drawn: its plate and part, its seat there (the count's, one past the last, while it waits) and the files it had on the
// map.
type Stood = { plate: string; part: string; seat: number; files: Set<string> };
let stood = new Map<string, Stood>();
// The last change of a file each agent was shown to make, kept while it is off the map: one that comes back has not made it again.
const shownChange = new Map<string, string>();
// The agent each changed file was last drawn for.
let changers: Changers = new Map();
// The agents on their way, by key, and the part and seat each goes to: called on meanwhile it finishes the trip, then goes to where it is by then,
// and its avatar waits in that seat, to close up from there when the others did.
type Going = { part: string; seat: number; trip: Trip | null; leaves: HTMLElement | null; arrives: HTMLElement | null };
const going = new Map<string, Going>();
// The map last drawn on, where its plates were, their widths, and who stood there.
let drawn: { surface: MapSurface; crew: Crew } | null = null;
let laidOut = "";
let widths = new Map<HTMLElement, number>();
// The avatar or count with the keyboard's focus, and its plate.
let focused: { node: HTMLElement; plate: string } | null = null;

const platesOf = (surface: MapSurface) => [...surface.canvas.querySelectorAll<HTMLElement>(".plate[data-id]")];
const idOf = (plate: HTMLElement) => plate.dataset.id ?? "";
/** The count on `plate`; null while everybody there has a seat. */
export const countOn = (plate: string): HTMLElement | null => plates.get(plate)?.count ?? null;

// Writes only what differs, so an update that changes no agent changes nothing in the page.
const wrote = new WeakMap<Element, Map<string, string>>();
function differs(node: Element, name: string, value: string): boolean {
  const known = wrote.get(node) ?? new Map<string, string>();
  wrote.set(node, known);
  if (known.get(name) === value) return false;
  known.set(name, value);
  return true;
}
const prop = (node: HTMLElement, name: string, value: string) => differs(node, name, value) && node.style.setProperty(name, value);
const attribute = (node: HTMLElement, name: string, value: string) => differs(node, name, value) && node.setAttribute(name, value);
// Whether it changed.
const flag = (node: Element, name: string, on: boolean) => {
  const changes = node.classList.contains(name) !== on;
  if (changes) node.classList.toggle(name, on);
  return changes;
};
const colour = (node: HTMLElement, session: Session) => {
  const key = logoKey(session);
  if (differs(node, "colours", key)) inAgentColours(node, key);
};

// How long a thing takes to come and to go, in milliseconds; with reduced motion an agent fades in a third of a second and nothing slides.
// `after` is how long one that takes a seat waits for the one that leaves it. With reduced motion one goes in the first half of that third and the
// other comes in the second.
const TIMES = { avatar: [240, 220], light: [460, 760], reduced: 333, slide: 420, after: 160 } as const;
const SLIDE = "cubic-bezier(.5, 0, .2, 1)";
// A change, seen as it lands: the light over its part from where its agent stands, the halo round the agent, and the file's pixel.
const CHANGE: { part: Keyframe[]; agent: Keyframe[]; pixel: Keyframe[]; ms: number } = {
  part: [{}, { opacity: 0.6, offset: 0.2 }, { opacity: 0 }],
  agent: [{}, { opacity: 1, offset: 0.25 }, { opacity: 0 }],
  pixel: [{ opacity: 0, transform: "scale(2.3)" }, { opacity: 1, transform: "scale(1.8)", offset: 0.14 }, { opacity: 0, transform: "none" }],
  ms: 900,
};
// Whether this draw animates: the map was here before it, with everybody in place (`settled`), and somebody can see it.
let moving = false;
let settled = false;
const animates = (node: Element) => moving && !document.hidden && node.isConnected && typeof node.animate === "function";
const motionOff = () => matchMedia("(prefers-reduced-motion: reduce)");
const reduced = () => motionOff().matches;

function comes(node: HTMLElement, [ms]: readonly [number, number] = TIMES.avatar, after = 0) {
  if (!animates(node)) return;
  const half = TIMES.reduced / 2;
  node.animate([{ opacity: 0 }, {}], { ...(reduced() ? { duration: half, delay: half } : { duration: ms, delay: after }), easing: "ease-out", fill: "backwards" });
}
// `node` is no agent's any more: it fades where it is, out of the keyboard's and a screen reader's reach, and goes.
function goes(node: HTMLElement, [, ms]: readonly [number, number] = TIMES.avatar) {
  if (!animates(node)) return node.remove();
  node.inert = true;
  node.classList.add("leaving");
  const fade = node.animate([{}, { opacity: 0 }], { duration: reduced() ? TIMES.reduced / 2 : ms, easing: "ease-out", fill: "forwards" });
  void fade.finished.finally(() => node.remove());
}

// `nodes` in this order in `slot`, moving only those out of it; whatever else is there (what fades, what another plate will take) stays.
function arrange(slot: Element, nodes: HTMLElement[]) {
  const wanted = new Set<Element | null>(nodes);
  const from = (at: Element | null) => {
    let next = at;
    while (next && !wanted.has(next)) next = next.nextElementSibling;
    return next;
  };
  let at = from(slot.firstElementChild);
  for (const node of nodes) {
    if (node === at) at = from(at.nextElementSibling);
    else place(slot, node, at);
  }
}

/** Who an avatar shows, in words: the session's name, and a subagent's after it. */
const whoIs = (one: Standing) => `${deps.name(one.session)}${one.subagent ? `, subagent ${one.subagent.name}` : ""}`;

const faceOf = (one: Standing) => {
  const face = text("span", "", "avatar-face");
  face.append(logoMark(logoKey(one.session)));
  return face;
};
// How `node`, an avatar or the picture of one that travels, shows `one`.
function dress(node: HTMLElement, one: Standing) {
  attribute(node, "data-look", one.look);
  attribute(node, "data-agent", one.key);
  colour(node, one.session);
  flag(node, "sub", one.subagent !== null);
}

function avatarOf(one: Standing, plate: string): Avatar {
  const node = pressable(text("button", "", "avatar"), null, (event) => {
    event.stopPropagation();
    deps.open(avatar.one);
  });
  const avatar: Avatar = { node, one, plate, seat: -1 };
  node.dataset.onPlate = "";
  node.append(faceOf(one));
  node.addEventListener("pointerenter", () => {
    entered = node;
    deps.find(avatar.one.session.id, node);
  });
  node.addEventListener("pointerleave", leaves);
  node.addEventListener("focus", () => {
    focused = { node, plate: avatar.plate };
    if (node.matches(":focus-visible")) deps.find(avatar.one.session.id, node);
  });
  // Once a draw that took it out of the page has put it back. On the page and without the focus, the keyboard has left it. What the pointer
  // has found since, another avatar or a session's row, stays found.
  node.addEventListener("blur", () => queueMicrotask(() => {
    if (document.activeElement === node) return;
    if (node.isConnected && focused?.node === node) focused = null;
    if (drawn?.crew.at === node) deps.find(null);
  }));
  avatars.set(one.key, avatar);
  return avatar;
}

// An agent in `seat` of `plate`: its avatar, made or kept, in its look. One that goes to another part leaves a picture there, which fades.
function seat(one: Standing, plate: string, at: number, found: string | null): { avatar: Avatar; came: boolean; from: number } {
  const known = avatars.get(one.key);
  const moved = known !== undefined && known.plate !== plate && known.one.part !== one.part;
  if (known && moved && animates(known.node)) {
    const picture = known.node.cloneNode(true) as HTMLElement;
    picture.removeAttribute("data-on-plate");
    known.node.after(picture);
    leavesFrom(one.key, picture);
  }
  const avatar = known ?? avatarOf(one, plate);
  const from = known && known.plate === plate ? avatar.seat : at;
  const trip = going.get(one.key);
  const sits = trip?.trip ? trip.seat : at;
  Object.assign(avatar, { one, plate, seat: sits });
  const { node } = avatar;
  if (focused?.node === node) focused.plate = plate;
  dress(node, one);
  attribute(node, "aria-label", `${whoIs(one)}: ${lookWords[one.look].toLowerCase()}`);
  prop(node, "--seat", String(sits));
  flag(node, "travels", trip !== undefined);
  flag(node, "found", one.session.id === found);
  return { avatar, came: known === undefined || moved, from };
}

// The picture of an agent on the part it leaves: one that travels takes it along, any other fades out there.
function leavesFrom(key: string, picture: HTMLElement) {
  const trip = going.get(key);
  if (!trip || trip.trip) return goes(picture);
  picture.inert = true;
  picture.classList.add("leaving");
  trip.leaves = picture;
}

const asking = (looks: { look: Look }[]) => looks.filter((one) => one.look === "needs-you").length;

// The count of those who wait for a seat on `plate`, made or kept: the last of them gone, none.
function count(on: OnPlate, plate: string, waiting: Standing[], given: { found: string | null; zone: boolean }): HTMLElement | null {
  if (!waiting.length) {
    // Its hint, open while the keyboard is on it, goes with it.
    if (on.count) goes(unhint(on.count));
    return null;
  }
  const node = on.count ?? pressable(text("button", "", "crew-count"), null, (event) => {
    event.stopPropagation();
    deps.list(plate, node, event);
  });
  if (!on.count) {
    node.dataset.onPlate = "";
    node.dataset.key = `crew-count ${plate}`;
    node.setAttribute("aria-expanded", "false");
    node.addEventListener("focus", () => (focused = { node, plate }));
  }
  const [more, asks] = [waiting.length, asking(waiting)];
  if (differs(node, "text", `+${more}`)) node.textContent = `+${more}`;
  attribute(node, "aria-label", `${more} more ${more === 1 ? "agent" : "agents"} ${given.zone ? "in this zone" : "on this part"}${asks ? `, ${asks} ${asks === 1 ? "needs" : "need"} you` : ""}`);
  const words = [...waiting.map((one) => `${whoIs(one)} · ${lookWords[one.look]}`), "Show everybody here"].join("\n");
  if (differs(node, "hint", words)) hint(node, words);
  prop(node, "--seat", String(on.seats.seats.length));
  flag(node, "needs-you", asks > 0);
  flag(node, "found", waiting.some((one) => one.session.id === given.found));
  return node;
}

// The light on `plate`: one for each colour of those there who changed a file of it and are not done, from where the first of them stands.
function lights(on: OnPlate, here: Standing[], parts: string[], found: string | null): HTMLElement[] {
  const seatOf = (one: Standing) => (on.seats.seats.includes(one.key) ? on.seats.seats.indexOf(one.key) : on.seats.seats.length);
  const lit = new Map<string, Standing[]>();
  for (const one of here) {
    if (one.look === "finished" || one.look === "reading" || !one.files.some((file) => parts.includes(file.part))) continue;
    const key = logoKey(one.session);
    lit.set(key, [...(lit.get(key) ?? []), one]);
  }
  for (const [key, node] of on.lights) {
    if (lit.has(key)) continue;
    goes(node, TIMES.light);
    on.lights.delete(key);
  }
  return [...lit].map(([key, by]) => {
    const node = on.lights.get(key) ?? text("span", "", "crew-light");
    on.lights.set(key, node);
    if (by[0]) colour(node, by[0].session);
    prop(node, "--seat", String(Math.min(...by.map(seatOf))));
    prop(node, "--span", `${Math.round(150 / lit.size ** 0.6)}%`);
    prop(node, "--lit", `${Math.round(46 / lit.size ** 0.6)}%`);
    flag(node, "shared", lit.size > 1);
    flag(node, "found", by.some((one) => one.session.id === found));
    return node;
  });
}

// The file pixels on `plate`'s lower edge, as many as its `width` on screen has room for, and a "+N" for the rest.
function pixels(on: OnPlate, parts: string[], width: number, { agents, found, quiet }: Crew): HTMLElement[] {
  const all = quiet ? [] : pixelsOn(agents, parts, [...on.pixels.keys()], changers);
  if (!all.length) {
    if (on.row) goes(on.row, TIMES.light);
    on.row = null;
    on.pixels.clear();
    return [];
  }
  const most = Math.max(3, Math.floor((width - PIXEL_ENDS) / PIXEL_STEP));
  const fits = all.length > most ? most - 2 : all.length;
  const row = on.row ?? text("span", "", "crew-pixels");
  on.row = row;
  attribute(row, "aria-hidden", "true");
  const kept = new Map<string, HTMLElement>();
  for (const { path, agent, done } of all) {
    const node = on.pixels.get(path) ?? text("i", "", "crew-pixel");
    colour(node, agent.session);
    flag(node, "done", done);
    flag(node, "found", agent.session.id === found);
    kept.set(path, node);
  }
  for (const [path, node] of on.pixels) if (!kept.has(path)) node.remove();
  on.pixels = kept;
  const nodes = [...kept.values()];
  for (const node of nodes.slice(fits)) node.remove();
  arrange(row, nodes.slice(0, fits));
  const more = all.length > fits ? `+${all.length - fits}` : "";
  if (more) attribute(row, "data-more", more);
  else if (differs(row, "data-more", "")) row.removeAttribute("data-more");
  return [row];
}

// Draws `plate`: in its slot its lights, its count, its avatars from left to right, which is the order the keyboard takes, and its pixels.
function drawPlate(plate: HTMLElement, crew: Crew, on: OnPlate, width: number) {
  const slot = plate.querySelector<HTMLElement>(".plate-chips");
  if (!slot) return;
  const [id, zone] = [idOf(plate), plate.classList.contains("zone")];
  const parts = crew.parts(id);
  const here = crew.agents.filter((one) => parts.includes(one.part));
  const arrived = here.filter((one) => !going.has(one.key));
  const known = new Map(here.map((one) => [one.key, one]));
  const sit = (keys: string[]) => keys.flatMap((key) => known.get(key) ?? []);
  // Who takes the seat of one that just left waits for it, also of one whose avatar goes to a plate that is not drawn yet.
  const left = [...slot.querySelectorAll<HTMLElement>(".avatar")].some((node) => node.matches(".leaving") || !on.seats.seats.includes(node.dataset.agent ?? ""));
  const after = left ? TIMES.after : 0;
  const row = sit(on.seats.seats).map((one, at) => seat(one, id, at, crew.found));
  const [lightsWere, countWas] = [new Set(on.lights.values()), on.count];
  const lit = lights(on, crew.quiet ? [] : arrived, parts, crew.found);
  on.count = count(on, id, sit(on.seats.waiting).filter((one) => !going.has(one.key)), { found: crew.found, zone });
  arrange(slot, [...lit, ...(on.count ? [on.count] : []), ...row.map(({ avatar }) => avatar.node).reverse(), ...pixels(on, parts, width, crew)]);
  flag(slot, "asks", !crew.quiet && asking(arrived) > 0);
  for (const node of lit) if (!lightsWere.has(node)) comes(node, TIMES.light);
  if (on.count && on.count !== countWas) comes(on.count, TIMES.avatar, after);
  for (const { avatar, came, from } of row) {
    const trip = going.get(avatar.one.key);
    // One that travels to the count and gets a seat meanwhile is not seen in it before it lands.
    const unseen = flag(avatar.node, "unseen", !!trip?.trip && trip.arrives !== avatar.node);
    if (trip) continue;
    if (came || unseen || (from !== avatar.seat && reduced())) comes(avatar.node, TIMES.avatar, after);
    else if (from !== avatar.seat && animates(avatar.node)) {
      const step = sizeNow + SEAT_GAP;
      avatar.node.animate([{ transform: `translateX(${(avatar.seat - from) * step}px)` }, { transform: "none" }], { duration: TIMES.slide, delay: after, easing: SLIDE, fill: "backwards" });
    }
  }
}

// A change of a file on `plate` by `one`, who stands there, seen once.
function brighten(plate: HTMLElement, one: Standing, path: string) {
  const slot = plate.querySelector<HTMLElement>(".plate-chips");
  if (!slot || drawn?.crew.quiet || !animates(slot) || reduced()) return;
  colour(slot, one.session);
  prop(slot, "--seat", String(placeOn(plate, one.key).seat));
  const timing = { duration: CHANGE.ms, easing: "ease-out" };
  slot.animate(CHANGE.part, { ...timing, pseudoElement: "::before" });
  avatars.get(one.key)?.node.animate(CHANGE.agent, { ...timing, pseudoElement: "::before" });
  plates.get(idOf(plate))?.pixels.get(path)?.animate(CHANGE.pixel, { ...timing, pseudoElement: "::after" });
}

// The avatar's size on screen on the map last drawn.
let sizeNow: number = SIZE.least;
// Sizes the crew to the map's plates and scale; returns the scale.
function fit(surface: MapSurface, all: HTMLElement[]): number {
  const scale = Number(surface.canvas.style.getPropertyValue("--cam-scale")) || 1;
  widths = new Map(all.map((plate) => [plate, widths.get(plate) ?? plate.offsetWidth]));
  const median = [...widths.values()].sort((a, b) => a - b)[Math.floor(all.length / 2)] ?? 0;
  sizeNow = Math.min(SIZE.most, Math.max(SIZE.least, Math.round(median * scale * SIZE.share)));
  prop(surface.canvas, "--avatar", `${sizeNow}px`);
  prop(surface.canvas, "--seat-step", `${sizeNow + SEAT_GAP}px`);
  return scale;
}

// Where the plates are and how large, all in one.
const layout = (all: HTMLElement[]) => all.map((plate) => [idOf(plate), plate.offsetLeft, plate.offsetTop, plate.offsetWidth, plate.offsetHeight].join()).join(";");

// Ends every trip where it goes to; whether there was any.
function endTrips(): boolean {
  const any = underWay();
  for (const { trip } of going.values()) trip?.stop();
  going.clear();
  clearTrips();
  return any;
}
// Ends the trips, with everybody at once where they are by now.
function settle() {
  if (drawn && endTrips()) drawCrew(drawn.surface, drawn.crew, true);
}

// The agents that go to another part with this draw, between two plates that are on the map; `plateOf` is a part's plate.
function departing(surface: MapSurface, crew: Crew, plateOf: Map<string, HTMLElement>): Standing[] {
  if (crew.quiet || !animates(surface.canvas) || reduced()) return [];
  const leave = crew.agents.filter((one) => {
    const [from, goal] = [stood.get(one.key), plateOf.get(one.part)];
    const left = from && plateOf.get(from.part);
    return !going.has(one.key) && goal && left && idOf(left) === from.plate && from.part !== one.part && goal !== left;
  });
  if (!leave.length || !isLaidOut(surface)) return [];
  for (const one of leave) going.set(one.key, { part: one.part, seat: 0, trip: null, leaves: null, arrives: null });
  return leave;
}

// `one` as it is drawn: on its way it is on the part it goes to, and the files it changed there, or where it is by now, wait for it.
function arriving(one: Standing): Standing {
  const to = going.get(one.key);
  if (!to) return one;
  const had = stood.get(one.key)?.files;
  return { ...one, part: to.part, files: one.files.filter(({ path, part }) => had?.has(path) || (part !== to.part && part !== one.part)) };
}

// Where `key` sits or waits on `plate`: a seat's number, or the count's, one past the last.
function placeOn(plate: HTMLElement, key: string) {
  const seats = plates.get(idOf(plate))?.seats.seats ?? [];
  return { id: idOf(plate), seat: seats.includes(key) ? seats.indexOf(key) : seats.length };
}

// Sends `one`, whose avatar is in its new seat, on its way there from where it stood.
function send(surface: MapSurface, crew: Crew, one: Standing, plateOf: Map<string, HTMLElement>) {
  const [to, from, goal] = [going.get(one.key), stood.get(one.key), plateOf.get(one.part)];
  const left = from && plateOf.get(from.part);
  if (!to || !left || !goal) return;
  const picture = text("span", "", "btn avatar");
  picture.append(faceOf(one));
  dress(picture, one);
  const { id, seat } = placeOn(goal, one.key);
  to.seat = seat;
  to.arrives = avatars.get(one.key)?.node ?? null;
  to.trip = travel({
    surface, picture, leaves: to.leaves, arrives: to.arrives, faint: one.look === "reading",
    from: { plate: left, parts: crew.parts(from.plate), seat: from.seat },
    to: { plate: goal, parts: crew.parts(id), seat },
    land() {
      if (going.get(one.key) !== to) return;
      going.delete(one.key);
      if (drawn) drawCrew(drawn.surface, drawn.crew);
    },
  });
  colour(to.trip.box, one.session);
  attribute(to.trip.box, "data-agent", one.key);
}

// Keeps where everybody is drawn, for the next draw, and shows each change that is new since the last one.
function remember(crew: Crew, plateOf: Map<string, HTMLElement>) {
  const next = new Map<string, Stood>();
  for (const one of crew.agents) {
    const plate = plateOf.get(one.part);
    if (!plate) continue;
    const { id, seat } = placeOn(plate, one.key);
    const change = lastChange(one);
    // It waits for its agent to arrive, and for the answer that says whose file it is.
    const at = change && !going.has(one.key) ? one.files.find((file) => file.path === change.path) : undefined;
    if (change && at && change.id !== shownChange.get(one.key)) {
      shownChange.set(one.key, change.id);
      if (plateOf.get(at.part) === plate) brighten(plate, one, at.path);
    }
    next.set(one.key, { plate: id, part: one.part, seat, files: new Set(one.files.map((file) => file.path)) });
  }
  stood = next;
}

// Takes away the avatars of those with no seat any more, who left the map or wait in a count.
function unseat(at: Crew["at"]) {
  const sits = new Set([...plates.values()].flatMap((on) => on.seats.seats));
  for (const [key, { node }] of avatars) {
    if (sits.has(key)) continue;
    avatars.delete(key);
    leavesFrom(key, node);
    const waits = [...plates].find(([, on]) => on.seats.waiting.includes(key));
    if (focused?.node === node && waits) focused.plate = waits[0];
    if (node === at) queueMicrotask(() => deps.find(null));
  }
}

/** Draws `crew` on `surface`, the map that shows, changing only what differs from what stands there; null, no map shows. `still`: with no motion. */
export function drawCrew(surface: MapSurface | null, crew: Crew, still = false) {
  const before = drawn?.surface;
  const same = !!surface && before?.kind === surface.kind && before.project === surface.project && before.now === surface.now;
  const all = surface ? platesOf(surface) : [];
  // Another map, a brief that plays, or plates that are elsewhere now end the trips.
  const cut = underWay() && (!same || crew.quiet || layout(all) !== laidOut) && endTrips();
  moving = same && settled && !still && !cut;
  settled = !document.hidden && ((same && settled) || crew.placed);
  // Another project's parts are other parts, whatever their ids.
  if (before?.project !== surface?.project) {
    focused = null;
    shownChange.clear();
    for (const id of [...plates.keys()]) dropPlate(id);
  }
  drawn = surface ? { surface, crew } : null;
  if (surface) drawOn(surface, crew, all);
  else {
    for (const id of [...plates.keys()]) dropPlate(id);
    unseat(crew.at);
    stood.clear();
  }
  keepFocus();
  tag(crew);
}

function drawOn(surface: MapSurface, given: Crew, all: HTMLElement[]) {
  const scale = fit(surface, all);
  const shown = new Set(all.map(idOf));
  for (const id of [...plates.keys()]) if (!shown.has(id)) dropPlate(id);
  const plateOf = new Map(all.flatMap((plate) => given.parts(idOf(plate)).map((part) => [part, plate] as const)));
  for (const [key, { trip }] of going) {
    if (given.agents.some((one) => one.key === key)) continue;
    going.delete(key);
    if (trip) goes(trip.box);
  }
  if (underWay()) keepTrips(surface);
  const leave = departing(surface, given, plateOf);
  const crew = { ...given, agents: given.agents.map(arriving) };
  changers = lastChangers(crew.agents, changers);
  const wide = (plate: HTMLElement) => (widths.get(plate) ?? 0) * scale;
  for (const plate of all) {
    const id = idOf(plate);
    const on = plates.get(id) ?? { seats: { seats: [], waiting: [] }, lights: new Map(), pixels: new Map(), row: null, count: null };
    plates.set(id, on);
    const parts = crew.parts(id);
    const here = crew.agents.filter((one) => parts.includes(one.part));
    const room = seatRoom(wide(plate) - (plate.classList.contains("zone") ? ZONE_BUTTON * scale : 0), sizeNow);
    on.seats = seated(on.seats, here, room);
  }
  unseat(crew.at);
  for (const plate of all) {
    const on = plates.get(idOf(plate));
    if (on) drawPlate(plate, crew, on, wide(plate));
  }
  for (const one of leave) send(surface, crew, one, plateOf);
  if (leave.length) laidOut = layout(all);
  remember(crew, plateOf);
  for (const [key, { trip }] of going) if (trip) flag(trip.box, "found", crew.agents.some((one) => one.key === key && one.session.id === crew.found));
  flag(surface.canvas, "finding", crew.found !== null && crew.agents.some((one) => one.session.id === crew.found));
}

function dropPlate(id: string) {
  const on = plates.get(id);
  plates.delete(id);
  for (const node of [...(on?.lights.values() ?? []), on?.row, on?.count]) node?.remove();
}

/** The map that shows was zoomed, or a drag moved or resized its plates: the crew takes its new size, and the seats there is room for now; trips end at once. */
export function fitCrew(change: "moved" | "zoomed") {
  if (!drawn) return;
  if (change === "moved") widths.clear();
  drawCrew(drawn.surface, drawn.crew, endTrips());
}

// A draw took the focused avatar out of the page and put it back, or the agent left: the focus goes back to it, else to the count it now
// waits in, else to its part's own button. Focus that somebody moved since is left alone.
function keepFocus() {
  if (!focused) return;
  const { node, plate } = focused;
  const active = document.activeElement;
  const here = node.isConnected && !node.inert;
  if (here ? active === node : false) return;
  if (active && active !== document.body && active !== node) return;
  const to = here ? node : (countOn(plate) ?? platesOnMap(plate)?.querySelector<HTMLElement>(".plate-open"));
  to?.focus({ preventScroll: true });
}
const platesOnMap = (id: string) => (drawn ? platesOf(drawn.surface).find((plate) => idOf(plate) === id) : undefined);

// The found session's name and state over its avatar, or its subagent's while that is the one pointed at or the only one seated: one popover in the top
// layer, which the browser keeps over the avatar (`map-crew.css`) as it moves and zooms. The avatar's own name says the same words.
let tagged: HTMLElement | null = null;
function tag({ found, at }: Crew) {
  const box = element("map-crew-tag");
  const all = found === null ? [] : [...avatars.values()].filter(({ one }) => one.session.id === found && !going.has(one.key));
  const on = all.find(({ node }) => node === at) ?? all.find(({ one }) => !one.subagent) ?? all[0];
  if (tagged !== (on?.node ?? null)) {
    if (tagged) flag(tagged, "tagged", false);
    if (on) flag(on.node, "tagged", true);
    tagged = on?.node ?? null;
  }
  if (!on) {
    if (box.matches(":popover-open")) box.hidePopover();
    return;
  }
  const words = [whoIs(on.one), lookWords[on.one.look]];
  if (differs(box, "text", words.join("\n"))) box.replaceChildren(text("b", words[0] ?? ""), text("span", words[1] ?? ""));
  attribute(box, "data-look", on.one.look);
  if (!box.matches(":popover-open")) box.showPopover();
}
