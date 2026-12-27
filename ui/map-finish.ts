// - **Commit map.** The head of a map read from the checkout says where the map stands in git (`map_git`): not committed yet, committed on a
//   branch and pushed or not, or with uncommitted changes, with Commit map (`map_git_commit`) while there is something to commit. It never pushes.

import { availability, failure, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import type { MapGit, MapState } from "./types.js";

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

/** Whether `HEAD` holds `project`'s checkout map; undefined until `map_git` answers. */
export const inHead = (project: string): boolean | undefined => gits.get(project)?.in_head;

/** What the head says of `project`'s checkout map, with its hint, by its git state; "Map not committed yet" until `map_git` answers. */
export function checkoutWords(state: Pick<MapState, "project" | "personal">, excludeFailed = false): [string, string] {
  const git = gits.get(state.project);
  // Once committed, where the map stands in git is what matters.
  if (excludeFailed && !git?.in_head) return ["Map is not kept out of Git", "system-map.json was saved, but plotkeeper could not tell Git to ignore it."];
  if (state.personal) return ["Kept on this machine", "system-map.json is in your checkout and out of Git's view. Share with the team in the map's ⋯ menu to commit it."];
  if (!git?.in_head) return ["Map not committed yet", "This map is the system-map.json in your checkout; it is in no commit yet"];
  if (git.changed) return ["Map has uncommitted changes", "The system-map.json in your checkout differs from the one in your last commit"];
  const on = git.branch ?? "a detached HEAD";
  if (git.pushed) return [`Map committed on ${on}`, `The map's commit is pushed to ${on}'s upstream; it reaches the default branch once that branch merges`];
  return [`Map committed on ${on}, not pushed yet`, "The map is in a local commit; it reaches the default branch once you push it and it merges"];
}

/**
 * Draws the head's Commit map into `box` for `state`'s checkout map: Commit map, or Commit map changes, while git sees the map changed, with
 * why the last press did not go through; once committed, the line to push it or open a PR. Hidden for any other map. `redraw` draws the page
 * again after a press; `done` runs once one is over, to read the map again: Commit map may leave setup files off it.
 */
export function drawCommit(box: HTMLElement, state: MapState | null, redraw: () => void, done: (project: string) => void) {
  const project = state?.status === "loaded" && state.from === "checkout" && !state.personal ? state.project : null;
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
      .then(() => {
        redraw();
        done(project);
      });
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
