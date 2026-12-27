// Update map in the page (spec danielrispler/plotkeeper#1092, "The free check and the chip", stories 49-53; ticket #1106). The head's chip says
// "M parts drifted · Update map" or offers Finish writing when parts still have the scan purpose. Its press asks the server what the run would cover (`map_update_scope`, which starts and spends nothing) and
// opens an estimate under the head: the parts, a time from the progress model (`map-progress.ts`) and what it uses (`run-cost.ts`). Only its
// Start press runs (`map_update_start`). The run is kept by the server as a Map draft that is an update's: the panel then shows its one bar
// and, once a part's text is written and checked, a card with the text before and after and Keep or Undo (`map_update_keep`,
// `map_update_undo`). Without `claude` the press opens the copy-prompt for the person's own agent instead. The panel is patched, so its
// listeners read the project and the run from this module's state.

import { confirmed, failure, hint, invoke, isUnavailable, availability, messageOf, patch, pressable, text } from "./dom.js";
import { agentPrompt } from "./map-waits.js";
import { barOf, forgetBar, meterOf, paintMeter } from "./map-draft.js";
import { lawMap } from "./law-draft.js";
import { counted, flagLine, parseMap, whichMap } from "./map-model.js";
import { progressRun, stepsRun } from "./map-progress.js";
import { updateUsage, withHover } from "./run-cost.js";
import type { MapDraft, MapPartText, MapRewrite, MapState, MapUpdateScope } from "./types.js";

// One project's Update map: the map its estimate is of (`lawMap`), whether its panel is open as the estimate, the scope read for it, the run the server holds (an update's Map draft),
// whether a press is on its way, and why the last one did not go through.
type Update = { project: string; map: string | null; fromSheet?: boolean; open: boolean; scope: MapUpdateScope | null; run: MapDraft | null; busy: "scope" | "start" | `part ${string}` | "stop" | "leftover" | null; note: string | null };
let update: Update | null = null;
let last: { chip: HTMLElement; panel: HTMLElement; state: MapState | null; now: boolean; reload: (project: string) => void } | null = null;
let tick: ReturnType<typeof setInterval> | null = null;

const redraw = () => last && drawUpdate(last.chip, last.panel, last.state, last.now, last.reload);
// The project the chip and the panel show now: their buttons are patched, keeping the first draw's listener, so a press reads it here.
const shownProject = () => (last?.now && last.state?.status === "loaded" ? last.state.project : null);
// Runs `act` on the project shown now, if any.
const onShown = (act: (project: string) => void) => () => {
  const project = shownProject();
  if (project) act(project);
};
const mine = (project: string): Update => {
  if (update?.project !== project) update = { project, map: null, open: false, scope: null, run: null, busy: null, note: null };
  return update;
};
const stopTick = () => {
  if (tick !== null) clearInterval(tick);
  tick = null;
};

/** The words of the time the run is estimated to take, from the progress model before anything runs: "about 2 min". */
function updateTime(scope: Pick<MapUpdateScope, "parts">): string {
  // The new and unverified parts' writers, and the drifted parts' still-true check, which has no writer.
  const group = (parts: string[], check: boolean) => ({ parts, zones: [], state: "waiting" as const, redraft: false, undone: false, check });
  const files = Object.fromEntries(scope.parts.map((part) => [part.id, part.files]));
  const writes = (part: MapUpdateScope["parts"][number]) => part.new || part.not_verified;
  const groups = [group(scope.parts.filter(writes).map((part) => part.id), false), group(scope.parts.filter((part) => !writes(part)).map((part) => part.id), true)].filter((each) => each.parts.length);
  return progressRun(false)(groups, files, 0).said.replace(/ left$/, "");
}

// A run replaces any open estimate, whether started here or reported by the server.
function showRun(now: Update, draft: MapDraft | null) {
  now.run = draft?.update ? draft : null;
  if (now.run) {
    now.open = false;
    now.scope = null;
  }
}

