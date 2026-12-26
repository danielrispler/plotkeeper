// The saved diffs' clean-up (`server/src/saved_diffs.rs`), for the project on screen: the question in a notice, once per repository that
// an earlier version of plotkeeper saved diffs in, and the button in Settings while there are any. The server keeps the answers; the page
// reads them again on every `saved-diffs` event, whatever path it carries, as another tab may show the same repository under another
// worktree's.

import { availability, confirmed, failure, hint, invoke, isUnavailable, listen, messageOf, pressable, statusLine, text } from "./dom.js";
import { stackToasts, toastSays } from "./toast-stack.js";
import type { SavedDiffs } from "./types.js";

const question = (name: string) => `Delete the diffs plotkeeper saved in ${name}? They may hold files you never committed. File lists and line counts stay. Every plotkeeper on this computer shares them.`;
// The words after a deletion, the command as code.
function deletedNodes(): (string | HTMLElement)[] {
  const command = text("code", "git gc --prune=now");
  command.translate = false;
  return ["Deleted. Git erases the data at its next clean-up, often at once for older diffs. To do it now, run ", command, "."];
}

type Shown = { project: string; name: string } | null;
// Where a press came from, whose words say how it went.
type From = "notice" | "settings";

// An answer that an event came after stays only while the page shows it, until the next one is in. `stale` holds the projects of those.
function forgetting(answers: Map<string, SavedDiffs | null>, stale: Set<string>, reading: Map<string, number>) {
  // The page shows `shown`'s answer alone.
  const leave = (shown: string | undefined) => {
    for (const project of stale) {
      if (project === shown) continue;
      stale.delete(project);
      answers.delete(project);
    }
  };
  // An event came.
  const forget = (shown: string | undefined) => {
    for (const project of answers.keys()) stale.add(project);
    leave(shown);
    reading.clear();
  };
  return { leave, forget };
}

// What the page holds of each project's answer and presses. `draw` draws it again after each change.
function answersOf(draw: () => void) {
  const answers = new Map<string, SavedDiffs | null>();
  const reading = new Map<string, number>();
  const busy = new Set<string>();
  // The projects whose answer an event came after.
  const stale = new Set<string>();
  // The project's press that deleted, and the last one that failed with the server's words.
  const deleted = new Map<string, From>();
  const failed = new Map<string, { from: From; words: string }>();
  let reads = 0;

  const read = (project: string) => {
    // The press's end reads.
    if (busy.has(project)) return;
    const mine = ++reads;
    reading.set(project, mine);
    invoke("saved_diffs", { project })
      .catch((e: unknown) => {
        failure("saved_diffs")(e);
        return null;
      })
      .then((got) => {
        // A later read has the newer answer.
        if (reading.get(project) !== mine) return;
        reading.delete(project);
        stale.delete(project);
        answers.set(project, got);
        draw();
      });
  };

  const press = (from: From, project: string, command: "delete_saved_diffs" | "keep_saved_diffs") => {
    if (busy.has(project)) return;
    busy.add(project);
    reading.delete(project);
    failed.delete(project);
    draw();
    invoke(command, { project })
      .then(() => {
        if (command === "delete_saved_diffs") deleted.set(project, from);
        const known = answers.get(project);
        if (known) answers.set(project, { ask: false, found: command === "keep_saved_diffs" && known.found });
      })
      .catch((e: unknown) => {
        failure(command)(e);
        failed.set(project, { from, words: messageOf(e) });
      })
      .finally(() => {
        busy.delete(project);
        draw();
        read(project);
      });
  };

  return { answers, reading, busy, deleted, failed, read, press, ...forgetting(answers, stale, reading) };
}
type Answers = ReturnType<typeof answersOf>;

const button = (words: string, title: string, key: string, click: () => void) => {
  const made = pressable(text("button", words, "btn small"), null);
  made.dataset.key = key;
  hint(made, title);
  made.addEventListener("click", () => {
    if (!isUnavailable(made)) click();
  });
  return made;
};

const DELETE_TITLE = "Delete the diffs plotkeeper saved in this repository";
const KEEP_TITLE = "Keep them, and don't ask about this repository again";

// The notice's nodes, made once, so a redraw keeps the focus on a button.
function noticeNodes(held: Answers, on: () => Shown, draw: () => void) {
  const press = (command: "delete_saved_diffs" | "keep_saved_diffs") => {
    const at = on();
    if (at) held.press("notice", at.project, command);
  };
  const words = text("p", "");
  const problem = statusLine("error", "");
  const remove = button("Delete saved diffs", DELETE_TITLE, "saved-diffs-delete", () => press("delete_saved_diffs"));
  const keep = button("Keep them", KEEP_TITLE, "saved-diffs-keep", () => press("keep_saved_diffs"));
  const close = button("×", "Hide this message", "saved-diffs-dismiss", () => {
    held.deleted.delete(on()?.project ?? "");
    draw();
  });
  close.classList.add("quiet");
  close.setAttribute("aria-label", "Dismiss");
  const actions = text("div", "", "saved-diffs-actions");
  actions.append(remove, keep);
  const body = text("div", "", "message-body");
  body.append(words, problem, actions);
  return { words, problem, remove, keep, close, actions, body };
}

