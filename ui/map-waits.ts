// Whose map it is and what waits for an answer (spec #1713, ticket #1752): one bar under the map's head, and the prompts for the person's
// own agent, whose copy makes the folder that agent writes its map in (`map_import_start`).
import { copyButton } from "./copy-button.js";
import { availability, failure, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import { agentMapFile, checkAgentMap, takenIn } from "./map-model.js";
import { openShare } from "./map-keep.js";
import type { MapState } from "./types.js";

type Press = { words: string; hover: string; run: () => void; sends: boolean };
type Bar = { kind: string; words: string; presses: Press[]; problems?: string[] };

// The one press on a bar, on its way or refused, until another bar shows.
let press: { key: string; busy: boolean; note: string | null } | null = null;
let last: { box: HTMLElement; said: HTMLElement; state: MapState | null; done: (project: string) => void } | null = null;

const redraw = () => last && drawWaits(last.box, last.said, last.state, last.done);
const keyOf = (project: string, kind: string) => JSON.stringify([project, kind]);

// Sends a bar's answer, once at a time; the map is read again once it is taken, and a refusal stays under the bar.
function answer(key: string, command: string, project: string, send: () => Promise<unknown>) {
  if (press?.key === key && press.busy) return;
  const mine = { key, busy: true, note: null as string | null };
  press = mine;
  redraw();
  void send().then(
    () => {
      mine.busy = false;
      last?.done(project);
      redraw();
    },
    (why: unknown) => {
      failure(command)(why);
      [mine.busy, mine.note] = [false, messageOf(why)];
      redraw();
    },
  );
}

// The bar the state asks for, the first of these that holds.
function barOf(state: MapState): Bar | null {
  const { project } = state;
  const sends = (kind: string, words: string, hover: string, command: string, send: () => Promise<unknown>): Press =>
    ({ words, hover, sends: true, run: () => answer(keyOf(project, kind), command, project, send) });
  if (state.moved) {
    return {
      kind: "moved", words: "Your map moved into this repository's .git folder, out of your project's files.",
      presses: [sends("moved", "Dismiss", "Close this line", "map_moved_seen", () => invoke("map_moved_seen", { project }))],
    };
  }
  const root = (kind: string, words: string, hover: string, take: "take" | "leave") => sends(kind, words, hover, "map_root_answer", () => invoke("map_root_answer", { project, answer: take }));
  if (state.root_map === "found") {
    const keep = root("found", "Keep it Personal", "Move it into this repository's .git folder, for you alone", "take");
    // Share with the team writes the map on screen, so it is offered while that is the file at the root.
    const share: Press = { words: "Share it", hover: "See the files that sharing writes, before anything is written", sends: false, run: () => openShare(project, false) };
    return { kind: "found", words: "There is a system-map.json in your project that Git doesn't track.", presses: state.from === "checkout" ? [keep, share] : [keep] };
  }
  if (state.root_map === "differs") {
    return {
      kind: "differs", words: "Your project's system-map.json differs from your Personal map.",
      presses: [
        root("differs", "Use that one", "Your project's file becomes your Personal map; the one you have now is kept as its backup", "take"),
        root("differs", "Keep mine", "Keep your Personal map and leave your project's file as it is", "leave"),
      ],
    };
  }
  // The switch of the two maps, on a bar of its own and on an agent's, which can wait for long. There the line is not about the team's map,
  // so the button names it.
  const which = state.other_map;
  const switching = (kind: string, team: string) => which
    ? [sends(kind, which === "team" ? team : "Show mine", which === "team" ? "Show your team's map; yours is kept" : "Show your Personal map again", "map_show", () => invoke("map_show", { project, which }))]
    : [];
  const showTeams = "Show your team's map";
  if (state.import?.state === "waiting") return { kind: "waiting", words: "Waiting for your agent's map", presses: switching("waiting", showTeams) };
  if (state.import) return { kind: "problems", words: "Your agent's map isn't in yet", presses: switching("problems", showTeams), problems: state.import.problems };
  if (!which) return null;
  return { kind: which, words: which === "team" ? "Your team added a map" : "This is your team's map", presses: switching(which, "Show it") };
}

// What Copy gives the agent about a map that was not taken in: what the check found, or what else keeps it out, such as an edit of the map
// here meanwhile.
const problemsPrompt = (main: string, problems: string[]) =>
  `plotkeeper has not taken in the map at \`${agentMapFile}\` in \`${main}\`:\n${problems.map((each) => `- ${each}`).join("\n")}\n` +
  `Put these right, keeping every law and link, and tell the user what you can't. Then ${checkAgentMap} ${takenIn}`;

/**
 * Draws into `box` the one bar `state` asks for, or hides it, and says its line in `said`, which stays in the page so it is read out. `done`
 * runs once a press was taken, to read the map again.
 */
export function drawWaits(box: HTMLElement, said: HTMLElement, state: MapState | null, done: (project: string) => void) {
  last = { box, said, state, done };
  const bar = state && barOf(state);
  const key = bar && state ? keyOf(state.project, bar.kind) : "";
  if (press && press.key !== key && !press.busy) press = null;
  const mine = press?.key === key ? press : null;
  const words = bar ? [bar.words, ...(mine?.note ? [mine.note] : [])].join(" ") : "";
  if (said.textContent !== words) said.textContent = words;
  const drawn = JSON.stringify([key, bar?.presses.map((each) => each.words), bar?.problems, mine, state?.main]);
  if (box.dataset.key === drawn) return;
  box.dataset.key = drawn;
  box.hidden = !bar;
  // Another bar starts anew, so a press on one never patches into the other's.
  if (box.dataset.bar !== key) box.replaceChildren();
  box.dataset.bar = key;
  if (!bar || !state) return;
  const line = text("p", bar.words, "map-pending-line");
  line.dataset.key = "wait line";
  const actions = text("div", "", "map-pending-actions");
  actions.dataset.key = "wait actions";
  actions.append(...bar.presses.map((each, i) => {
    const button = pressable(text("button", each.words, "btn small"), null, () => {
      if (!isUnavailable(button) && last?.state) barOf(last.state)?.presses[i]?.run();
    });
    // By its place, and it runs what the bar has there now: the switch keeps the focus as it turns from one map to the other.
    button.dataset.key = `wait ${key} ${i}`;
    availability(button, each.hover, each.sends && mine?.busy ? "Your answer is on its way" : null);
    return button;
  }));
  const shown: HTMLElement[] = [line, actions];
  const { problems } = bar;
  if (problems) {
    const list = text("ul", "", "map-problems-list");
    list.dataset.key = "wait problems";
    list.append(...problems.map((each) => text("li", each)));
    const copy = copyButton("Copy the problems", "Copy these problems, to paste into your agent", () => problemsPrompt(state.main, problems));
    copy.dataset.key = `wait ${key} copy ${JSON.stringify(problems)}`;
    actions.append(copy);
    shown.splice(1, 0, list);
  }
  if (mine?.note) {
    const note = text("p", mine.note, "map-scan-why map-commit-note");
    note.dataset.key = "wait note";
    shown.push(note);
  }
  patch(box, shown);
}

// Why the folder for the agent's map was not made, by the prompt whose Copy asked for it, until the next press on any prompt's.
const starts = new Map<string, string>();

/**
 * A prompt for the person's own agent with its copy icon. With `update`, true for a copy of the Personal map to update and false for a new
 * map, the press also makes the folder the agent writes in; why it did not shows under the prompt. The copy never waits for that. With
 * null the prompt is for a map in the project's own files, so its press makes no folder.
 */
export function agentPrompt(project: string, prompt: string, update: boolean | null): HTMLElement {
  const key = `${project} ${update}`;
  const block = text("div", "", "map-agent-prompt");
  block.dataset.key = `prompt ${key}`;
  const row = text("div", "", "map-draft-row");
  row.dataset.key = `prompt row ${key}`;
  const pre = text("pre", prompt, "map-draft");
  // The prompt is for an agent: a page translator leaves it as it is.
  pre.setAttribute("translate", "no");
  const why = text("p", starts.get(key) ?? "", "map-scan-why");
  why.dataset.key = `prompt why ${key}`;
  why.setAttribute("aria-live", "polite");
  // The copy reads the prompt as drawn, so a block kept across a redraw copies the newest.
  const copy = copyButton("Copy the prompt", "Copy this prompt, to paste into your own agent in the project", () => {
    starts.clear();
    why.textContent = "";
    if (update !== null) {
      invoke("map_import_start", { project, update }).catch((e: unknown) => {
        failure("map_import_start")(e);
        starts.set(key, messageOf(e));
        why.textContent = messageOf(e);
      });
    }
    return pre.textContent ?? prompt;
  });
  copy.dataset.key = `prompt copy ${key}`;
  row.append(pre, copy);
  block.append(row, why);
  return block;
}
