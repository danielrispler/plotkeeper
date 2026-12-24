// The Map draft on the map (spec danielrispler/plotkeeper#753, "The drafting run", stories 14-22; ticket #763): while First map drafts,
// the scan's parts are its plates, and each fills in as its writer group lands, "being checked" until its reviewer answers. The panel beside
// them says how far the draft is, offers Retry of a failed group alone, and lists the parts, each opening on its purpose and its tier.
// A part the reviewer flagged was redrafted once already (the redraft round, `map_draft.rs`): one its reviewer then supported says
// "Rewritten after check", with the text before and Undo; one still flagged "Needs review", with why in a line, Edit and Keep this text,
// and the first of them opens by itself. Edit opens its name, caption and purpose to edit in place.
//
// The server keeps the Map draft (`map_draft.rs`); each answer, and each `map-landed` while it drafts, draws it again here. A screen
// already drawn is patched, plates and panel alike, so a field being typed in keeps its words and its focus while another group lands;
// the fields not being typed in say the Map draft's text again. A skeleton with zones (spec #855) has a card a zone, before its parts' cards,
// and its zones' frames on the canvas, each saying where the zone group stands; a frame is patched by its zone's id, as a plate is by its part's.

import { drawWeekHead, paintScanWeek, readWeek, scanWeekLine, weekList } from "./map-week.js";
import { availability, closeButton, confirmed, element, held, hint, isUnavailable, patch, pressable, text } from "./dom.js";
import { type Bar, type Phase, progressRun, stepsRun } from "./map-progress.js";
import { described, draftProgress, draftWords, resumeWords, stripWords, talksTo, type DraftStage, type DraftState, type MapDoc, own, parseMap, partStage, type Tier, type Zone, zoneOf } from "./map-model.js";
import { plateCanvas, showWorld } from "./map-scan.js";
import { firstSurface, type MapSurface, showSurface } from "./map-surface.js";
import { costHover, estimateLine, spentLine } from "./run-cost.js";
import type { MapDraft, MapState, MapWeek } from "./types.js";

type Doc = Extract<MapDoc, { ok: true }>;
type Part = Doc["parts"][number];
/** A part's field the person edits in the Map draft; a zone's are its name, caption and purpose. */
export type DraftField = "name" | "caption" | "purpose" | "tier";
// What a card's text fields say: a part's or a zone's.
type Texts = Part | Zone;
/**
 * What the Map draft's presses do: `edit` keeps one field of a part or a zone (by its id) in the Map draft, `retry` runs a failed group again, `undo` sets a
 * part's redraft aside, `keep` settles a part's or a zone's flag as it is, and `stop` keeps the written parts.
 */
export type DraftActs = {
  reveal: (id: string) => void;
  edit: (part: Part | Zone, field: DraftField, value: string, before: string) => void;
  retry: (group: number) => void;
  retrySave: () => void;
  saving: boolean;
  undo: (part: string) => void;
  keep: (part: string) => void;
  stop: () => void;
  stopping: boolean;
  note: string | null;
};

/** The words of Open a draft PR while it is on its way: the fetch, the push and `gh` take some seconds. */
export const openingWords = "Opening the draft PR…";

