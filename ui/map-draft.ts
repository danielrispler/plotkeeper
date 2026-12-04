// The Map draft on the map (spec danielrispler/plotkeeper#753, "The drafting run", stories 14-22; ticket #763): while First map drafts,
// the scan's parts are its plates, and each fills in as its writer group lands, "being checked" until its reviewer answers. The panel beside
// them says how far the draft is, offers Retry of a failed group alone, and lists the parts, each opening on its purpose and its tier.
// A part the reviewer flagged was redrafted once already (the redraft round, `map_draft.rs`): one its reviewer then supported says
// "Rewritten after check", with the text before and Undo; one still flagged "Needs review", with why in a line, Edit and Keep this text,
// and the first of them opens by itself. Edit opens its name, caption and purpose to edit in place. Finish stays locked until every
// reviewer answered. The files in no part (the scan placed every loose file, so these came after it) are listed first, each folder on its
// own new part, or off the map when it has no code, which the person may change to a part; Finish's ways out place them as shown first,
// with no Apply (#1092, story 15). The setup box (`map-finish.ts`) shows while the draft runs, its ticks kept across the redraws.
// Finish and Discard are the only ways out (#1092, ticket #1101): Finish opens "Your map is ready", whose Save in my checkout writes
// `system-map.json` into the checkout, uncommitted, asking before it replaces a file there that does not read (#764), and whose Open a draft
// PR pushes the map on a new branch and opens a draft PR for it, writing nothing to the checkout, muted while `gh` cannot open one (#765);
// each carries the ticked setup files. Discard asks first, then returns to the scan.
//
// The server keeps the Map draft (`map_draft.rs`); each answer, and each `map-landed` while it drafts, draws it again here. A screen
// already drawn is patched, plates and panel alike, so a field being typed in keeps its words and its focus while another group lands;
// the fields not being typed in say the Map draft's text again. A skeleton with zones (spec #855) has a card a zone, before its parts' cards,
// and its zones' frames on the canvas, each saying where the zone group stands; a frame is patched by its zone's id, as a plate is by its part's.

import { availability, confirmed, hint, isUnavailable, patch, pressable, text } from "./dom.js";
import { finishAsk, setupBox } from "./map-finish.js";
import { type Bar, type Phase, progressRun, stepsRun } from "./map-progress.js";
import { draftProgress, draftStep, type DraftStage, type LooseArea, looseAreas, type MapDoc, own, parseMap, partStage, type Tier, type Zone, zoneOf } from "./map-model.js";
import { plateCanvas } from "./map-scan.js";
import { estimateLine, spentLine } from "./run-cost.js";
import { counts, duration } from "./times.js";
import type { MapDraft, MapSetupTicked, MapState } from "./types.js";

type Doc = Extract<MapDoc, { ok: true }>;
type Part = Doc["parts"][number];
/** A part's field the person edits in the Map draft; a zone's are its name, caption and purpose. */
export type DraftField = "name" | "caption" | "purpose" | "tier";
// What a card's text fields say: a part's or a zone's.
type Texts = Pick<Part, "id" | "name" | "caption" | "purpose">;
/**
 * What the Map draft's presses do: `edit` keeps one field of a part or a zone (by its id) in the Map draft, `retry` runs a failed group again, `undo` sets a
 * part's redraft aside, `keep` settles a part's or a zone's flag as it is, `accept` writes the map into the checkout and `openPr` opens a draft PR with it, each
 * first placing the rows of files in no part as given and carrying the setup boxes ticked, `discard` throws the Map draft away; `note` is why the last of them did
 * not go through, or null, and `opening` says a draft PR is being opened.
 */
export type DraftActs = {
  edit: (part: string, field: DraftField, value: string) => void;
  retry: (group: number) => void;
  undo: (part: string) => void;
  keep: (part: string) => void;
  accept: (rows: DraftPlace[], setup: MapSetupTicked) => void;
  openPr: (rows: DraftPlace[], setup: MapSetupTicked) => void;
  discard: () => void;
  note: string | null;
  opening: boolean;
};

/** A row of files in no part as placed (`map_draft_place`): into the part `part`, into a new part (`new`), or off the map. */
export type DraftPlace = { files: string[]; part: string | null; new: boolean };

/** The words of Open a draft PR while it is on its way: the fetch, the push and `gh` take some seconds. */
export const openingWords = "Opening the draft PR…";

