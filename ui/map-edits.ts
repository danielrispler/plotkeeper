// Light edits on a part's card and the pending edits bar (spec danielrispler/plotkeeper#1092, "Light edits" and "Pending edits"; ticket #1103).
// A part's card, outside scrubbing, offers Rename (inline), Merge into… (a select of the other parts), Split by subfolders and Leave off the
// map. Each goes through the map-edit command (`map_edit`), which recomputes the import links, then shows the edit toast with an Undo
// (`map_edits_undo`); there are no hand-drawn links. A map on the default branch with edits kept over it shows the bar: "N edits not in the
// repo", Open a PR, Write to checkout and Discard. Once written, the default branch's map still wins the read order, so the edits stay drawn
// over it until it holds them: the bar then says so and offers Commit map (`map_git_commit`) while the file is not committed. Neither imports
// `map.ts`: what draws the map again is given to each.

import { availability, confirmed, failure, hint, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import { counted, whichMap } from "./map-model.js";
import { hideEditToast, showEditToast, unsaved } from "./toast.js";
import type { MapEdit, MapState, PendingEdits, WhichMap } from "./types.js";

type Named = { id: string; name: string };
// The map an edit is made on.
type OnScreen = Pick<MapState, "project" | "personal">;

/** What an edit did, in the names the person sees: the edit toast's words. */
export function editedWords(edit: MapEdit, parts: Named[]): string {
  const name = (id: string) => parts.find((part) => part.id === id)?.name ?? id;
  switch (edit.kind) {
    case "set-text":
      return `Updated the ${edit.name !== undefined ? "name" : edit.caption !== undefined ? "caption" : "purpose"} for ${name(edit.part)}`;
    case "rename":
      return `Renamed ${name(edit.part)} to ${edit.name}`;
    case "merge":
      return `Merged ${name(edit.part)} into ${name(edit.into)}`;
    case "split":
      return `Split ${name(edit.part)} by its subfolders`;
    case "leave-off":
      return `Took ${name(edit.part)} off the map`;
    default:
      return "Edited the map";
  }
}

/** The bar's line: how many edits are kept, where they are (the checkout's file, written or committed), and the draft PR proposing them while it is open. */
export function pendingWords(edits: PendingEdits): string {
  const where = edits.committed ? "committed in your checkout, not on the default branch yet" : edits.written ? "written to your checkout, not committed" : "not in the repo";
  const words = `${counted(edits.count, "edit", "edits")} ${where}`;
  return edits.pr === null ? words : `${words}, proposed on PR #${edits.pr}`;
}

// Whether the shown map may be edited at all: read from the default branch or the checkout, not a PR's copy.
export const editable = (state: MapState) => state.status === "loaded" && (state.from === "checkout" || state.from === "default-branch");

// Rename: its button turns into a focused field in place; Enter or leaving the field applies a changed name, Esc keeps the old one.
function renameButton(part: Named, apply: (name: string) => void): HTMLElement {
  const rename: HTMLElement = pressable(text("button", "Rename", "btn quiet small"), null, () => {
    const field = text("input", "", "field small sheet-rename");
    field.value = part.name;
    field.name = "name";
    field.autocomplete = "off";
    field.setAttribute("aria-label", `New name for ${part.name}`);
    let over = false;
    const finish = (keep: boolean) => {
      if (over) return;
      over = true;
      const name = field.value.trim();
      field.replaceWith(rename);
      if (keep && name && name !== part.name) apply(name);
      else rename.focus();
    };
    field.addEventListener("keydown", (event) => {
      // An Enter that confirms an IME's conversion (`isComposing`, or Safari's keyCode 229) is not the person's apply.
      if (event.key === "Enter") {
        event.preventDefault();
        if (!event.isComposing && event.keyCode !== 229) finish(true);
      }
      if (event.key === "Escape") {
        event.stopPropagation();
        finish(false);
      }
    });
    field.addEventListener("blur", () => finish(true));
    rename.replaceWith(field);
    field.focus();
    field.select();
  });
  return rename;
}

// The draft and the live sheet share the same write and Undo. A failed
// refresh after a successful write must never offer to send it again.
export async function applyMapEdit(state: OnScreen, edit: MapEdit, parts: Named[], done: () => Promise<unknown>) {
  const { project } = state;
  const which = whichMap(state);
  const result = await invoke("map_edit", { project, which, edit });
  const undo = async () => {
    try {
      await invoke("map_edits_undo", { project, which });
      hideEditToast();
    } catch (why) {
      unsaved("map_edits_undo", `Undo did not apply: ${messageOf(why)}`)(why);
    }
    await done().catch(failure("map"));
  };
  showEditToast(editedWords(edit, parts), () => void undo());
  await done().catch(failure("map"));
  return result;
}

export const setMapTier = (project: string, part: string, tier: string) => invoke("map_set_tier", { project, part, tier });

/**
 * The card's row of light edits for `part`: it applies at once, shows the Undo toast, and runs `done` to draw the map again. A refused edit
 * says why in the error toast and changes nothing.
 */
export function partEditActions(state: OnScreen, part: Named, parts: Named[], done: () => Promise<unknown>): HTMLElement {
  const row = text("div", "", "sheet-edits");
  row.setAttribute("role", "group");
  row.setAttribute("aria-label", `Edit ${part.name}`);
  row.dataset.key = `edits ${part.id}`;
  const run = (edit: MapEdit) => applyMapEdit(state, edit, parts, done).catch((why: unknown) => {
    unsaved("map_edit", `That edit did not apply: ${messageOf(why)}`)(why);
  });
  const rename = renameButton(part, (name) => void run({ kind: "rename", part: part.id, name }));
  hint(rename, "Change this part's name in the map");
  const merge = text("select", "", "field small sheet-merge");
  merge.name = "merge";
  merge.setAttribute("aria-label", `Merge ${part.name} into another part`);
  const option = (words: string, value: string) => Object.assign(text("option", words), { value });
  merge.append(option("Merge into…", ""), ...parts.filter((each) => each.id !== part.id).map((each) => option(each.name, each.id)));
  merge.addEventListener("change", () => {
    const into = merge.value;
    merge.value = "";
    if (into) void run({ kind: "merge", part: part.id, into });
  });
  const split = pressable(text("button", "Split by subfolders", "btn quiet small"), null, () => void run({ kind: "split", part: part.id }));
  hint(split, "Break this part into one part for each of its subfolders");
  const off = pressable(text("button", "Leave off the map", "btn quiet small"), null, () => void run({ kind: "leave-off", part: part.id }));
  hint(off, "Take this part off the map and ignore its paths");
  row.append(rename, merge, split, off);
  return row;
}

// The bar's notes: where each older map that Write to checkout replaced is kept, each edit dropped when the default branch's map moved, and
// why the last press did not go through.
function notesOf(edits: PendingEdits, why: string | null): HTMLElement[] {
  const noted = (words: string, key: string) => {
    const line = text("p", words, "map-scan-sub");
    line.dataset.key = key;
    return line;
  };
  const notes = [
    ...(edits.kept ?? []).map((path, i) => noted(`The system-map.json that was in your checkout is kept at ${path}`, `edits kept ${i}`)),
    ...edits.notes.map((note, i) => noted(`An edit was dropped: ${note}`, `edits note ${i}`)),
  ];
  if (!why) return notes;
  const refused = text("p", `That did not go through: ${why}`, "map-scan-why");
  refused.dataset.key = "edits why";
  refused.setAttribute("role", "status");
  return [...notes, refused];
}

// Commit map for the file Write to checkout wrote: `run` commits it unless the button is muted by `waiting`.
function commitButton(busy: boolean, waiting: string | null, run: () => void): HTMLElement {
  const commit = pressable(text("button", busy ? "Committing…" : "Commit map", "btn small primary"), null, () => {
    if (!isUnavailable(commit)) run();
  });
  commit.dataset.key = "edits commit";
  availability(commit, "Commit the system-map.json written in your checkout, and the setup files plotkeeper wrote, with your git identity. Nothing is pushed, and your other changes stay as they are.", waiting);
  return commit;
}

// What the bar's press is doing, and why the last one did not go through; the bar is patched, so its listeners read this module's state.
type Press = { project: string; busy: "pr" | "write" | "discard" | "commit" | null; note: string | null };
let press: Press | null = null;
// What each bar last drew: a press reads the project and the edits from it, since `patch` keeps the first draw's listener.
type Shown = { state: MapState; edits: PendingEdits; done: (project: string) => void };
const shownBars = new WeakMap<HTMLElement, Shown>();

// The bar in `box` drawn again with what it last showed.
function redrawBar(box: HTMLElement) {
  const shown = shownBars.get(box);
  if (shown) drawEdits(box, shown.state, shown.done);
}

// A press of the bar in `box`, which showed `shown` when pressed: `run` on its project, one press at a time; the map is read again once it
// is over.
function pressBar(box: HTMLElement, shown: Shown | undefined, which: NonNullable<Press["busy"]>, run: (on: { project: string; which: WhichMap }) => Promise<unknown>) {
  if (press?.busy || !shown) return;
  const { project } = shown.state;
  const now: Press = { project, busy: which, note: null };
  press = now;
  redrawBar(box);
  run({ project, which: whichMap(shown.state) })
    .catch((why: unknown) => {
      failure(which === "commit" ? "map_git_commit" : `map_edits_${which}`)(why);
      now.note = messageOf(why);
    })
    .finally(() => {
      now.busy = null;
      shown.done(project);
      if (press === now) redrawBar(box);
    });
}

/**
 * Draws the pending edits bar into `box` for `state`: hidden unless a map on the default branch has edits kept over it, or notes of edits
 * dropped as it moved, which Discard clears. `done` runs once a press is over, whatever it did, to read the map again. The server refuses
 * Open a PR with its reason (an open PR, nothing to propose), and the bar says it.
 */
export function drawEdits(box: HTMLElement, state: MapState | null, done: (project: string) => void) {
  const edits = state?.status === "loaded" && state.from === "default-branch" ? state.edits : null;
  if (!state || !edits || (edits.count === 0 && edits.notes.length === 0)) {
    shownBars.delete(box);
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  shownBars.set(box, { state, edits, done });
  const mine = press?.project === state.project ? press : null;
  const busy = mine?.busy ?? null;
  box.hidden = false;
  box.setAttribute("aria-busy", String(busy !== null));
  const waiting = busy ? "Wait until the press on its way is done" : null;
  const go = (which: NonNullable<Press["busy"]>, run: Parameters<typeof pressBar>[3]) => pressBar(box, shownBars.get(box), which, run);
  // Written to the checkout and not committed, the file's Commit map leads; written, Write to checkout has nothing left to do. With no edit
  // left, only Discard of the notes is.
  const uncommitted = Boolean(edits.written && !edits.committed);
  const pr = pressable(text("button", busy === "pr" ? "Opening the PR…" : "Open a PR", uncommitted ? "btn small" : "btn small primary"), null, () => {
    if (!isUnavailable(pr)) go("pr", (on) => invoke("map_edits_pr", on));
  });
  pr.dataset.key = "edits pr";
  availability(pr, "Open a draft PR with the map these edits make, on a new branch, writing nothing to your checkout", waiting);
  const write = pressable(text("button", busy === "write" ? "Writing…" : "Write to checkout", "btn small"), null, () => {
    if (!isUnavailable(write)) go("write", (on) => invoke("map_edits_write", on));
  });
  write.dataset.key = "edits write";
  availability(write, "Write system-map.json into your checkout, uncommitted; these edits stay shown here until the default branch holds them", waiting);
  const commit = commitButton(busy === "commit", waiting, () => go("commit", ({ project }) => invoke("map_git_commit", { project })));
  const discard = pressable(text("button", "Discard", "btn small"), null, async () => {
    // What the bar shows at the press, before the ask: it may show another project once the ask is answered.
    const pressed = shownBars.get(box);
    if (isUnavailable(discard) || !pressed) return;
    if (await confirmed(discardAsk(pressed.edits))) pressBar(box, pressed, "discard", (on) => invoke("map_edits_discard", on));
  });
  discard.dataset.key = "edits discard";
  availability(discard, edits.count ? "Delete these edits; the map goes back to the default branch's" : "Clear these notes", waiting);
  const line = text("p", edits.count ? pendingWords(edits) : "No pending edits left", "map-pending-line");
  line.dataset.key = "edits line";
  const actions = text("div", "", "map-pending-actions");
  actions.dataset.key = "edits actions";
  const ways = edits.count === 0 ? [] : uncommitted ? [commit, pr] : edits.written ? [pr] : [pr, write];
  actions.append(...ways, discard);
  const shown: HTMLElement[] = [line, actions];
  shown.push(...notesOf(edits, mine?.note ?? null));
  patch(box, shown);
}

// What Discard asks before it deletes `edits`, as the bar shows them now.
function discardAsk(edits: PendingEdits) {
  if (edits.count === 0) return { heading: "Clear the notes?", lost: "The notes of the edits that were dropped are cleared. The map does not change.", verb: "Clear notes" };
  const kept = edits.written ? " The system-map.json written in your checkout stays as it is." : "";
  const lost = `The ${counted(edits.count, "edit", "edits")} plotkeeper keeps over the default branch's map are deleted. The map goes back to what the default branch holds.${kept}`;
  return { heading: "Discard the pending edits?", lost, verb: "Discard edits" };
}