const tiers: [Tier, string][] = [["core", "Core"], ["interface", "Interface"], ["black-box", "Black box"]];
// A part being written: its fields wait for its text, as a zone's do while it waits for its parts.
const writing = (stage: DraftStage) => stage === "waiting" || stage === "writing" || stage === "redrafting";
// The states of a text no reviewer has settled: their words take the caption's size, so they show wherever a caption does.
const unsettled: Said[0][] = ["checking", "redrafting", "rechecking", "unchecked"];
// "a, b and c".
const listed = (items: string[]) => (items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`);

// Map state and draft answers can arrive separately. Only a matching run can hold this step.
type ShownDraft = MapDraft & { pause?: string; held?: Set<string> };

function shownDraft(draft: MapDraft, { runs }: MapState): ShownDraft {
  if (!runs?.paused) return draft;
  const held = draft.groups.filter(group => !group.undone && runs.runs.some(run => run.id === group.run && run.held));
  if (!held.length) return draft;
  return { ...draft, pause: runs.paused, held: new Set(held.flatMap(group => [...group.parts, ...group.zones])) };
}

type Said = [DraftState | "paused", string];
function stageWords(draft: ShownDraft, item: Texts): Said {
  const said = draftWords(draft, item.id, described(item));
  // The person's own words wait for no check, so a held one says nothing of the pause.
  return draft.held?.has(item.id) && said[0] !== "reviewed" ? ["paused", "Paused"] : said;
}

// The stage a plate or a frame head is marked for. One its writer left out has no failed check of its own to mark.
const lookOf = (draft: MapDraft, id: string, state: Said[0]) => (state === "undescribed" ? state : partStage(draft, id));

// A plate's or a frame head's word. A checked one shows none: its state stays in the button's name and hint. A pause on a described one
// hides an unchecked text's mark, so it takes that mark's size.
function stateOf([state, words]: Said, item: Texts): HTMLElement {
  const marks = unsettled.includes(state) || (state === "paused" && described(item));
  return text("span", words, `plate-state${state === "checked" ? " visually-hidden" : marks ? " unsettled" : ""}`);
}

// The id of a part's or a zone's field, which its plate's or frame's press focuses.
const fieldId = (id: string, field: DraftField) => `map-drafting-${id}-${field}`;

// A part's plate: its name and caption once written (its folder before), and where it stands; its press goes to its card in the panel.
// A described one takes the live map's look.
function plateOf(part: Part, draft: MapDraft): HTMLElement {
  const said = stageWords(draft, part);
  const stage = lookOf(draft, part.id, said[0]);
  const landed = described(part);
  const plate = text("div", "", `plate draft ${stage}${landed ? ` described tier-${part.tier}` : ""}`);
  plate.dataset.id = part.id;
  plate.dataset.key = `draft plate ${part.id}`;
  const open = pressable(text("button", "", "btn plate-open"), null, () => toCard(part.id));
  open.dataset.key = `draft plate open ${part.id}`;
  const caption = stage === "writing" ? (part.paths.join(", ") || part.caption) : part.caption;
  open.append(text("span", part.name, "plate-name"), text("span", caption, "plate-caption"), stateOf(said, part));
  hint(open, `${part.name}: ${said[1]}\nRead it in the panel`);
  plate.append(open, text("div", "", "plate-chips"));
  return plate;
}

// Opens the part or zone `id` in the panel, brings it into view and puts the focus on its header.
function toCard(id: string) {
  if (last) pressed(`draft ${last.state.project}`, id, true);
  showPanel(true);
  open(id, true);
  last?.acts.reveal(id);
  const head = document.querySelector<HTMLElement>(`.map-drafting-part[data-id="${CSS.escape(id)}"] > details > summary`);
  head?.scrollIntoView({ block: "nearest" });
  head?.focus({ preventScroll: true });
}

// A zone's frame header on the draft's canvas (spec #855): its name and where it stands, as a plate says; its press goes to its card.
function frameHead(zone: Zone, draft: MapDraft): HTMLElement {
  const said = stageWords(draft, zone);
  const head = text("div", "", `zone-head ${lookOf(draft, zone.id, said[0])}`);
  const open = pressable(text("button", "", "btn plate-open"), null, () => toCard(zone.id));
  open.dataset.key = `draft frame open ${zone.id}`;
  open.append(text("span", zone.name, "plate-name"), stateOf(said, zone));
  hint(open, `${zone.name}: ${said[1]}\nRead it in the panel`);
  head.append(open);
  return head;
}

// The parts and zones open in the panel, by project; a press on a header opens it, a second closes it, and a plate's press opens it. The
// part or zone whose fields are open to edit, by project. The projects whose first part needing review was opened already.
const opened = new Map<string, Set<string>>();
// Of those, the ones the person opened by a press and has not closed, the last pressed at the end: a row the page opened is not among them.
const reading = new Map<string, Set<string>>();
function pressed(key: string, id: string, on: boolean) {
  const rows = reading.get(key) ?? new Set<string>();
  reading.set(key, rows);
  rows.delete(id);
  if (on) rows.add(id);
}
// A build's rows end with it: the next one starts with every row closed, none open to edit, and the first to review not opened yet.
function forgetRows(key: string) {
  opened.delete(key);
  reading.delete(key);
  editing.delete(key);
  firstOpened.delete(key);
}
// The id under which `opened` remembers that what the writers left out is open; no part or zone has it, since ids have no spaces.
const leftOut = "left out";
const editing = new Map<string, string>();
const firstOpened = new Set<string>();
let last: { week: MapWeek | null; body: HTMLElement; state: MapState; draft: MapDraft; acts: DraftActs; files: Record<string, number> } | null = null;
// The latest draw's draft and presses: the panel is patched, which keeps the first draw's listeners, so each press reads them here.
const actsNow = (acts: DraftActs) => last?.acts ?? acts;
// Draws the Map draft last drawn again, as it stands.
const redraw = () => {
  if (last) showSurface(drawDraft(last.body, last.state, last.draft, last.acts, last.files));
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

// The draft's one bar (#1097), by the draft's key: what its model saw and the fill it showed, kept across draws until Stop or Ready. `retry`
// says whether a failed group has Retry (`progressRun`).
const bars = new Map<string, ReturnType<typeof progressRun>>();
export function startBuildBar(project: string, now: number) {
  started.set(project, now);
  problems.delete(project);
  invited.delete(project);
  forgetRows(`draft ${project}`);
  bars.set(`draft ${project}`, progressRun(true, now));
}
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
  const words = meter.querySelector(".map-drafting-phases") ? bar.said : [bar.phase, bar.said].filter(Boolean).join(" · ");
  if (left && left.textContent !== words) left.textContent = words;
}

// The bar under the panel's head: the draft's progress, the phase it is in and the time left. Its words are not announced as they change,
// each few seconds; the status line above says the draft's progress.
export function meterOf(bar: Bar, first = false): HTMLElement {
  const meter = text("div", "", "map-drafting-meter");
  meter.dataset.key = "draft meter";
  const track = text("progress", "", "map-drafting-bar");
  track.setAttribute("max", "100");
  track.setAttribute("aria-label", "Map draft progress");
  const row = text("div", "", "map-drafting-meter-row");
  if (!first) {
    const steps = text("ol", "", "map-drafting-phases");
    steps.setAttribute("aria-label", "Phase");
    steps.append(...phases.map((phase) => text("li", phase)));
    row.append(steps);
  }
  row.append(text("span", "", "map-drafting-time"));
  meter.append(track, row);
  paintMeter(meter, bar);
  return meter;
}

// Each tick moves the drawn bar with the Map draft last drawn; once the draft has left the page, or no step runs, the tick stops.
function moveBar() {
  const meter = last?.body.querySelector(".map-drafting-meter");
  if (!last || !meter?.isConnected) return stopBar();
  const bar = barOf(`draft ${last.state.project}`)(last.draft.groups, last.files, performance.now(), last.draft.ms_per_part);
  paintMeter(meter, bar);
  paintStrip(bar);
  if (!bar.running) stopBar();
}

function currentTarget(part: Texts): Texts {
  const doc = last && parseMap(last.draft.map);
  return doc?.ok ? [...doc.parts, ...doc.zones].find(item => item.id === part.id) ?? part : part;
}

// A labelled field of a part's or a zone's editor, saying the Map draft's text, kept in the Map draft once committed. Its label is for readers
// of the screen; the field's place says what it is.
function fieldOf(part: Texts, field: Exclude<DraftField, "tier">, words: string, readOnly: boolean, acts: DraftActs): HTMLElement {
  const label = text("label", words, "visually-hidden");
  const input = field === "purpose" ? text("textarea", part.purpose) : text("input", "");
  if (field === "purpose") input.maxLength = 240;
  input.id = fieldId(part.id, field);
  input.name = field;
  input.className = `field ghost map-drafting-in ${field}`;
  input.setAttribute("autocomplete", "off");
  if (input instanceof HTMLInputElement) input.setAttribute("value", part[field]);
  // The writer's words are not checked for spelling as the person's own are.
  input.spellcheck = false;
  input.readOnly = readOnly;
  label.htmlFor = input.id;
  // A patch can change defaultValue under a focused editor. Remember
  // what the person actually started from, including the original target.
  let target = part;
  let before = part[field];
  input.addEventListener("focus", () => {
    target = currentTarget(part);
    before = input.value;
  });
  const commit = () => {
    if (input.value === before) return;
    acts.edit(target, field, input.value, before);
    before = input.value;
  };
  input.addEventListener("change", commit);
  input.addEventListener("blur", commit);
  const row = text("div", "", "map-drafting-field");
  row.append(label, input);
  return row;
}

// Whether the panel asks the person about `id`: its flag stands after the redraft round, and they have not kept it or edited its purpose.
const needsReview = (draft: MapDraft, id: string) => partStage(draft, id) === "flagged" && !draft.settled.includes(id);

// A box in an open part: what the person may do about its purpose.
function boxOf(kind: "review" | "rewritten" | "correcting", label: string, why: string, clamp: boolean, ...rest: Node[]): HTMLElement {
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
function bodyOf(part: Texts & { tier?: Tier }, stage: DraftStage, draft: ShownDraft, doc: Doc, acts: DraftActs, key: string, zone: boolean): HTMLElement {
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
    purpose.append(text("span", !zone && !described(part) && wait && !draft.held?.has(part.id) ? "Description being written…" : part.purpose));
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
  if (correcting(draft, part.id) && item?.flagged) body.append(boxOf("correcting", `Why ${part.name} is being corrected`, item.summary ?? item.why, !item.summary));
  const rewritten = own(draft.rewritten, part.id);
  if (rewritten && editing.get(key) !== part.id) body.append(rewrittenOf(part, rewritten, acts));
  if (!zone) body.append(tiersOf(part, acts), ...talksOf(part.id, doc));
  return body;
}

// Whether a redraft of `id` is being written or checked, and the person has not settled its text since.
const correcting = (draft: MapDraft, id: string) => ["redrafting", "rechecking"].includes(partStage(draft, id)) && !draft.settled.includes(id);

// "Talks to" in a part's open row (spec #1471): the live sheet's rows, from the draft's links, which have no reason and nothing to ratify.
function talksOf(id: string, doc: Doc): HTMLElement[] {
  const talks = talksTo(id, doc.links, (other) => [...doc.parts, ...doc.actors].find((each) => each.id === other)?.name ?? other);
  if (!talks.length) return [];
  const list = text("ul", "", "pr-list map-drafting-talks");
  list.append(...talks.map((talk) => {
    const row = text("li", "", "sheet-link");
    const line = text("div", "", "sheet-link-line");
    const arrow = text("span", talk.out ? "→" : "←", "sheet-link-dir");
    arrow.setAttribute("role", "img");
    arrow.setAttribute("aria-label", talk.out ? "to" : "from");
    line.append(arrow, text("span", talk.other, "sheet-link-text"));
    // The kind is a code token: never machine-translated.
    if (talk.kind) line.append(Object.assign(text("span", talk.kind, "sheet-link-kind"), { translate: false }));
    row.append(line);
    return row;
  }));
  return [text("h4", "Talks to", "sheet-fold-title"), list];
}

// A part's tier picker: Core, Interface or Black box.
function tiersOf(part: Texts & { tier?: Tier }, acts: DraftActs): HTMLElement {
  const pick = text("div", "", "map-drafting-tiers");
  pick.setAttribute("role", "group");
  pick.setAttribute("aria-label", "Tier");
  pick.id = fieldId(part.id, "tier");
  for (const [tier, words] of tiers) {
    const choice = pressable(text("button", words, "btn small"), null, () => {
      const target = currentTarget(part);
      if ("tier" in target) acts.edit(target, "tier", tier, target.tier);
    });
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
  section.dataset.key = `draft section ${title}`;
  const head = text("div", "", "pr-section-head");
  head.append(text("h3", title, "pr-section-title"), text("span", count, "pr-count"));
  section.append(head, ...content);
  return section;
}

export function headOf(draft: ShownDraft, doc: Doc, key: string, now: number, files: Record<string, number> = {}, bar = barOf(key)(draft.groups, files, now, draft.ms_per_part)): HTMLElement[] {
  const folder = draft.path.slice(0, draft.path.lastIndexOf("/")) || draft.path;
  const head = text("div", "", "pr-head");
  const status = text("p", "", "pr-meta");
  status.dataset.key = "draft status";
  const progress = text("span", draft.pause ?? draftProgress(draft, doc.parts.map((part) => part.id)), "map-drafting-progress");
  progress.dataset.key = "draft progress";
  status.append(progress);
  // What its runs took together, once the draft is ready (#1056).
  const took = draft.ready ? spentLine(draft.cost, "map-drafting-cost", "span") : null;
  if (took) status.append(took);
  const title = text("h2", folder.slice(folder.lastIndexOf("/") + 1) || folder, "pr-title");
  title.setAttribute("translate", "no");
  head.append(text("p", "Map draft", "pr-eyebrow"), title, status);
  // A ready draft's bar starts afresh, as a new draft after it would.
  if (draft.ready) bars.delete(key);
  return draft.pause ? [head] : [head, meterOf(bar, true)];
}

// A part's or a zone's header: its name, or its folder while it is written, with "● Needs review" or "Rewritten after check"; then its caption,
// or in its place the word its plate says (`draftWords`, or "Paused").
function headerOf(part: Texts, caption: string, where: string | null, draft: ShownDraft): HTMLElement {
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
  const [state, words] = stageWords(draft, part);
  // The row says the word in its caption's place; a checked part shows none, and a flag shows its dot.
  const inPlace = state !== "checked" && state !== "flagged";
  head.append(line, text("span", inPlace ? words : caption, "map-drafting-caption"), text("span", words, "visually-hidden map-drafting-state"));
  // A flag's why is cut to a line when the reviewer gave no summary: the hint holds it whole.
  const item = own(draft.verdicts, part.id);
  const rewritten = own(draft.rewritten, part.id);
  const cut = (needsReview(draft, part.id) || correcting(draft, part.id)) && item?.flagged && !item.summary ? item.why : rewritten && !rewritten.summary ? rewritten.why : null;
  const why = cut ? `\n${cut}` : "";
  hint(head, `${part.name}: ${words}${why}\nOpen or close its purpose`);
  return head;
}

// The Parts list: each zone comes in its first part's place, its parts after it, as the canvas puts a frame before its plates. Each opens and
// closes from its header (`headerOf`). The first part needing review opens by itself, once a build.
function partsOf(draft: ShownDraft, doc: Doc, acts: DraftActs, key: string): HTMLElement {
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
    const each = text("li", "", `map-drafting-part${zone ? " map-drafting-zone" : ""}`);
    each.dataset.id = part.id;
    each.dataset.key = `draft ${zone ? "zone" : "part"} ${part.id}`;
    const details = text("details", "", "map-drafting-item");
    details.dataset.key = `draft item ${part.id}`;
    details.open = at.has(part.id);
    const body = bodyOf(part, partStage(draft, part.id), draft, doc, acts, key, zone);
    const fill = (target: HTMLElement) => {
      if (zone || !last || target.querySelector(".week-list")) return;
      const commits = own(last.week?.parts, part.id)?.commits;
      if (commits?.length) target.append(text("h4", "This week", "sheet-fold-title"), weekList(last.state.project, commits));
    };
    if (details.open) fill(body);
    details.addEventListener("toggle", () => {
      if (details.open) {
        at.add(part.id);
        fill(body);
      } else at.delete(part.id);
    });
    const head = headerOf(part, caption, where, draft);
    // A press on the header comes before the row turns; `toggle` runs for the page's own opening too.
    head.addEventListener("click", () => pressed(key, part.id, !details.open));
    details.append(head, body);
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

// A problem is the set of failed group indices plus the save. Seeing it while
// work continues announces it, but only a stall consumes its one automatic open.
const problems = new Map<string, { announced: Set<string>; opened: Set<string> }>();

export function startBuildStrip(resumeRuns: () => void) {
  const resume = element("build-resume");
  hint(resume, "Resume background runs in all projects");
  resume.onclick = resumeRuns;
  const chip = element("build-attention");
  hint(chip, "Show what needs your attention");
  chip.onclick = () => {
    showPanel(true)?.querySelector<HTMLElement>(".map-drafting-failed button")?.focus();
  };
  const details = element("build-details");
  details.onclick = () => showPanel(details.getAttribute("aria-expanded") === "false");
  hint(details, "Show or hide the progress");
  hint(element("build-stop"), "Keep the written parts, or return to the scan if none are written");
}

const started = new Map<string, number>();
// By project, the progress at which the status said the map can be explored; null once that is spent.
const invited = new Map<string, string | null>();
const spendInvitation = (project: string) => {
  if (invited.has(project)) invited.set(project, null);
};

// Only a build that reached the live map gets a receipt. A draft already
// running on page load has no measured start, and some runs report no cost.
// Returns the part or zone being read as it ends: the one the person opened last in the open panel and left open.
export function finishBuild(project: string, saved: MapDraft | null): string | null {
  stopBar();
  const read = document.getElementById("map-drafting-panel")?.hidden === false ? [...(reading.get(`draft ${project}`) ?? [])].at(-1) : undefined;
  forgetRows(`draft ${project}`);
  forgetBar(`draft ${project}`);
  problems.delete(project);
  invited.delete(project);
  const start = started.get(project);
  started.delete(project);
  if (saved?.save?.state === "appeared") return null;
  const ready = element("map-ready");
  const seconds = start === undefined ? null : Math.max(1, Math.round((performance.now() - start) / 1000));
  const duration = seconds === null ? "" : seconds < 60 ? ` · took ${seconds} s` : ` · took ${Math.round(seconds / 60)} min`;
  const cost = saved?.cost ?? last?.draft.cost;
  const line = text("span", `Map ready${duration}${cost ? " · " + cost.text : ""}`);
  line.setAttribute("role", "status");
  line.tabIndex = 0;
  hint(line, `${line.textContent}. ${cost ? costHover(cost) : "Your map is saved on this machine."}`);
  const dismiss = pressable(text("button", "×", "btn quiet small"), null, () => {
    ready.hidden = true;
    document.querySelector<HTMLElement>("#map-body .map-canvas")?.focus({ preventScroll: true });
  });
  dismiss.setAttribute("aria-label", "Dismiss map ready");
  ready.replaceChildren(line, hint(dismiss, "Dismiss the summary"));
  ready.hidden = false;
  return read ?? null;
}

// Leave the field in its original DOM subtree through Ready and subsequent
// live redraws. Removing and reinserting it would commit it and drop focus.
export function keepDraftEditor(body: HTMLElement): boolean {
  const editor = body.querySelector<HTMLElement>(".map-ready-editor");
  if (editor) return true;
  const field = document.activeElement;
  const screen = body.querySelector<HTMLElement>(".map-drafting");
  if (!screen || !field?.matches("input, textarea") || !screen.contains(field)) return false;
  const panel = field.closest<HTMLElement>(".map-drafting-panel");
  if (!panel) return false;
  screen.className = "map-ready-editor";
  panel.onkeydown = event => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    body.querySelector<HTMLElement>(".map-canvas")?.focus({ preventScroll: true });
  };
  panel.querySelector(".map-drafting-actions")?.remove();
  field.addEventListener("blur", () => screen.remove(), { once: true });
  return true;
}

function showPanel(open: boolean) {
  const panel = document.getElementById("map-drafting-panel");
  if (!panel) return null;
  panel.hidden = !open;
  element("build-details").setAttribute("aria-expanded", String(open));
  return panel;
}

function closePanel() {
  showPanel(false);
  element("build-details").focus({ preventScroll: true });
}

function paintStrip(bar: Bar) {
  const track = element("build-bar");
  track.setAttribute("value", (bar.fill * 100).toFixed(1));
  hint(track, bar.phase);
  const time = element("build-time");
  if (time.textContent !== bar.said) time.textContent = bar.said;
}

// What the strip's polite status says: the progress, and once a build, at the first text a step still runs after, that the map can be
// explored; a redraw of the same progress keeps the sentence, and a pause, a stall or another screen between (`drawDraft`) spends it.
function statusWords(project: string, draft: ShownDraft, doc: Doc): string {
  const progress = draft.pause ?? draftProgress(draft, doc.parts.map(part => part.id));
  if (draft.pause || !stepsRun(draft.groups)) {
    spendInvitation(project);
    return progress;
  }
  if (!doc.parts.some(described)) return progress;
  const at = invited.get(project);
  // Once the progress has moved on, a retry that brings the same words back does not say it again.
  invited.set(project, at === undefined || at === progress ? progress : null);
  return invited.get(project) === null ? progress : "You can explore the map while the rest is written and checked";
}

function drawStrip({ project, runs }: MapState, draft: ShownDraft, doc: Doc, acts: DraftActs, bar: Bar) {
  const strip = element("map-build");
  strip.hidden = false;
  const [full, short] = stripWords(draft, doc.parts);
  const progress = statusWords(project, draft, doc);
  const resume = element("build-resume");
  resume.hidden = !draft.pause;
  if (draft.pause) resume.textContent = resumeWords(runs);
  const status = element("build-status");
  status.classList.toggle("visually-hidden", !draft.pause);
  if (status.textContent !== progress) status.textContent = progress;
  element("build-count").textContent = full;
  element("build-short").textContent = short;
  paintStrip(bar);
  const failed = draft.groups.flatMap((g, i) => !g.undone && (g.state === "writer-failed" || g.state === "reviewer-failed") ? [i] : []);
  const save = draft.save?.state === "failed";
  const key = [...failed, ...(save ? ["save"] : [])].join(",");
  const stalled = !!key && !bar.running && !acts.saving;
  strip.classList.toggle("stalled", stalled || !!draft.pause);
  const chip = element("build-attention");
  chip.hidden = !key;
  const why = save ? "your map was not saved" : `${failed.length} group${failed.length === 1 ? "" : "s"} failed`;
  const count = failed.length + Number(save);
  const message = stalled ? `Waiting for you · ${why}` : `${count} ${count === 1 ? "needs" : "need"} you`;
  if (chip.textContent !== message) {
    chip.textContent = message;
    hint(chip, `${message}. Show what needs your attention`);
  }
  const notice = element("build-notice");
  const seen = problems.get(project) ?? { announced: new Set<string>(), opened: new Set<string>() };
  problems.set(project, seen);
  if (!key) notice.textContent = "";
  else if (!seen.announced.has(key)) {
    seen.announced.add(key);
    notice.replaceChildren(message);
  }
  if (stalled && !seen.opened.has(key)) {
    seen.opened.add(key);
    if (element("build-details").getAttribute("aria-expanded") === "false") {
      showPanel(true)?.querySelector(".map-drafting-failed")?.scrollIntoView({ block: "nearest" });
    }
  }
  const stop = element("build-stop");
  stop.textContent = acts.stopping ? "Stopping…" : "Stop";
  stop.onclick = () => {
    if (!isUnavailable(stop)) acts.stop();
  };
  const reason = draft.save ? "It has ended. Only the save remains." : acts.stopping ? STOP_HINT : null;
  availability(stop, STOP_HINT, reason);
}

function saveStatus(draft: MapDraft, acts: DraftActs) {
  const save = draft.save;
  const saveBox = text("div", "", "map-drafting-save");
  saveBox.dataset.key = "draft save";
  const status = text("p", "", "map-scan-why");
  status.dataset.key = "draft save status";
  status.setAttribute("role", "status");
  const saving = acts.saving || save?.state === "saving";
  if (saving) status.textContent = "Saving your map…";
  else if (save?.state === "failed") status.textContent = `Could not save your map. ${save.why}`;
  saveBox.append(status);
  if (save?.state === "failed") {
    const retry = pressable(text("button", "Retry", "btn small"), null, () => {
      if (!isUnavailable(retry)) actsNow(acts).retrySave();
    });
    retry.type = "button";
    retry.dataset.key = "draft retry save";
    availability(retry, "Try saving your map again", saving ? "Saving your map…" : null);
    saveBox.classList.add("map-drafting-failed");
    saveBox.append(retry);
  }
  return saveBox;
}

function panelOf(draft: MapDraft, doc: Doc, acts: DraftActs, project: string, now: number, files: Record<string, number>, bar: Bar): HTMLElement {
  const key = `draft ${project}`;
  const panel = text("aside", "", "map-scan-panel map-drafting-panel glass");
  panel.id = "map-drafting-panel";
  panel.hidden = true;
  panel.onkeydown = event => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    event.preventDefault();
    closePanel();
  };
  panel.append(closeButton("Close the progress", closePanel, "small build-close"));
  panel.setAttribute("aria-label", "Map draft");
  panel.append(...headOf(draft, doc, key, now, files, bar), scanWeekLine());
  const save = draft.save;
  panel.append(saveStatus(draft, acts));
  const failed = failedOf(draft, doc, acts);
  if (failed.length) panel.append(sectionOf("Needs you", String(failed.length), ...failed));
  panel.append(partsOf(draft, doc, acts, key));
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
  if (!save || acts.note) panel.append(actionsOf(acts, !save));
  return panel;
}

// Stop's hint, also while its label says "Stopping…": a hint that only repeats the label says nothing.
const STOP_HINT = "Keep the written parts, or return to the scan if none are written";

function actionsOf(acts: DraftActs, building: boolean): HTMLElement {
  const actions = text("div", "", "map-drafting-actions");
  actions.dataset.key = "draft actions";
  actions.setAttribute("role", "group");
  actions.setAttribute("aria-label", "Map draft actions");
  if (building) {
    const stop = pressable(text("button", acts.stopping ? "Stopping…" : "Stop", "btn"), null, () => {
      if (!isUnavailable(stop)) actsNow(acts).stop();
    });
    stop.dataset.key = "draft stop";
    availability(stop, STOP_HINT, acts.stopping ? STOP_HINT : null);
    actions.append(stop);
  }
  // Why the last press did not go through, beside the buttons pressed, until the next press answers.
  if (acts.note) {
    const note = text("p", `That did not go through: ${acts.note}`, "map-scan-why map-drafting-note");
    note.id = "map-drafting-note";
    note.dataset.key = "draft note";
    note.setAttribute("role", "status");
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
 * Draws `draft`, `state`'s project's Map draft, into `body`; a draft whose map does not read draws nothing and gives null, else the surface drawn. A screen already
 * drawn for the project is patched, its plates and its panel, so their nodes, the panel's scroll and the focus stay.
 */
export function drawDraft(body: HTMLElement, state: MapState, source: MapDraft, acts: DraftActs, files: Record<string, number>): MapSurface | null {
  const draft = shownDraft(source, state);
  const doc = parseMap(draft.map);
  if (!doc.ok) return null;
  const key = `draft ${state.project}`;
  const drawn = body.firstElementChild;
  const kept = drawn?.querySelector<HTMLElement>(".map-canvas") ?? null;
  const canvas = plateCanvas(body, doc, kept, (part) => plateOf(part, draft), (zone) => frameHead(zone, draft), null, draft.layout);
  const week = readWeek(state, draft.map, () => {
    if (body.firstElementChild?.getAttribute("data-key") === key) redraw();
  });
  last = { body, state, draft: source, acts, files, week };
  const now = performance.now();
  const bar = barOf(key)(draft.groups, files, now, draft.ms_per_part);
  if (draft.save?.state === "failed" && !acts.saving) bar.phase = "Not saved";
  const panel = panelOf(draft, doc, acts, state.project, now, files, bar);
  if (drawn instanceof HTMLElement && drawn.classList.contains("map-drafting") && drawn.dataset.key === key && body.childElementCount === 1) {
    const [world, next] = [kept?.querySelector(".map-world"), canvas.querySelector(".map-world")];
    // The same parts in the same zones are placed where they were: their plates and frames are patched, and the camera's fit stays.
    if (kept && kept.dataset.parts === canvas.dataset.parts && world && next) {
      // What stands on the plates is the sessions' (`map-agents.ts`): the patch leaves it as it is.
      const slots = world.querySelectorAll(".plate-chips");
      next.querySelectorAll(".plate-chips").forEach((slot, i) => slots[i] && slot.replaceWith(held(slots[i])));
      patch(world, [...next.childNodes]);
    } else if (kept) showWorld(kept, canvas);
    const side = drawn.querySelector(".map-drafting-panel");
    if (side) patch(side, [...panel.childNodes]);
  } else {
    spendInvitation(state.project);
    const screen = text("div", "", "map-scan map-drafting");
    screen.dataset.key = key;
    if (kept) showWorld(kept, canvas);
    element("build-details").setAttribute("aria-expanded", "false");
    screen.append(kept ?? canvas, panel);
    body.replaceChildren(screen);
  }
  drawStrip(state, draft, doc, acts, bar);
  drawWeekHead(doc.parts, week, state.next, () => "Read it in the panel", (part) => toCard(part.id));
  if (week) paintScanWeek(body, week);
  sayDraft(body);
  // The bar moves between draws while a step runs; a redraw never starts a second tick.
  if (!draft.pause && stepsRun(draft.groups)) tick ??= setInterval(moveBar, 500);
  else stopBar();
  return firstSurface("draft", state.project, draft.map, doc, kept ?? canvas);
}
