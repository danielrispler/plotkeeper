// The page's small parts: the server's commands, events and log, and the elements every region builds.

import { showError } from "./notice.js";
import type { Connection } from "./transport.js";
import type { Args, Command, Reply, Step } from "./types.js";

type None = Record<string, never>;

// The seam `transport.ts` installs, read at each call so a test may stand in for it. This is the one place outside `transport.ts` that
// names it.
const seam = () => window.__TAURI__;

/** Only a command of the map, with its arguments' and its reply's types from there (#144, #554); one with no arguments takes none. */
export const invoke = <C extends Command>(command: C, ...args: Args<C> extends None ? [] : [args: Args<C>]) =>
  seam().core.invoke<Reply<C>>(command, args[0]);
export const listen = <T>(event: string, handler: (payload: T) => void) =>
  seam().event.listen<T>(event, (e) => handler(e.payload));
/** Hears the event stream reopen, retry and close for good (#909). */
export const watchConnection = (handler: (state: Connection) => void) => seam().event.connection(handler);
/** Closes the event stream for good: no event reaches a listener after. */
export const stopEvents = () => seam().event.stop();

/**
 * Tells the newest of a series of requests: the promise it returns for a request resolves to `undefined` once a later request was
 * made, so a slow, older reply never lands over a newer one.
 */
export function newest() {
  let latest = 0;
  return <T>(request: Promise<T>) => {
    const mine = ++latest;
    return request.then((value): T | undefined => (mine === latest ? value : undefined));
  };
}

// The Studio log (#190): the line is the command's name and the error's message, nothing else of the error. `error` is for a
// failed action Daniel asked for, `warn` for a call that degrades and carries on. A log that fails is dropped.
/** The words of a caught error: an `Error`'s message, such as a refused command's reason, else the value as text. */
export const messageOf = (e: unknown): string => (e instanceof Error ? e.message : String(e));
// What of a line may reach the log, as Rust's `scrubbed` keeps it: one line, up to the first quote mark, so a writer's words never do.
const kept = (line: string) =>
  (line.replace(/\s*\n\s*/g, " ").split('"')[0] ?? "").replace(/[: ]+$/, "");
/** An `error` also shows in the notice line (#191), whole, unless the view shows it itself (`notice` false); the server does not send the
 * UI's own lines back as `server-error`. */
export function logLine(level: "warn" | "error", line: string, notice = true) {
  if (level === "error" && notice) {
    showError(line);
  }
  try {
    seam().log[level](kept(line)).catch(() => {});
  } catch {}
}
export const failure = (command: string, level: "warn" | "error" = "warn") => (e: unknown) => logLine(level, `${command}: ${messageOf(e)}`);

/** An uncaught error or unhandled rejection in the page goes to the log at `error`. */
export function logUncaught(target: Pick<Window, "addEventListener">) {
  target.addEventListener("error", (event) => logLine("error", `uncaught: ${event.message}`));
  target.addEventListener("unhandledrejection", (event) => logLine("error", `unhandled rejection: ${messageOf(event.reason)}`));
}

/**
 * The page's element `id`, which `index.html` holds; with `type`, checked to be one, so a caller needs no cast. A missing or mistyped
 * element is a broken page, and fails here by its id.
 */
export function element(id: string): HTMLElement;
export function element<T extends HTMLElement>(id: string, type: abstract new () => T): T;
export function element(id: string, type?: abstract new () => HTMLElement): HTMLElement {
  const found = document.getElementById(id);
  if (!found) throw new Error(`#${id} is not on the page`);
  const kind = found.constructor.name;
  if (type && !(found instanceof type)) throw new Error(`#${id} is ${kind}, not ${type.name}`);
  return found;
}

/**
 * A question before a button destroys something (#459): the dialog's heading, what is lost, and the confirm button's words, which repeat
 * the button's verb.
 */
export type Confirm = { heading: string; lost: string; verb: string };
/**
 * Opens the confirm dialog with Cancel focused, as Delete's is (`story.ts`), and resolves to true only when Daniel confirms; Cancel, Esc
 * or any other close resolve to false. The answer comes from the button that submitted the form and from the dialog's cancel, which fire
 * with the press, not from its close event, which Chrome fires at the next frame and snap's Chrome never draws. Since it comes a frame
 * late, a close that finds the dialog open is an earlier ask's, after the dialog was opened again; it leaves this ask waiting.
 */
