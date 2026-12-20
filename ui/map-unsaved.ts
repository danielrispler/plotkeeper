import { counted, effectiveTier, parseMap } from "./map-model.js";
import type { DraftField } from "./map-draft.js";
import { copyText } from "./copy-button.js";
import { availability, element, failure, hint, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import { applyMapEdit, setMapTier } from "./map-edits.js";
import type { MapDraft, MapState } from "./types.js";

export type FieldEdit = {
  project: string;
  part: string;
  name: string;
  paths: string[] | null;
  field: DraftField;
  before: string;
  value: string;
};

// The target decides, not the rest of the map: an unrelated change, or
// another held edit applied first, never blocks this one.
export function retryProblem(edit: FieldEdit, state: Pick<MapState, "project" | "from" | "source" | "user">): string | null {
  if (edit.project !== state.project) return "Different project";
  if (state.from !== "checkout" || !state.source) return "Map changed or replaced";
  const doc = parseMap(state.source);
  if (!doc.ok) return "Cannot read the saved map";
  const part = doc.parts.find(item => item.id === edit.part);
  if (!part) return "Part removed";
  if (JSON.stringify(part.paths) !== JSON.stringify(edit.paths)) return "Part replaced";
  if (part.name !== edit.name) return "Part renamed";
  const now = edit.field === "tier" ? effectiveTier(part, state.user.tiers) : part[edit.field];
  return now === edit.before ? null : `The ${edit.field} changed`;
}

type Held = FieldEdit & { id: string; reason: string };
// The list while browser storage cannot be used: this tab's alone.
const memory = new Map<string, Held[]>();
const temporary = new Set<string>();
const key = (project: string) => "plotkeeper.map.unsaved." + project;
let shown: string | null = null;

// Read from storage each time: another tab may have held or dismissed edits.
function held(project: string): Held[] {
  if (!temporary.has(project)) {
    try {
      const stored = JSON.parse(localStorage.getItem(key(project)) ?? "[]");
      return Array.isArray(stored) ? stored.filter(edit => edit?.project === project && typeof edit.value === "string") : [];
    } catch {
      temporary.add(project);
    }
  }
  return memory.get(project) ?? [];
}

function change(project: string, edit: (edits: Held[]) => Held[]) {
  const edits = edit(held(project));
  memory.set(project, edits);
  try {
    if (edits.length) localStorage.setItem(key(project), JSON.stringify(edits));
    else localStorage.removeItem(key(project));
    temporary.delete(project);
  } catch {
    temporary.add(project);
  }
  if (project === shown) drawUnsaved(project);
}

const remove = (edit: Held) => change(edit.project, edits => edits.filter(each => each.id !== edit.id));

globalThis.addEventListener?.("storage", event => {
  if (shown && event.key === key(shown)) drawUnsaved(shown);
});

function unsupported(edit: FieldEdit) {
  if (!edit.paths) return "Zone text cannot be edited after the map is saved.";
  if (!edit.value.trim()) return "A saved field cannot be blank.";
  return null;
}

async function apply(edit: FieldEdit, refresh: () => Promise<void>) {
  const { project, part, field, value } = edit;
  if (field === "tier") {
    await setMapTier(project, part, value);
    await refresh().catch(failure("map"));
    return;
  }
  await applyMapEdit(project, { kind: "set-text", part, [field]: value }, [{ id: part, name: edit.name }], refresh);
}

// The server's receipt says when this build's draft is gone, so later
// edits go to the saved map under Try again's rule.
export class BuildEdits {
  finished = false;

  receipt(draft: MapDraft | null) {
    const state = draft?.save?.state;
    if (state === "appeared" || state === "saved") this.finished = true;
  }

  hold(edit: FieldEdit, reason: string) {
    change(edit.project, edits => [...edits, { ...edit, id: crypto.randomUUID(), reason }]);
  }

  async late(edit: FieldEdit, refresh: () => Promise<void>) {
    const reason = unsupported(edit);
    if (reason) return this.hold(edit, reason);
    if (!this.finished) this.receipt(await invoke("map_draft", { project: edit.project }));
    const state = await invoke("map_state", { project: edit.project, fetch: false });
    const problem = retryProblem(edit, state);
    if (problem) return this.hold(edit, problem);
    await apply(edit, refresh);
  }
}

let reload: () => Promise<void>;
const busy = new Set<string>();

async function retry(edit: Held) {
  if (busy.has(edit.id) || shown !== edit.project) return;
  busy.add(edit.id);
  drawUnsaved(shown);
  let reason: string | null = null;
  try {
    const state = await invoke("map_state", { project: edit.project, fetch: false });
    const problem = retryProblem(edit, state);
    if (shown !== edit.project) return;
    if (problem) reason = problem;
    else {
      await apply(edit, reload);
      remove(edit);
      return;
    }
  } catch (error) {
    reason = messageOf(error);
  } finally {
    busy.delete(edit.id);
    change(edit.project, edits => edits.map(each => (each.id === edit.id && reason ? { ...each, reason } : each)));
  }
}

function rowOf(edit: Held) {
  const row = text("section", "", "unsaved-edit");
  row.dataset.key = edit.id;
  const title = `${edit.name} · ${edit.field}`;
  row.setAttribute("aria-label", title);
  const why = text("p", edit.reason);
  why.setAttribute("role", "status");
  row.append(text("strong", title), text("p", edit.value.trim() ? edit.value : "(blank)", "unsaved-value"), why);
  const actions = text("div", "", "map-pending-actions");
  const action = (label: string, tip: string, run: () => void) => {
    const button = pressable(text("button", label, "btn small"), null, () => {
      if (!isUnavailable(button)) run();
    });
    button.dataset.key = "unsaved " + edit.id + label;
    availability(button, tip, label !== "Copy" && busy.has(edit.id) ? "Checking this edit…" : null);
    actions.append(button);
  };
  action("Copy", "Copy your original text to the clipboard", () => copyText(edit.value));
  if (!unsupported(edit)) action("Try again", "Check this field and apply your edit if it is unchanged", () => void retry(edit));
  action("Dismiss", "Forget this unsaved edit on this machine", () => remove(edit));
  row.append(actions);
  return row;
}

export function drawUnsaved(project: string | null, refresh?: () => Promise<void>) {
  if (refresh) reload = refresh;
  const note = element("map-unsaved");
  const review = element("map-review");
  const edits = project ? held(project) : [];
  const focused = review.contains(document.activeElement);
  if (shown !== project || !edits.length) {
    if (review.matches(":popover-open")) review.hidePopover();
    review.replaceChildren();
  }
  shown = project;
  note.hidden = !edits.length;
  hint(note, "Show edits kept in this browser and why they were not saved");
  const line = edits.length ? counted(edits.length, "edit", "edits") + " not saved · Review" : "";
  if (note.textContent !== line) note.textContent = line;
  const rows: HTMLElement[] = edits.map(rowOf);
  if (project && temporary.has(project) && edits.length) rows.unshift(text("p", "Browser storage unavailable. Copy your edits before reloading."));
  patch(review, rows);
  if (focused && !review.contains(document.activeElement)) {
    const next = review.querySelector("button") ?? document.querySelector<HTMLElement>("#map-body .map-canvas");
    next?.focus({ preventScroll: true });
  }
}
