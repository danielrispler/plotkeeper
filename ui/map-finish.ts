// First map's Finish and Commit map, in the page (spec danielrispler/plotkeeper#1092, "Finish" and "After writing"; ticket #1101).
//
// - **The setup box.** Two boxes, ticked by default, each with a Preview of what it writes: the Keep it current card's agent line for the
//   agent file the server names, and its CI workflow, only with a GitHub `origin` (`map_setup`, `server/src/map_setup.rs`). Its ticks are
//   kept here by project, so they survive the Map draft's redraws: the panel shows the box while the draft runs, and Finish's dialog shows
//   the same ticks; a tick changed in one is changed in the other.
// - **Finish's dialog.** "Your map is ready": the setup box, Open a draft PR (the main way out, or muted with its reason), Save in my
//   checkout, and Not yet, which keeps the draft. Each way out closes it and hands the ticked boxes to the press.
// - **Commit map.** The head of a map read from the checkout says where the map stands in git (`map_git`): not committed yet, committed on a
//   branch and pushed or not, or with uncommitted changes, with Commit map (`map_git_commit`) while there is something to commit. It never pushes.

import { availability, failure, hint, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import type { MapGit, MapSetup, MapSetupFile, MapSetupTicked, MapState } from "./types.js";

type Box = "agent" | "ci";
// A project's setup box: what is ticked, what the server found (`asking` until it answers, null when it failed, with why), the Previews
// open, and what draws it again once the server answers.
type Setup = { ticked: Record<Box, boolean>; found: MapSetup | "asking" | null; why: string | null; previews: Set<Box>; redraw: () => void };
const setups = new Map<string, Setup>();

// `project`'s setup box, asked of the server the first time it is wanted.
function setupOf(project: string, redraw: () => void): Setup {
  const known = setups.get(project);
  if (known) {
    known.redraw = redraw;
    return known;
  }
  const setup: Setup = { ticked: { agent: true, ci: true }, found: "asking", why: null, previews: new Set(), redraw };
  setups.set(project, setup);
  invoke("map_setup", { project }).then(
    (found) => {
      setup.found = found;
      setup.redraw();
    },
    (why: unknown) => {
      failure("map_setup")(why);
      [setup.found, setup.why] = [null, messageOf(why)];
      setup.redraw();
    },
  );
  return setup;
}

/**
 * What the server says the setup boxes write for `project` (`map_setup`): asked the first time it is wanted, "asking" until it answers, and
 * null, with why, when it failed. `redraw` draws again once it answers. The Keep it current card shows the same texts.
 */
export function setupFound(project: string, redraw: () => void): { found: MapSetup | "asking" | null; why: string | null } {
  const setup = setupOf(project, redraw);
  return { found: setup.found, why: setup.why };
}

// The boxes ticked for `project`, as Save in my checkout and Open a draft PR send them: a box not offered (no CI with no GitHub `origin`, or none while the server has not answered) is not ticked.
function tickedOf(project: string): MapSetupTicked {
  const setup = setups.get(project);
  const found = setup?.found;
  if (!setup || !found || found === "asking") return { agent: false, ci: false };
  return { agent: setup.ticked.agent, ci: setup.ticked.ci && found.ci !== null };
}

// One box: its tick and its words, then its Preview; a file that has what the box adds already says so, with no tick.
function boxRow(setup: Setup, name: Box, file: MapSetupFile, where: string): HTMLElement {
  const item = text("div", "", "map-setup-item");
  item.dataset.key = `setup ${name}`;
  if (file.present) {
    item.append(text("p", name === "agent" ? `${file.file} already runs the map check` : `${file.file} is already there`, "map-setup-present"));
    return item;
  }
  const tick = text("input", "", "map-setup-tick");
  tick.type = "checkbox";
  tick.id = `map-setup-${where}-${name}`;
  tick.name = `setup-${name}`;
  tick.defaultChecked = tick.checked = setup.ticked[name];
  // Every box of the same name on the page follows, so the panel's and the dialog's never disagree.
  tick.addEventListener("change", () => {
    setup.ticked[name] = tick.checked;
    for (const other of document.querySelectorAll<HTMLInputElement>(`input[name="setup-${name}"]`)) other.checked = tick.checked;
  });
  // The tick sits in its label, so the two are one target with no gap between them.
  const label = text("label", "", "map-setup-label");
  label.htmlFor = tick.id;
  label.append(tick, name === "agent" ? `Add the map line to ${file.file}` : "Add a CI check");
  const line = text("div", "", "map-setup-line");
  line.append(label);
  // Where it goes, when the label does not say: a new agent file, or the workflow's path.
  if (name === "agent" && !file.exists) line.append(text("span", "a new file", "map-setup-file"));
  if (name === "ci") line.append(Object.assign(text("span", file.file, "map-setup-file"), { translate: false }));
  const preview = text("details", "", "map-setup-preview");
  preview.dataset.key = `setup preview ${name}`;
  preview.open = setup.previews.has(name);
  preview.addEventListener("toggle", () => (preview.open ? setup.previews.add(name) : setup.previews.delete(name)));
  const code = text("pre", file.preview, "map-keep-code");
  code.setAttribute("translate", "no");
  const summary = hint(text("summary", "Preview"), name === "agent" ? `The line it appends to ${file.file}` : `The workflow it saves as ${file.file}`);
  preview.append(summary, code);
  item.append(line, preview);
  return item;
}

/**
 * `project`'s setup box: the panel's while the Map draft runs (`draft`) or Finish's dialog's (`finish`); `redraw` draws it again once the
 * server has said what each box writes.
 */
export function setupBox(project: string, redraw: () => void, where: "draft" | "finish"): HTMLElement {
  const setup = setupOf(project, redraw);
  const box = text(where === "draft" ? "section" : "div", "", "map-setup");
  box.dataset.key = `${where} setup`;
  // A group named by its title: the panel's section head, or the dialog's "Also add".
  const title = text(where === "draft" ? "h3" : "p", where === "draft" ? "Keep the map current" : "Also add", "map-setup-title");
  title.id = `map-setup-${where}-title`;
  box.setAttribute("role", "group");
  box.setAttribute("aria-labelledby", title.id);
  box.append(title);
  if (where === "draft") box.append(text("p", "Ticked files go in with the map when you finish, so your agents and CI keep it true.", "map-setup-sub"));
  const found = setup.found;
  if (found === "asking") box.append(text("p", "Reading your agent file…", "map-setup-sub"));
  else if (found === null) box.append(text("p", `The setup files could not be read: ${setup.why ?? "no reason was given"}. Finish writes only the map.`, "map-scan-why"));
  else box.append(boxRow(setup, "agent", found.agent, where), ...(found.ci ? [boxRow(setup, "ci", found.ci, where)] : []));
  return box;
}

/** What Finish's dialog needs: the project, why Open a draft PR is muted (null when it is not), the map's path, and its two ways out, each given the ticked boxes. */
export type Finish = { project: string; prMuted: string | null; path: string; save: (setup: MapSetupTicked) => void; pr: (setup: MapSetupTicked) => void };

// A way out of the dialog: its button, then what it does, which describes it.
function wayOf(button: HTMLElement, words: string, id: string): HTMLElement {
  const why = text("p", words, "map-finish-why");
  why.id = id;
  button.setAttribute("aria-describedby", id);
  const row = text("div", "", "map-finish-way");
  row.append(button, why);
  return row;
}

/** Opens Finish's dialog, "Your map is ready" (#1092, stories 26-36), for `finish.project`'s Map draft. */
export function finishAsk(finish: Finish) {
  const { project } = finish;
  let dialog = document.getElementById("map-finish") as HTMLDialogElement | null;
  if (!dialog) {
    dialog = text("dialog", "", "ask map-finish");
    dialog.id = "map-finish";
    dialog.setAttribute("aria-labelledby", "map-finish-title");
    // A click outside is Not yet, as Esc is.
    dialog.setAttribute("closedby", "any");
    document.body.append(dialog);
  }
  const shown = dialog;
  const title = text("h2", "Your map is ready", "ask-heading");
  title.id = "map-finish-title";
  const choose = (run: (setup: MapSetupTicked) => void) => () => {
    const ticked = tickedOf(project);
    shown.close();
    run(ticked);
  };
  const muted = finish.prMuted;
  const pr = text("button", "Open a draft PR", muted ? "btn" : "btn primary");
  pr.type = "button";
  pressable(pr, null, () => {
    if (!isUnavailable(pr)) choose(finish.pr)();
  });
  availability(pr, "Open a draft PR with the map and the ticked files", muted);
  const prWords = muted ? `Not available: ${muted}` : "Pushes the map on a new branch and opens a draft PR for it, with the ticked files. Nothing changes in your checkout.";
  const save = pressable(text("button", "Save in my checkout", muted ? "btn primary" : "btn"), null, choose(finish.save));
  save.type = "button";
  hint(save, "Write the map and the ticked files into your checkout, uncommitted");
  const saveWords = `Writes ${finish.path} and the ticked files into your checkout, uncommitted. Commit them from the map's head, or your own way.`;
  const notYet = pressable(text("button", "Not yet", "btn quiet"), null, () => shown.close());
  notYet.type = "button";
  hint(notYet, "Close this and keep the Map draft as it is");
  const foot = text("div", "", "map-finish-foot");
  foot.append(notYet);
  // The box draws again in the dialog when the server answers while it is open.
  const redraw = () => {
    if (shown.open) shown.querySelector('[data-key="finish setup"]')?.replaceWith(setupBox(project, redraw, "finish"));
  };
  shown.replaceChildren(title, setupBox(project, redraw, "finish"), wayOf(pr, prWords, "map-finish-pr-why"), wayOf(save, saveWords, "map-finish-save-why"), foot);
  shown.showModal();
  (muted ? save : pr).focus();
}

// The checkout map's git state by project, as `map_git` last answered; a Commit map on its way or refused, by project.
const gits = new Map<string, MapGit>();
const commits = new Map<string, { busy: boolean; note: string | null }>();

/** Asks where `project`'s checkout map stands in git, and draws again with `redraw` when the answer changes it. */
export function askGit(project: string, redraw: () => void) {
  invoke("map_git", { project }).then((git) => {
    if (JSON.stringify(gits.get(project)) === JSON.stringify(git)) return;
    gits.set(project, git);
    redraw();
  }, failure("map_git"));
}

/** What the head says of `project`'s checkout map, with its hint, by its git state; "Map not committed yet" until `map_git` answers. */
export function checkoutWords(project: string): [string, string] {
  const git = gits.get(project);
  if (!git?.in_head) return ["Map not committed yet", "This map is the system-map.json in your checkout; it is in no commit yet"];
  if (git.changed) return ["Map has uncommitted changes", "The system-map.json in your checkout differs from the one in your last commit"];
  const on = git.branch ?? "a detached HEAD";
  if (git.pushed) return [`Map committed on ${on}`, `The map's commit is pushed to ${on}'s upstream; it reaches the default branch once that branch merges`];
  return [`Map committed on ${on}, not pushed yet`, "The map is in a local commit; it reaches the default branch once you push it and it merges"];
}

/**
 * Draws the head's Commit map into `box` for `state`'s checkout map: Commit map, or Commit map changes, while git sees the map changed, with
 * why the last press did not go through; once committed, the line to push it or open a PR. Hidden for any other map. `redraw` draws the page
 * again after a press.
 */
export function drawCommit(box: HTMLElement, state: MapState | null, redraw: () => void) {
  const project = state?.status === "loaded" && state.from === "checkout" ? state.project : null;
  const git = project === null ? undefined : gits.get(project);
  const press = project === null ? undefined : commits.get(project);
  const key = project !== null && git && (git.changed || git.in_head) ? JSON.stringify([project, git, press ?? null]) : "";
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.hidden = !key;
  if (project === null || !git || !key) return box.replaceChildren();
  // Another project's box starts anew, so a press on one never patches into the other's.
  if (box.dataset.project !== project) box.replaceChildren();
  box.dataset.project = project;
  // Why a setup file that changed stays out of the commit: it holds changes of theirs besides plotkeeper's.
  const leftOut = git.left_out.map((why, i) => {
    const note = text("p", why, "map-scan-sub map-commit-note");
    note.dataset.key = `commit left out ${i}`;
    return note;
  });
  if (!git.changed) return patch(box, [text("span", git.pushed ? "Open a PR to bring it to the default branch" : "Push it, or open a PR, to share it", "map-commit-line"), ...leftOut]);
  const words = press?.busy ? "Committing…" : git.in_head ? "Commit map changes" : "Commit map";
  const button = text("button", words, "btn small primary");
  button.type = "button";
  button.dataset.key = `commit ${project}`;
  pressable(button, null, () => {
    if (isUnavailable(button) || commits.get(project)?.busy) return;
    commits.set(project, { busy: true, note: null });
    redraw();
    invoke("map_git_commit", { project })
      .then(
        (after) => {
          gits.set(project, after);
          commits.delete(project);
        },
        (why: unknown) => {
          failure("map_git_commit")(why);
          commits.set(project, { busy: false, note: messageOf(why) });
        },
      )
      .then(redraw);
  });
  const on = git.branch ? `on ${git.branch}` : "on this detached HEAD";
  availability(button, `Commit system-map.json and the setup files plotkeeper wrote ${on}, with your git identity. Nothing is pushed, and your other changes stay as they are.`, press?.busy ? "The commit is on its way" : null);
  const shown: HTMLElement[] = [button, ...leftOut];
  if (press?.note) {
    const note = text("p", `That did not go through: ${press.note}`, "map-scan-why map-commit-note");
    note.dataset.key = "commit note";
    note.setAttribute("role", "status");
    shown.push(note);
  }
  patch(box, shown);
}