export function confirmed(ask: Confirm): Promise<boolean> {
  const dialog = element("confirm-dialog", HTMLDialogElement);
  element("confirm-heading").textContent = ask.heading;
  element("confirm-lost").textContent = ask.lost;
  element("confirm-yes").textContent = ask.verb;
  const form = dialog.querySelector("form");
  if (!form) throw new Error("#confirm-dialog has no form");
  return new Promise((resolve) => {
    form.onsubmit = (event) => resolve((event.submitter as HTMLButtonElement | null)?.value === "confirm");
    dialog.oncancel = () => resolve(false);
    dialog.onclose = () => {
      if (!dialog.open) resolve(false);
    };
    dialog.showModal();
  });
}

export function text<K extends keyof HTMLElementTagNameMap>(tag: K, content: string, className = ""): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = content;
  return node;
}

/**
 * The page's own storage under `key`: a per-browser convenience, read and written in a try, so a browser that refuses it (blocked site
 * data, a private window) reads none and keeps nothing.
 */
export const pageStore = (key: string) => ({
  get(): string | null {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  },
  set(value: string) {
    try {
      localStorage.setItem(key, value);
    } catch {}
  },
  remove() {
    try {
      localStorage.removeItem(key);
    } catch {}
  },
});

/** A disclosure shared across selections, kept for the page's life even when the browser refuses storage. */
export function storedDisclosure(key: string) {
  const store = pageStore(key);
  let remembered: boolean | undefined;
  return {
    get: () => remembered ?? (store.get() === "true"),
    set(open: boolean) {
      remembered = open;
      store.set(String(open));
    },
  };
}

/** Drops every entry of `cache` whose key `keep` refuses: a page cache pruned to what is still listed (spec #548, Group 4). */
export function keepOnly<K>(cache: { keys(): Iterable<K>; delete(key: K): unknown }, keep: (key: K) => boolean) {
  for (const key of [...cache.keys()]) if (!keep(key)) cache.delete(key);
}

/** An SVG element `tag` with its attributes. */
export function svg(tag: string, attrs: Record<string, string> = {}): SVGElement {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  return node;
}

/** A glyph drawn for the eye alone, such as ☰ or ✗, hidden from assistive tech (#456); its button or row is named in words. */
export function glyphOnly(glyph: string, className = ""): HTMLElement {
  const node = text("span", glyph, className);
  node.setAttribute("aria-hidden", "true");
  return node;
}

/** Words for assistive tech alone, not drawn (#456), such as "failed" beside a ✕. */
export const unseenWords = (words: string): HTMLElement => text("span", words, "visually-hidden");

/**
 * Enter in `field` runs `run`, except the Enter that confirms an input method's word (#461); Safari's out-of-order confirming key
 * down reports keyCode 229 with isComposing false. With `lines`, Shift+Enter is the field's own, adding a line.
 */
export function onEnter(field: HTMLElement, run: () => void, lines = false) {
  field.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || (lines && event.shiftKey)) return;
    event.preventDefault();
    if (!event.isComposing && event.keyCode !== 229) run();
  });
}

/** The prompt in a read-only box, to copy by hand when the clipboard refused it. */
export function promptBox(prompt: string, rows = 4): HTMLTextAreaElement {
  const area = document.createElement("textarea");
  area.className = "ratify-prompt";
  area.value = prompt;
  area.readOnly = true;
  area.rows = rows;
  area.name = "prompt";
  area.autocomplete = "off";
  area.spellcheck = false;
  area.setAttribute("aria-label", "The prompt, to copy by hand");
  return area;
}

/** A `<pre>` that scrolls on its own, so it takes focus, named `name`, for the keys to scroll it (#462). */
export function scrollingPre(words: string, className: string, name: string): HTMLElement {
  const pre = text("pre", words, className);
  pre.setAttribute("tabindex", "0");
  pre.setAttribute("aria-label", name);
  return pre;
}

