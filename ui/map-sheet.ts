// The part sheet of the Map view (spec danielrispler/plotkeeper#306, ticket #310): a click on a plate opens it over the map's right, in the
// side area's `sheet` slot, in the glass the left panel shares (#385). `map-model.ts`'s `sheetOf` is what it shows; Esc closes it (the
// `sheet` layer). The name and purpose lead into Here now (`map-here.ts`, #1564), the catch-up card and then the folds. Details
// reveals the tier, passing CI, edits, the fog source, and closed folds with nothing in them. CI that needs attention and the drifted note are always visible on the live map.
//
// A fogged part's Decide card gives the count, the waiting catch-up's title and its Must stay true step. Its main button opens the
// catch-up or the one PR brief chapter that lights it; Mark as caught up lifts the mist. While none is stored for the current fog, "Read the one
// you have" opens the older one (#638). The caught-up row gives staleness and the Refresher (#392).
//
// "See the proof" (`.sheet-law-actions` of a law a check backs) and the CI chip, or the red row's Log, open the drawer (`map-drawer.ts`).
// A law on trust has Back a law there instead, or its run's patch (`patch-review.ts`, #398). While a past commit is shown the sheet is
// read-only: the tier is text, no proof, no CI chip, no catch-up card.
//
// The sheet's left edge resizes it (#445), and a click on the empty map closes it and its drawer (`map.ts`'s `pan`).

import { logStop, markMap } from "./stop-rules.js";
import { briefWriters, insteadNodes, onBriefWriters } from "./brief-writer.js";
import { age, availability, closeButton, cut, element, failure, hint, invoke, isUnavailable, keepsFold, keyed, messageOf, pageStore, patch, pressable, prose, statusLine, text, unseenWords } from "./dom.js";
import { checkLanded, currentMap, lawMark, nameIn, onBuildRead, onDraw, onWeek, onMapLanded, onPlateClick, onZoneClick, openZone, openZones, reloadMap, registerLayer, sheetLawRow, showsNow, syncSide, type MapView } from "./map.js";
import { lawMap, lawsOf, partLawDraft } from "./law-draft.js";
import { zoneSheetCard } from "./map-zone-sheet.js";
import { openUpdateEstimate } from "./map-update.js";
import { editable, partEditActions, setMapTier } from "./map-edits.js";
import { openDrawer } from "./map-drawer.js";
import { holdsFocus, keepFocusIn, overlayFocus } from "./overlay-focus.js";
import { drawStrip } from "./map-history.js";
import { overturnNote, ratifyActions } from "./map-ratify.js";
import { sheetLinkItem, sheetPending, statusWords } from "./ratify.js";
import { currentPlacement } from "./map-agents.js";
import { closeFreePart, freePart, hereSlot } from "./map-here.js";
import { sessionHere } from "./map-live.js";
import { studio } from "./state.js";
import type { Session, UnreadCommit } from "./types.js";
import { endedOn } from "./words.js";
import { enterRefresher, refresherNode, staleWhy } from "./map-stale.js";
import { changesLine, fogActions, olderLine, unreadCommits } from "./map-catch-up.js";
import { type Fold, fold, partDetails, partFolds } from "./map-sheet-folds.js";
import { fillRuled } from "./map-ruled-out.js";
import { drawMapRow, hideMapRow, unreadList, weekList } from "./map-week.js";
import { pathLink } from "./editor-link.js";
import { counted, ciDrawer, ciWord, effectiveTier, flagLine, type FoldKey, foldOrder, type PanelContent, type Part, own, proofDrawer, type Sheet, sheetCi, sheetGlances, sheetOf, talksTo, type Tier, type Zone, thinOnly, whichMap } from "./map-model.js";
import { openCatchUpOf } from "./map-brief.js";
import { lawAction, lawActionNodes, patchActs } from "./patch-review.js";
import { explainedChoice, explainedLinks, explanationsOn, explainToggle, onExplanations, SHEET } from "./explanations.js";

// The part whose sheet is open, and the project it is in; a sheet never carries over to another project's map.
let open: { project: string; part: string } | null = null;
// The zone whose sheet is open (spec #834, ticket #842), in the same place; it and a part's sheet are never both open.
let openedZone: { project: string; zone: string } | null = null;
// The sentences opened on that zone's sheet (spec #1029, ticket #1033), by key, kept across its draws (the server's `map-landed` draws it
// at every stage of a write); another zone's sheet, or none, starts them closed.
let openSentences: { project: string; zone: string; keys: Set<string> } | null = null;
// Part links remember their open state for the page's life, including across map reloads.
const openLinks = new Set<string>();
// The parts whose part catch-up the sheet offered, told once per window.
const offered = new Set<string>();
// The part as the live map last had it, so the sheet of a part a past commit no longer has still draws.
let remembered: Part | null = null;
// The part whose refresher is entered on its open sheet (#392); it shows until the sheet closes or another part's opens.
let refreshing: string | null = null;
let lawDraft: ReturnType<typeof partLawDraft> | null = null;
const pressingLaws = new Set<ReturnType<typeof partLawDraft>>();

// A press owns its controls until it settles, even if another sheet opens in the meantime.
function leaveLaws() {
  if (lawDraft?.busy()) pressingLaws.add(lawDraft);
  lawDraft = null;
}

// How long the lifting mist plays before the map is drawn without it: the stylesheet's `--mist-lift`, none under reduced motion.
const lifted = (node: HTMLElement) =>
  new Promise<void>((done) => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return done();
    node.addEventListener("animationend", () => done(), { once: true });
    setTimeout(done, 1500);
  });

