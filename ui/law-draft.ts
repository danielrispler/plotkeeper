import { availability, failure, held, hint, invoke, isUnavailable, keyed, messageOf, newest, patch, pressable, text } from "./dom.js";
import { openingWords } from "./map-draft.js";
import { counted, whichMap, type MapDoc } from "./map-model.js";
import { showOpenedPr } from "./toast.js";
import { estimateLine } from "./run-cost.js";
import type { DraftedLaw, LawDraft, LawFill, MapState } from "./types.js";

/** Keep's two buttons, their hints, and Keep all's words while it runs: in a checkout or a Personal map a law joins the file at once, on the
 * default branch's only a pull request can bring it. */
const keepWords = (opensPr: boolean): Record<"one" | "all" | "keeping", [label: string, hint: string]> => opensPr
  ? {
    one: ["Open a draft PR", "Push a branch with this law on trust and open a draft PR for it"],
    all: ["Open a draft PR with all", "Push a branch with every law left here on trust and open one draft PR for them"],
    keeping: [openingWords, "The draft PR is on its way"],
  }
  : {
    one: ["Keep", "Keep this proposed law on trust"],
    all: ["Keep all", "Keep all remaining proposals on trust"],
    keeping: ["Keeping laws…", "Keeping the remaining laws"],
  };

/** Which map a page's Law draft is of: another one has laws of its own, and keeping one there can do something else. */
export const lawMap = ({ from, personal }: Pick<MapState, "from" | "personal">) => `${from} ${personal}`;

/** The map on screen, as its laws' surfaces keep it: its project, its `lawMap`, and which one a command names. */
export const lawsOf = (state: Pick<MapState, "project" | "from" | "personal">) => ({ project: state.project, map: lawMap(state), which: whichMap(state) });
type LawsOf = ReturnType<typeof lawsOf>;

function liveNote(tag: "p" | "span" | "div", className: string) {
  const note = text(tag, "", className);
  note.setAttribute("role", "status");
  return note;
}

function fillStatus(fill: LawFill | undefined, busy: boolean, reason: string | null | undefined): HTMLElement[] {
  const lines: HTMLElement[] = [];
  if (fill?.state === "opened") {
    const link = text("a", `Draft PR #${fill.number} opened`);
    if (fill.url.startsWith("https://")) link.setAttribute("href", fill.url);
    link.target = "_blank";
    link.rel = "noopener";
    lines.push(hint(keyed(link, `law-draft-pr-${fill.id}`), "Open the proposed laws on GitHub"));
  }
  const progress = busy || fill?.state === "running" ? "Drafting laws…"
    : fill?.state === "failed" ? `Drafting laws failed. ${fill.why}` : "";
  for (const words of [progress, reason]) {
    if (words) lines.push(text("span", words, "law-draft-state"));
  }
  return lines;
}

/** A list of laws and the line over it. */
const lawList = (className: string) => [text("p", "", "law-draft-status"), text("ul", "", className)] as const;

/** Draws `laws` into `rows`, and over them in `unchecked` that the Map text review of their PR checks them, while they wait for its press. */
function updateRows(
  rows: Map<string, ReturnType<typeof draftedLawRow>>, unchecked: HTMLElement, laws: DraftedLaw[], opensPr: boolean,
  project: string, refresh: () => Promise<void>,
) {
  unchecked.textContent = opensPr && laws.length ? "Checked once the PR is open" : "";
  const next = laws.map((law) => {
    const row = rows.get(law.id) ?? draftedLawRow(project, law, refresh);
    row.update(law);
    const [label, words] = keepWords(opensPr).one;
    row.keep.textContent = label;
    hint(row.keep, words);
    return [law.id, row] as const;
  });
  rows.clear();
  for (const [id, row] of next) rows.set(id, row);
  return rows.values();
}