/** An empty polite live region, drawn for assistive tech alone (#456): made before its words, so each change of them is heard. */
export function statusRegion(): HTMLElement {
  const live = text("p", "", "visually-hidden");
  live.setAttribute("role", "status");
  return live;
}

// `box`'s children become `nodes`, then its one status region saying `words` (#452's review). The region is made once and never leaves
// the box while the rest is drawn afresh, so a redraw that keeps the words says nothing again. A region the box did not hold yet takes
// its words a moment after it is drawn, once a screen reader knows it is there.
const regions = new WeakMap<HTMLElement, HTMLElement>();
export function drawWithStatus(box: HTMLElement, nodes: Node[], words: string) {
  const live = regions.get(box) ?? statusRegion();
  regions.set(box, live);
  const fresh = ![...box.childNodes].includes(live);
  for (const child of [...box.childNodes]) if (child !== live) box.removeChild(child);
  // A region the box dropped, as a closed overlay's emptied box does, comes back empty, so its words are heard again.
  if (fresh) {
    live.textContent = "";
    box.appendChild(live);
  }
  for (const node of nodes) box.insertBefore(node, live);
  live.dataset.words = words;
  const say = () => {
    if (live.textContent !== live.dataset.words) live.textContent = live.dataset.words ?? "";
  };
  if (fresh && words) setTimeout(say, 100);
  else say();
}

// The page's one status region for what a click just did (#465): a copied prompt, an overturn. Lines drawn again with every map draw,
// such as a run's or a world's copy note, are not live; their words are said here, once, by the click. The region is put in the body at
// its first use and never moved or drawn again, so a draw says nothing. It is emptied first and takes the words a moment later, so the
// same words said by a second click are heard again, and a region the page did not hold yet is known before its words come.
// A second click within that moment drops the first one's words, so only the last are said.
let actionRegion: HTMLElement | null = null;
let actionTimer: ReturnType<typeof setTimeout> | undefined;
export function sayAction(words: string) {
  if (!actionRegion) {
    actionRegion = statusRegion();
    document.body.append(actionRegion);
  }
  const live = actionRegion;
  live.textContent = "";
  clearTimeout(actionTimer);
  actionTimer = setTimeout(() => (live.textContent = words), 100);
}

/**
 * `node` as cut text that scrolls in place (#582): its text stays whole in the page, in an inner box the `cut` class cuts with an ellipsis
 * and moves on hover or focus, only when it overflows (`style.css`). With `words`, they replace what the node held, as for a node the
 * page draws once and fills again.
 */
export function cut<T extends HTMLElement>(node: T, words?: string): T {
  if (!/(^| )cut( |$)/.test(node.className)) node.className = `${node.className} cut`.trim();
  // No words leave the node empty, so a rule such as the header's `:empty` hides it (spec #658).
  if (words === "" || (words === undefined && !node.hasChildNodes())) {
    node.replaceChildren();
    return node;
  }
  const inner = document.createElement("span");
  if (words === undefined) inner.append(...node.childNodes);
  else inner.textContent = words;
  node.replaceChildren(inner);
  return node;
}

/** `node` with `key` as its `data-key`, the name its hint and `patch` know it by; returns `node`. */
export function keyed<T extends HTMLElement>(node: T, key: string): T {
  node.setAttribute("data-key", key);
  return node;
}

// The page's hints (spec #582): each trigger's own `popover="hint"`, kept in `#hints` by id, so a trigger drawn again, as the list's rows
// are on every update, finds its hint and does not make another. A hint whose trigger the page dropped for good goes once the trigger is collected.
const hints = new Map<string, HTMLElement>();
// A trigger kept off the page (a box a view keeps and puts back) keeps its hint: only a trigger the page has dropped for good loses it.
const owners = new Map<string, WeakRef<Element>>();
let loose = 0;
let pruneQueued = false;
const hintId = (key: string) => `hint-${key.replace(/[^\w-]/g, (c) => `_${c.charCodeAt(0).toString(16)}`)}`;
const squeezed = (words: string | null) => (words ?? "").replace(/\s+/g, " ").trim();

