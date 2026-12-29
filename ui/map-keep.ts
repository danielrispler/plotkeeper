// Share with the team (spec #1713, decision 7): the map menu's two items and the dialog they open. The dialog lies outside the map's
// drawing, so a redraw never changes its ticks or its focus; it takes what it shows from a fresh preview at each opening.
import { availability, confirmed, failure, invoke, isUnavailable, messageOf, text } from "./dom.js";
import { element } from "./elements.js";
import { inHead } from "./map-finish.js";
import { unsaved } from "./toast.js";
import type { MapSetup, MapSetupFile, MapState } from "./types.js";

// What the dialog opened for: a Personal map, a map found at the root that Git does not track, or a Shared one.
type Form = "personal" | "root" | "shared";
// One opening of the dialog. A reply for an opening that is gone fills nothing.
type Opening = { project: string; personal: boolean; form: Form | null; muted: string | null; agent: HTMLInputElement | null; ci: HTMLInputElement | null };

let opening: Opening | null = null;
// The projects with a press on its way, by what its button said; Make it Personal again's too.
const pressing = new Map<string, string>();
const unsharing = new Set<string>();
let done: (project: string) => void = () => {};

const dialogBox = () => element("share-dialog") as HTMLDialogElement;
// The opening on screen.
const onScreen = () => (dialogBox().open ? opening : null);

/**
 * Wires the menu's two items and the dialog's buttons: `current` is the project shown, and `changed` runs once a press changed its map,
 * to read it again.
 */
export function startShare(current: () => string | null, changed: (project: string) => void) {
  done = changed;
  const menu = element("map-actions");
  element("map-share").addEventListener("click", () => {
    const project = current();
    if (project === null) return;
    // The menu gives ⋯ its focus back as it shuts, so the dialog does when it closes.
    menu.hidePopover();
    openShare(project, element("map-share").dataset.personal === "true");
  });
  element("map-unshare").addEventListener("click", async () => {
    const project = current();
    if (project === null) return;
    menu.hidePopover();
    const lost = element("map-unshare").dataset.closed === "true"
      ? "The map of your closed PR becomes your Personal map again. No file of your project changes."
      : "system-map.json leaves your project’s files and becomes your Personal map again. The agent file's line and the workflow, if they were written, stay: they are yours to undo.";
    if (!(await confirmed({ heading: "Make it Personal again?", lost, verb: "Make it Personal" }))) return;
    if (project !== current() || unsharing.has(project)) return;
    unsharing.add(project);
    try {
      await invoke("map_unshare", { project });
      done(project);
    } catch (why) {
      unsaved("map_unshare", `Could not make it Personal. ${messageOf(why)}`)(why);
    } finally {
      unsharing.delete(project);
    }
  });
  element("share-write").addEventListener("click", () => press(false));
  element("share-pr").addEventListener("click", () => press(true));
}

/** What Start over says it does to the map on screen: which one goes, and what shows after it. */
export function startOverWords({ personal, other_map: other }: Pick<MapState, "personal" | "other_map">) {
  const map = personal ? "your Personal map" : "system-map.json from your checkout";
  const [verb, then] = other === "team" ? ["show", "your team's map"] : other === "mine" ? ["show", "your Personal map"] : ["return", "to the scan"];
  return {
    hover: `Remove ${map} and ${verb} ${then}`,
    lost: `This removes ${map} and ${verb}s ${then}. ${personal ? "Your scan choices and a copy of the map are kept." : "Your scan choices and any backup are kept."}`,
  };
}

/**
 * The menu's items for the map `loaded`, which is on screen as the live map when `live`. An open dialog whose map is gone, or whose
 * project is no longer shown, closes.
 */
export function drawShare(loaded: MapState | null, live: boolean) {
  const open = onScreen();
  if (open && (loaded?.status !== "loaded" || loaded.project !== open.project)) dialogBox().close();
  const share = element("map-share");
  const back = element("map-unshare");
  if (!live || !loaded) {
    share.hidden = back.hidden = true;
    return;
  }
  const { project, personal, from, pending, other_map: other } = loaded;
  const committed = from === "checkout" ? inHead(project) : undefined;
  const shared = from !== "checkout" || (!personal && committed === true);
  // A team's map beside the Personal one is why the server refuses to share it, and there is nothing to set up for a Personal map.
  share.hidden = personal && other === "team";
  share.textContent = shared ? "Agent instructions and CI…" : "Share with the team…";
  share.dataset.personal = String(personal);
  // What `map_unshare` takes: a map at the root in no commit, or the copy of a closed PR, with no other Personal map beside it.
  back.dataset.closed = String(from === "pending-pr");
  back.hidden = personal || other === "mine" || !(from === "pending-pr" ? pending?.closed : committed === false);
}