const tiers: [Tier, string][] = [["core", "Core"], ["interface", "Interface"], ["black-box", "Black box"]];
// A part being written: its fields wait for its text, as a zone's do while it waits for its parts.
const writing = (stage: DraftStage) => stage === "waiting" || stage === "writing" || stage === "redrafting";
// "a, b and c".
const listed = (items: string[]) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`);

function stageWords(stage: DraftStage, draft: MapDraft, id: string): string {
  const words: Record<DraftStage, string> = {
    waiting: "Waits for its parts",
    writing: "Being written…",
    redrafting: "Being redrafted…",
    checking: "Being checked",
    checked: "Checked",
    flagged: draft.settled.includes(id) ? "Reviewed by you" : `Flagged: ${own(draft.verdicts, id)?.verdict ?? "flagged"}`,
    "writer-failed": "Writing failed",
    "reviewer-failed": "Checking failed",
  };
  return words[stage];
}

// The id of a part's or a zone's field, which its plate's or frame's press focuses.
const fieldId = (id: string, field: DraftField) => `map-drafting-${id}-${field}`;

// A part's plate: its name and caption once written (its folder before), and where it stands; its press goes to its card in the panel.
function plateOf(part: Part, draft: MapDraft): HTMLElement {
  const stage = partStage(draft, part.id);
  const plate = text("div", "", `plate draft ${stage}`);
  plate.dataset.id = part.id;
  plate.dataset.key = `draft plate ${part.id}`;
  const open = pressable(text("button", "", "btn plate-open"), null, () => toCard(part.id));
  open.dataset.key = `draft plate open ${part.id}`;
  const caption = stage === "writing" ? (part.paths.join(", ") || part.caption) : part.caption;
  const state = stageWords(stage, draft, part.id);
  open.append(text("span", part.name, "plate-name"), text("span", caption, "plate-caption"), text("span", state, "plate-state"));
  hint(open, `${part.name}: ${state}\nEdit it in the panel`);
  plate.append(open);
  return plate;
}

// Opens the part or zone `id` in the panel, brings it into view and puts the focus on its header.
function toCard(id: string) {
  open(id, true);
  const head = document.querySelector<HTMLElement>(`.map-drafting-part[data-id="${CSS.escape(id)}"] > details > summary`);
  head?.scrollIntoView({ block: "nearest" });
  head?.focus({ preventScroll: true });
}

// A zone's frame header on the draft's canvas (spec #855): its name and where it stands, as a plate says; its press goes to its card.
function frameHead(zone: Zone, draft: MapDraft): HTMLElement {
  const stage = partStage(draft, zone.id);
  const head = text("div", "", `zone-head ${stage}`);
  const open = pressable(text("button", "", "btn plate-open"), null, () => toCard(zone.id));
  open.dataset.key = `draft frame open ${zone.id}`;
  const state = stageWords(stage, draft, zone.id);
  open.append(text("span", zone.name, "plate-name"), text("span", state, "plate-state"));
  hint(open, `${zone.name}: ${state}\nEdit it in the panel`);
  head.append(open);
  return head;
}

// The parts and zones open in the panel, by project; a press on a header opens it, a second closes it, and a plate's press opens it. The
// part or zone whose fields are open to edit, by project. The projects whose first part needing review was opened already.
const opened = new Map<string, Set<string>>();
// The id under which `opened` remembers that what the writers left out is open; no part or zone has it, since ids have no spaces.
const leftOut = "left out";
const editing = new Map<string, string>();
const firstOpened = new Set<string>();
let last: { body: HTMLElement; state: MapState; draft: MapDraft; acts: DraftActs; files: Record<string, number> } | null = null;
// The latest draw's draft and presses: the panel is patched, which keeps the first draw's listeners, so each press reads them here.
const draftNow = (draft: MapDraft) => last?.draft ?? draft;
const actsNow = (acts: DraftActs) => last?.acts ?? acts;
// Draws the Map draft last drawn again, as it stands.
const redraw = () => {
  if (last) drawDraft(last.body, last.state, last.draft, last.acts, last.files);
};
const open = (id: string, on: boolean) => {
  if (!last) return;
  const key = `draft ${last.state.project}`;
  const set = opened.get(key) ?? new Set<string>();
  opened.set(key, set);
  if (on) set.add(id);
  else set.delete(id);
  redraw();
};

// The draft's one bar (#1097), by the draft's key: what its model saw and the fill it showed, kept across draws until Discard or Ready. `retry`
// says whether a failed group has Retry (`progressRun`).
const bars = new Map<string, ReturnType<typeof progressRun>>();
export function barOf(key: string, retry = true) {
  const bar = bars.get(key) ?? progressRun(retry);
  bars.set(key, bar);
  return bar;
}
/** Forgets a draft's bar, so the next run under the key fills from empty. */
export const forgetBar = (key: string) => bars.delete(key);
// The half-second tick that moves the bar between draws: one at most, running while a step runs and the Map draft is on the page.
let tick: ReturnType<typeof setInterval> | null = null;
const phases: Phase[] = ["Writing", "Checking", "Fixing flags", "Ready"];

function stopBar() {
  if (tick !== null) clearInterval(tick);
  tick = null;
}

// The bar's fill, its phase line and the time left, as `bar` says them.
export function paintMeter(meter: Element, bar: Bar) {
  meter.querySelector(".map-drafting-bar")?.setAttribute("value", (bar.fill * 100).toFixed(1));
  const at = phases.indexOf(bar.phase);
  meter.querySelectorAll("li").forEach((step, i) => {
    step.className = i < at ? "done" : i === at ? "now" : "";
    if (i === at) step.setAttribute("aria-current", "step");
    else step.removeAttribute("aria-current");
  });
  const left = meter.querySelector(".map-drafting-time");
  if (left && left.textContent !== bar.said) left.textContent = bar.said;
}

// The bar under the panel's head: the draft's progress, the phase it is in and the time left. Its words are not announced as they change,
// each few seconds; the status line above says the draft's progress.
export function meterOf(bar: Bar): HTMLElement {
  const meter = text("div", "", "map-drafting-meter");
  meter.dataset.key = "draft meter";
  const track = text("progress", "", "map-drafting-bar");
  track.setAttribute("max", "100");
  track.setAttribute("aria-label", "Map draft progress");
  const row = text("div", "", "map-drafting-meter-row");
  const steps = text("ol", "", "map-drafting-phases");
  steps.setAttribute("aria-label", "Phase");
  steps.append(...phases.map((phase) => text("li", phase)));
  row.append(steps, text("span", "", "map-drafting-time"));
  meter.append(track, row);
  paintMeter(meter, bar);
  return meter;
}

// Each tick moves the drawn bar with the Map draft last drawn; once the draft has left the page, or no step runs, the tick stops.
function moveBar() {
  const meter = last?.body.querySelector(".map-drafting-meter");
  if (!last || !meter?.isConnected) return stopBar();
  const bar = barOf(`draft ${last.state.project}`)(last.draft.groups, last.files, Date.now());
  paintMeter(meter, bar);
  if (!bar.running) stopBar();
}

// A labelled field of a part's or a zone's editor, saying the Map draft's text, kept in the Map draft once committed. Its label is for readers
// of the screen; the field's place says what it is.
function fieldOf(part: Texts, field: Exclude<DraftField, "tier">, words: string, readOnly: boolean, acts: DraftActs): HTMLElement {
  const label = text("label", words, "visually-hidden");
  const input = field === "purpose" ? text("textarea", part.purpose) : text("input", "");
  input.id = fieldId(part.id, field);
  input.name = field;
  input.className = `field ghost map-drafting-in ${field}`;
  input.setAttribute("autocomplete", "off");
  if (input instanceof HTMLInputElement) input.setAttribute("value", part[field]);
  // The writer's words are not checked for spelling as the person's own are.
  input.spellcheck = false;
  input.readOnly = readOnly;
  label.htmlFor = input.id;
  input.addEventListener("change", () => actsNow(acts).edit(part.id, field, input.value));
  const row = text("div", "", "map-drafting-field");
  row.append(label, input);
  return row;
}

// Whether the panel asks the person about `id`: its flag stands after the redraft round, and they have not kept it or edited its purpose.
const needsReview = (draft: MapDraft, id: string) => partStage(draft, id) === "flagged" && !draft.settled.includes(id);

// A box in an open part: what the person may do about its purpose.
function boxOf(kind: "review" | "rewritten", label: string, why: string, clamp: boolean, ...rest: Node[]): HTMLElement {
  const box = text("div", "", `map-drafting-box ${kind}`);
  box.setAttribute("role", "group");
  box.setAttribute("aria-label", label);
  const line = text("p", "", `map-drafting-why${clamp ? " clamp" : ""}`);
  line.append(text("strong", "Why: "), why);
  box.append(line, ...rest);
  return box;
}

// A redraft its reviewer supported: why it was flagged, the text before struck through, and Undo.
function rewrittenOf(part: Texts, rewritten: MapDraft["rewritten"][string], acts: DraftActs): HTMLElement {
  const before = text("p", "", "map-drafting-before");
  before.append(text("strong", "Before: "), text("s", rewritten.before));
  const undo = pressable(text("button", "Undo", "btn small"), null, () => actsNow(acts).undo(part.id));
  undo.dataset.key = `draft undo ${part.id}`;
  undo.setAttribute("aria-label", `Undo the rewrite of ${part.name}`);
  hint(undo, "Put the text from before back, with its flag");
  return boxOf("rewritten", `How ${part.name} was rewritten`, rewritten.summary ?? rewritten.why, !rewritten.summary, before, undo);
}

// What an open part or zone holds: its purpose, with Edit, or its fields while they are open to edit; for a part, its tier; and the box
// for a flag that needs review (Edit and Keep this text, saying when the flagged text is a rewrite) or a redraft its reviewer supported (the text before, and Undo).
function bodyOf(part: Texts & { tier?: Tier }, stage: DraftStage, draft: MapDraft, acts: DraftActs, key: string, zone: boolean): HTMLElement {
  const body = text("div", "", "map-drafting-body");
  const wait = writing(stage);
  const review = needsReview(draft, part.id);
  // Its fields open in it: it stays open, whether or not its header's toggle was told yet.
  const edit = (on: boolean) => () => {
    if (on) {
      editing.set(key, part.id);
      opened.get(key)?.add(part.id);
    } else editing.delete(key);
    redraw();
    if (on) document.getElementById(fieldId(part.id, "purpose"))?.focus();
  };
  if (editing.get(key) === part.id) {
    const done = pressable(text("button", "Done", "btn small"), null, edit(false));
    done.dataset.key = `draft done ${part.id}`;
    hint(done, "Close the fields: each edit is kept as you leave its field");
    body.append(fieldOf(part, "name", "Name", wait, acts), fieldOf(part, "caption", "Caption", wait, acts), fieldOf(part, "purpose", "Purpose", wait, acts), done);
  } else {
    const purpose = text("p", "", "map-drafting-purpose");
    purpose.append(text("span", part.purpose));
    if (!review && !wait) {
      const open = pressable(text("button", "Edit", "link map-drafting-edit"), null, edit(true));
      open.dataset.key = `draft edit ${part.id}`;
      open.setAttribute("aria-label", `Edit ${part.name}`);
      hint(open, `Edit ${part.name}'s name, caption and purpose`);
      purpose.append(" ", open);
    }
    body.append(purpose);
  }
  const item = own(draft.verdicts, part.id);
  if (review && item && editing.get(key) !== part.id) {
    const fix = pressable(text("button", "Edit", "btn small primary"), null, edit(true));
    fix.dataset.key = `draft fix ${part.id}`;
    fix.setAttribute("aria-label", `Edit ${part.name}`);
    hint(fix, "Write the purpose yourself: your words settle the flag, with no new check");
    const keep = pressable(text("button", "Keep this text", "btn small quiet"), null, () => actsNow(acts).keep(part.id));
    keep.dataset.key = `draft keep ${part.id}`;
    hint(keep, "Keep the purpose shown above, flag and all: the panel stops asking about it");
    const row = text("div", "", "map-drafting-choices");
    row.append(fix, keep);
    // A flag that stands on a redraft: the text shown is the rewrite, so Keep keeps the new text, not the first one.
    const rewrite = draft.groups.some((group) => group.redraft && !group.undone && group.state === "done" && group.parts.includes(part.id));
    const again = rewrite ? [text("p", "This is the rewritten text: the reviewer flagged the first one, then this.", "map-drafting-again")] : [];
    body.append(boxOf("review", `${part.name} needs review`, item.summary ?? item.why, !item.summary, ...again, row));
  }
  const rewritten = own(draft.rewritten, part.id);
  if (rewritten && editing.get(key) !== part.id) body.append(rewrittenOf(part, rewritten, acts));
  if (!zone) body.append(tiersOf(part, acts));
  return body;
}