// The run the server holds for the project, read again: its groups, and the text it wrote for each part. A project with none says null.
function readRun(project: string, refocus = false) {
  invoke("map_draft", { project }).then(
    (draft) => {
      const now = mine(project);
      showRun(now, draft);
      redraw();
      // The settled card is gone. Return focus to the next action in the panel or map head.
      if (refocus && shownProject() === project && (!document.activeElement || document.activeElement === document.body)) {
        const next = last?.panel.querySelector<HTMLElement>("button") ?? last?.chip.querySelector<HTMLElement>("button") ?? document.getElementById("fit-map-button");
        next?.focus();
      }
    },
    failure("map_draft"),
  );
}

/** A group of the Map draft landed or a run of it ended: an update's run is read again. */
export function updateLanded(project: string) {
  if (last?.state?.project === project && last.state.status === "loaded") readRun(project);
}

// A part's name on the map the page shows, else its id.
function namesOf(state: MapState): (id: string) => string {
  const doc = state.source ? parseMap(state.source) : null;
  const parts = doc?.ok ? doc.parts : [];
  return (id) => parts.find((part) => part.id === id)?.name ?? id;
}

/**
 * Draws the chip into `chip` and the estimate or run into `panel` for `state`; neither shows while the map does not show now (`now`: no past
 * commit, no Timeline moment), unless a run is on the server. `reload` reads the map again once a rewrite is kept.
 */
export function drawUpdate(chip: HTMLElement, panel: HTMLElement, state: MapState | null, now: boolean, reload: (project: string) => void) {
  last = { chip, panel, state, now, reload };
  const loaded = state?.status === "loaded" && now ? state : null;
  if (update && update.project !== loaded?.project && !update.busy) update = null;
  if (!loaded) {
    stopTick();
    chip.hidden = true;
    chip.replaceChildren();
    panel.hidden = true;
    panel.replaceChildren();
    return;
  }
  const own = mine(loaded.project);
  // An estimate is of one map. A run goes on whichever shows, since it keeps the map it writes.
  const map = lawMap(loaded);
  if (own.map !== map && !own.busy) Object.assign(own, { map, open: false, scope: null, note: null });
  // The server may hold a run the page has not asked about yet (a reload mid-run): asked once per project.
  if (own.run === null && !asked.has(loaded.project)) {
    asked.add(loaded.project);
    readRun(loaded.project);
  }
  const drifted = loaded.drifted?.length ?? 0;
  const running = own.run !== null;
  // Match Update map's new parts from the live text, including after a reload or a kept rewrite.
  const doc = !running && loaded.from === "checkout" && loaded.source ? parseMap(loaded.source) : null;
  const unwritten = doc?.ok ? doc.parts.filter((part) => part.purpose === "Not yet described.").length : 0;
  chip.hidden = running || (!drifted && !unwritten);
  if (chip.hidden) chip.replaceChildren();
  else {
    const button = pressable(text("button", "", "btn small map-drifted-chip"), null, onShown(press));
    button.dataset.key = "drifted chip";
    button.setAttribute("aria-controls", panel.id);
    button.setAttribute("aria-expanded", String(own.open));
    const dot = text("span", " · ", "map-new-files-dot");
    dot.setAttribute("aria-hidden", "true");
    if (unwritten) {
      button.append(`${counted(unwritten, "part", "parts")} not written yet`, dot, "Finish writing");
      hint(button, "See the estimate for parts that still need writing or updating");
    } else {
      button.append(`${counted(drifted, "part", "parts")} drifted`, dot, "Update map");
      hint(button, "Parts whose files changed since their text was written or checked. Update map writes the new parts and re-checks these, after an estimate");
    }
    patch(chip, [button]);
  }
  panel.hidden = !(own.open || running);
  if (panel.hidden) {
    stopTick();
    return panel.replaceChildren();
  }
  patch(panel, own.run ? runNodes(loaded, own, own.run) : estimateNodes(loaded, own));
  if (own.run && stepsRun(own.run.groups)) tick ??= setInterval(moveBar, 500);
  else stopTick();
}
const asked = new Set<string>();