// Mark as caught up sends the commits the card listed (`listed`), so what landed since keeps the mist, which then does not lift.
async function know(view: MapView, part: string, listed: UnreadCommit[]) {
  const { fog } = await invoke("map_know", { project: view.project, which: whichMap(view.state), part, commits: listed.map((entry) => entry.commit) });
  logStop("know", view.project);
  const filesBefore = view.state.user.fog?.files ?? {};
  if (own(fog?.parts, part)?.length || Object.keys(fog?.files ?? {}).some((commit) => !own(filesBefore, commit))) return reloadMap();
  const mist = view.slots.canvas.querySelector<HTMLElement>(`.plate[data-id="${CSS.escape(part)}"] .plate-fog`);
  if (mist) {
    mist.classList.add("lifting");
    await lifted(mist);
  }
  await reloadMap();
}

async function setTier(view: MapView, part: string, tier: Tier) {
  await setMapTier(view.project, part, tier);
  await reloadMap();
}

// The sheet's width (#445): 360 px at first, never under 300 px or over half the map, kept in this browser; it reaches the stylesheet as
// `--sheet-w` on the side area, whose width is the sheet's.
const [firstWidth, leastWidth, widthStep] = [360, 300, 16];
const kept = pageStore("map-sheet-width");
const keptWidth = () => Number(kept.get()) || firstWidth;
const showWidth = (px: number) => element("map-side").style.setProperty("--sheet-w", `${px}px`);
// Sets the width, bounded, and keeps it; null goes back to the first width and forgets the kept one.
function resize(px: number | null) {
  const side = element("map-side");
  const most = Math.max(leastWidth, (side.parentElement?.clientWidth ?? 0) / 2);
  const width = px === null ? firstWidth : Math.round(Math.min(most, Math.max(leastWidth, px)));
  showWidth(width);
  // A browser that keeps nothing still resizes.
  if (px === null) kept.remove();
  else kept.set(String(width));
}
// The handle on the sheet's left edge, made once and kept in the sheet's slot while a sheet is open: a drag, the arrow keys while it has the focus, and a
// double-click back to the first width.
let resizeHandle: HTMLButtonElement | null = null;
function handle() {
  if (resizeHandle) return resizeHandle;
  const bar = pressable(text("button", "", "btn quiet sheet-resize"), null);
  bar.setAttribute("aria-label", "Resize the sheet: the left arrow widens it, the right arrow narrows it");
  hint(bar, "Drag to resize the sheet; double-click for its first width");
  const width = () => element("map-side").getBoundingClientRect().width;
  let from = { x: 0, width: 0 };
  bar.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    from = { x: event.clientX, width: width() };
    bar.setPointerCapture(event.pointerId);
    bar.classList.add("dragging");
    document.body.classList.add("resizing");
  });
  // The edge is on the left, so a move left widens the sheet.
  bar.addEventListener("pointermove", (event) => {
    if (bar.hasPointerCapture(event.pointerId)) resize(from.width + from.x - event.clientX);
  });
  bar.addEventListener("lostpointercapture", () => {
    bar.classList.remove("dragging");
    document.body.classList.remove("resizing");
  });
  bar.addEventListener("dblclick", () => resize(null));
  bar.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: widthStep, ArrowRight: -widthStep }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    event.stopPropagation();
    resize(width() + step);
  });
  resizeHandle = bar;
  return bar;
}

/** The plate whose sheet is open on the shown map, a part's or a zone's id, null with none; on the free map, the part whose panel is. */
export function sheetPlate(): string | null {
  if (freePart() !== null) return freePart();
  const project = currentMap()?.project;
  if (open && open.project === project) return open.part;
  return openedZone && openedZone.project === project ? openedZone.zone : null;
}

export function closeSheet() {
  if (freePart() !== null) return closeFreePart();
  const view = currentMap();
  open = null;
  openedZone = null;
  refreshing = null;
  tierOpen = null;
  if (view) drawSheet(view);
  // A scan or a build took the map's place, and the sheet's slot is empty already: the focus stays, never on a plate of the same id.
  else overlayFocus("sheet", element("map-sheet"), null, undefined, false);
}

// Fills the sheet slot for the open part (or empties it) and marks its plate. `take` says whether an opening sheet takes the focus, by
// default when a key opened it.
function drawSheet(view: MapView, take?: boolean) {
  const slot = view.slots.sheet;
  view.slots.canvas.querySelectorAll(".plate.open, .zone-frame.open").forEach((node) => node.classList.remove("open"));
  const zone = openedZone && openedZone.project === view.project ? view.doc.zones.find((each) => each.id === openedZone?.zone) : undefined;
  // No part's sheet shows (a zone's, or none): the tier's panel starts closed when one opens again.
  if (zone) {
    leaveLaws();
    tierOpen = null;
    return drawZoneSheet(view, zone, take);
  }
  openedZone = null;
  openSentences = null;
  const asked = open && open.project === view.project ? open.part : null;
  const there = asked === null ? undefined : view.doc.parts.find((each) => each.id === asked);
  if (there && !view.scrub) remembered = there;
  const part = there ?? (view.scrub && open?.project === view.project && remembered?.id === open.part ? remembered : undefined);
  if (!part) {
    leaveLaws();
    open = null;
    tierOpen = null;
    slot.replaceChildren();
    overlayFocus("sheet", slot, null);
    return syncSide(view.slots);
  }
  view.slots.canvas.querySelector(`.plate[data-id="${CSS.escape(part.id)}"]`)?.classList.add("open");
  // The `?` keeps the focus across a draw (a click on it draws the sheet again with or without the explanations): the new one takes it.
  const focused = document.activeElement;
  const keepFocus = focused instanceof HTMLElement && focused.classList.contains("explain-toggle") && slot.contains(focused);
  const previous = slot.querySelector<HTMLElement>(".sheet");
  const samePart = previous?.dataset.part === part.id;
  const top = view.slots.side.scrollTop;
  const stripTop = samePart ? previous.querySelector(".hist")?.scrollTop : 0;
  const refocus = keepFocusIn("sheet", slot, `part ${part.id}`);
  const { card, extra, toggle } = sheetCard(view, part);
  const lawFocus = appendLawDraft(card, view, part, focused);
  showWidth(keptWidth());
  // The handle stays in the slot across draws: moving it out, even to put it back, drops its pointer capture and ends a drag, and the
  // server's `map-landed` draws the sheet again at every stage of a write (#450).
  const bar = handle();
  if (bar.parentElement === slot) [...slot.children].forEach((child) => child !== bar && child.remove());
  else slot.replaceChildren(bar);
  slot.append(card);
  lawFocus?.focus({ preventScroll: true });
  if (keepFocus) toggle.focus();
  drawStrip(view, part.id, extra, stripTop);
  refocus();
  syncSide(view.slots);
  if (samePart) view.slots.side.scrollTop = top;
  overlayFocus("sheet", slot, `part ${part.id}`, undefined, take);
}