// A part's tier picker: Core, Interface or Black box.
function tiersOf(part: Texts & { tier?: Tier }, acts: DraftActs): HTMLElement {
  const pick = text("div", "", "map-drafting-tiers");
  pick.setAttribute("role", "group");
  pick.setAttribute("aria-label", "Tier");
  pick.id = fieldId(part.id, "tier");
  for (const [tier, words] of tiers) {
    const choice = pressable(text("button", words, "btn small"), null, () => actsNow(acts).edit(part.id, "tier", tier));
    choice.setAttribute("aria-pressed", String(tier === part.tier));
    choice.dataset.tier = tier;
    hint(choice, tier === "core" ? "Core parts tell you when they change" : `Mark ${part.name} as ${words.toLowerCase()}`);
    pick.append(choice);
  }
  return pick;
}

// Each failed group: what failed, for which parts (or, for the zone group, which zones), why, and Retry of that group alone.
export function failedOf(draft: MapDraft, doc: Doc, acts: DraftActs): HTMLElement[] {
  const nameOf = (id: string) => [...doc.parts, ...doc.zones].find((each) => each.id === id)?.name ?? id;
  return draft.groups.flatMap((group, at) => {
    // A redraft that failed is set aside: the part's text stands as it was, with nothing to retry.
    if (group.undone || (group.state !== "writer-failed" && group.state !== "reviewer-failed")) return [];
    const row = text("div", "", "map-drafting-failed");
    row.dataset.key = `draft failed ${at}`;
    const what = group.state === "writer-failed" ? "Writing" : "Checking";
    const zones = group.zones.length ? `the ${group.zones.length === 1 ? "zone" : "zones"} ${listed(group.zones.map(nameOf))}` : null;
    const line = text("p", `${what} ${zones ?? listed(group.parts.map(nameOf))} failed: ${group.why ?? "no reason was given"}`, "map-scan-why");
    const retry = pressable(text("button", "Retry", "btn small"), null, () => actsNow(acts).retry(at));
    retry.dataset.key = `draft retry ${at}`;
    const again = group.state === "writer-failed" ? "Run the zones' writer again; the parts stay as they are" : "Check the zones again; their text stays as it is";
    hint(retry, zones ? again : "Run this group again; the other parts stay as they are");
    row.append(line, retry);
    const costs = estimateLine(group.estimate);
    if (costs) row.append(costs);
    return [row];
  });
}