export function partLawDraft({ project, map, which }: LawsOf, part: string) {
  const node = text("div", "", "sheet-law-draft");
  const actions = text("div", "", "law-draft-actions");
  const [unchecked, laws] = lawList("drafted-laws");
  const rows = new Map<string, ReturnType<typeof draftedLawRow>>();
  const estimate = text("span", "");
  const refusalNote = liveNote("p", "law-draft-refusal");
  const status = liveNote("p", "law-draft-status");
  let draft: LawDraft | null = null;
  let readError = "";
  let busy = false;
  const latest = newest();

  const start = pressable(text("button", "Draft laws", "quiet"), null, () => {
    if (isUnavailable(start)) return;
    busy = true;
    refusalNote.replaceChildren();
    draw();
    void invoke("law_draft_start", { project, which, part }).then(refresh, (error) => {
      refusalNote.textContent = messageOf(error);
    }).finally(() => {
      busy = false;
      draw();
    });
  });
  actions.append(start, estimate);
  node.append(actions, refusalNote, status, unchecked, laws);
  let targets = new Set<string>();

  function draw() {
    const fill = draft?.fills.find((fill) => fill.part === part);
    const reason = readError || draft?.muted || draft?.muted_parts?.[part];
    availability(start, "Propose laws for this part and its outgoing import links", reason || (busy || fill?.state === "running" ? "Already drafting laws for this part" : draft ? null : "Reading law draft availability"));
    const cost = estimateLine(draft?.estimate, "", "span");
    estimate.replaceChildren(...(cost ? [cost] : []));
    patch(status, fillStatus(fill, busy, reason));
    patch(laws, Array.from(updateRows(rows, unchecked, (draft?.laws ?? []).filter((law) => targets.has(law.target)), !!draft?.opens_pr, project, refresh), (row) => held(row.node)));
  }

  async function refresh() {
    const answer = await latest(invoke("law_draft", { project }).then(
      (value) => ({ value, error: "" }),
      (error: unknown) => ({ value: null, error: messageOf(error) }),
    ));
    if (!answer) return;
    if (!answer.error) draft = answer.value;
    readError = answer.error;
    draw();
  }

  return {
    project, map, part, node, refresh,
    busy: () => busy || [...rows.values()].some((row) => row.busy()),
    show: (on: Set<string>) => {
      targets = on;
      draw();
    },
  };
}

type LoadedDoc = Extract<MapDoc, { ok: true }>;

function paintFill(draft: LawDraft, names: Map<string, string>, progress: HTMLProgressElement, count: HTMLElement, status: HTMLElement) {
  const fills = new Map<string, [LawFill, ...LawFill[]]>();
  for (const fill of draft.fills) {
    const group = fills.get(fill.id);
    if (group) group.push(fill);
    else fills.set(fill.id, [fill]);
  }
  const running = [...fills.values()].filter(([fill]) => fill.state === "running").length;
  progress.hidden = count.hidden = running === 0;
  const progressWords = `Drafting laws: ${counted(running, "group", "groups")} left`;
  if (count.textContent !== progressWords) count.textContent = progressWords;
  const notes = [...fills.values()].flatMap((group) => {
    const [fill] = group;
    if (fill.state !== "failed") return [];
    const parts = group.map(({ part }) => names.get(part) ?? part).join(", ");
    return [keyed(text("p", `${parts} — ${fill.why}`, "map-update-line"), fill.id)];
  });
  if (draft.gone) {
    const target = draft.gone === 1 ? "its target is gone" : "their targets are gone";
    notes.push(text("p", `${counted(draft.gone, "law", "laws")} dropped because ${target}.`, "map-update-line"));
  }
  patch(status, notes);
  return running > 0;
}

function lawDraftGroups(doc: LoadedDoc, laws: DraftedLaw[], rows: Map<string, ReturnType<typeof draftedLawRow>>, names: Map<string, string>) {
  const owners = new Map(doc.parts.map((part) => [`part:${part.id}`, part.id]));
  for (const link of doc.links) if (names.has(link.from)) owners.set(`link:${link.id}`, link.from);
  const byPart = new Map<string | undefined, DraftedLaw[]>();
  for (const law of laws) {
    const owner = owners.get(law.target);
    const group = byPart.get(owner) ?? [];
    group.push(law);
    byPart.set(owner, group);
  }
  const group = (id: string, name: string, laws: DraftedLaw[]) => {
    const node = keyed(text("li", "", "law-draft-part map-update-rewrite"), id);
    const list = text("ul", "", "drafted-laws");
    for (const law of laws) {
      const row = rows.get(law.id);
      if (row) list.append(held(row.node));
    }
    node.append(text("h3", name, "map-update-name"), list);
    return node;
  };
  const parts = doc.parts.flatMap((part) => {
    const laws = byPart.get(part.id);
    return laws ? [group(`part:${part.id}`, part.name, laws)] : [];
  });
  const gone = byPart.get(undefined);
  if (gone) parts.push(group("gone", "Targets no longer on the map", gone));
  return parts;
}