function appendLawDraft(card: HTMLElement, view: MapView, part: Part, focused: Element | null): HTMLElement | null {
  if (!showsNow(view) || view.diff) {
    leaveLaws();
    return null;
  }
  const map = lawMap(view.state);
  if (lawDraft?.project !== view.project || lawDraft.map !== map || lawDraft.part !== part.id) {
    leaveLaws();
    for (const draft of pressingLaws) {
      if (draft.project === view.project && draft.map === map && draft.part === part.id) lawDraft = draft;
      if (draft === lawDraft || !draft.busy()) pressingLaws.delete(draft);
    }
    lawDraft ??= partLawDraft(lawsOf(view.state), part.id);
    void lawDraft.refresh();
  }
  const targets = view.state.from === "checkout" || view.state.from === "default-branch"
    ? new Set([`part:${part.id}`, ...view.doc.links.filter((link) => link.from === part.id).map((link) => `link:${link.id}`)])
    : new Set<string>();
  lawDraft.show(targets);
  const keep = focused instanceof HTMLElement && lawDraft.node.contains(focused) ? focused : null;
  card.append(lawDraft.node);
  return keep;
}

// The zone's sheet in the sheet slot, its plate or frame marked open.
function drawZoneSheet(view: MapView, zone: Zone, take?: boolean) {
  const slot = view.slots.sheet;
  view.slots.canvas.querySelector(`.plate[data-id="${CSS.escape(zone.id)}"], .zone-frame[data-id="${CSS.escape(zone.id)}"]`)?.classList.add("open");
  if (openSentences?.project !== view.project || openSentences.zone !== zone.id) openSentences = { project: view.project, zone: zone.id, keys: new Set() };
  const { keys } = openSentences;
  const refocus = keepFocusIn("sheet", slot, `zone ${zone.id}`);
  const card = zoneSheetCard(view, zone, { show: showPart, close: closeSheet, opened: keys, flipped: (key, open) => (open ? keys.add(key) : keys.delete(key)) });
  showWidth(keptWidth());
  const bar = handle();
  if (bar.parentElement === slot) [...slot.children].forEach((child) => child !== bar && child.remove());
  else slot.replaceChildren(bar);
  slot.append(card);
  refocus();
  syncSide(view.slots);
  overlayFocus("sheet", slot, `zone ${zone.id}`, undefined, take);
}

// A part's sheet from the zone's sheet: its zone opens first when it is closed, so the part's plate is there to mark.
function showPart(part: Part) {
  const view = currentMap();
  if (!view) return;
  const zone = view.zoneOf[part.id];
  if (zone && !openZones().has(zone)) openZone(zone);
  const now = currentMap() ?? view;
  openedZone = null;
  refreshing = null;
  open = { project: now.project, part: part.id };
  deps?.besideSheet(part.id);
  markMap("interact", now.project);
  logStop("map-action", now.project);
  drawSheet(now);
}

// The sheet's card for `part` on `view`, its History fold's body (the history strip's, drawn once the card is in the page) and its `?`.
export function sheetCard(view: MapView, part: Part): { card: HTMLElement; extra: HTMLElement; toggle: HTMLElement } {
  const tier = effectiveTier(part, view.state.user.tiers);
  const sheet = sheetOf(part, view.doc.laws, tier, view.scrub ? undefined : own(view.state.fog, part.id));
  const closer = closeButton("Close the sheet", closeSheet, "sheet-close");
  // Explanations (#522): a line inside each fold, the selected tier's meaning under the tiers, a link kind's and "not yet ratified"'s
  // at their first link. The `?` beside the × shows or hides them all.
  const explain = explanationsOn();
  const header = text("div", "", "sheet-header");
  const actions = text("div", "", "sheet-header-actions");
  const details = pressable(text("button", "Details", "btn quiet sheet-details"), null);
  const toggle = explainToggle(explain);
  hint(details, "Show or hide the tier, CI, edits and what changed", "start");
  actions.append(details, toggle, closer);
  header.append(text("h2", sheet.name, "sheet-name"), actions);
  // CI is of now: a past commit shows none.
  const ci = view.scrub ? null : sheetCi(view.state.ci, part.id, sheet.laws.some((law) => law.backing === "check"));
  // The tier's panel is kept open only for its own part's sheet.
  if (!tierShown(view, part.id)) tierOpen = null;
  const { folds, empty, extra } = sheetFolds(view, part, sheet, explain);
  const { catchUp, source } = view.scrub ? {} : catchUpCard(view, part.id, sheet);
  const passing = view.state.ci?.status === "passed";
  const chip = ci ? ciChip(view, ci) : null;
  const warning = chip && !passing ? text("div", "", "sheet-status") : null;
  if (warning && chip) warning.append(chip);
  const content = text("div", "", "sheet-details-content");
  content.id = "part-sheet-details";
  content.append(
    ...statusRow(view, part, sheet, passing ? chip : null, explain),
    // Light edits (#1103) are of now, on a map that can be edited.
    ...(showsNow(view) && editable(view.state) ? [partEditActions(view.state, part, view.doc.parts, reloadMap)] : []),
    ...(source ? [source] : []),
  );
  const description = sheet.purpose ? Object.assign(prose("p", sheet.purpose), { className: "sheet-purpose whole" })
    : text("p", sheet.caption, "sheet-caption");
  const card = text("div", "", "sheet");
  card.dataset.part = part.id;
  card.append(header, description, hereSlot(part.id), ...verificationNotes(view, part.id), ...driftedNotes(view, part.id), ...(catchUp ? [catchUp] : []), ...(warning ? [warning] : []), folds, content);

  bindDetails(details, content, empty);
  const overturned = overturnNote(view.project, (item) =>
    item.kind === "law" ? sheet.laws.some((law) => law.id === item.id) : item.kind === "link" && view.doc.links.some((link) => link.id === item.id && (link.from === part.id || link.to === part.id)),
  );
  if (overturned) card.append(overturned);
  return { card, extra, toggle };
}