// A section of the panel: a head with its title and count, then its content.
function sectionOf(title: string, count: string, ...content: Node[]): HTMLElement {
  const section = text("section", "", "pr-section");
  const head = text("div", "", "pr-section-head");
  head.append(text("h3", title, "pr-section-title"), text("span", count, "pr-count"));
  section.append(head, ...content);
  return section;
}

// When each Map draft's step line last changed, by the draft's key: a running step counts up from then. The page sees the change when it
// draws, so after a reload a step counts from the reload.
const stepSince = new Map<string, [string, number]>();

// The step line: what runs now and for how long ("Now: a reviewer is checking 4 parts against the code · 23s"), else what Write waits for.
function stepOf(draft: MapDraft, doc: Doc, key: string, now: number): HTMLElement | null {
  const words = draftStep(draft, Object.fromEntries(doc.parts.map((part) => [part.id, part.name])));
  if (words === null) return null;
  const before = stepSince.get(key);
  const since = before?.[0] === words ? before[1] : now;
  stepSince.set(key, [words, since]);
  const line = text("span", words, "map-drafting-step");
  line.dataset.key = "draft step";
  if (!words.startsWith("Now:")) return line;
  // The time ticks each second: kept out of the status line's announcements, which say the step once when it changes.
  const time = text("span", "");
  time.setAttribute("aria-hidden", "true");
  line.append(counts(time, (at) => ` · ${duration(at - since)}`, `${key} step`));
  return line;
}