// The question, or the words after its delete, in the notice.
function fillNotice(toast: HTMLElement, nodes: ReturnType<typeof noticeNodes>, held: Answers, { project, name }: NonNullable<Shown>) {
  const { words, problem, remove, keep, close, actions, body } = nodes;
  const done = held.deleted.get(project) === "notice";
  const why = held.failed.get(project);
  const error = !done && why?.from === "notice" ? why.words : "";
  // The answered buttons go: the focus one of them holds moves to ×, not to the page.
  const focused = done && actions.contains(document.activeElement);
  words.replaceChildren(...(done ? deletedNodes() : [question(name)]));
  problem.textContent = error;
  problem.hidden = !error;
  actions.hidden = done;
  const saving = held.busy.has(project) ? "Saving your answer…" : null;
  if (!done) {
    availability(remove, DELETE_TITLE, saving);
    availability(keep, KEEP_TITLE, saving);
  }
  if (!toast.contains(body)) toast.replaceChildren(body);
  // Only the answer closes the question; the words after it have their ×.
  if (done && !toast.contains(close)) toast.append(close);
  if (!done && toast.contains(close)) toast.removeChild(close);
  if (focused) close.focus();
  toast.dataset.say = toastSays([words.textContent ?? ""]);
}

function noticeView(held: Answers, on: () => Shown, ready: () => boolean, draw: () => void) {
  const nodes = noticeNodes(held, on, draw);
  // What the notice last showed, so a draw of the map that changes nothing leaves the toasts alone.
  let noticed = "";
  return () => {
    const toast = globalThis.document.getElementById("saved-diffs-toast");
    if (!toast) return;
    const at = on();
    const project = at?.project ?? "";
    const done = held.deleted.get(project) === "notice";
    const show = ready() && at !== null && (done || held.answers.get(project)?.ask === true);
    const state = JSON.stringify([show && at, done, held.failed.get(project), held.busy.has(project)]);
    if (state === noticed) return;
    noticed = state;
    if (show && at) fillNotice(toast, nodes, held, at);
    toast.hidden = !show;
    stackToasts();
  };
}

// The Settings button, which asks before it deletes.
function settingsDelete(held: Answers, { project, name }: NonNullable<Shown>) {
  const title = `Delete the diffs plotkeeper saved in ${name}`;
  const go = button("Delete saved diffs", title, "saved-diffs-settings", () => {
    const lost = `The diffs plotkeeper saved in ${name} are deleted. File lists and line counts stay. Every plotkeeper on this computer shares them.`;
    void confirmed({ heading: "Delete saved diffs?", lost, verb: "Delete saved diffs" }).then((yes) => yes && held.press("settings", project, "delete_saved_diffs"));
  });
  availability(go, title, held.busy.has(project) ? "Deleting…" : null);
  return go;
}

// The Settings section's nodes: the button while there are saved diffs, and how the last press went.
function sectionNodes(held: Answers, at: Shown, found: boolean, done: boolean) {
  const nodes: HTMLElement[] = [text("h3", "Saved diffs", "side-title")];
  if (found && at) nodes.push(text("p", `The diffs plotkeeper saved in ${at.name}. They may hold files you never committed.`, "writer-hint"), settingsDelete(held, at));
  const why = held.failed.get(at?.project ?? "");
  if (why?.from === "settings") nodes.push(statusLine("error", why.words));
  if (done) {
    const after = text("p", "", "writer-hint");
    after.append(...deletedNodes());
    after.setAttribute("role", "status");
    nodes.push(after);
  }
  return nodes;
}

function sectionView(held: Answers, on: () => Shown) {
  const node = text("div", "", "writers saved-diffs");
  node.id = "saved-diffs";
  const draw = () => {
    const at = on();
    const project = at?.project ?? "";
    const found = held.answers.get(project)?.found === true;
    const done = held.deleted.get(project) === "settings";
    const state = JSON.stringify([at, found, done, held.failed.get(project), held.busy.has(project)]);
    if (node.dataset.state === state) return;
    node.dataset.state = state;
    node.hidden = !(found || done);
    // Drawn anew: the focus held here moves to the button, or to the words that take its place.
    const focused = node.contains(document.activeElement);
    const nodes = sectionNodes(held, at, found, done);
    node.replaceChildren(...nodes);
    const next = nodes.find((each) => each.tagName === "BUTTON") ?? nodes.at(-1);
    if (!focused || !next) return;
    if (next.tagName !== "BUTTON") next.tabIndex = -1;
    next.focus();
  };
  return { node, draw };
}

/**
 * `shown` is the project on screen. The notice waits until `ready`: the sessions are read and no first map's screen shows. `section` is
 * the Settings section, drawn while the panel is closed too.
 */
export function savedDiffs(shown: () => Shown) {
  // The project the notice and the section are drawn for.
  let on: Shown = null;
  let ready = false;
  const draw = () => {
    drawNotice();
    section.draw();
  };
  const held = answersOf(draw);
  const drawNotice = noticeView(held, () => on, () => ready, draw);
  const section = sectionView(held, () => on);

  // The project whose answer shows.
  const seen = () => (ready ? on?.project : undefined);
  const again = () => {
    held.forget(seen());
    draw();
    if (on) held.read(on.project);
  };
  listen<string>("saved-diffs", again);

  return {
    // Draws for the project on screen, reading its answer the first time it is asked about.
    place: (isReady: boolean) => {
      ready = isReady;
      on = shown();
      held.leave(seen());
      if (ready && on && !held.answers.has(on.project) && !held.reading.has(on.project)) held.read(on.project);
      draw();
    },
    again,
    // Settings opened: there may be diffs saved since the last read.
    section: () => {
      on = shown();
      held.leave(seen());
      if (on && !held.reading.has(on.project)) held.read(on.project);
      section.draw();
      return section.node;
    },
  };
}