// Toggle the secondary content in place so the button, the open folds and their contents keep their nodes.
function bindDetails(details: HTMLButtonElement, content: HTMLElement, empty: Fold[]) {
  let expanded = partDetails.get();
  details.setAttribute("aria-controls", [content.id, ...empty.map(({ node }) => node.id)].join(" "));
  const showDetails = () => {
    details.setAttribute("aria-expanded", String(expanded));
    content.hidden = !expanded;
    for (const { node } of empty) node.hidden = !expanded && !node.open;
  };
  for (const { node, summary } of empty) {
    // At the press, not at `toggle`: a redraw between the two draws the row hidden, and a hidden row cannot take its focus back (#1621).
    summary.addEventListener("click", () => {
      if (!expanded && node.open && document.activeElement === summary) details.focus({ preventScroll: true });
    });
    node.addEventListener("toggle", () => {
      node.hidden = !expanded && !node.open;
    });
  }
  showDetails();
  details.addEventListener("click", () => {
    const side = document.getElementById("map-side");
    const scroll = side?.scrollTop ?? 0;
    expanded = !expanded;
    partDetails.set(expanded);
    showDetails();
    details.focus({ preventScroll: true });
    if (side) side.scrollTop = scroll;
  });
}

function verificationNotes(view: MapView, part: string): HTMLElement[] {
  const reason = showsNow(view) ? own(view.state.not_verified, part) : undefined;
  if (reason === undefined) return [];
  const note = text("div", "", "sheet-verification");
  const words = text("p", "", "sheet-verification-reason");
  words.append(text("strong", "Not verified"), " · ", reason);
  const status = text("p", "", "sheet-verification-reason");
  status.setAttribute("role", "status");
  const keep = pressable(text("button", "Keep this text", "btn small"), null, async () => {
    if (keep.getAttribute("aria-disabled") === "true") return;
    keep.setAttribute("aria-disabled", "true");
    status.textContent = "Keeping…";
    try {
      await invoke("map_keep_text", { project: view.project, which: whichMap(view.state), part });
      await reloadMap();
    } catch (why) {
      keep.removeAttribute("aria-disabled");
      status.textContent = `Could not keep this text. ${messageOf(why)}. Try again.`;
      failure("map_keep_text")(why);
    }
  });
  hint(keep, "Clear Not verified and leave this purpose as written", "start");
  const rewrite = pressable(text("button", "Rewrite with Update map", "btn small quiet sheet-rewrite"), null, () => openUpdateEstimate(view.project));
  rewrite.setAttribute("aria-controls", "map-update");
  hint(rewrite, "See the parts and estimated cost before starting Update map", "start");
  note.append(words, keep, rewrite, status);
  return [note];
}

function driftedNotes(view: MapView, part: string): HTMLElement[] {
  if (view.scrub || !view.state.drifted?.includes(part)) return [];
  const note = Object.assign(text("p", "Drifted: its text may be out of date. Update map re-checks it.", "sheet-drifted"), { role: "note" });
  const flags = view.state.drift_flags?.filter((flag) => flag.part === part) ?? [];
  if (!flags.length) return [note];
  return [note, listOf("map-drift-flags", flags.map((flag) => text("li", flagLine(flag))))];
}

type Unratified = ReturnType<typeof sheetPending>;

// The folds in their order (`foldOrder`), each with its glance and, with the explanations on, its line; and the History fold's body, which
// the strip fills.
function sheetFolds(view: MapView, part: Part, sheet: Sheet, explain: boolean) {
  // The laws and links at this part that landed without Daniel's say: marked "not yet ratified", with accept and overturn. Of now only.
  const unratified = view.scrub ? sheetPending([], part.id, []) : sheetPending(view.state.ratify ?? [], part.id, view.doc.links);
  const talks = talksRows(view, part.id, unratified, explain);
  const skippedTests = !view.scrub && view.state.skipped_test_parts?.includes(part.id);
  const talksBody = talks.length ? [listOf("sheet-links", talks)] : [];
  if (skippedTests) talksBody.push(statusLine("empty", "Imports in test files aren't shown."));
  else if (!talks.length) talksBody.push(statusLine("empty", "No link at this part"));
  const glances = sheetGlances(sheet, talks.length);
  const here = text("div", "", "sheet-here");
  const extra = text("div", "", "sheet-extra");
  const make: Record<FoldKey, () => Fold> = {
    week: () => fold(partFolds, "week", "", explain, [text("div", "", "week-commits")]),
    laws: () => fold(partFolds, "laws", glances.laws, explain, lawsBody(view, part.id, sheet, unratified)),
    talks: () => fold(partFolds, "talks", glances.talks, explain, talksBody),
    here: () => fold(partFolds, "here", "", explain, [here]),
    holds: () => fold(partFolds, "holds", glances.holds, explain, [heldList(view.project, sheet.holds)]),
    ruled: () => fold(partFolds, "ruled", "", explain, [text("div", "", "sheet-ruled")]),
    history: () => fold(partFolds, "history", "", explain, [extra]),
  };
  const drawn = new Map(foldOrder(sheet.holds.length > 0).map((key) => [key, make[key]()]));
  const week = drawn.get("week");
  if (week) fillWeek(week.node, view, part.id);
  const herefold = drawn.get("here");
  if (herefold) fillHere(herefold.node, part.id, !view.scrub, explain);
  const ruled = drawn.get("ruled");
  if (ruled) {
    // Hidden until the part has a note, and of now only.
    ruled.node.hidden = true;
    fillRuled(ruled.node, view.project, part.id, part.name, !view.scrub);
  }
  const folds = text("div", "", "sheet-folds");
  folds.append(...[...drawn.values()].map((each) => each.node));
  const empty = [
    ...(sheet.laws.length ? [] : [drawn.get("laws")]),
    ...(talks.length || skippedTests ? [] : [drawn.get("talks")]),
  ].filter((each) => each !== undefined);
  for (const { node } of empty) node.id = `part-sheet-${node.dataset.fold}`;
  return { folds, empty, extra };
}