// The panel's head, as the PR panel's: the folder's name, the status line, and the draft's one bar, its estimate from `files`, the scan's
// file count per part.
export function headOf(draft: MapDraft, doc: Doc, key: string, now: number, files: Record<string, number> = {}): HTMLElement[] {
  const folder = draft.path.slice(0, draft.path.lastIndexOf("/")) || draft.path;
  const head = text("div", "", "pr-head");
  const status = text("p", "", "pr-meta");
  status.setAttribute("role", "status");
  status.dataset.key = "draft status";
  const progress = text("span", draftProgress(draft, doc.parts.map((part) => part.id)), "map-drafting-progress");
  progress.dataset.key = "draft progress";
  status.append(progress);
  const step = stepOf(draft, doc, key, now);
  if (step) status.append(step);
  // What its runs took together, once the draft is ready (#1056).
  const took = draft.ready ? spentLine(draft.cost, "map-drafting-cost", "span") : null;
  if (took) status.append(took);
  const title = text("h2", folder.slice(folder.lastIndexOf("/") + 1) || folder, "pr-title");
  title.setAttribute("translate", "no");
  head.append(text("p", "Map draft", "pr-eyebrow"), title, status);
  const bar = barOf(key)(draft.groups, files, now);
  // A ready draft's bar starts afresh, as a new draft after it would.
  if (bar.phase === "Ready") bars.delete(key);
  return [head, meterOf(bar)];
}

// A part's or a zone's header: its name, or its folder while it is written, with "● Needs review" or "Rewritten after check"; then its caption,
// or where it stands while it is written, checked or failed.
function headerOf(part: Texts, caption: string, where: string | null, stage: DraftStage, draft: MapDraft): HTMLElement {
  const head = text("summary", "", "map-drafting-head");
  const line = text("span", "", "map-drafting-line");
  const title = where ? text("code", where, "map-drafting-name") : text("span", part.name, "map-drafting-name");
  title.setAttribute("translate", "no");
  line.append(title);
  if (needsReview(draft, part.id)) {
    const dot = text("span", "", "map-drafting-dot");
    dot.append(text("span", "●", "map-drafting-dot-mark"), text("span", "Needs review", "map-drafting-dot-words"));
    line.append(dot);
  } else if (own(draft.rewritten, part.id)) line.append(text("span", "Rewritten after check", "map-drafting-tag"));
  const working = writing(stage) || stage === "checking" || stage === "writer-failed" || stage === "reviewer-failed";
  const words = stageWords(stage, draft, part.id);
  head.append(line, text("span", working ? words : caption, "map-drafting-caption"), text("span", words, "visually-hidden map-drafting-state"));
  // A flag's why is cut to a line when the reviewer gave no summary: the hint holds it whole.
  const item = own(draft.verdicts, part.id);
  const rewritten = own(draft.rewritten, part.id);
  const cut = needsReview(draft, part.id) && item && !item.summary ? item.why : rewritten && !rewritten.summary ? rewritten.why : null;
  const why = cut ? `\n${cut}` : "";
  hint(head, `${part.name}: ${words}${why}\nOpen or close its purpose`);
  return head;
}