// The bar moves between draws while a step runs.
function moveBar() {
  const meter = last?.panel.querySelector(".map-drafting-meter");
  const run = update?.run;
  if (!update || !run || !meter?.isConnected) return stopTick();
  paintMeter(meter, barOf(`update ${update.project}`, false)(run.groups, {}, Date.now()));
  if (!stepsRun(run.groups)) stopTick();
}

// The chip's press: closes an open estimate, else reads what the run would cover, which spends nothing, and opens it.
function press(project: string) {
  const now = mine(project);
  if (now.busy) return;
  if (now.open) {
    now.open = false;
    return redraw();
  }
  openUpdateEstimate(project, false);
}

// The sheet can open the same estimate even when nothing is drifted and there is no chip.
export function openUpdateEstimate(project: string, fromSheet = true) {
  if (shownProject() !== project) return;
  const now = mine(project);
  if (now.run || now.busy) {
    last?.panel.querySelector<HTMLElement>("button")?.focus();
    return;
  }
  now.open = true;
  now.scope = null;
  now.fromSheet = fromSheet;
  now.busy = "scope";
  now.note = null;
  redraw();
  invoke("map_update_scope", { project }).then(
    (scope) => {
      now.scope = scope;
    },
    (why: unknown) => {
      failure("map_update_scope")(why);
      now.note = messageOf(why);
    },
  ).finally(() => {
    now.busy = null;
    redraw();
    last?.panel.querySelector<HTMLElement>("button, [tabindex]")?.focus();
  });
}

// What a press that spends nothing or something is doing, in the button's words.
const closeAction = (label: string) =>
  hint(
    pressable(text("button", label, "btn small quiet"), null, () => {
      if (!update || update.busy) return;
      update.open = false;
      redraw();
      const rewrite = update.fromSheet ? document.querySelector<HTMLElement>("#map-sheet .sheet-rewrite") : null;
      (rewrite ?? last?.chip.querySelector<HTMLElement>("button") ?? document.getElementById("fit-map-button"))?.focus();
    }),
    "Close this; nothing runs",
  );

// The estimate: the parts the run covers, its time and plan use, then Start or the reason and copy-prompt when the run is unavailable.
function estimateNodes(state: MapState, now: Update): HTMLElement[] {
  const name = namesOf(state);
  const head = text("h3", "Update map", "map-update-title");
  head.dataset.key = "update title";
  const shown: HTMLElement[] = [head];
  const scope = now.scope;
  if (now.busy === "scope" || (!scope && !now.note)) {
    const wait = text("p", "Reading what would change…", "map-scan-sub");
    wait.dataset.key = "update wait";
    wait.setAttribute("role", "status");
    return [...shown, wait];
  }
  if (!scope) {
    const why = text("p", `That did not go through: ${now.note}. Try it again.`, "map-scan-why");
    why.dataset.key = "update why";
    why.setAttribute("role", "status");
    return [...shown, why, actionsOf(closeAction("Close"))];
  }
  if (scope.parts.length === 0) {
    const none = text("p", "Nothing to update: no part is new or drifted.", "map-scan-sub");
    none.dataset.key = "update none";
    return [...shown, none, actionsOf(closeAction("Close"))];
  }
  const list = text("ul", "", "map-update-parts");
  list.dataset.key = "update parts";
  list.append(...scope.parts.map((part) => text("li", `${name(part.id)} · ${part.new ? "new" : part.not_verified ? "Not verified" : "drifted"} · ${counted(part.files, "file", "files")}`)));
  const { words, hover, warning } = updateUsage(scope);
  const line = text("p", `${counted(scope.parts.length, "part", "parts")} · ${updateTime(scope)}${words && ` · ${words}`}`, "map-scan-sub map-update-line");
  line.dataset.key = "update line";
  if (warning) line.append(text("span", " " + warning, "map-scan-share"));
  shown.push(list, withHover(line, hover));
  if (scope.run_unavailable !== null) {
    const why = text("p", `${scope.run_unavailable} Give this to your own agent, in the project:`, "map-scan-sub");
    why.dataset.key = "update unavailable";
    why.setAttribute("role", "status");
    // A Personal map's prompt names the copy the agent writes, which its Copy puts out; a Shared map's writes the project's file.
    return [...shown, why, agentPrompt(state.project, scope.prompt, state.personal ? true : null), actionsOf(closeAction("Close"))];
  }
  const leftover = scope.leftover ? "A First map draft from before this map is still kept: discard it first" : null;
  // While a leftover draft holds it, Discard leads and Start waits on it.
  const go = pressable(text("button", now.busy === "start" ? "Starting…" : "Start Update map", leftover ? "btn small" : "btn small primary"), null, () => {
    if (!isUnavailable(go)) onShown(start)();
  });
  go.dataset.key = "update start";
  availability(go, "Run the writers and the still-true check now. Nothing is written to the map until you keep it", now.busy ? "The press on its way is not done" : leftover);
  shown.push(...(leftover ? leftoverNodes(now, go) : [actionsOf(go, closeAction("Not now"))]));
  if (now.note) shown.push(failedNote(now.note));
  return shown;
}