// A list (`ul`, or `ol` when its order counts) of `rows` with `className`. Safari drops a list's semantics under `list-style: none`; the
// role brings them back.
function listOf(className: string, rows: HTMLElement[], tag: "ul" | "ol" = "ul"): HTMLElement {
  const list = text(tag, "", className);
  list.setAttribute("role", "list");
  list.append(...rows);
  return list;
}

// The part whose tier buttons show under the status row, and its project, kept across the sheet's draws (a tier press, a `?` flip, a map
// reload); another part's sheet, or another project's part of the same id, starts with them closed.
let tierOpen: { project: string; part: string } | null = null;
const tierShown = (view: MapView, part: string) => tierOpen?.project === view.project && tierOpen.part === part;

// The status row (spec #1011, ticket #1014): the tier, `Core ▾`, which opens the tier buttons in place under the row, and the CI chip.
// Of now: a past commit's tier is plain text, with no buttons and no CI.
function statusRow(view: MapView, part: Part, sheet: Sheet, chip: HTMLElement | null, explain: boolean): HTMLElement[] {
  const row = text("div", "", "sheet-status");
  const label = sheet.tiers.find((each) => each.pressed)?.label ?? "";
  if (view.scrub) {
    row.append(text("span", label, "sheet-tier"));
    return [row];
  }
  const tier = pressable(text("button", label, "btn sheet-tier"), null);
  hint(tier, SHEET.tier);
  const panel = text("div", "", "sheet-tier-panel");
  panel.append(...tierChoice(view, part.id, sheet, explain));
  const show = (opened: boolean) => {
    tier.setAttribute("aria-expanded", String(opened));
    panel.hidden = !opened;
  };
  show(tierShown(view, part.id));
  tier.addEventListener("click", () => {
    tierOpen = tierShown(view, part.id) ? null : { project: view.project, part: part.id };
    show(tierShown(view, part.id));
  });
  row.append(tier, ...(chip ? [chip] : []));
  return [row, panel];
}

// The CI chip: `✓ CI passing`, or `CI` and the run's word; its hint is the run's whole line, and a press opens the drawer where there is
// a run to show. When a run broke one of this part's laws it is one red row, its words not naming the law, with a quiet Log.
function ciChip(view: MapView, state: NonNullable<ReturnType<typeof sheetCi>>): HTMLElement {
  const found = view.state.ci;
  const open = found && state.drill ? () => openDrawer(ciDrawer(found)) : null;
  if (state.broken) {
    const row = text("span", "", "sheet-ci-fail");
    row.setAttribute("role", "status");
    const log = pressable(text("button", "Log", "btn quiet sheet-ci-log"), null, open ?? undefined);
    hint(log, state.line);
    row.append(text("span", "✕ A law's test failed on main", "sheet-ci-words"), log);
    return row;
  }
  const words = found?.status === "passed" ? "✓ CI passing" : `CI ${ciWord(found)}`;
  if (!open) return hint(text("span", words, "sheet-ci-chip"), state.line);
  return hint(pressable(text("button", words, `btn sheet-ci-chip${found?.status === "passed" ? "" : " failed"}`), null, open), state.line);
}

// The tier buttons, the selected one's meaning under them with the explanations on.
function tierChoice(view: MapView, part: string, sheet: Sheet, explain: boolean): HTMLElement[] {
  const tiers = text("div", "", "sheet-tiers");
  const meaning = (tier: Tier) => (thinOnly(view.state) && tier === "interface" ? SHEET.personalInterface : SHEET.tiers[tier]);
  let selected: HTMLElement | undefined;
  for (const each of sheet.tiers) {
    const button = pressable(text("button", each.label, "btn"), each.pressed, () => setTier(view, part, each.tier).catch(failure("map_set_tier")));
    // Each tier's meaning on hover, so the ones not picked compare without a change.
    hint(button, meaning(each.tier));
    if (each.pressed) selected = button;
    tiers.append(button);
  }
  return explainedChoice(tiers, selected, meaning(sheet.tier), explain);
}

// The part's laws, each its mark, text and backing, "See the proof" for one a check backs and Back a law for one on trust, and accept and
// overturn for one not yet ratified.
function lawsBody(view: MapView, part: string, sheet: Sheet, unratified: Unratified): HTMLElement[] {
  const ratified = () => void reloadMap().catch(failure("map_state"));
  const rows = sheet.laws.map((law) => {
    // The law's mark says its backing and text on the pointer, as the row's title did; keyed apart from the plate's own mark of it.
    const row = sheetLawRow({ id: law.id, on: part, backing: law.backing, text: law.text }, `sheet-${part}-${law.id}`);
    const acts = text("span", "", "sheet-law-actions");
    row.append(text("span", law.label, "sheet-law-backing"), acts);
    if (law.backing === "check" && !view.scrub) {
      const proof = pressable(text("button", "See the proof", "btn quiet"), null);
      hint(proof, "Show the test that stands behind this law, read from the default branch");
      proof.addEventListener("click", () => {
        invoke("map_proof", { project: view.project, law: law.id })
          .then((proofs) => openDrawer(proofDrawer(law.id, proofs)))
          .catch(failure("map_proof"));
      });
      acts.append(proof);
    }
    // A law on trust offers Back a law, or shows where its run's patch stands (#398). Of now only.
    if (law.backing === "trust" && !view.scrub) acts.append(...lawActionNodes(lawAction(law.id, view.state.law_patches), patchActs, "Back a law", view.state.law_estimate));
    const pr = unratified.laws.get(law.id);
    if (pr !== undefined) {
      row.classList.add("unratified");
      row.append(text("span", statusWords["not-yet"], "ratify-mark"), ratifyActions(view.project, { pr, kind: "law", id: law.id, text: law.text, change: "" }, ratified));
    }
    return row;
  });
  return rows.length ? [listOf("sheet-laws", rows)] : [statusLine("empty", "No laws on this part")];
}

