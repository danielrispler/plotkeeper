import { availability, held, hint, invoke, isUnavailable, keyed, messageOf, newest, patch, pressable, text } from "./dom.js";
import { estimateLine } from "./run-cost.js";
import type { DraftedLaw, LawDraft, LawFill } from "./types.js";

function liveNote(tag: "p" | "span", className: string) {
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
  list: HTMLElement, rows: Map<string, ReturnType<typeof draftedLawRow>>, laws: DraftedLaw[],
  project: string, refresh: () => Promise<void>,
) {
  const next = laws.map((law) => {
    const row = rows.get(law.id) ?? draftedLawRow(project, law, refresh);
    row.update(law);
    return [law.id, row] as const;
  });
  rows.clear();
  for (const [id, row] of next) rows.set(id, row);
  patch(list, [...rows.values()].map((row) => held(row.node)));
}

export function partLawDraft(project: string, part: string) {
  const node = text("div", "", "sheet-law-draft");
  const actions = text("div", "", "law-draft-actions");
  const laws = text("ul", "", "drafted-laws");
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
  node.append(actions, refusalNote, status, laws);
  let targets = new Set<string>();

  function draw() {
    const fill = draft?.fills.find((fill) => fill.part === part);
    const unavailable = readError || draft?.muted || (busy || fill?.state === "running" ? "A fill is already running" : draft ? null : "Reading law draft availability");
    availability(start, "Propose laws for this part and its outgoing import links", unavailable);
    const cost = estimateLine(draft?.estimate, "", "span");
    estimate.replaceChildren(...(cost ? [cost] : []));
    patch(status, fillStatus(fill, busy, readError || draft?.muted));
    updateRows(laws, rows, (draft?.laws ?? []).filter((law) => targets.has(law.target)), project, refresh);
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
    project, part, node, refresh,
    busy: () => busy || [...rows.values()].some((row) => row.busy()),
    show: (on: Set<string>) => {
      targets = on;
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
  return { node, note };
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

  actions.append(
    action("Keep", "Add this law to the map on trust", () => invoke("law_draft_keep", args)).node,
    hint(edit, "Revise the sentence before deciding whether to keep it"),
    action("Drop", "Remove this proposal from the Law draft", () => invoke("law_draft_drop", args)).node,
  );
  node.append(detail, actions);
  update(law);
  return { node, update, busy: () => busy };
}