const actionsOf = (...buttons: HTMLElement[]) => {
  const actions = text("div", "", "map-pending-actions");
  actions.dataset.key = "update actions";
  actions.append(...buttons);
  return actions;
};
function failedNote(note: string): HTMLElement {
  const why = text("p", `That did not go through: ${note}. Try it again.`, "map-scan-why");
  why.dataset.key = "update why";
  why.setAttribute("role", "status");
  return why;
}

// A First map draft left from before the map holds Update map: why, and its Discard beside the muted Start. The page shows no First map draft
// once a map is there, so its Discard is offered here.
function leftoverNodes(now: Update, go: HTMLElement): HTMLElement[] {
  const why = text("p", "A First map draft from before this map is still kept, so Update map cannot start. Discard it to go on; the map is not changed.", "map-scan-sub");
  why.id = "update-leftover-why";
  why.dataset.key = "update leftover";
  const discard = pressable(text("button", now.busy === "leftover" ? "Discarding…" : "Discard the old draft", "btn small primary"), null, () => {
    if (!isUnavailable(discard)) onShown((project) => void discardLeftover(project))();
  });
  discard.dataset.key = "update leftover discard";
  discard.setAttribute("aria-describedby", why.id);
  availability(discard, "Delete the First map draft left from before this map", now.busy ? "The press on its way is not done" : null);
  return [why, actionsOf(discard, go, closeAction("Not now"))];
}

// Discard of a First map draft left from before the map, after a yes; then what the run would cover is read again.
async function discardLeftover(project: string) {
  const now = mine(project);
  if (now.busy) return;
  const lost = "The First map draft kept from before this map is deleted, with what its writers wrote. The map is not changed.";
  if (!(await confirmed({ heading: "Discard the old First map draft?", lost, verb: "Discard draft" }))) return;
  now.busy = "leftover";
  now.note = null;
  redraw();
  invoke("map_draft_discard", { project })
    .then(() => invoke("map_update_scope", { project }))
    .then(
      (scope) => {
        now.scope = scope;
      },
      (why: unknown) => {
        failure("map_draft_discard")(why);
        now.note = messageOf(why);
      },
    )
    .finally(() => {
      now.busy = null;
      redraw();
      last?.panel.querySelector<HTMLElement>('[data-key="update start"]')?.focus();
    });
}