// The Parts list: each zone comes in its first part's place, its parts after it, as the canvas puts a frame before its plates. Each opens and
// closes from its header: its name and its caption, or its folder and where it stands while it is written, checked or failed; a dot and
// "Needs review" when its flag stands, or "Rewritten after check". The first part needing review opens by itself, once.
function partsOf(draft: MapDraft, doc: Doc, acts: DraftActs, key: string): HTMLElement {
  const of = zoneOf(doc);
  const shown = new Set<string>();
  const at = opened.get(key) ?? new Set<string>();
  opened.set(key, at);
  const first = [...doc.zones, ...doc.parts].find((each) => needsReview(draft, each.id));
  if (first && !firstOpened.has(key)) {
    firstOpened.add(key);
    at.add(first.id);
  }
  const item = (part: Texts & { tier?: Tier }, caption: string, where: string | null, zone: boolean) => {
    const stage = partStage(draft, part.id);
    const each = text("li", "", `map-drafting-part${zone ? " map-drafting-zone" : ""}`);
    each.dataset.id = part.id;
    each.dataset.key = `draft ${zone ? "zone" : "part"} ${part.id}`;
    const details = text("details", "", "map-drafting-item");
    details.dataset.key = `draft item ${part.id}`;
    details.open = at.has(part.id);
    details.addEventListener("toggle", () => (details.open ? at.add(part.id) : at.delete(part.id)));
    details.append(headerOf(part, caption, where, stage, draft), bodyOf(part, stage, draft, acts, key, zone));
    each.append(details);
    return each;
  };
  const partItem = (part: Part) => {
    const stage = partStage(draft, part.id);
    const where = stage === "waiting" || stage === "writing" ? part.paths.join(", ") || part.id : null;
    return item(part, part.caption, where, false);
  };
  const items = doc.parts.flatMap((part) => {
    const zone = doc.zones.find((each) => each.id === of[part.id]);
    if (!zone) return [partItem(part)];
    if (shown.has(zone.id)) return [];
    shown.add(zone.id);
    const inside = doc.parts.filter((each) => of[each.id] === zone.id);
    return [item(zone, `A zone of ${listed(inside.map((each) => each.name))}`, null, true), ...inside.map(partItem)];
  });
  const list = text("ul", "", "pr-list map-drafting-list");
  list.append(...items);
  const all = [...doc.zones, ...doc.parts];
  const review = all.filter((each) => needsReview(draft, each.id)).length;
  const rewritten = doc.parts.filter((part) => own(draft.rewritten, part.id)).length;
  const done = doc.parts.filter((part) => ["checked", "flagged"].includes(partStage(draft, part.id))).length;
  const count = [rewritten ? `${rewritten} rewritten` : "", review ? `${review} to review` : ""].filter(Boolean).join(" · ");
  return sectionOf("Parts", count || `${done} / ${doc.parts.length}`, list);
}

// The panel, as the PR panel is: its head, the files in no part, what needs the person, the setup box, the parts, what the writers left out,
// then Finish and Discard.
function panelOf(draft: MapDraft, doc: Doc, acts: DraftActs, project: string, now: number, files: Record<string, number>): HTMLElement {
  const key = `draft ${project}`;
  const panel = text("aside", "", "map-scan-panel map-drafting-panel");
  panel.setAttribute("aria-label", "Map draft");
  panel.append(...headOf(draft, doc, key, now, files));
  const failed = failedOf(draft, doc, acts);
  // What Finish places first comes first, under the head, so a long panel never hides it below the fold.
  const loose = looseOf(draft, doc, key);
  if (loose) panel.append(loose);
  if (failed.length) panel.append(sectionOf("Needs you", String(failed.length), ...failed));
  // The setup box, to settle while the draft runs (#1092, story 23); Finish's dialog shows the same ticks.
  const setup = setupBox(project, redraw, "draft");
  setup.classList.add("pr-section");
  panel.append(setup, partsOf(draft, doc, acts, key));
  // What the writers left out, folded under a line saying how much: it is for reading, not acting on, and can run long. It stays as the
  // person left it across redraws, as a part does.
  if (draft.not_written.length) {
    const at = opened.get(key) ?? new Set<string>();
    opened.set(key, at);
    const left = text("details", "", "map-drafting-left");
    left.dataset.key = "draft left out";
    left.open = at.has(leftOut);
    left.addEventListener("toggle", () => (left.open ? at.add(leftOut) : at.delete(leftOut)));
    const head = text("summary", "", "map-drafting-head");
    head.append(text("span", `Left out rather than guessed · ${draft.not_written.length}`, "map-drafting-line"));
    hint(head, "What the writers did not write because they could not ground it in the code they read");
    const list = text("ul", "", "map-drafting-cites");
    list.append(...draft.not_written.map((item) => text("li", `${item.what}: ${item.why}`)));
    left.append(head, list);
    panel.append(left);
  }
  panel.append(actionsOf(draft, doc.zones.length > 0, acts, project));
  return panel;
}

