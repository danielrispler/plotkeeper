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
const coreLine = "Mark the parts you work in as Core: they'll tell you when they change.";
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

// A labelled field of a part's or a zone's card, saying the Map draft's text, kept in the Map draft once committed.
function fieldOf(part: Texts, field: Exclude<DraftField, "tier">, words: string, readOnly: boolean, acts: DraftActs): HTMLElement {
  const row = text("div", "", "map-drafting-field");
  const label = text("label", words, "map-scan-label");
  const input = field === "purpose" ? text("textarea", part.purpose) : text("input", "");
  input.id = fieldId(part.id, field);
  input.name = field;
  input.setAttribute("autocomplete", "off");
  if (input instanceof HTMLInputElement) input.setAttribute("value", part[field]);
  // The writer's words are not checked for spelling as the person's own are.
  input.spellcheck = false;
  input.readOnly = readOnly;
  label.htmlFor = input.id;
  input.addEventListener("change", () => acts.edit(part.id, field, input.value));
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

// A zone's card (spec #855): where it stands, its fields and its flag; a zone has no tier, and its text is never redrafted.
function zoneCardOf(zone: Zone, parts: Part[], draft: MapDraft, acts: DraftActs): HTMLElement {
  const stage = partStage(draft, zone.id);
  const card = text("section", "", "map-drafting-part map-drafting-zone");
  card.dataset.id = zone.id;
  card.dataset.key = `draft zone ${zone.id}`;
  const what = `A zone of ${listed(parts.map((part) => part.name))}`;
  card.setAttribute("aria-label", what);
  const head = text("p", "", "map-drafting-head");
  head.append(text("span", what), text("span", stageWords(stage, draft, zone.id), `map-drafting-state ${stage}`));
  const wait = writing(stage);
  card.append(head, fieldOf(zone, "name", "Name", wait, acts), fieldOf(zone, "caption", "Caption", wait, acts), fieldOf(zone, "purpose", "Purpose", wait, acts));
  const flag = flagOf(draft, zone.id);
  if (flag) card.append(flag);
  return card;
}

// A part's card: where it stands, its fields, its flag, its tier and Redraft this part.
function cardOf(part: Part, draft: MapDraft, acts: DraftActs): HTMLElement {
  const stage = partStage(draft, part.id);
  const card = text("section", "", "map-drafting-part");
  card.dataset.id = part.id;
  card.dataset.key = `draft part ${part.id}`;
  card.setAttribute("aria-label", part.paths.join(", ") || part.id);
  const head = text("p", "", "map-drafting-head");
  const where = text("code", part.paths.join(", ") || part.id);
  where.setAttribute("translate", "no");
  head.append(where, text("span", stageWords(stage, draft, part.id), `map-drafting-state ${stage}`));
  const wait = writing(stage);
  card.append(head, fieldOf(part, "name", "Name", wait, acts), fieldOf(part, "caption", "Caption", wait, acts), fieldOf(part, "purpose", "Purpose", wait, acts));
  const flag = flagOf(draft, part.id);
  if (flag) card.append(flag);
  const foot = text("div", "", "map-drafting-foot");
  const label = text("label", "Tier", "map-scan-label");
  const pick = text("select", "", "map-scan-pick");
  pick.id = fieldId(part.id, "tier");
  pick.name = "tier";
  label.htmlFor = pick.id;
  for (const [tier, words] of tiers) {
    const option = Object.assign(text("option", words), { value: tier });
    if (tier === part.tier) option.setAttribute("selected", "");
    pick.append(option);
  }
  pick.addEventListener("change", () => acts.edit(part.id, "tier", pick.value));
  const redraft = pressable(text("button", "Redraft this part", "btn small"), null, () => {
    if (!isUnavailable(redraft)) acts.redraft(part.id);
  });
  redraft.dataset.key = `draft redraft ${part.id}`;
  const why = busy(stage) ? "This part is being written or checked: redraft it once its reviewer answers" : null;
  availability(redraft, "Write this part again, with its flag as input; its reviewer checks it again, and Accept locks until it answers", why);
  foot.append(label, pick, redraft);
  card.append(foot);
  return card;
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

// The panel: how far the draft is, the failed groups, the Core line, a card a part, each zone's before its parts', what the writers left out,
// Accept and Discard.
function panelOf(draft: MapDraft, doc: Doc, acts: DraftActs): HTMLElement {
  const panel = text("aside", "", "map-scan-panel map-drafting-panel");
  panel.setAttribute("aria-label", "Map draft");
  const said = (line: string, className: string, key: string) => {
    const node = text("p", line, className);
    node.dataset.key = key;
    return node;
  };
  const progress = said(draftProgress(draft, doc.parts.map((part) => part.id)), "map-drafting-progress", "draft progress");
  progress.setAttribute("role", "status");
  panel.append(
    said("Map draft", "map-empty-title", "draft title"),
    said("Claude Code names and describes these parts in the background, and a reviewer checks each purpose. Nothing is written to your repository until you accept.", "empty", "draft teach"),
    progress,
    ...failedOf(draft, doc, acts),
  );
  if (acts.note) {
    const note = said(`That did not go through: ${acts.note}. Try it again.`, "map-scan-why", "draft note");
    note.setAttribute("role", "status");
    panel.append(note);
  }
  // A zone's card comes in its first part's place, its parts' cards after it, as the canvas puts a frame before its plates.
  const of = zoneOf(doc);
  const shown = new Set<string>();
  const cards = doc.parts.flatMap((part) => {
    const zone = doc.zones.find((each) => each.id === of[part.id]);
    if (!zone) return [cardOf(part, draft, acts)];
    if (shown.has(zone.id)) return [];
    shown.add(zone.id);
    const parts = doc.parts.filter((each) => of[each.id] === zone.id);
    return [zoneCardOf(zone, parts, draft, acts), ...parts.map((each) => cardOf(each, draft, acts))];
  });
  panel.append(said(coreLine, "map-scan-note map-drafting-core", "draft core"), ...cards);
  if (draft.not_written.length) {
    const left = text("div", "", "map-drafting-left");
    left.dataset.key = "draft left out";
    const list = text("ul", "", "map-drafting-cites");
    list.append(...draft.not_written.map((item) => text("li", `${item.what}: ${item.why}`)));
    left.append(text("p", "The writers left these out rather than guess:", "map-scan-note"), list);
    panel.append(left);
  }
  panel.append(actionsOf(draft, doc.zones.length > 0, acts));
  return panel;
}

// Accept's two ways out, both locked until every reviewer answered: Write is the main one, with the line on what it adds; Open a draft PR
// writes nothing to the checkout and is muted while `gh` cannot open one. Both wait while a draft PR is being opened. Then Discard. `zoned`
// says the skeleton has zones, whose purposes a reviewer checks too.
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
  availability(write, `Accept the map: write ${draft.path} into your checkout, uncommitted`, locked);
  const uncommitted = text("p", "It adds an uncommitted file to your checkout, like a CLAUDE.md: commit it the way you commit anything.", "map-drafting-uncommitted");
  uncommitted.dataset.key = "draft uncommitted";
  const pr = pressable(text("button", acts.opening ? openingWords : "Open a draft PR", "btn"), null, () => {
    if (!isUnavailable(pr)) acts.openPr();
  });
  pr.dataset.key = "draft pr";
  const prWords = "Accept the map as a draft PR on a new branch, writing nothing to your checkout; it shows from plotkeeper's copy until the PR merges";
  availability(pr, prWords, locked ?? draft.pr_muted);
  const discard = pressable(text("button", "Discard", "btn"), null, async () => {
    const lost = "The Map draft's names, captions and purposes and your edits are thrown away, and its runs stop. The scan stays, to draft again.";
    if (await confirmed({ heading: "Discard the Map draft?", lost, verb: "Discard draft" })) acts.discard();
  });
  discard.dataset.key = "draft discard";
  hint(discard, "Throw the Map draft away and return to the scan");
  actions.append(write, uncommitted, pr, discard);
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
  for (const field of screen.querySelectorAll<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>(".map-drafting-part :is(input, textarea, select)")) {
    if (field === document.activeElement) continue;
    if (field instanceof HTMLSelectElement) field.value = field.querySelector("option[selected]")?.getAttribute("value") ?? field.value;
    else field.value = field.defaultValue;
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
  const panel = panelOf(draft, doc, acts);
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