// The hint `trigger` names now: its `interestfor` or its `data-hint`.
const named = (trigger: Element) => trigger.getAttribute("interestfor") ?? trigger.getAttribute("data-hint");

// A hint stays while a trigger on the page names it, or while its trigger, kept off the page, still does. A trigger drawn again with
// other words, as an unkeyed one is, names a new hint, so the old one goes, once it is closed: an open one waits for the next prune.
// A hint shows only while a trigger on the page names it (#1044): one whose trigger left the page, which gets no pointerleave, closes.
// Its recorded owner is not read for that, as `hint()` records each new trigger before `patch` may keep the older one. The listener
// path's open hint stays with the trigger that opened it while that trigger is on the page, though a redraw gave it other words, and
// closes once that trigger left it, though a new trigger with the same key names it.
// While a hint shows, the prune runs again each tick, so one stranded by a page change that calls no `hint()` closes within a tick.
function pruneHints() {
  pruneQueued = false;
  if (!document.querySelectorAll) return;
  const triggers = [...document.querySelectorAll("[interestfor], [data-hint]")];
  const wired = new Set(triggers.map(named));
  let showing = false;
  for (const [id, node] of hints) {
    const open = node.matches(":popover-open");
    // The listener path's open hint is held by the trigger that opened it, alone: once that one left the page, a new trigger with the
    // same key, which got no pointerenter, does not hold it, or it would stay drawn over the window's corner.
    const opener = open && node === openHint ? openTrigger : null;
    if (opener ? triggers.includes(opener) : wired.has(id)) {
      showing ||= open;
      continue;
    }
    if (open) {
      node.hidePopover();
      showing = true;
      continue;
    }
    const owner = owners.get(id)?.deref();
    if (owner && named(owner) === id) continue;
    node.remove();
    owners.delete(id);
    hints.delete(id);
  }
  if (showing) queuePrune();
}
function queuePrune() {
  if (pruneQueued) return;
  pruneQueued = true;
  setTimeout(pruneHints, 300);
}

// The listener path, for what `interestfor` cannot reach (a summary, an input, a select, and the marks of ticket 4): the trigger's own
// pointer-enter/leave and focus/blur open and close its hint, with `showPopover({ source })` so the trigger is its implicit anchor, after
// the page's `--hint-delay` (0.5 s) and Chromium's end delay (0.15 s). The pointer may rest on the hint. Esc and light dismiss are the
// popover's own. A trigger shows at once while any other hint is open, as the CSS does for the other path.
// The trigger's listeners open the hint its `data-hint` names when they run, so a trigger `patch` kept, which took a new draw's
// `data-hint`, opens that draw's hint; a hint's own listeners act for the trigger that opened it, so no hint holds a trigger the page dropped.
const listened = new Set(["SUMMARY", "INPUT", "SELECT", "TEXTAREA"]);
// What `interestfor` reaches: any other trigger (a mark, a span with words) is pointer-only, or by focus too when it has a tabindex.
const interested = new Set(["BUTTON", "A", "AREA"]);
// Whether the pointer (on the trigger or its open hint) or the focus holds a trigger's hint, and its pending open or close.
type Interest = { pointer: boolean; focus: boolean; timer?: ReturnType<typeof setTimeout> };
const interests = new WeakMap<Element, Interest>();
const HINT_END_DELAY = 150;
// The one open hint of the listener path, and the trigger that opened it.
let openTrigger: Element | null = null;
let openHint: HTMLElement | null = null;

// An SVG shape cannot be an anchor, nor the `source` of `showPopover`: its hint anchors to this box, an invisible HTML one laid over
// the shape, a single one since only one hint is open at a time.
let anchorBox: HTMLElement | null = null;
function anchorOver(shape: Element): HTMLElement {
  if (!anchorBox) {
    anchorBox = document.createElement("div");
    anchorBox.className = "hint-anchor";
    element("hints").append(anchorBox);
  }
  const at = shape.getBoundingClientRect();
  Object.assign(anchorBox.style, { left: `${at.left}px`, top: `${at.top}px`, width: `${at.width}px`, height: `${at.height}px` });
  return anchorBox;
}
const isSvg = (node: Element) => "namespaceURI" in node && node.namespaceURI === "http://www.w3.org/2000/svg";

