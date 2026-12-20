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
  map: string | null;
};

// The checkout has no persistent map id. Pin the exact saved bytes without
// duplicating the repository's entire map in local storage.
export async function mapIdentity(source: string): Promise<string> {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(source));
  return Array.from(new Uint8Array(bytes), byte => byte.toString(16).padStart(2, "0")).join("");
}

export async function retryProblem(edit: FieldEdit, state: Pick<MapState, "project" | "from" | "source" | "user">): Promise<string | null> {
  if (edit.project !== state.project) return "Different project";
  if (state.from !== "checkout" || !state.source) return "Map changed or replaced";
  if (!edit.map) return "Cannot verify the saved map";
  const doc = parseMap(state.source);
  if (!doc.ok) return "Cannot read the saved map";
  const part = doc.parts.find(item => item.id === edit.part);
  if (!part) return "Part removed";
  if (JSON.stringify(part.paths) !== JSON.stringify(edit.paths)) return "Part replaced";
  if (part.name !== edit.name) return "Part renamed";
  const now = edit.field === "tier" ? effectiveTier(part, state.user.tiers) : part[edit.field];
  if (now !== edit.before) return `The ${edit.field} changed`;
  return edit.map === await mapIdentity(state.source) ? null : "Map changed or replaced";
}

type Held = FieldEdit & { id: string; reason: string };
const byProject = new Map<string, Held[]>();
const temporary = new Set<string>();
const key = (project: string) => "plotkeeper.map.unsaved." + project;
let shown: string | null = null;

function held(project: string): Held[] {
  const known = byProject.get(project);
  if (known) return known;
  let edits: Held[] = [];
  try {
    const stored = JSON.parse(localStorage.getItem(key(project)) ?? "[]");
    if (Array.isArray(stored)) edits = stored.filter(edit => edit?.project === project && typeof edit.value === "string");
  } catch {
    temporary.add(project);
  }
  byProject.set(project, edits);
  return edits;
}

function persist(project: string) {
  const edits = held(project);
  try {
    if (edits.length) localStorage.setItem(key(project), JSON.stringify(edits));
    else localStorage.removeItem(key(project));
    temporary.delete(project);
  } catch {
    temporary.add(project);
  }
  if (project === shown) drawUnsaved(project);
}

function remove(edit: Held) {
  const edits = held(edit.project);
  const index = edits.indexOf(edit);
  if (index >= 0) edits.splice(index, 1);
  persist(edit.project);
}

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
  const result = await applyMapEdit(project, { kind: "set-text", part, [field]: value }, [{ id: part, name: edit.name }], refresh);
  return result.map;
}

// Only the server's receipt for this build may bind a refusal to a
// checkout. Never adopt whatever map happens to be open on a later visit.
export class BuildEdits {
  private saved?: string | null;
  private waiting = new Set<Held>();

  get finished() { return this.saved !== undefined; }

  receipt(draft: MapDraft | null) {
    if (this.finished) return;
    if (draft?.save?.state === "appeared") this.saved = null;
    if (draft?.save?.state !== "saved") return;
    this.saved = draft.map;
    for (const edit of this.waiting) void this.bind(edit);
    this.waiting.clear();
  }

  private async bind(edit: Held) {
    if (!this.saved) return;
    edit.map = await mapIdentity(this.saved);
    persist(edit.project);
  }

  hold(edit: FieldEdit, reason: string) {
    const item = { ...edit, id: crypto.randomUUID(), reason };
    held(edit.project).push(item);
    persist(edit.project);
    if (!this.finished) this.waiting.add(item);
    else void this.bind(item);
  }

  async late(edit: FieldEdit, refresh: () => Promise<void>) {
    const reason = unsupported(edit);
    if (reason) return this.hold(edit, reason);
    if (!this.finished) this.receipt(await invoke("map_draft", { project: edit.project }));
    const state = await invoke("map_state", { project: edit.project, fetch: false });
    if (!this.saved || state.project !== edit.project || state.from !== "checkout" || state.source !== this.saved) {
      return this.hold(edit, "Map changed or replaced");
    }
    const updated = await apply(edit, refresh);
    if (updated) this.saved = updated;
  }
}

let reload: () => Promise<void>;
const busy = new Set<Held>();

async function retry(edit: Held) {
  if (busy.has(edit) || shown !== edit.project) return;
  busy.add(edit);
  drawUnsaved(shown);
  try {
    const state = await invoke("map_state", { project: edit.project, fetch: false });
    const problem = await retryProblem(edit, state);
    if (shown !== edit.project) return;
    if (problem) edit.reason = problem;
    else {
      await apply(edit, reload);
      remove(edit);
      return;
    }
  } catch (error) {
    edit.reason = messageOf(error);
  } finally {
    busy.delete(edit);
    persist(edit.project);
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
    availability(button, tip, label !== "Copy" && busy.has(edit) ? "Checking this edit…" : null);
    actions.append(button);
  };
  action("Copy", "Copy your original text to the clipboard", () => copyText(edit.value));
  if (!unsupported(edit) && edit.map) action("Try again", "Check this field and apply your edit if it is unchanged", () => void retry(edit));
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
