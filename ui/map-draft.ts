// The Map draft on the map (spec danielrispler/plotkeeper#753, "The drafting run", stories 14-22; ticket #763): while First map drafts,
// the scan's parts are its plates, and each fills in as its writer group lands, "being checked" until its reviewer answers. The panel beside
// them says how far the draft is, offers Retry of a failed group alone, and holds a card a part: its name, caption and purpose to edit in
// place, the reviewer's flag on its purpose with the lines it cites, its tier, and Redraft this part. Accept stays locked until every
// reviewer answered (`ready`). Then its main way out writes `system-map.json` into the checkout, uncommitted, asking before it replaces a file
// there that does not read (#764); its second, Open a draft PR, pushes the map on a new branch and opens a draft PR for it, writing nothing to
// the checkout, muted while `gh` is missing or not logged in (#765). Discard asks first, then returns to the scan.
//
// The server keeps the Map draft (`map_draft.rs`); each answer, and each `map-landed` while it drafts, draws it again here. A screen
// already drawn is patched, plates and panel alike, so a field being typed in keeps its words and its focus while another group lands;
// the fields not being typed in say the Map draft's text again. A skeleton with zones (spec #855) has a card a zone, before its parts' cards,
// and its zones' frames on the canvas, each saying where the zone group stands; a frame is patched by its zone's id, as a plate is by its part's.

import { availability, confirmed, hint, isUnavailable, patch, pressable, text } from "./dom.js";
import { draftProgress, type DraftStage, type MapDoc, own, parseMap, partStage, type Tier, type Zone, zoneOf } from "./map-model.js";
import { plateCanvas } from "./map-scan.js";
import type { MapDraft, MapState } from "./types.js";

type Doc = Extract<MapDoc, { ok: true }>;
type Part = Doc["parts"][number];
/** A part's field the person edits in the Map draft; a zone's are its name, caption and purpose. */
export type DraftField = "name" | "caption" | "purpose" | "tier";
// What a card's text fields say: a part's or a zone's.
type Texts = Pick<Part, "id" | "name" | "caption" | "purpose">;
/**
 * What the Map draft's presses do: `edit` keeps one field of a part or a zone (by its id) in the Map draft, `retry` runs a failed group again, `redraft` runs
 * one part's writer again, `accept` writes the map into the checkout, `openPr` opens a draft PR with it, `discard` throws the Map draft
 * away; `note` is why the last of them did not go through, or null, and `opening` says a draft PR is being opened.
 */
export type DraftActs = {
  edit: (part: string, field: DraftField, value: string) => void;
  retry: (group: number) => void;
  redraft: (part: string) => void;
  accept: () => void;
  openPr: () => void;
  discard: () => void;
  note: string | null;
  opening: boolean;
};

/** The words of Open a draft PR while it is on its way: the fetch, the push and `gh` take some seconds. */
export const openingWords = "Opening the draft PR…";

const tiers: [Tier, string][] = [["core", "Core"], ["interface", "Interface"], ["black-box", "Black box"]];
// A part whose writer or reviewer is at work: it cannot be redrafted, and while it is written its fields wait for its text, as a zone's do
// while it waits for its parts.
const busy = (stage: DraftStage) => stage === "writing" || stage === "redrafting" || stage === "checking";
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
    flagged: `Flagged: ${own(draft.verdicts, id)?.verdict ?? "flagged"}`,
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