// "Talks to" (specs #473 and #1151): every link at either end, with its reason and decision actions in a native disclosure.
function talksRows(view: MapView, part: string, unratified: Unratified, explain: boolean): HTMLElement[] {
  const ratified = () => void reloadMap().catch(failure("map_state"));
  const nameOf = (id: string) => nameIn(view, id);
  const pending = new Map(unratified.links.map((link) => [link.id, sheetLinkItem(link, link.pr)]));
  const talks = talksTo(part, view.doc.links, nameOf);
  const rows = talks.map((talk) => {
    const row = text("li", "", "sheet-link");
    row.dataset.link = talk.link;
    const item = pending.get(talk.link);
    const line = text(talk.reason || item ? "summary" : "div", "", "sheet-link-line");
    const arrow = text("span", talk.out ? "→" : "←", "sheet-link-dir");
    arrow.setAttribute("role", "img");
    arrow.setAttribute("aria-label", talk.out ? "to" : "from");
    line.append(arrow, cut(text("span", talk.other, "sheet-link-text")));
    // The kind is a code token: never machine-translated.
    if (talk.kind) line.append(Object.assign(text("span", talk.kind, "sheet-link-kind"), { translate: false }));
    if (!talk.reason && !item) {
      row.append(line);
      return row;
    }
    const key = JSON.stringify([view.project, part, talk.link]);
    const disclosure = text("details", "", "sheet-link-disclosure");
    const body = text("div", "", "sheet-link-body");
    if (talk.reason) body.append(text("p", talk.reason, "sheet-link-reason"));
    if (item) {
      row.classList.add("unratified");
      const mark = text("span", "Not yet", "ratify-mark");
      mark.append(unseenWords(" ratified"));
      line.append(mark);
      body.append(ratifyActions(view.project, item, ratified));
    }
    hint(keyed(line, `sheet-link-${key}`), talk.reason ? "Read why this link exists" : "Review this map change");
    disclosure.append(line, body);
    keepsFold(disclosure, line, () => openLinks.has(key), (isOpen) => (isOpen ? openLinks.add(key) : openLinks.delete(key)));
    row.append(disclosure);
    return row;
  });
  return explainedLinks(rows, talks.map((talk) => ({ kind: talk.kind, unratified: pending.has(talk.link) })), explain);
}

// The catch-up card is of now only. A fogged part gives the count and the stored catch-up title and Must stay true step. The source
// goes under Details, and the gist stays behind Explain-back. Under them the main button and "Mark as caught up", with the write's stage or failure,
// and, while none is stored for the current fog list, "Read the one you have" (#638) with what the one stored for an earlier list covers.
// A part with no fog's is one row, see `caughtUp`.
function catchUpCard(view: MapView, part: string, sheet: Sheet): { catchUp: HTMLElement; source?: HTMLElement | undefined } {
  const shown = own(view.state.fog, part);
  if (!shown) return { catchUp: caughtUp(view, part, sheet) };
  const card = text("article", "", `catch-up-card ${shown}`);
  const entries = unreadCommits(view.state, part);
  const offer = own(view.state.catch_ups, part);
  // The outline is the card's middle only once the catch-up is stored for this fog list.
  const outline = offer?.kind === "catch-up" && offer.ready ? offer.outline : undefined;
  const law = outline?.steps.find((step) => step.k === "Must stay true");
  card.append(text("p", changesLine(Math.max(1, entries.length)), "catch-up-eyebrow"));
  const source = entries.length ? unreadList(view.project, entries, law?.law) : undefined;
  if (outline) card.append(text("h3", outline.title, "catch-up-title"), ...(law ? [lawRow(sheet, law)] : []));
  card.append(...catchUpActions(view, part, fogActions(shown, offer, briefWriters()), entries));
  const older = offer?.kind === "catch-up" && !offer.ready ? offer.older : undefined;
  if (older) card.append(olderNodes(view, part, older));
  return { catchUp: card, source };
}

// The "Must stay true" row: its label always, then the step's headline; the law's own mark (filled when a check backs it, hollow on trust)
// only when the step names a law that is on this part, so a mark never claims a backing the card does not know.
function lawRow(sheet: Sheet, step: { h: string; law?: string }): HTMLElement {
  const row = text("p", "", "catch-up-law");
  const on = step.law ? sheet.laws.find((each) => each.id === step.law) : undefined;
  row.append(text("span", "Must stay true", "catch-up-law-label"), " ");
  if (on && step.law) row.append(lawMark({ id: on.id, on: "", backing: on.backing, text: on.text }, `catch-up-${step.law}`), " ");
  row.append(text("span", step.h, "catch-up-law-text"));
  return row;
}

