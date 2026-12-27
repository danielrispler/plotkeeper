// The free check's chip and Place (spec danielrispler/plotkeeper#1092, "The free check and the chip"; ticket #1102). After a turn end, or a
// focus once a local commit moved `HEAD`, the server lists the checkout's files, and `MapState.new_files` gives the ones no part of the shown
// map owns, by folder, each placed by the scan's rule with its reason. The head's chip says "N new files not on the map · Place"; its press
// opens the rows under the head, a picker each (Off the map, Its own part, or into a part of the map), and Place them sends their edits one
// by one through the map-edit command (`map_edit`), so a committed map gets pending edits; the map is read again once they are in. Nothing
// here starts a run. The panel is patched, so its listeners read the row and the project from the node and this module's `placing`.

import { availability, failure, hint, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import { lawMap } from "./law-draft.js";
import { counted, parseMap, whichMap } from "./map-model.js";
import { type PlacedRow, placedEdits, placedRows } from "./map-scan.js";
import type { MapState } from "./types.js";

// The Place panel of one of a project's maps (`lawMap`): whether it is open, the rows' choices the person changed, by folder, whether Place them is on its way,
// and why the last one stopped short.
type Placing = { project: string; map: string; open: boolean; choices: Record<string, string>; busy: boolean; note: string | null };
let placing: Placing | null = null;
// What the draw needs again when a press redraws.
let last: { chip: HTMLElement; panel: HTMLElement; state: MapState | null; now: boolean; placed: (project: string) => void } | null = null;

// The chip's words for `count` new files.
const newFilesWords = (count: number) => `${counted(count, "new file", "new files")} not on the map`;

const redraw = () => last && drawNewFiles(last.chip, last.panel, last.state, last.now, last.placed);

// The rows of the shown map's new files, each on the person's choice, else the rule's.
function rowsOf(state: MapState): PlacedRow[] {
  const chosen = placing?.project === state.project ? placing.choices : {};
  return placedRows(state.new_files ?? []).map((row) => ({ ...row, choice: chosen[row.folder] ?? row.place }));
}

/**
 * Draws the chip into `chip` and the Place panel into `panel` for `state`'s new files; neither shows while the map does not show now (`now`:
 * no past commit, no Timeline moment) or nothing is new. `placed` runs once Place them is done, whether or not each edit went in, to read the
 * map again.
 */
export function drawNewFiles(chip: HTMLElement, panel: HTMLElement, state: MapState | null, now: boolean, placed: (project: string) => void) {
  last = { chip, panel, state, now, placed };
  const loaded = state?.status === "loaded" && now ? state : null;
  if (placing && !placing.busy && (placing.project !== loaded?.project || placing.map !== lawMap(loaded))) placing = null;
  const rows = loaded ? rowsOf(loaded) : [];
  const count = rows.reduce((sum, row) => sum + row.files.length, 0);
  chip.hidden = count === 0;
  if (!loaded || count === 0) {
    chip.replaceChildren();
    panel.hidden = true;
    panel.replaceChildren();
    return;
  }
  const open = placing?.project === loaded.project && placing.open;
  const button = pressable(text("button", "", "btn small map-new-files-chip"), null, () => {
    const state = last?.state;
    if (!state) return;
    const { project } = state;
    const opening = !(placing?.project === project && placing.open);
    placing = placing?.project === project ? { ...placing, open: opening } : { project, map: lawMap(state), open: opening, choices: {}, busy: false, note: null };
    redraw();
    // The rows come in answer to the press, so the focus goes to the first of them.
    if (opening) last?.panel.querySelector<HTMLElement>("select")?.focus();
  });
  button.dataset.key = "new files chip";
  button.setAttribute("aria-controls", panel.id);
  button.setAttribute("aria-expanded", String(open));
  // The dot is only a separator: a screen reader reads the words either side of it.
  const dot = text("span", " · ", "map-new-files-dot");
  dot.setAttribute("aria-hidden", "true");
  button.append(newFilesWords(count), dot, "Place");
  hint(button, "Files in your checkout that no part of the map owns. Place them by the scan's rule, which you can change for each folder");
  patch(chip, [button]);
  panel.hidden = !open;
  if (!open) return panel.replaceChildren();
  patch(panel, panelNodes(loaded, rows));
}

// A folder's row: its name, file count and reason (or "Your choice"), and its labelled picker, sent as soon as it changes.
function rowNode(row: PlacedRow, i: number, parts: { id: string; name: string }[], busy: boolean): HTMLElement {
  const node = text("div", "", "map-scan-row");
  node.dataset.key = `place ${row.folder}`;
  const what = text("div", "", "map-scan-what");
  const label = row.folder ? row.folder.slice(0, -1) : "Root files";
  const name = text("code", label, "map-scan-name");
  name.setAttribute("translate", "no");
  what.append(name, text("span", counted(row.files.length, "file", "files"), "map-scan-count"), text("p", row.choice === row.place ? row.reason : "Your choice", "map-scan-sub"));
  const pick = text("select", "", "field map-scan-placed-pick");
  pick.id = `map-place-pick-${i}`;
  pick.name = "place";
  pick.dataset.folder = row.folder;
  pick.disabled = busy;
  const option = (words: string, value: string) => Object.assign(text("option", words), { value, defaultSelected: value === row.choice });
  pick.append(option("Off the map", "off"), option("Its own part", "new"), ...parts.map((part) => option(`Into ${part.name}`, part.id)));
  pick.addEventListener("change", () => {
    if (!placing) return;
    placing.choices = { ...placing.choices, [pick.dataset.folder ?? ""]: pick.value };
    redraw();
  });
  const named = text("label", `Where ${label} goes`, "visually-hidden");
  named.htmlFor = pick.id;
  node.append(what, named, pick);
  return node;
}

// The panel: its line, a row a folder (its name, file count, reason and picker), then Place them, Not now and why the last Place stopped.
function panelNodes(state: MapState, rows: PlacedRow[]): HTMLElement[] {
  const busy = placing?.busy ?? false;
  const doc = state.source ? parseMap(state.source) : null;
  const parts = doc?.ok ? doc.parts : [];
  const line = text("p", "Each folder goes where it most likely belongs. Change any, then place them.", "map-scan-sub map-place-line");
  line.dataset.key = "place line";
  const list = text("div", "", "map-place-rows");
  list.dataset.key = "place rows";
  list.append(...rows.map((row, i) => rowNode(row, i, parts, busy)));
  const go = pressable(text("button", busy ? "Placing…" : "Place them", "btn small primary"), null, () => {
    if (!isUnavailable(go)) placeThem();
  });
  go.dataset.key = "place go";
  availability(go, "Put each folder where its row says: a map on the default branch keeps them as pending edits, a checkout map's file is rewritten", busy ? "The folders are being placed" : null);
  const later = pressable(text("button", "Not now", "btn small quiet"), null, () => {
    if (!placing || placing.busy) return;
    placing.open = false;
    redraw();
    last?.chip.querySelector<HTMLElement>("button")?.focus();
  });
  later.dataset.key = "place later";
  hint(later, "Close the rows; the chip stays until the files are on the map");
  const actions = text("div", "", "map-pending-actions");
  actions.dataset.key = "place actions";
  actions.append(go, later);
  const shown = [line, list, actions];
  if (placing?.note) {
    const note = text("p", `Not every folder was placed: ${placing.note}. Try it again.`, "map-scan-why");
    note.dataset.key = "place note";
    note.setAttribute("role", "status");
    shown.push(note);
  }
  return shown;
}

// Place them: the rows' edits, one map edit at a time, each on the map the one before it left; a refused edit stops the rest, with why.
function placeThem() {
  const state = last?.state;
  if (!state || !placing || placing.project !== state.project || placing.busy) return;
  const press = placing;
  const edits = placedEdits(rowsOf(state));
  press.busy = true;
  press.note = null;
  redraw();
  const project = state.project;
  void (async () => {
    for (const edit of edits) {
      try {
        await invoke("map_edit", { project, which: whichMap(state), edit });
      } catch (why) {
        failure("map_edit")(why);
        press.note = messageOf(why);
        break;
      }
    }
    press.busy = false;
    if (press.note === null) {
      // The chip and the rows go with the files: the focus goes to the map, not to the page's body.
      if (last?.panel.contains(document.activeElement)) document.getElementById("map")?.focus();
      if (placing === press) placing = null;
    }
    redraw();
    last?.placed(project);
  })();
}