function startDelay(): number {
  const read = typeof getComputedStyle === "function" ? Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--hint-delay")) : Number.NaN;
  return Number.isFinite(read) ? read * 1000 : 500;
}

const hintNamed = (trigger: Element) => hints.get(trigger.getAttribute("data-hint") ?? "") ?? null;

function showFor(trigger: Element, interest: Interest) {
  const node = hintNamed(trigger);
  if (!node || !(interest.pointer || interest.focus) || node.matches(":popover-open")) return;
  node.showPopover({ source: isSvg(trigger) ? anchorOver(trigger) : (trigger as HTMLElement) });
  openTrigger = trigger;
  openHint = node;
  queuePrune();
}
function hideFor(trigger: Element, interest: Interest) {
  if (interest.pointer || interest.focus || openTrigger !== trigger) return;
  if (openHint?.matches(":popover-open")) openHint.hidePopover();
  openTrigger = openHint = null;
}
function interestIn(trigger: Element, interest: Interest) {
  clearTimeout(interest.timer);
  // Any open hint but the trigger's own, whichever path opened it, so the hint of an `interestfor` trigger counts too.
  const own = hintNamed(trigger);
  const beside = [...hints.values()].some((node) => node !== own && node.matches(":popover-open"));
  interest.timer = setTimeout(() => showFor(trigger, interest), beside ? 0 : startDelay());
}
function loseInterest(trigger: Element, interest: Interest) {
  clearTimeout(interest.timer);
  interest.timer = setTimeout(() => hideFor(trigger, interest), HINT_END_DELAY);
}

// A hint's own listeners, added once when it is made: the pointer resting on it holds it open for the trigger that opened it.
function listenOnHint(node: HTMLElement) {
  const opener = () => (openHint === node && openTrigger ? openTrigger : null);
  node.addEventListener("pointerenter", () => {
    const trigger = opener();
    const interest = trigger && interests.get(trigger);
    if (!interest) return;
    interest.pointer = true;
    clearTimeout(interest.timer);
  });
  node.addEventListener("pointerleave", () => {
    const trigger = opener();
    const interest = trigger && interests.get(trigger);
    if (!interest) return;
    interest.pointer = false;
    loseInterest(trigger, interest);
  });
  // Opening, by either path, starts the prunes that close a hint whose trigger leaves the page.
  node.addEventListener("toggle", (event) => {
    if ((event as ToggleEvent).newState === "open") queuePrune();
    else if (openHint === node) openTrigger = openHint = null;
  });
}

/**
 * Wires `trigger` to open and close the hint its `data-hint` names, by pointer and, when `keyboard`, by focus. A mark that stays out of
 * the Tab order passes false: it is pointer-only. The trigger's listeners are added once.
 */
function listenForHint(trigger: Element, keyboard: boolean) {
  if (interests.has(trigger)) return;
  const interest: Interest = { pointer: false, focus: false };
  interests.set(trigger, interest);
  trigger.addEventListener("pointerenter", () => {
    interest.pointer = true;
    interestIn(trigger, interest);
  });
  trigger.addEventListener("pointerleave", () => {
    interest.pointer = false;
    loseInterest(trigger, interest);
  });
  if (!keyboard) return;
  trigger.addEventListener("focus", () => {
    if (!trigger.matches(":focus-visible")) return;
    interest.focus = true;
    interestIn(trigger, interest);
  });
  trigger.addEventListener("blur", () => {
    interest.focus = false;
    loseInterest(trigger, interest);
  });
}

/** Where a hint opens beside its trigger, given to `hint`: "start", at its inline start; "end", at its inline end. */
export type Place = "start" | "end";