// Where each row of files in no part goes, by the draft's key and the row's folder: a part's id, "new" for a new part or "off" for off the
// map. Kept across redraws, so a pick stays while a group lands.
const placing = new Map<string, Map<string, string>>();
// The files in no part the latest draw showed, by the draft's key: a press reads them, since `patch` keeps the first draw's listener.
const shownLoose = new Map<string, string[]>();

// The rows of files in no part as the screen shows them: each folder on the person's pick, else a new part when it has code, off the map
// when not.
function looseRows(loose: string[], key: string): (LooseArea & { choice: string })[] {
  const picked = placing.get(key) ?? new Map<string, string>();
  placing.set(key, picked);
  return looseAreas(loose).map((area) => ({ ...area, choice: picked.get(area.folder) ?? (area.code ? "new" : "off") }));
}

// The placements Finish's ways out send first, from the rows as the latest draw showed them.
const placesOf = (key: string): DraftPlace[] =>
  looseRows(shownLoose.get(key) ?? [], key).map((row) => ({ files: row.files, part: row.choice === "new" || row.choice === "off" ? null : row.choice, new: row.choice === "new" }));

// The files no part owns, which the check refuses a map for: a row a top-level folder (the root's own files one row, as the scan's Adjust
// drawer has them), each with a picker of New part, the draft's parts and Not on the map. The words say the files stay in the repository
// either way.
function looseOf(draft: MapDraft, doc: Doc, key: string): HTMLElement | null {
  shownLoose.set(key, draft.loose);
  const n = draft.loose.length;
  if (!n) return null;
  const shown = looseRows(draft.loose, key);
  const picked = placing.get(key) ?? new Map<string, string>();
  const rows = shown.map((area, i) => {
    const row = text("div", "", "map-scan-row");
    row.dataset.key = `draft place ${area.folder}`;
    const what = text("div", "", "map-scan-what");
    const name = text("code", area.label, "map-scan-name");
    name.setAttribute("translate", "no");
    const count = `${area.files.length} ${area.files.length === 1 ? "file" : "files"}${area.code ? "" : " · no code"}`;
    what.append(name, text("span", count, "map-scan-count"));
    const pick = text("select", "", "field map-scan-pick");
    pick.id = `map-drafting-place-${i}`;
    pick.name = "place";
    const option = (words: string, value: string) => Object.assign(text("option", words), { value, defaultSelected: value === area.choice });
    pick.append(option("New part", "new"), ...doc.parts.map((part) => option(part.name, part.id)), option("Not on the map", "off"));
    pick.addEventListener("change", () => picked.set(area.folder, pick.value));
    const label = text("label", `Where ${area.label} go`, "visually-hidden");
    label.htmlFor = pick.id;
    row.append(what, label, pick);
    return row;
  });
  const why = text("p", "These files came after the scan. They stay in your repo either way; each goes where it shows when you accept the map, and you can change it later in system-map.json.", "pr-quiet");
  const section = sectionOf("Not in any part", `${n} ${n === 1 ? "file" : "files"}`, why, ...rows);
  section.dataset.key = "draft loose";
  return section;
}

