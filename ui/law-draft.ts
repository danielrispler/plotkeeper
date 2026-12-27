import { availability, failure, held, hint, invoke, isUnavailable, keyed, messageOf, newest, patch, pressable, text } from "./dom.js";
import { openingWords } from "./map-draft.js";
import { counted, type MapDoc } from "./map-model.js";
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

/** Said over laws that wait for a press to open their PR, whose Map text review checks them. */
const uncheckedWords = (draft: LawDraft | null, laws: DraftedLaw[]) => draft?.opens_pr && laws.length ? "Checked once the PR is open" : "";

/** Runs `refresh` when another map shows than before: its laws, and what keeping one does, are its own. */
function onOtherMap(refresh: () => Promise<void>) {
  let seen: string | null = null;
  return ({ from, personal }: Pick<MapState, "from" | "personal">) => {
    const now = `${from} ${personal}`;
    if (seen !== null && seen !== now) void refresh();
    seen = now;
  };
}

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

function updateRows(
  rows: Map<string, ReturnType<typeof draftedLawRow>>, laws: DraftedLaw[], opensPr: boolean,
  project: string, refresh: () => Promise<void>,
) {
  const next = laws.map((law) => {
    const row = rows.get(law.id) ?? draftedLawRow(project, law, refresh);
    row.update(law, opensPr);
    return [law.id, row] as const;
  });
  rows.clear();
  for (const [id, row] of next) rows.set(id, row);
  return rows.values();
}

export function partLawDraft(project: string, part: string) {
  const node = text("div", "", "sheet-law-draft");
  const actions = text("div", "", "law-draft-actions");
  const laws = text("ul", "", "drafted-laws");
  const unchecked = text("p", "", "law-draft-status");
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
    void invoke("law_draft_start", { project, part }).then(refresh, (error) => {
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
    const own = (draft?.laws ?? []).filter((law) => targets.has(law.target));
    unchecked.textContent = uncheckedWords(draft, own);
    patch(laws, Array.from(updateRows(rows, own, !!draft?.opens_pr, project, refresh), (row) => held(row.node)));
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
  const shows = onOtherMap(refresh);

  return {
    project, part, node, refresh,
    busy: () => busy || [...rows.values()].some((row) => row.busy()),
    show: (on: Set<string>, state: MapState) => {
      targets = on;
      shows(state);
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

export function mapLawDraft(panel: HTMLElement, project: string, doc: LoadedDoc) {
  const title = text("h2", "Law draft", "map-update-title");
  title.id = "map-law-draft-title";
  const progress = text("progress", "", "law-draft-progress");
  progress.setAttribute("aria-label", "Drafting laws");
  const count = text("p", "", "map-update-line law-draft-count");
  const status = liveNote("div", "law-draft-status");
  const unchecked = text("p", "", "law-draft-status");
  const groups = text("ul", "", "map-update-list law-draft-parts");
  let keeping = false;
  const keep = decision("Keep all", keepWords(false).all[1], (note) => {
    if (isUnavailable(keep.button)) return;
    keeping = true;
    note.replaceChildren();
    draw();
    void invoke("law_draft_keep_all", { project }).then(showOpenedPr).then(refresh, (error) => {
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
    const words = keepWords(!!draft?.opens_pr);
    keep.button.textContent = keeping ? words.keeping[0] : words.all[0];
    availability(keep.button, words.all[1], keeping ? words.keeping[1] : null);
    unchecked.textContent = uncheckedWords(draft, laws);
    updateRows(rows, laws, !!draft?.opens_pr, project, refresh);
    patch(groups, lawDraftGroups(doc, laws, rows, names));
    if (focusInside && (panel.hidden || !panel.contains(focused) || keep.node.hidden && keep.node.contains(focused))) {
      const next = (!panel.hidden && groups.querySelector<HTMLElement>("button")) || document.getElementById("fit-map-button");
      next?.focus();
    }
  }

  async function refresh() {
    const answer = await latest(invoke("law_draft", { project })).catch(failure("law_draft"));
    if (!answer || !panel.contains(groups)) return;
    draft = answer;
    draw();
  }

  panel.replaceChildren(title, progress, count, status, unchecked, groups, keep.node);
  void refresh();
  const shows = onOtherMap(refresh);
  return {
    project, refresh,
    show(next: typeof doc, state: MapState) {
      doc = next;
      shows(state);
      draw();
    },
  };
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
  let opens = false;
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

  const keep = action("Keep", keepWords(false).one[1], () => invoke("law_draft_keep", args).then(showOpenedPr));
  function update(next: DraftedLaw, opensPr = opens) {
    current = next;
    opens = opensPr;
    const [label, words] = keepWords(opens).one;
    keep.button.textContent = label;
    hint(keep.button, words);
    edit.hidden = editing;
    patch(detail, [editing ? held(editor) : text("p", current.sentence, "drafted-law-sentence"), ...lawEvidence(current)]);
  }

  actions.append(
    keep.node,
    hint(edit, "Revise the sentence before deciding whether to keep it"),
    action("Drop", "Remove this proposal from the Law draft", () => invoke("law_draft_drop", args)).node,
  );
  node.append(detail, actions);
  update(law);
  return { node, update, busy: () => busy };
}