/**
 * `trigger`, an enabled `<button>` or `<a>`, or a `<summary>`, `<input>` or `<select>` (the listener path), with its own hint of `words`, the one hover of the page: it shows on hover and on focus,
 * closes on Esc and sits beside its trigger (`interestfor`, `popover="hint"`; `style.css`). The words are plain text, known when the
 * trigger is drawn. A hint that adds to the trigger's name (its `aria-label`, else its text) is its description: `role="tooltip"` on the
 * hint and `aria-describedby` on the trigger, unless the author set one; a hint that only repeats the name adds nothing, as it would be
 * read twice. Any `title` goes. The trigger's `data-key` or `id` pins its hint across draws; give a trigger one. A trigger this has
 * already wired keeps its hint when drawn again. `place` "start" sets the hint at the trigger's inline start, flipping to its end when
 * there is no room, as the session list's hints are, so they leave the rows above and below in view (spec #658); without it the hint
 * sits above the trigger and flips below. "end" sets it at the trigger's inline end, beside the left panel, as the session panel's part rows
 * are (#1023), so it covers none of the rows above. A placement, not a check for the list, as a trigger is often hinted before it is attached.
 */
export function hint<T extends Element>(trigger: T, words: string, place?: Place): T {
  const id = named(trigger) ?? hintId(trigger.getAttribute("data-key") ?? trigger.getAttribute("id") ?? `n${++loose}`);
  let node = hints.get(id);
  if (!node) {
    node = document.createElement("div");
    node.setAttribute("id", id);
    node.setAttribute("popover", "hint");
    node.className = "hint";
    hints.set(id, node);
    listenOnHint(node);
    element("hints").append(node);
  }
  node.textContent = words;
  if (place) node.setAttribute("data-place", place);
  else node.removeAttribute("data-place");
  owners.set(id, new WeakRef(trigger));
  const adds = squeezed(words) !== squeezed(trigger.getAttribute("aria-label") ?? trigger.textContent);
  if (adds) node.setAttribute("role", "tooltip");
  else node.removeAttribute("role");
  trigger.removeAttribute("title");
  if (interested.has(trigger.nodeName)) trigger.setAttribute("interestfor", id);
  else {
    trigger.setAttribute("data-hint", id);
    listenForHint(trigger, listened.has(trigger.nodeName) || trigger.hasAttribute("tabindex"));
  }
  const described = trigger.getAttribute("aria-describedby");
  if (adds && (described === null || described === id)) trigger.setAttribute("aria-describedby", id);
  else if (!adds && described === id) trigger.removeAttribute("aria-describedby");
  queuePrune();
  return trigger;
}

/** `trigger` without its hint, on either path: it names none and is described by none it had; the hint goes at the next prune. */
export function unhint<T extends Element>(trigger: T): T {
  const id = named(trigger);
  if (id === null) return trigger;
  trigger.removeAttribute("interestfor");
  trigger.removeAttribute("data-hint");
  if (trigger.getAttribute("aria-describedby") === id) trigger.removeAttribute("aria-describedby");
  queuePrune();
  return trigger;
}

/**
 * `node`, a mark or a dot that explains itself (a state's shape, a law's mark, an agent's logo): `role="img"` named by `words`, with
 * `words` as its hint on the pointer alone (#582). It stays out of the Tab order, so what it says must also reach the keyboard some
 * other way, in the part sheet's law list or the row's own words. Give it a `data-key` or an `id`, so its hint is the same on every draw.
 */
export function mark<T extends Element>(node: T, words: string, place?: Place): T {
  node.setAttribute("role", "img");
  node.setAttribute("aria-label", words);
  return hint(node, words, place);
}

/**
 * `button` available, with `words` as its hint, or, given `why`, unavailable: `aria-disabled="true"` instead of `disabled`, so it
 * stays focusable and its hint says why (#582). Its handlers check `isUnavailable` first, as a click or Enter still reaches them.
 */
export function availability(button: HTMLElement, words: string, why: string | null = null) {
  if (why === null) button.removeAttribute("aria-disabled");
  else button.setAttribute("aria-disabled", "true");
  hint(button, why ?? words);
}

export const isUnavailable = (button: HTMLElement) => button.getAttribute("aria-disabled") === "true";

/** `trigger`'s hint, for a test to read, or null when it has none. */
export const hintOf = (trigger: HTMLElement): HTMLElement | null => hints.get(trigger.getAttribute("interestfor") ?? trigger.getAttribute("data-hint") ?? "") ?? null;

export const stepText = (step: Step | null) => (step ? `${step.tool} ${step.detail ?? ""}` : "No step yet");