/** Opens the dialog for `project`'s map, `personal` when the Personal one is on screen; already open, it stays as it is. */
export function openShare(project: string, personal: boolean) {
  const dialog = dialogBox();
  if (dialog.open) return;
  const mine: Opening = { project, personal, form: null, muted: null, agent: null, ci: null };
  opening = mine;
  element("share-heading").textContent = "Share this map with your team";
  element("share-files").replaceChildren();
  element("share-status").textContent = "Reading what would be written…";
  paint();
  dialog.showModal();
  invoke("map_setup", { project }).then(
    (found) => {
      if (onScreen() !== mine) return;
      element("share-status").textContent = "";
      fill(mine, found);
    },
    (why: unknown) => {
      failure("map_setup")(why);
      if (onScreen() === mine) element("share-status").textContent = messageOf(why);
    },
  );
}

const path = (file: string) => Object.assign(text("span", file, "share-path"), { translate: false });

// The rows of setup files that take the same text: one box naming every file it changes, and each file that has the text already.
function ticked(files: MapSetupFile[], name: string): [HTMLElement[], HTMLInputElement | null] {
  const rows = files.filter((file) => file.present).map((file) => {
    const row = text("li", "", "share-file");
    row.append(path(file.file), text("p", "Already there", "share-words"));
    return row;
  });
  const [first, ...more] = files.filter((file) => !file.present);
  if (!first) return [rows, null];
  const box = document.createElement("input");
  box.type = "checkbox";
  box.checked = false;
  box.name = name;
  const names = text("span", "");
  names.append(path(first.file), ...more.flatMap((file) => [" and ", path(file.file)]));
  const label = text("label", "");
  label.append(box, names);
  const row = text("li", "", "share-file");
  row.append(label, Object.assign(text("pre", first.preview, "share-written"), { translate: false }));
  return [[...rows, row], box];
}

function fill(mine: Opening, found: MapSetup) {
  // `pr_muted` is only set for a map not shared yet.
  mine.form = mine.personal ? "personal" : found.pr_muted === null ? "shared" : "root";
  mine.muted = found.pr_muted;
  if (mine.form === "shared") element("share-heading").textContent = "Agent instructions and CI";
  const rows: HTMLElement[] = [];
  if (mine.form !== "shared") {
    const map = text("li", "", "share-file");
    map.append(path(found.map), text("p", mine.form === "root" ? "Your map, in your checkout already" : "Your map, as it is now", "share-words"));
    rows.push(map);
  }
  const [agents, agentBox] = ticked(found.agents, "share-agent");
  mine.agent = agentBox;
  rows.push(...agents);
  if (found.ci) {
    const [ci, ciBox] = ticked([found.ci], "share-ci");
    mine.ci = ciBox;
    rows.push(...ci);
  }
  element("share-files").replaceChildren(...rows);
  paint();
}

// The buttons of the dialog as its form and a press on its way leave them.
function paint() {
  const mine = opening;
  if (!mine) return;
  const busy = pressing.get(mine.project);
  const write = element("share-write");
  const pr = element("share-pr");
  write.hidden = element("share-write-way").hidden = !mine.form || (mine.form === "shared" && !mine.agent && !mine.ci);
  pr.hidden = element("share-pr-way").hidden = !mine.form || mine.form === "shared";
  element("share-pr-note").textContent = mine.muted ?? "Pushes a branch";
  const what = mine.form === "shared" ? "the ticked files" : "the map and the ticked files";
  availability(write, `Write ${what} into your checkout, uncommitted`, busy ?? null);
  availability(pr, `Open a draft PR with ${what} on a new branch, leaving your checkout as it is`, busy ?? mine.muted);
  if (busy) element("share-status").textContent = busy;
}

// Sends what is ticked by the button pressed, one press at a time in a project.
async function press(pr: boolean) {
  const mine = onScreen();
  const button = element(pr ? "share-pr" : "share-write");
  if (!mine?.form || isUnavailable(button)) return;
  const { project, form } = mine;
  const args = { project, agent: mine.agent?.checked === true, ci: mine.ci?.checked === true };
  const command = form === "shared" ? "map_setup_agents" : pr ? "map_share_pr" : "map_share";
  pressing.set(project, pr ? "Opening the draft PR…" : "Writing…");
  paint();
  try {
    await invoke(command, args);
    pressing.delete(project);
    if (onScreen()?.project === project) dialogBox().close();
    done(project);
  } catch (why) {
    pressing.delete(project);
    const now = onScreen();
    // With the dialog shut, the toast says it.
    failure(command, now?.project === project ? "warn" : "error")(why);
    if (now?.project !== project) return;
    element("share-status").textContent = messageOf(why);
    paint();
  }
}
