// What a recording holds (spec #1608, "The recorder"). The recorder saves by this list, and the player answers by it.
// A recording is `tape.jsonl`, one JSON line for each thing the page received, with times in epoch milliseconds:
//   { kind: "start", at, version, project }                 the first line
//   { kind: "reply", name, args, asked, at, ok, body }      `ok` false: a refusal, and `body` says why
//   { kind: "event", name, at, data }
//   { kind: "left-out", name, at }                          a command or an event whose content isn't kept
// Two tabs write it, each line as it comes, so two lines a few ms apart can stand in the other order: `linesOf` puts them in the order of `at`.

// The commands whose replies are kept: those behind the map, a part and the explanation. A command that isn't here is left out, a new one too.
const kept = [
  "projects", "sessions", "map_state", "map_draft", "map_place", "map_week",
  // The free map: the scan, then each edit that places its loose files, worked out on the map it is given.
  "map_scan", "map_scan_edit",
  "map_history",
  "pr_panel", "pr_brief_stored", "pr_brief", "pr_map_diff",
  "part_catch_up",
];
const keptEvents = ["projects", "sessions", "map-landed", "catch-up-draft", "catch-up-ended"];
/** What is kept for a film alone, a part's catch-up as it is written: the playable hides Catch up, so its build publishes none of it. */
export const forFilms = ["part_catch_up", "catch-up-draft", "catch-up-ended"];

// What the page gets for a command that isn't kept, where null would not do.
const empty = {
  about: { version: "", start: 0 },
  brief_writers: { by: null, needs: null, choices: [] },
  cards: { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] },
  law_draft: { fills: [], laws: [], dropped: 0, gone: 0, all_failed: false, muted: null, muted_parts: {}, estimate: { text: "", measured: null } },
  map_git: { in_head: true, changed: false, branch: null, pushed: true, left_out: [] },
  map_marks: [],
  map_proof: [],
  part_lines: [],
  pr_diff: { commit: "", short: "", label: "", url: null, files: [] },
  pr_ratify: [],
  rounds: [],
  ruled_out: [],
  settings_files: { settings: null, keymap: null },
  watch: [],
  wired: { wired: true, blocked: null, agents: [] },
  // `briefs` is for the page in site/play/, which was built before `brief_writers`.
  writers: { writers: [], summaries_on: false, briefs: true, keys: [], base_url: null, key_store: "" },
};

/** What the page is answered from: the kept commands, and the empty value of the others, null for one not named. */
export const replies = { kept, empty };

// `item` with `fields` in place of its own; one that it doesn't have isn't added.
const blank = (item, fields) => item && { ...item, ...Object.fromEntries(Object.entries(fields).filter(([name]) => Object.hasOwn(item, name))) };

/** Whether a session's step changes a file. */
export const edits = (step) => ["Edit", "Write", "MultiEdit", "NotebookEdit"].includes(step?.tool);

// What a step works on is kept for an edit alone, whose path places the agent on the map (`inFlight`, `ui/map-live.ts`). Any other's can be a
// whole command.
const stepOf = (step) => blank(step, { command: null, ...(!edits(step) && { detail: null }) });

// What was said and run in a session, its process and its terminal are blank. The map and a part draw who an agent is, its state and its files.
const blanked = (session) => blank(session, {
  pid: null, terminal: null,
  // `line` says the last step again.
  line: null, last_step: stepOf(session.last_step),
  questions: [], stopped_waiting: [], asker: blank(session.asker, { text: null }),
  blocked_commands: session.blocked_commands?.map((blocked) => blank(blocked, { command: null, reason: null })),
  stopped: blank(session.stopped, { message: null }),
  transcript: blank(session.transcript, { intention: null, responses: [] }),
  turns: session.turns.map((turn) => blank(turn, { message: null, listed: [], checks: [] })),
  agents: session.agents.map((agent) => blank(agent, { asked: null, result: null, last_step: stepOf(agent.last_step) })),
});

// Of the two lists that hold every project, the recorded one's.
const lists = {
  projects: (list, project) => list.filter(({ path }) => path === project),
  sessions: (list, project) => list.filter((session) => session.project === project).map(blanked),
};

// Links to GitHub, which name the repository's owner, are blank, and so is what `gh` and a run said, was told or wrote: the playable draws none
// of it. A PR's number stays, and what the build reads of a law's run (`spoils`, `model.mjs`).
const unlinked = (item) => blank(item, { url: null });
const blanks = {
  // The check of what landed (#1685) is left out whole: its words name commits and what git said.
  map_state: ({ landed_check: _, ...state }) => blank(state, {
    ci: blank(state.ci, { run_url: null, tail: "", note: null }),
    law_patches: state.law_patches?.map((patch) => blank(patch, { url: null, line: null, diff: null, proof: null })),
    runs: blank(state.runs, { runs: [], total: null }),
  }),
  map_week: (week) => ({ ...week, parts: Object.fromEntries(Object.entries(week.parts).map(([id, part]) => [id, { ...part, commits: part.commits.map(unlinked) }])) }),
};

/** A line from the page as it is saved: what the playable draws of `project`, else only its name. */
export function asSaved(line, project) {
  const { kind, name, at } = line;
  const leftOut = { kind: "left-out", name, at };
  if (!(kind === "event" ? keptEvents : kept).includes(name)) return leftOut;
  const content = kind === "event" ? "data" : "body";
  if (Object.hasOwn(lists, name)) return Array.isArray(line[content]) ? { ...line, [content]: lists[name](line[content], project) } : leftOut;
  // `map-landed` is the project itself.
  if ((kind === "event" ? line.data?.project ?? line.data : line.args.project) !== project) return leftOut;
  return line.ok && Object.hasOwn(blanks, name) ? { ...line, body: blanks[name](line.body) } : line;
}

/** A tape's lines, in the order of their time. A last line that a kill cut off is dropped. */
export function linesOf(tape) {
  const lines = tape.split("\n");
  // Every whole line ends with a newline.
  lines.pop();
  return lines.map((line) => JSON.parse(line)).sort((a, b) => a.at - b.at);
}