/** A short stamp of `words` (FNV-1a), so a key stays short however long what it stamps. */
export function stamp(words: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < words.length; i++) hash = Math.imul(hash ^ words.charCodeAt(i), 0x01000193);
  return (hash >>> 0).toString(36);
}

/** The time from `from` to `to`, such as "3m". */
export function age(from: number, to = Date.now()): string {
  const minutes = Math.floor((to - from) / 60_000);
  return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h`;
}

/**
 * A button: the one button component (danielrispler/Falinks#566), its type, pressed state and click. Only a real toggle has a pressed
 * state; any other button, a disclosure among them (which says `aria-expanded`), passes null and has no `aria-pressed` (#456). A
 * button whose caller wires its own listeners passes no `click`.
 */
export function pressable<T extends HTMLElement>(button: T, pressed: boolean | null, click?: (event: MouseEvent) => void): T {
  button.classList.add("btn");
  button.setAttribute("type", "button");
  if (pressed !== null) button.setAttribute("aria-pressed", String(pressed));
  if (click) button.addEventListener("click", click);
  return button;
}

/**
 * The one close control of a surface (spec #1035): a quiet ×, named "Close", whose hint is `words`, naming the surface ("Close the sheet"),
 * then "(Esc)": every surface that has one closes on Esc too. Notifications keep their own "Dismiss", and a footer's text "Close" is a
 * button of its own.
 */
export function closeButton(words: string, close: (() => void) | null, className = ""): HTMLButtonElement {
  const button = pressable(text("button", "×", `btn quiet ${className}`.trim()), null, close ?? undefined);
  button.setAttribute("aria-label", "Close");
  return hint(button, `${words} (Esc)`);
}

/**
 * The one status line of a view (spec #1035, "Errors and loading"): `loading`, `empty` or `error`, drawn alike in every view. An error line
 * is an alert, so a screen reader announces it when it appears, and holds a Try again when `again` is given, which runs the read once more.
 * `tag` is `li` where the line stands in a list.
 */
export type StatusKind = "loading" | "empty" | "error";
export function statusLine(kind: StatusKind, words: string, again: (() => void) | null = null, tag: "p" | "li" = "p"): HTMLElement {
  const line = text(tag, words, `empty status-${kind}`);
  if (kind !== "error") return line;
  line.setAttribute("role", "alert");
  if (again) {
    const retry = pressable(text("button", "Try again", "btn quiet small status-again"), null, () => again());
    line.append(" ", hint(retry, "Read it again"));
  }
  return line;
}

/**
 * Makes `parent`'s children match `next`, keeping each node that stays, so the focused element and
 * the text selection survive an update (danielrispler/Falinks#570). A node stays when its tag and `data-key` match, and
 * takes the new one's attributes and text. A keyed node is found by its key wherever it was, so rows added or dropped before it
 * do not replace it; an unkeyed one is matched by its place. Give a node with a listener a key that pins what the
 * listener does, such as its session's id. A node `next` names by `held` is put in as it is, never patched.
 */
export function patch(parent: Node, next: Node[]) {
  // A test's page may have no document.
  const focused = (globalThis.document?.activeElement ?? null) as HTMLElement | null;
  patchInto(parent, next);
  standing.clear();
  // A held node whose old parent left the page, such as an Ask box going with its turn into the turn's past row (spec #661), was
  // out of the page a moment, which dropped the focus in it: it gets it back.
  const now = globalThis.document?.activeElement ?? null;
  if (focused && focused !== now && (now === null || now === globalThis.document?.body) && focused.isConnected && parent.contains(focused)) {
    focused.focus({ preventScroll: true });
  }
}
function patchInto(parent: Node, given: Node[]) {
  const next = given.map((node) => heldBy.get(node) ?? node);
  const old = [...parent.childNodes];
  const byKey = new Map<string, Node>();
  for (const node of old) {
    const k = key(node);
    if (k !== null && !byKey.has(k)) byKey.set(k, node);
  }
  const claimed = new Set<Node>();
  const targets = next.map((node, i) => {
    if (heldNodes.has(node)) {
      if (node.parentNode === parent) claimed.add(node);
      return { node, was: null };
    }
    const k = key(node);
    const was = k === null ? old[i] : byKey.get(k);
    if (!was || claimed.has(was) || was.nodeName !== node.nodeName || key(was) !== k) return { node, was: null };
    claimed.add(was);
    return { node: was, was };
  });
  for (const node of old) if (!claimed.has(node)) parent.removeChild(node);
  targets.forEach(({ node }, i) => {
    const at = parent.childNodes[i];
    if (at !== node) place(parent, node, at ?? null);
  });
  targets.forEach(({ node, was }, i) => {
    if (!was) return settle(node);
    const to = next[i];
    if (!to) return;
    if (was.nodeType !== 1) {
      if (was.nodeValue !== to.nodeValue) was.nodeValue = to.nodeValue;
      return;
    }
    const [from, goal] = [was as Element, to as Element];
    for (const { name, value } of [...goal.attributes]) if (from.getAttribute(name) !== value) from.setAttribute(name, value);
    for (const { name } of [...from.attributes]) if (!goal.hasAttribute(name)) from.removeAttribute(name);
    patchInto(from, [...goal.childNodes]);
  });
}

// The nodes a draw keeps in the page as they are (spec #661), such as an Ask box with a question being typed: building the next draw
// around the node itself would take it out of the page, which drops the focus in it. While it is in the page, the draw holds a
// stand-in in its place, and `patch` puts the node there instead, untouched, leaving it where it is when it already was.
const heldBy = new WeakMap<Node, Node>();
const heldNodes = new WeakSet<Node>();
// The stand-ins of the draw being built, which a node `patch` puts in whole may hold.
const standing = new Set<Element>();
/** `node`, kept by each draw as it is: `node` itself while it is out of the page, else a stand-in for `patch` alone to put in. */
export function held<T extends Element>(node: T): T {
  heldNodes.add(node);
  if (!node.isConnected) return node;
  const stand = node.cloneNode(false) as T;
  heldBy.set(stand, node);
  standing.add(stand);
  return stand;
}
// The held nodes in `node`, a node `patch` put in whole, in place of their stand-ins.
function settle(node: Node) {
  if (node.nodeType !== 1) return;
  for (const stand of standing) {
    const real = heldBy.get(stand);
    if (real && stand.parentNode && node.contains(stand)) {
      place(stand.parentNode, real, stand);
      stand.parentNode?.removeChild(stand);
      standing.delete(stand);
    }
  }
}

// Puts `node` before `at` in `parent`, at its end for null: by `moveBefore` when both are in the page and the browser has it (Chrome
// 133+), so a moved node keeps its focus and state; else by `insertBefore`, which takes it out of the page first.
function place(parent: Node, node: Node, at: Node | null) {
  const into = parent as Node & { moveBefore?: (node: Node, at: Node | null) => void };
  if (into.moveBefore && node.isConnected && parent.isConnected) into.moveBefore(node, at);
  else parent.insertBefore(node, at);
}
const key = (node: Node) => (node.nodeType === 1 ? (node as Element).getAttribute("data-key") : null);

/** Code, left to right, in its own isolate. */
export function code(text: string): HTMLElement {
  const node = document.createElement("code");
  node.dir = "ltr";
  node.textContent = text;
  return node;
}

/**
 * The writer's text, whose code is in backticks. It sets its own direction, so a card stored in Hebrew
 * still reads right to left; each code span is a left-to-right isolate, so `a <= b` is not mirrored.
 */
export function prose(tag: string, text: string): HTMLElement {
  const node = document.createElement(tag);
  node.dir = "auto";
  node.append(...text.split("`").map((part, i) => (i % 2 ? code(part) : part)));
  return node;
}

/** Brings `fold` into its scroller's view when it opens, to the nearest edge: smoothly, or at once when reduced motion is asked for. */
export function revealsOnOpen(fold: HTMLElement) {
  fold.addEventListener("toggle", () => {
    if (!(fold as HTMLDetailsElement).open) return;
    const moves = matchMedia("(prefers-reduced-motion: no-preference)").matches;
    fold.scrollIntoView({ block: "nearest", behavior: moves ? "smooth" : "auto" });
  });
}