// The Map draft's two ways out (#1092, story 25): Finish, locked until every reviewer answered and while a draft PR is being opened, opens
// "Your map is ready" (`map-finish.ts`); then Discard. `zoned` says the skeleton has zones, whose purposes a reviewer checks too.
function actionsOf(draft: MapDraft, zoned: boolean, acts: DraftActs, project: string): HTMLElement {
  const key = `draft ${project}`;
  const actions = text("div", "", "map-drafting-actions");
  actions.dataset.key = "draft actions";
  actions.setAttribute("role", "group");
  actions.setAttribute("aria-label", "Finish or discard the Map draft");
  actions.setAttribute("aria-busy", String(acts.opening));
  // The files in no part hold nothing back: Finish's ways out place them as shown first.
  const checked = draft.groups.every((group) => group.undone || group.state === "done");
  const unlocks = `Finish unlocks once a reviewer has checked every part${zoned ? " and zone" : ""}`;
  const locked = draft.ready || checked ? (acts.opening ? "A draft PR is being opened" : null) : unlocks;
  const finish = pressable(text("button", acts.opening ? openingWords : "Finish", "btn primary map-drafting-finish"), null, () => {
    if (isUnavailable(finish)) return;
    const [now, press] = [draftNow(draft), actsNow(acts)];
    finishAsk({ project, prMuted: now.pr_muted, path: now.path, save: (setup) => press.accept(placesOf(key), setup), pr: (setup) => press.openPr(placesOf(key), setup) });
  });
  finish.dataset.key = "draft finish";
  availability(finish, "Put the map in your repository: as a draft PR, or saved in your checkout", locked);
  const discard = pressable(text("button", "Discard", "btn"), null, async () => {
    const lost = "The Map draft's names, captions and purposes and your edits are thrown away, and its runs stop. The scan stays, to draw again.";
    if (!(await confirmed({ heading: "Discard the Map draft?", lost, verb: "Discard draft" }))) return;
    // Its bar stops, and a draft started after it fills from empty.
    stopBar();
    bars.delete(key);
    actsNow(acts).discard();
  });
  discard.dataset.key = "draft discard";
  hint(discard, "Throw the Map draft away and return to the scan");
  actions.append(finish, discard);
  // Why the last press did not go through, beside the buttons pressed, until the next press answers.
  if (acts.note) {
    const note = text("p", `That did not go through: ${acts.note}`, "map-scan-why map-drafting-note");
    note.id = "map-drafting-note";
    note.dataset.key = "draft note";
    note.setAttribute("role", "status");
    finish.setAttribute("aria-describedby", note.id);
    actions.append(note);
  }
  return actions;
}

/** Asks before Save in my checkout replaces the checkout's `system-map.json`, which does not read for `problem` (#764, story 25); true on a yes. */
export const replaceAsked = (problem: string) =>
  confirmed({
    heading: "Replace system-map.json?",
    lost: `The system-map.json in your checkout does not read: ${problem}. Writing the map replaces it, and what it holds now is lost unless git has it.`,
    verb: "Replace it",
  });

// The Map draft's text in each field not being typed in, as a patch leaves a field the person changed with its own words.
function sayDraft(screen: Element) {
  for (const field of screen.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(".map-drafting-part :is(input, textarea)")) {
    if (field !== document.activeElement) field.value = field.defaultValue;
  }
}

/**
 * Draws `draft`, `state`'s project's Map draft, into `body`; a draft whose map does not read draws nothing and says false. A screen already
 * drawn for the project is patched, its plates and its panel, so their nodes, the panel's scroll and the focus stay.
 */
export function drawDraft(body: HTMLElement, state: MapState, draft: MapDraft, acts: DraftActs, files: Record<string, number>): boolean {
  const doc = parseMap(draft.map);
  if (!doc.ok) return false;
  const key = `draft ${state.project}`;
  // What places the plates and frames: the parts and the zone each is in.
  const of = zoneOf(doc);
  const parts = doc.parts.map((part) => (of[part.id] ? `${part.id}@${of[part.id]}` : part.id)).join(" ");
  const canvas = plateCanvas(doc, (part) => plateOf(part, draft), (zone) => frameHead(zone, draft));
  canvas.dataset.parts = parts;
  last = { body, state, draft, acts, files };
  const panel = panelOf(draft, doc, acts, state.project, Date.now(), files);
  const drawn = body.firstElementChild;
  if (drawn instanceof HTMLElement && drawn.classList.contains("map-drafting") && drawn.dataset.key === key && body.childElementCount === 1) {
    const kept = drawn.querySelector<HTMLElement>(".map-scan-canvas");
    const [world, next] = [kept?.querySelector(".map-world"), canvas.querySelector(".map-world")];
    // The same parts in the same zones are placed where they were: their plates and frames are patched, and the camera's fit stays.
    if (kept?.dataset.parts === parts && world && next) patch(world, [...next.childNodes]);
    else kept?.replaceWith(canvas);
    const side = drawn.querySelector(".map-drafting-panel");
    if (side) patch(side, [...panel.childNodes]);
  } else {
    const screen = text("div", "", "map-scan map-drafting");
    screen.dataset.key = key;
    screen.append(canvas, panel);
    body.replaceChildren(screen);
  }
  sayDraft(body);
  // The bar moves between draws while a step runs; a redraw never starts a second tick.
  if (stepsRun(draft.groups)) tick ??= setInterval(moveBar, 500);
  else stopBar();
  return true;
}