// Brings the card of `id`, a part or a zone, into the panel's view and puts the focus on its name.
function toCard(id: string) {
  open(id, true);
  const name = document.getElementById(fieldId(id, "name"));
  name?.closest(".map-drafting-part")?.scrollIntoView({ block: "nearest" });
  name?.focus({ preventScroll: true });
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

// The parts and zones whose editors are open in the panel, by project; a press on a row or its plate opens its editor, a second closes it.
const opened = new Map<string, Set<string>>();
let last: { body: HTMLElement; state: MapState; draft: MapDraft; acts: DraftActs } | null = null;
const open = (id: string, on: boolean) => {
  if (!last) return;
  const key = `draft ${last.state.project}`;
  const set = opened.get(key) ?? new Set<string>();
  opened.set(key, set);
  if (on) set.add(id);
  else set.delete(id);
  drawDraft(last.body, last.state, last.draft, last.acts);
};

// How long the writers and reviewers took on this run, for the estimate: each stage change of a part is seen when the Map draft is drawn.
type Run = { at: Map<string, [DraftStage, number]>; writes: number[]; checks: number[] };
const seen = new Map<string, Run>();
const [parallel, priorWrite, priorCheck] = [3, 18, 10];
const mean = (took: number[], prior: number) => (took.length ? took.reduce((sum, each) => sum + each, 0) / took.length : prior);

function watch(key: string, stages: [string, DraftStage][], now: number) {
  const run: Run = seen.get(key) ?? { at: new Map(), writes: [], checks: [] };
  seen.set(key, run);
  for (const [id, stage] of stages) {
    const before = run.at.get(id);
    if (before?.[0] === stage) continue;
    if (before && writing(before[0]) && before[0] !== "waiting" && stage === "checking") run.writes.push((now - before[1]) / 1000);
    if (before?.[0] === "checking" && (stage === "checked" || stage === "flagged")) run.checks.push((now - before[1]) / 1000);
    run.at.set(id, [stage, now]);
  }
}

/** Where the draft stands and how long is left, in words, or null once it is done or stuck on a failure. Learns from the stage changes watched. */
function etaOf(key: string, stages: [string, DraftStage][], now: number): { left: string | null; done: number } {
  const run = seen.get(key);
  const [write, check] = [mean(run?.writes ?? [], priorWrite), mean(run?.checks ?? [], priorCheck)];
  let [total, longest, done] = [0, 0, 0];
  for (const [id, stage] of stages) {
    const elapsed = (now - (run?.at.get(id)?.[1] ?? now)) / 1000;
    const left = { waiting: write + check, writing: Math.max(write - elapsed, 3) + check, redrafting: Math.max(write - elapsed, 3) + check, checking: Math.max(check - elapsed, 2) }[stage as string] ?? 0;
    total += left;
    longest = Math.max(longest, left);
    if (stage === "checked" || stage === "flagged") done += 1;
  }
  const seconds = Math.max(total / parallel, longest);
  const failed = stages.some(([, stage]) => stage === "writer-failed" || stage === "reviewer-failed");
  const words = seconds < 15 ? "almost done" : seconds < 60 ? "under a minute left" : `about ${Math.round(seconds / 60)} min left`;
  return { left: total > 0 && !failed ? words : null, done };
}

// A labelled field of a part's or a zone's editor, saying the Map draft's text, kept in the Map draft once committed. Its label is for readers
// of the screen; the field's place says what it is.
function fieldOf(part: Texts, field: Exclude<DraftField, "tier">, words: string, readOnly: boolean, acts: DraftActs): HTMLElement {
  const label = text("label", words, "visually-hidden");
  const input = field === "purpose" ? text("textarea", part.purpose) : text("input", "");
  input.id = fieldId(part.id, field);
  input.name = field;
  input.className = `map-drafting-in ${field}`;
  input.setAttribute("autocomplete", "off");
  if (input instanceof HTMLInputElement) input.setAttribute("value", part[field]);
  // The writer's words are not checked for spelling as the person's own are.
  input.spellcheck = false;
  input.readOnly = readOnly;
  label.htmlFor = input.id;
  input.addEventListener("change", () => acts.edit(part.id, field, input.value));
  const row = text("div", "", "map-drafting-field");
  row.append(label, input);
  return row;
}

// The reviewer's flag on a part's purpose: the verdict, its reason and the lines it cites. It never locks Accept.
function flagOf(draft: MapDraft, id: string): HTMLElement | null {
  const item = own(draft.verdicts, id);
  if (!item?.flagged) return null;
  const flag = text("div", "", "map-drafting-flag");
  flag.append(text("p", `The reviewer says ${item.verdict}: ${item.why}`, "map-drafting-why"));
  if (item.cites.length) {
    const cites = text("ul", "", "map-drafting-cites");
    cites.setAttribute("aria-label", "The lines it cites");
    for (const cite of item.cites) {
      const line = text("code", cite);
      line.setAttribute("translate", "no");
      const each = text("li", "");
      each.append(line);
      cites.append(each);
    }
    flag.append(cites);
  }
  return flag;
}

const marks: Partial<Record<DraftStage, string>> = { checked: "✓", flagged: "!", "writer-failed": "×", "reviewer-failed": "×" };

// A row of the Parts list: its mark, its name and caption (its folder while it is unwritten), and where it stands; its press opens its editor below.
function rowOf(id: string, name: string, caption: string, where: string | null, stage: DraftStage, draft: MapDraft, isOpen: boolean): HTMLElement {
  const row = pressable(text("button", "", "btn pr-row"), null, () => open(id, !isOpen));
  row.dataset.key = `draft row ${id}`;
  row.setAttribute("aria-expanded", String(isOpen));
  const words = text("span", "", "pr-row-words");
  const title = where ? text("code", where, "pr-row-title") : text("span", name, "pr-row-title");
  title.setAttribute("translate", "no");
  const flagged = own(draft.verdicts, id);
  const note = writing(stage) || stage === "checking" || stage === "writer-failed" || stage === "reviewer-failed" ? stageWords(stage, draft, id) : flagged?.flagged ? `Reviewer: ${flagged.why}` : caption;
  words.append(title, text("span", note, "pr-row-note"));
  const mark = text("span", marks[stage] ?? "", `pr-mark st-${stage}`);
  mark.setAttribute("aria-hidden", "true");
  row.append(mark, words, text("span", stageWords(stage, draft, id), "visually-hidden map-drafting-state"));
  hint(row, `${name}: ${stageWords(stage, draft, id)}\n${isOpen ? "Close its editor" : "Edit it"}`);
  return row;
}

// An editor: the fields, the reviewer's flag and, for a part, its tier and Redraft this part. A zone has no tier, and its text is never redrafted.
function editorOf(part: Texts & { tier?: Tier }, stage: DraftStage, draft: MapDraft, acts: DraftActs, zone: boolean): HTMLElement {
  const editor = text("div", "", "map-drafting-editor");
  const wait = writing(stage);
  editor.append(fieldOf(part, "name", "Name", wait, acts), fieldOf(part, "caption", "Caption", wait, acts), fieldOf(part, "purpose", "Purpose", wait, acts));
  const flag = flagOf(draft, part.id);
  if (flag) editor.append(flag);
  if (zone) return editor;
  const foot = text("div", "", "map-drafting-foot");
  const pick = text("div", "", "map-drafting-tiers");
  pick.setAttribute("role", "radiogroup");
  pick.setAttribute("aria-label", "Tier");
  pick.id = fieldId(part.id, "tier");
  for (const [tier, words] of tiers) {
    const choice = pressable(text("button", words, "btn small"), null, () => acts.edit(part.id, "tier", tier));
    choice.setAttribute("role", "radio");
    choice.setAttribute("aria-checked", String(tier === part.tier));
    choice.dataset.tier = tier;
    hint(choice, tier === "core" ? "Core parts tell you when they change" : `Mark ${part.name} as ${words.toLowerCase()}`);
    pick.append(choice);
  }
  const redraft = pressable(text("button", "Redraft", "btn small"), null, () => {
    if (!isUnavailable(redraft)) acts.redraft(part.id);
  });
  redraft.dataset.key = `draft redraft ${part.id}`;
  const why = busy(stage) ? "This part is being written or checked: redraft it once its reviewer answers" : null;
  availability(redraft, "Write this part again, with its flag as input; its reviewer checks it again, and Accept locks until it answers", why);
  foot.append(pick, redraft);
  editor.append(foot);
  return editor;
}

// Each failed group: what failed, for which parts (or, for the zone group, which zones), why, and Retry of that group alone.
function failedOf(draft: MapDraft, doc: Doc, acts: DraftActs): HTMLElement[] {
  const nameOf = (id: string) => [...doc.parts, ...doc.zones].find((each) => each.id === id)?.name ?? id;
  return draft.groups.flatMap((group, at) => {
    if (group.state !== "writer-failed" && group.state !== "reviewer-failed") return [];
    const row = text("div", "", "map-drafting-failed");
    row.dataset.key = `draft failed ${at}`;
    const what = group.state === "writer-failed" ? "Writing" : "Checking";
    const zones = group.zones.length ? `the ${group.zones.length === 1 ? "zone" : "zones"} ${listed(group.zones.map(nameOf))}` : null;
    const line = text("p", `${what} ${zones ?? listed(group.parts.map(nameOf))} failed: ${group.why ?? "no reason was given"}`, "map-scan-why");
    const retry = pressable(text("button", "Retry", "btn small"), null, () => acts.retry(at));
    retry.dataset.key = `draft retry ${at}`;
    const again = group.state === "writer-failed" ? "Run the zones' writer again; the parts stay as they are" : "Check the zones again; their text stays as it is";
    hint(retry, zones ? again : "Run this group again; the other parts stay as they are");
    row.append(line, retry);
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

// The panel's head, as the PR panel's: the folder's name, the status line with the estimate, and a segment a part.
function headOf(draft: MapDraft, doc: Doc, key: string, now: number): HTMLElement[] {
  const stages = doc.parts.map((part): [string, DraftStage] => [part.id, partStage(draft, part.id)]);
  const { left } = etaOf(key, stages, now);
  const folder = draft.path.slice(0, draft.path.lastIndexOf("/")) || draft.path;
  const head = text("div", "", "pr-head");
  const status = text("p", "", "pr-meta");
  status.setAttribute("role", "status");
  status.dataset.key = "draft status";
  const progress = text("span", draftProgress(draft, doc.parts.map((part) => part.id)), "map-drafting-progress");
  progress.dataset.key = "draft progress";
  status.append(progress);
  if (left) status.append(text("span", left, "map-drafting-eta"));
  const title = text("h2", folder.slice(folder.lastIndexOf("/") + 1) || folder, "pr-title");
  title.setAttribute("translate", "no");
  head.append(text("p", "Map draft", "pr-eyebrow"), title, status);
  const bar = text("div", "", "map-drafting-bar");
  bar.setAttribute("aria-hidden", "true");
  bar.append(...stages.map(([, stage]) => text("span", "", `map-drafting-seg st-${stage}`)));
  return [head, bar];
}

// The Parts list: each zone's row comes in its first part's place, its parts' rows after it, as the canvas puts a frame before its plates. A row
// whose editor is open has it below.
function partsOf(draft: MapDraft, doc: Doc, acts: DraftActs, key: string): HTMLElement {
  const of = zoneOf(doc);
  const shown = new Set<string>();
  const at = opened.get(key) ?? new Set<string>();
  const item = (id: string, row: HTMLElement, editor: HTMLElement, zone: boolean) => {
    const each = text("li", "", `map-drafting-part${zone ? " map-drafting-zone" : ""}`);
    each.dataset.id = id;
    each.dataset.key = `draft ${zone ? "zone" : "part"} ${id}`;
    each.append(row);
    if (at.has(id)) each.append(editor);
    return each;
  };
  const partItem = (part: Part) => {
    const stage = partStage(draft, part.id);
    const where = stage === "waiting" || stage === "writing" ? part.paths.join(", ") || part.id : null;
    return item(part.id, rowOf(part.id, part.name, part.caption, where, stage, draft, at.has(part.id)), at.has(part.id) ? editorOf(part, stage, draft, acts, false) : text("div", ""), false);
  };
  const items = doc.parts.flatMap((part) => {
    const zone = doc.zones.find((each) => each.id === of[part.id]);
    if (!zone) return [partItem(part)];
    if (shown.has(zone.id)) return [];
    shown.add(zone.id);
    const inside = doc.parts.filter((each) => of[each.id] === zone.id);
    const stage = partStage(draft, zone.id);
    const what = `A zone of ${listed(inside.map((each) => each.name))}`;
    const row = rowOf(zone.id, zone.name, what, null, stage, draft, at.has(zone.id));
    return [item(zone.id, row, at.has(zone.id) ? editorOf(zone, stage, draft, acts, true) : text("div", ""), true), ...inside.map(partItem)];
  });
  const list = text("ul", "", "pr-list");
  list.append(...items);
  const done = doc.parts.filter((part) => ["checked", "flagged"].includes(partStage(draft, part.id))).length;
  return sectionOf("Parts", `${done} / ${doc.parts.length}`, list);
}

// The panel, as the PR panel is: its head, what needs the person, the parts, what the writers left out, then Write, Open a draft PR and Discard.
function panelOf(draft: MapDraft, doc: Doc, acts: DraftActs, key: string, now: number): HTMLElement {
  const panel = text("aside", "", "map-scan-panel map-drafting-panel");
  panel.setAttribute("aria-label", "Map draft");
  panel.append(...headOf(draft, doc, key, now));
  const failed = failedOf(draft, doc, acts);
  if (acts.note) {
    const note = text("p", `That did not go through: ${acts.note}. Try it again.`, "map-scan-why");
    note.dataset.key = "draft note";
    note.setAttribute("role", "status");
    failed.push(note);
  }
  if (failed.length) panel.append(sectionOf("Needs you", String(failed.length), ...failed));
  panel.append(partsOf(draft, doc, acts, key));
  if (draft.not_written.length) {
    const left = text("div", "", "map-drafting-left");
    left.dataset.key = "draft left out";
    const list = text("ul", "", "map-drafting-cites");
    list.append(...draft.not_written.map((item) => text("li", `${item.what}: ${item.why}`)));
    left.append(text("p", "The writers left these out rather than guess:", "pr-quiet"), list);
    panel.append(left);
  }
  panel.append(actionsOf(draft, doc.zones.length > 0, acts));
  return panel;
}

// Accept's two ways out, both locked until every reviewer answered: Write is the main one, its hover saying it adds an uncommitted file; Open a
// draft PR writes nothing to the checkout and is muted while `gh` cannot open one. Both wait while a draft PR is being opened. Then Discard.
// `zoned` says the skeleton has zones, whose purposes a reviewer checks too.
function actionsOf(draft: MapDraft, zoned: boolean, acts: DraftActs): HTMLElement {
  const actions = text("div", "", "map-drafting-actions");
  actions.dataset.key = "draft actions";
  actions.setAttribute("role", "group");
  actions.setAttribute("aria-label", "Accept or discard the Map draft");
  actions.setAttribute("aria-busy", String(acts.opening));
  const unlocks = `Accept unlocks once a reviewer has checked every part${zoned ? " and zone" : ""}`;
  const locked = draft.ready ? (acts.opening ? "A draft PR is being opened" : null) : unlocks;
  const folder = draft.path.slice(0, draft.path.lastIndexOf("/")) || draft.path;
  const write = text("button", "", "btn primary map-drafting-write");
  write.append("Write system-map.json to ", Object.assign(text("span", folder, "map-drafting-path"), { translate: false }));
  pressable(write, null, () => {
    if (!isUnavailable(write)) acts.accept();
  });
  write.dataset.key = "draft accept";
  availability(write, `Accept the map: write ${draft.path} into your checkout. It adds an uncommitted file, like a CLAUDE.md: commit it the way you commit anything.`, locked);
  const pr = pressable(text("button", acts.opening ? openingWords : "Open a draft PR", "btn"), null, () => {
    if (!isUnavailable(pr)) acts.openPr();
  });
  pr.dataset.key = "draft pr";
  const prWords = "Accept the map as a draft PR on a new branch, writing nothing to your checkout; it shows from plotkeeper's copy until the PR merges";
  availability(pr, prWords, locked ?? draft.pr_muted);
  const discard = pressable(text("button", "Discard", "btn"), null, async () => {
    const lost = "The Map draft's names, captions and purposes and your edits are thrown away, and its runs stop. The scan stays, to draw again.";
    if (await confirmed({ heading: "Discard the Map draft?", lost, verb: "Discard draft" })) acts.discard();
  });
  discard.dataset.key = "draft discard";
  hint(discard, "Throw the Map draft away and return to the scan");
  actions.append(write, pr, discard);
  return actions;
}

/** Asks before Write replaces the checkout's `system-map.json`, which does not read for `problem` (#764, story 25); true on a yes. */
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
export function drawDraft(body: HTMLElement, state: MapState, draft: MapDraft, acts: DraftActs): boolean {
  const doc = parseMap(draft.map);
  if (!doc.ok) return false;
  const key = `draft ${state.project}`;
  // What places the plates and frames: the parts and the zone each is in.
  const of = zoneOf(doc);
  const parts = doc.parts.map((part) => (of[part.id] ? `${part.id}@${of[part.id]}` : part.id)).join(" ");
  const canvas = plateCanvas(doc, (part) => plateOf(part, draft), (zone) => frameHead(zone, draft));
  canvas.dataset.parts = parts;
  last = { body, state, draft, acts };
  const now = Date.now();
  watch(key, doc.parts.map((part): [string, DraftStage] => [part.id, partStage(draft, part.id)]), now);
  const panel = panelOf(draft, doc, acts, key, now);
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
  return true;
}