// A part with no fog's card, one row: "Caught up", then ` · ` and how long since Daniel engaged when the part has a band, and the Refresher
// on the right, which opens in the row's place. A part that never fogs, or fogs only on its laws, links or flows, says so under it.
// (A fogged part shows no staleness: catching up or clearing the fog clears the band.)
function caughtUp(view: MapView, part: string, sheet: Sheet): HTMLElement {
  const card = text("article", "", "catch-up-card clear");
  const showing = () => refreshing === part;
  const refresher = showing() ? refresherNode(view, part, showing) : null;
  if (refresher) {
    card.append(refresher);
    return card;
  }
  const stale = staleWhy(view, part);
  const said = text("p", "", "catch-up-caught");
  said.append(text("span", "Caught up", "catch-up-word"), ...(stale ? [text("span", ` · ${stale.line}`, "sheet-stale")] : []));
  const enter = pressable(text("button", "Refresher", "btn quiet sheet-refresher"), null);
  hint(enter, "The flows through this part, hop by hop");
  // It shows at once in the row's place, drawn from the map; once its last row has been seen, the server records the activity, and the
  // reload, which draws the sheet again with it open, drops the band.
  enter.addEventListener("click", () => {
    refreshing = part;
    enterRefresher(view, part);
    const opened = refresherNode(view, part, showing);
    if (opened) card.replaceChildren(opened);
  });
  const row = text("div", "", "catch-up-row");
  row.append(said, enter);
  const tierLine = thinOnly(view.state) && sheet.tier === "interface" ? SHEET.personalInterface : sheet.fogLine;
  card.append(row, ...(sheet.tier !== "core" ? [text("p", tierLine, "catch-up-line")] : []));
  return card;
}

// The card's buttons in a row, and under them the write's stage or failure, or why Catch up is muted.
function catchUpActions(view: MapView, part: string, actions: ReturnType<typeof fogActions>, entries: UnreadCommit[]): HTMLElement[] {
  const buttons: HTMLElement[] = [];
  if (actions.main) {
    const { open: opens, label, title, why } = actions.main;
    const main = pressable(text("button", label, "btn primary light sheet-catch-up"), null);
    availability(main, title, why);
    main.addEventListener("click", () => {
      if (isUnavailable(main)) return;
      if (opens.kind === "chapter") return deps?.openPrPanel(view.project, opens.pr, opens.chapter, entries[0]?.commit);
      void openCatchUpOf(view.project, part);
    });
    buttons.push(main);
    const key = `${view.project}|${part}`;
    if (opens.kind === "catch-up" && why === null && !offered.has(key)) {
      offered.add(key);
      logStop("catch-up-offered", view.project);
    }
  }
  if (actions.second) {
    const clear = pressable(text("button", actions.second, "btn quiet sheet-know"), null);
    hint(clear, "Takes the mist off without reading what changed. Your code is untouched.");
    clear.addEventListener("click", () => {
      clear.disabled = true;
      know(view, part, entries).catch(failure("map_know"));
    });
    buttons.push(clear);
  }
  const row = text("div", "", "catch-up-actions");
  row.append(...buttons);
  return [row, ...(actions.main?.note ? [text("p", actions.main.note, "sheet-catch-up-note")] : []), ...(actions.main?.why ? insteadNodes("sheet", view.project) : [])];
}

// "Read the one you have" (#638): the stored catch-up of an earlier fog list, played under its own list, so reading it to the end clears only
// the entries it covers, which the line under it names; the button is described by that line.
let olderLines = 0;
function olderNodes(view: MapView, part: string, older: { fog: string[] }): HTMLElement {
  const box = text("div", "", "catch-up-older");
  const read = pressable(text("button", "Read the one you have", "btn quiet sheet-catch-up-older"), null);
  hint(read, "Play the catch-up written before the newest change; reading it to the end clears only what it covers");
  read.addEventListener("click", () => void openCatchUpOf(view.project, part, true));
  const line = text("p", olderLine(older, unreadCommits(view.state, part)), "catch-up-older-line");
  line.id = `catch-up-older-${++olderLines}`;
  read.setAttribute("aria-describedby", line.id);
  box.append(read, line);
  return box;
}

// "This session here" (#561): while a session's story is open in the left panel beside the sheet, its turns of the last 7 days that changed
// the part, newest first, each its number, Headline and age; a row's press goes to the turn in the story (`showTurn`). Of now only. Below
// 1007 px the sheet takes the panel's place, so the section never shows there, and nothing is kept for it.
const hereEmpty = "No turn of this session changed this part in the last 7 days";
const hereOlder = "Turns older than 7 days aren't listed";
const day = 24 * 60 * 60 * 1000;
const hereAge = (from: number, now: number) => (now - from >= day ? `${Math.floor((now - from) / day)}d` : age(from, now));

/**
 * What the sheet asks of the page, given by `main.ts` to `startMapSheet`: the left panel's `besideSheet` and `panelShown` (`panel.ts`, which
 * imports this module; below 1007 px, or over the widened diff, the sheet takes the panel's place, #385), and the story's turn Headline and
 * the press of a "This session here" row (`story.ts`, so the sheet never imports the story and its clocks), and the PR panel's open
 * (`pr-panel.ts`, which `panel.ts` imports too) for a chapter's button (#964).
 */
export type SheetDeps = {
  besideSheet: (plate: string) => void;
  panelShown: () => PanelContent | null;
  headline: (session: Session, index: number) => string | null;
  show: (index: number) => void;
  openPrPanel: (project: string, number: number, chapter?: number, landed?: string) => void;
};
let deps: SheetDeps | null = null;

// The session whose story is open beside the sheet, none for a subagent's view.
function storyBeside() {
  const shown = deps?.panelShown() ?? null;
  const selected = studio.selection;
  if (shown?.kind !== "story" || selected === null || selected.agent !== null || selected.session.id !== shown.session) return null;
  return selected.session;
}