// Start: the one press that spends; the server's answer is the run.
function start(project: string) {
  const now = mine(project);
  const state = last?.state;
  if (now.busy || !state) return;
  now.busy = "start";
  now.note = null;
  redraw();
  invoke("map_update_start", { project, which: whichMap(state) }).then(
    (run) => {
      showRun(now, run);
      forgetBar(`update ${project}`);
    },
    (why: unknown) => {
      failure("map_update_start")(why);
      now.note = messageOf(why);
    },
  ).finally(() => {
    now.busy = null;
    redraw();
  });
}

// The words of one text field: what it said, as the card shows it.
const fieldWords = (value: string | undefined) => value?.trim() || "(no text)";

// A part's text as `text` gives it, the fields it changes against `before`: its name, caption and purpose, each as its own row.
function changes(rewrite: MapRewrite): HTMLElement[] {
  const fields: ["name" | "caption" | "purpose", string][] = [["name", "Name"], ["caption", "Caption"], ["purpose", "Purpose"]];
  const pick = (from: MapPartText, key: "name" | "caption" | "purpose") => from[key];
  return fields.flatMap(([key, label]) => {
    const after = pick(rewrite.text, key);
    if (after === undefined || (!rewrite.new && after === pick(rewrite.before, key))) return [];
    const row = text("div", "", "map-update-change");
    row.append(text("span", label, "map-update-field"));
    if (!rewrite.new && pick(rewrite.before, key)) row.append(text("p", fieldWords(pick(rewrite.before, key)), "map-update-before"), text("p", fieldWords(after), "map-update-after"));
    else row.append(text("p", fieldWords(after), "map-update-after"));
    return [row];
  });
}

// One rewrite: the part, whether it is a new part's first text or a drifted part's rewrite, why the text it replaces was flagged, the text
// before and after, and Keep or Undo.
function rewriteNode(now: Update, rewrite: MapRewrite, name: (id: string) => string): HTMLElement {
  const card = text("li", "", "map-update-rewrite");
  card.dataset.key = `update rewrite ${rewrite.part}`;
  const head = text("div", "", "map-update-rewrite-head");
  const title = text("span", name(rewrite.part), "map-update-name");
  title.setAttribute("translate", "no");
  head.append(title, text("span", rewrite.new ? "New text" : "Rewrite", "map-drafting-tag"));
  card.append(head);
  const why = rewrite.summary ?? rewrite.why;
  if (why) card.append(text("p", why, "map-scan-sub map-update-why"));
  card.append(...changes(rewrite));
  const busy = now.busy === `part ${rewrite.part}`;
  const waiting = now.busy ? "The press on its way is not done" : null;
  const keep = pressable(text("button", busy ? "Keeping…" : "Keep", "btn small primary"), null, () => {
    if (!isUnavailable(keep)) onShown((project) => settle(project, rewrite.part, "map_update_keep"))();
  });
  keep.dataset.key = `update keep ${rewrite.part}`;
  availability(keep, `Put this text on ${name(rewrite.part)} in the map, as an edit you can undo`, waiting);
  const undo = pressable(text("button", "Undo", "btn small"), null, () => {
    if (!isUnavailable(undo)) onShown((project) => settle(project, rewrite.part, "map_update_undo"))();
  });
  undo.dataset.key = `update undo ${rewrite.part}`;
  availability(undo, "Throw this text away; the map keeps what it says now", waiting);
  const actions = text("div", "", "map-pending-actions");
  actions.append(keep, undo);
  card.append(actions);
  return card;
}

// Keep or Undo one rewrite, then the run and the map are read again.
function settle(project: string, part: string, command: "map_update_keep" | "map_update_undo") {
  const now = mine(project);
  if (now.busy) return;
  now.busy = `part ${part}`;
  now.note = null;
  redraw();
  invoke(command, { project, part }).then(
    () => undefined,
    (why: unknown) => {
      failure(command)(why);
      now.note = messageOf(why);
    },
  ).finally(() => {
    now.busy = null;
    readRun(project, true);
    last?.reload(project);
  });
}