function paintKeepAll(button: HTMLElement, opensPr: boolean, keeping: boolean) {
  const { all, keeping: during } = keepWords(opensPr);
  button.textContent = (keeping ? during : all)[0];
  availability(button, all[1], keeping ? during[1] : null);
}

// After a draw the focus stays in the panel, on what replaced its button, or goes to the map once the panel is empty.
function keepLawFocus(panel: HTMLElement, groups: HTMLElement, keep: HTMLElement, focused: Element | null) {
  if (!panel.hidden && panel.contains(focused) && !(keep.hidden && keep.contains(focused))) return;
  const next = (!panel.hidden && groups.querySelector<HTMLElement>("button")) || document.getElementById("fit-map-button");
  next?.focus();
}

function mapLawDraft(panel: HTMLElement, { project, map, which }: LawsOf, doc: LoadedDoc) {
  const title = text("h2", "Law draft", "map-update-title");
  title.id = "map-law-draft-title";
  const progress = text("progress", "", "law-draft-progress");
  progress.setAttribute("aria-label", "Drafting laws");
  const count = text("p", "", "map-update-line law-draft-count");
  const status = liveNote("div", "law-draft-status");
  const [unchecked, groups] = lawList("map-update-list law-draft-parts");
  let keeping = false;
  const keep = decision("Keep all", keepWords(false).all[1], (note) => {
    if (isUnavailable(keep.button)) return;
    keeping = true;
    note.replaceChildren();
    draw();
    void invoke("law_draft_keep_all", { project, which }).then(showOpenedPr).then(refresh, (error) => {
      note.textContent = messageOf(error);
    }).finally(() => {
      keeping = false;
      if (panel.contains(groups)) draw();
    });
  });
  const rows = new Map<string, ReturnType<typeof draftedLawRow>>();
  const latest = newest();
  let draft: LawDraft | null = null;

  function draw() {
    const laws = draft?.laws ?? [];
    const focused = document.activeElement;
    const focusInside = !!focused && panel.contains(focused);
    const names = new Map(doc.parts.map((part) => [part.id, part.name]));
    const running = draft && paintFill(draft, names, progress, count, status);
    panel.hidden = laws.length === 0 && !running && !draft?.all_failed;
    keep.node.hidden = laws.length === 0;
    paintKeepAll(keep.button, !!draft?.opens_pr, keeping);
    updateRows(rows, unchecked, laws, !!draft?.opens_pr, project, refresh);
    patch(groups, lawDraftGroups(doc, laws, rows, names));
    if (focusInside) keepLawFocus(panel, groups, keep.node, focused);
  }

  async function refresh() {
    const answer = await latest(invoke("law_draft", { project })).catch(failure("law_draft"));
    if (!answer || !panel.contains(groups)) return;
    draft = answer;
    draw();
  }

  return {
    project, map, refresh,
    busy: () => keeping || [...rows.values()].some((row) => row.busy()),
    open() {
      panel.replaceChildren(title, progress, count, status, unchecked, groups, keep.node);
      void refresh();
    },
    show(next: typeof doc) {
      doc = next;
      draw();
    },
  };
}

// The Law draft of the map on screen, and those left with a press on its way: why it was refused shows once their map is back.
let onMap: ReturnType<typeof mapLawDraft> | null = null;
const leftPressing = new Set<ReturnType<typeof mapLawDraft>>();

/** Draws the Law draft of `state`'s map into `panel`, or empties it with none. */
export function drawMapLaws(panel: HTMLElement, state: MapState | null, doc: LoadedDoc | null) {
  const of = state && lawsOf(state);
  if (onMap && (onMap.project !== of?.project || onMap.map !== of.map)) {
    if (onMap.busy()) leftPressing.add(onMap);
    onMap = null;
    panel.hidden = true;
    panel.replaceChildren();
  }
  if (!of || !doc) return;
  if (!onMap) {
    onMap = [...leftPressing].find((left) => left.project === of.project && left.map === of.map) ?? mapLawDraft(panel, of, doc);
    leftPressing.delete(onMap);
    onMap.open();
  }
  onMap.show(doc);
}