// Fills the "This session here" fold for `part`: hidden with no session's story beside the sheet, else its turns in its body and how
// many beside its title; drawn again only when what it shows changed, so a focused row keeps the focus. The fold's summary is its heading.
function fillHere(fold: HTMLElement, part: string, live: boolean, explain: boolean) {
  const box = fold.querySelector<HTMLElement>(".sheet-here");
  const value = fold.querySelector<HTMLElement>(".sheet-fold-value");
  if (!box || !value) return;
  const given = deps;
  const session = live && given ? storyBeside() : null;
  const now = Date.now();
  const found = session ? sessionHere(session, part, currentPlacement(), now) : null;
  const rows = (session && found ? found.rows : []).map(({ turn, index, number }) => ({
    index,
    number: String(number),
    headline: (session ? given?.headline(session, index) : null) ?? (turn.prompt.trim().split("\n")[0] || "No headline"),
    failed: session !== null && endedOn(session, index)?.failed === true,
    age: hereAge(turn.ended_at ?? turn.started_at, now),
  }));
  const drawn = JSON.stringify([session?.id ?? null, rows, found?.older, found?.pending, explain]);
  if (box.dataset.drawn === drawn) return;
  box.dataset.drawn = drawn;
  const focused = box.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset.turn : undefined;
  fold.hidden = found === null;
  if (found === null) {
    box.replaceChildren();
    return;
  }
  value.textContent = rows.length ? `${rows.length} ${rows.length === 1 ? "turn" : "turns"}` : found.pending ? "" : "None";
  const list = text("ul", "", "sheet-here-turns");
  // Safari drops a list's semantics under `list-style: none`; the role brings them back.
  list.setAttribute("role", "list");
  for (const row of rows) {
    const button = pressable(text("button", "", "sheet-here-turn"), null, () => deps?.show(row.index));
    button.dataset.turn = String(row.index);
    hint(button, "Show this turn in the story");
    button.append(text("span", row.number, "sheet-here-number"), cut(text("span", row.headline, `sheet-here-headline${row.failed ? " turn-failed" : ""}`)), text("span", row.age, "sheet-here-age"));
    const item = text("li", "");
    item.append(button);
    list.append(item);
  }
  box.replaceChildren(
    // While `map_place` has not answered for one of the turns' files, an empty list says nothing yet.
    ...(rows.length ? [list] : found.pending ? [] : [statusLine("empty", hereEmpty)]),
    ...(found.older ? [text("p", hereOlder, "sheet-here-older")] : []),
  );
  if (focused !== undefined) box.querySelector<HTMLElement>(`[data-turn="${focused}"]`)?.focus();
}

// The story or its panel changed: the open sheet's "This session here" follows.
export function refreshHere() {
  const view = currentMap();
  const fold = view?.slots.sheet.querySelector<HTMLElement>(".sheet-fold-here");
  const part = fold?.closest<HTMLElement>(".sheet")?.dataset.part;
  if (view && fold && part) fillHere(fold, part, !view.scrub, explanationsOn());
}

/**
 * The things a part holds, each its name, its sentence and its key files. An item with no key files is a note (#525): its name in italics,
 * then "· note", so it never reads as a section heading.
 */
export function heldList(project: string, holds: Sheet["holds"]): HTMLElement {
  const list = text("ul", "", "sheet-holds");
  // Safari drops a list's semantics under `list-style: none` and flex; the role brings them back.
  list.setAttribute("role", "list");
  for (const item of holds) {
    const note = !item.files.length;
    const row = text("li", "", note ? "sheet-held sheet-held-note" : "sheet-held");
    const name = text("span", item.name, "sheet-held-name");
    if (note) {
      const head = text("span", "", "sheet-held-head");
      head.append(name, " ", text("span", "· note", "sheet-held-kind"));
      row.append(head);
    } else row.append(name);
    row.append(text("span", item.text, "sheet-held-text"));
    if (!note) {
      const files = text("span", "", "sheet-held-files");
      // A path is a code token: never machine-translated. A file opens in the editor; a folder stays text.
      files.append(...item.files.map((file) => (file.endsWith("/") ? Object.assign(text("code", file), { translate: false }) : pathLink(project, file))));
      row.append(files);
    }
    list.append(row);
  }
  return list;
}

function fillWeek(node: HTMLElement, view: MapView, part: string) {
  const activity = own(view.week?.parts, part);
  node.hidden = !activity?.commits.length;
  if (!activity?.commits.length) return;
  const value = node.querySelector(".sheet-fold-value");
  if (value) value.textContent = counted(activity.commits.length, "commit", "commits");
  const slot = node.querySelector(".week-commits");
  if (slot) patch(slot, [weekList(view.project, activity.commits)]);
}

/** Hooks the sheet into the map's plate clicks and draws, the explanations switch and Esc's `sheet` layer, with what `given` holds. */
export function startMapSheet(given: SheetDeps) {
  deps = given;
  onPlateClick(({ view, part }) => {
    if (open?.part !== part.id) refreshing = null;
    openedZone = null;
    open = { project: view.project, part: part.id };
    given.besideSheet(part.id);
    markMap("interact", view.project);
    logStop("map-action", view.project);
    drawSheet(view);
  });
  onZoneClick(({ view, zone }) => {
    open = null;
    refreshing = null;
    openedZone = { project: view.project, zone: zone.id };
    given.besideSheet(zone.id);
    logStop("map-action", view.project);
    drawSheet(view);
  });
  onDraw((view) => drawSheet(view));
  // Not the person's own action on the map, so it leaves no mark and no log.
  onBuildRead((view, id, take) => {
    const zone = view.doc.zones.some((each) => each.id === id);
    open = zone ? null : { project: view.project, part: id };
    openedZone = zone ? { project: view.project, zone: id } : null;
    given.besideSheet(id);
    drawSheet(view, take);
  });
  onWeek((view) => {
    if (showsNow(view)) drawMapRow(view.state, view.doc.parts, view.week, (part) => `Open ${part.name}’s sheet`, showPart, checkLanded);
    else hideMapRow();
    const node = view.slots.sheet.querySelector<HTMLElement>(".sheet-fold-week");
    if (node && open) fillWeek(node, view, open.part);
  });
  onMapLanded((project) => {
    if (lawDraft?.project === project) void lawDraft.refresh();
  });
  // The explanations switched on or off (#522): the open sheet draws again with or without them.
  onExplanations(() => {
    const view = currentMap();
    if (view && open) drawSheet(view);
  });
  // Another writer has other words and another offer, which the map's state may not show.
  onBriefWriters(() => {
    const view = currentMap();
    if (view && open) drawSheet(view);
  });
  registerLayer("sheet", {
    open: () => freePart() !== null || ((open !== null || openedZone !== null) && currentMap() !== null),
    close: closeSheet,
    holdsFocus: () => holdsFocus(element("map-sheet")),
  });
}