// Whether `run` has nothing left: no step runs and no text waits to be kept or undone.
const over = (run: MapDraft) => !stepsRun(run.groups) && (run.proposals ?? []).length === 0;

// Stop, or Done once nothing is left (as the run stands at the press): the run is discarded, which frees the project for the next one.
async function leave(project: string) {
  const now = mine(project);
  if (now.busy || !now.run) return;
  const stop = !over(now.run);
  if (stop && !(await confirmed({ heading: "Stop Update map?", lost: "The run stops, and the text it has written is thrown away. The map is not changed.", verb: "Stop the run" }))) return;
  now.busy = "stop";
  redraw();
  invoke("map_draft_discard", { project }).then(
    () => {
      now.run = null;
      now.open = false;
      stopTick();
      forgetBar(`update ${project}`);
    },
    (why: unknown) => {
      failure("map_draft_discard")(why);
      now.note = messageOf(why);
    },
  ).finally(() => {
    now.busy = null;
    redraw();
    last?.reload(project);
  });
}

// The run: its phase line and bar, what failed, each finished text with Keep or Undo, then Stop (or Done when nothing is left).
function runNodes(state: MapState, now: Update, run: MapDraft): HTMLElement[] {
  const name = namesOf(state);
  const head = text("h3", "Update map", "map-update-title");
  head.dataset.key = "update title";
  const bar = barOf(`update ${state.project}`, false)(run.groups, {}, Date.now());
  if (bar.phase === "Ready") forgetBar(`update ${state.project}`);
  const meter = meterOf(bar);
  meter.querySelector(".map-drafting-bar")?.setAttribute("aria-label", "Update map progress");
  const proposals = run.proposals ?? [];
  const flags = run.drift_flags ?? [];
  const running = stepsRun(run.groups);
  const outcome = flags.length ? "Some map text is still flagged" : "Everything checked is still true";
  const status = text("p", running ? `${bar.phase}…` : proposals.length ? `${counted(proposals.length, "text", "texts")} to keep or undo` : outcome, "map-scan-sub");
  status.dataset.key = "update status";
  status.setAttribute("role", "status");
  const shown: HTMLElement[] = [head, status, meter];
  const failed = run.groups.filter((group) => !group.undone && (group.state === "writer-failed" || group.state === "reviewer-failed"));
  for (const [i, group] of failed.entries()) {
    const note = text("p", `${group.state === "writer-failed" ? "Writing" : "Checking"} ${group.parts.map(name).join(", ")} failed: ${group.why ?? "no reason was given"}`, "map-scan-why");
    note.dataset.key = `update failed ${i}`;
    shown.push(note);
  }
  if (proposals.length) {
    const list = text("ul", "", "map-update-list");
    list.dataset.key = "update rewrites";
    list.append(...proposals.map((rewrite) => rewriteNode(now, rewrite, name)));
    shown.push(list);
  }
  // Shared text can be flagged on both of a link's parts. Purpose and caption flags belong to the rewrite cards.
  const otherFlags = new Map(flags.filter(({ item, part }) => item !== `part:${part}/purpose` && item !== `part:${part}/caption`)
    .map((flag) => [flag.item, flag]));
  if (otherFlags.size) {
    const list = text("ul", "", "map-drift-flags");
    list.dataset.key = "update flags";
    list.setAttribute("role", "list");
    list.append(...[...otherFlags.values()].map((flag) => text("li", flagLine(flag))));
    shown.push(list);
  }
  if (now.note) shown.push(failedNote(now.note));
  const done = over(run);
  const leaveButton = pressable(text("button", done ? "Done" : "Stop the run", done ? "btn small primary" : "btn small quiet"), null, onShown((project) => void leave(project)));
  leaveButton.dataset.key = "update leave";
  hint(leaveButton, done ? "Close the run" : "Stop the run and throw away the text it wrote; the map is not changed");
  shown.push(actionsOf(leaveButton));
  return shown;
}