/** Reads the open Law draft again once `project`'s map or laws changed. */
export function refreshMapLaws(project: string) {
  if (onMap?.project === project) void onMap.refresh();
}

function lawEvidence(law: DraftedLaw): HTMLElement[] {
  const files = text("ul", "", "drafted-law-files");
  files.setAttribute("aria-label", "Cited files");
  files.append(...law.files.map((file) => {
    const entry = keyed(text("li", ""), file);
    entry.append(Object.assign(text("code", file), { translate: false }));
    return entry;
  }));
  if (!law.flag) return [files];
  const flag = text("p", `Reviewer flagged this law (${law.flag}). ${law.why ?? ""}`, "drafted-law-flag");
  return [files, flag];
}

function decision(label: string, words: string, run: (note: HTMLElement) => void) {
  const node = text("span", "", "law-draft-action");
  const note = liveNote("span", "law-draft-refusal");
  const button = pressable(text("button", label, "quiet"), null, () => run(note));
  node.append(hint(button, words), note);
  return { node, note, button };
}

let sentenceFields = 0;
function sentenceEditor() {
  const field = text("textarea", "", "field");
  field.id = `law-draft-sentence-${++sentenceFields}`;
  field.name = "sentence";
  field.autocomplete = "off";
  field.rows = 3;
  const label = text("label", "Law sentence");
  label.htmlFor = field.id;
  const editor = text("div", "", "drafted-law-editor");
  const actions = text("div", "", "law-draft-actions");
  editor.append(label, field, actions);
  return { field, editor, actions };
}

function enableDecisions(actions: HTMLElement, editorActions: HTMLElement, enabled: boolean) {
  for (const button of [...actions.querySelectorAll("button"), ...editorActions.querySelectorAll("button")]) {
    if (enabled) button.removeAttribute("aria-disabled");
    else button.setAttribute("aria-disabled", "true");
  }
}

/** The review row shared by the part sheet and the Law draft. */
export function draftedLawRow(project: string, law: DraftedLaw, refresh: () => Promise<void>) {
  const node = text("li", "", "drafted-law");
  const detail = text("div", "", "drafted-law-detail");
  const actions = text("div", "", "law-draft-actions");
  const args = { project, law: law.id };
  let busy = false;
  let editing = false;
  let current = law;
  const { field, editor, actions: editActions } = sentenceEditor();

  const action = (label: string, words: string, run: () => Promise<void>) => decision(label, words, (note) => {
    if (busy) return;
    busy = field.readOnly = true;
    enableDecisions(actions, editActions, false);
    note.replaceChildren();
    void run().then(refresh, (error) => {
      note.textContent = messageOf(error);
    }).finally(() => {
      busy = field.readOnly = false;
      enableDecisions(actions, editActions, true);
    });
  });

  const edit = pressable(text("button", "Edit", "quiet"), null, () => {
    if (busy || editing) return;
    editing = true;
    field.value = current.sentence;
    save.note.replaceChildren();
    update(current);
    field.focus();
  });
  function closeEditor() {
    editing = false;
    update(current);
    if (node.contains(document.activeElement) || document.activeElement === document.body || !document.activeElement) edit.focus();
  }
  const save = action("Save sentence", "Check and save the revised sentence", () => invoke("law_draft_edit", { ...args, sentence: field.value }).then(closeEditor));
  const cancel = pressable(text("button", "Cancel", "quiet"), null, () => { if (!busy) closeEditor(); });
  editActions.append(save.node, hint(cancel, "Close the editor and discard the changes"));

  function update(next: DraftedLaw) {
    current = next;
    edit.hidden = editing;
    patch(detail, [editing ? held(editor) : text("p", current.sentence, "drafted-law-sentence"), ...lawEvidence(current)]);
  }

  const keep = action("Keep", keepWords(false).one[1], () => invoke("law_draft_keep", args).then(showOpenedPr));
  actions.append(
    keep.node,
    hint(edit, "Revise the sentence before deciding whether to keep it"),
    action("Drop", "Remove this proposal from the Law draft", () => invoke("law_draft_drop", args)).node,
  );
  node.append(detail, actions);
  update(law);
  return { node, update, keep: keep.button, busy: () => busy };
}
