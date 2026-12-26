// This week's placements survive the trip from scan to live map. New words
// don't change ownership. Keep one request and give its answer to the latest
// draw only, so Git never holds up a plate or a group of words.
import { pathLink } from "./editor-link.js";
import { copyButton } from "./copy-button.js";
import { cut, element, failure, hint, invoke, keyed, patch, pressable, prose, sayAction, text } from "./dom.js";
import { counted, fogSource, own, type Part, startWith } from "./map-model.js";
import type { LandedCheck, MapState, MapWeek, UnreadCommit, WeekCommit } from "./types.js";

type Reading = {
  head: string | null;
  key: string;
  map: string;
  project: string;
  week: MapWeek | null;
  paint: (week: MapWeek) => void;
  pending: boolean;
};
let reading: Reading | null = null;

// Window focus can bring new commits or recorded turns even on an unchanged checkout map.
export function refreshWeek() {
  const request = reading;
  if (!request || request.pending) return;
  request.pending = true;
  const { project, map } = request;
  void invoke("map_week", { project, map }).then((week) => {
    if (reading !== request || !week) return;
    request.week = week;
    request.paint(week);
  }, failure("map_week")).finally(() => { request.pending = false; });
}

export function forgetWeek() {
  reading = null;
}

// What of `map` the week's answer rests on: its parts, links and ignored paths. The draft and the saved map write them in different orders.
function restsOn(map: string) {
  const { parts, links, ignored } = JSON.parse(map) as { parts: Part[]; links?: object[]; ignored?: string[] };
  return [
    parts.map(({ id, paths }) => JSON.stringify([id, [...paths].sort()])).sort(),
    (links ?? []).map((link) => JSON.stringify(Object.entries(link).sort())).sort(),
    [...(ignored ?? [])].sort(),
  ];
}

export function readWeek(state: MapState, map: string, paint: Reading["paint"]) {
  if (reading?.project !== state.project || reading.map !== map || reading.head !== state.commit) {
    const key = JSON.stringify([state.project, state.commit, restsOn(map)]);
    if (key !== reading?.key) {
      reading = { project: state.project, head: state.commit, key, map, paint, week: null, pending: false };
      refreshWeek();
      return null;
    }
    reading.map = map;
  }
  reading.paint = paint;
  return reading.week;
}

export function liveWeekParts(state: Pick<MapState, "user">, week: MapWeek | null): string[] {
  return week && !state.user.fog?.misted ? Object.entries(week.parts).flatMap(([id, part]) => part.lines ? [id] : []) : [];
}

export function buildWeekLine() {
  const line = text("p", "", "map-scan-sub week-line");
  line.dataset.key = "week";
  line.setAttribute("aria-live", "polite");
  line.hidden = true;
  return line;
}

export function paintBuildWeek(body: HTMLElement, week: MapWeek) {
  const line = body.querySelector<HTMLElement>(".week-line");
  if (!line) return;
  line.hidden = week.areas_changed === 0;
  line.textContent = line.hidden ? "" : `Your project changed in ${counted(week.areas_changed, "area", "areas")} this week`;
  for (const plate of body.querySelectorAll<HTMLElement>(".plate[data-id]")) {
    plate.classList.toggle("week-bracket", !!own(week.parts, plate.dataset.id ?? "")?.lines);
  }
}

// What Start with does as last drawn: `patch` keeps the first draw's button through Ready, where the row it opens becomes a sheet.
let pressStart: (part: Part) => void;

const summaryOf = ({ session_parts_changed: sessions, areas_changed: areas, commits_co_written: coWritten }: Partial<MapWeek>) =>
  sessions ? `Your agents changed ${counted(sessions, "part", "parts")} this week`
    : areas ? `${counted(areas, "area", "areas")} changed this week${coWritten ? `, ${coWritten} by commits your agents co-wrote` : ""}`
    : "";

function startButton({ part, label }: { part: Part; label: string }, says: (part: Part) => string) {
  return hint(keyed(pressable(text("button", label, "link"), null, () => pressStart(part)), `start-with:${part.id}`), says(part));
}

/** The week line under a build's head: this week's summary, then Start with, whose hint `says` and `press` opens. */
export function drawWeekHead(parts: readonly Part[], week: MapWeek | null, next: MapState["next"], says: (part: Part) => string, press: (part: Part) => void) {
  pressStart = press;
  hideWhy();
  const line = element("map-week");
  line.setAttribute("aria-live", "polite");
  const starting = startWith(parts, week?.start, next);
  const summary = summaryOf(week ?? {});
  line.hidden = !summary && !starting;
  const nodes: Node[] = summary ? [document.createTextNode(summary)] : [];
  if (starting) {
    if (summary) nodes.push(document.createTextNode(". "));
    nodes.push(startButton(starting, says));
  }
  patch(line, nodes);
}

// What the row's buttons do as last drawn, since `patch` keeps the first draw's, the project whose failed check was said aloud already, and this
// week's words as last drawn.
let checkAgain: () => void;
let command = "";
let told: string | null = null;
let weekWords = "";
const failedWords = "Could not check what landed, so newer changes may be missing.";

/**
 * The live map's row (#1685), of one height whatever it says: the check of what landed while it runs or after it failed, else this week's
 * summary and Start with. `again` reads the map with a new check. A failure is said aloud once, and again only when it fails after a Try again
 * or a check that ended well.
 */
export function drawMapRow(state: MapState, parts: readonly Part[], week: MapWeek | null, says: (part: Part) => string, press: (part: Part) => void, again: () => void) {
  pressStart = press;
  checkAgain = again;
  const line = element("map-week"), why = element("map-check-why");
  line.hidden = false;
  const check = state.landed_check;
  const nodes: Node[] = [];
  // This week's words are said aloud when they change, not when they come back after a check. The running check's never are, a failed one's once, below.
  let live = "off";
  const say = (words: string, full = words) => nodes.push(hint(keyed(text("span", words, "week-words"), "week-words"), full));
  if (check?.state === "checking") say("Checking what landed…");
  else if (check?.state === "failed") {
    say(failedWords);
    const retry = pressable(text("button", "Try again", "link"), null, () => {
      told = null;
      checkAgain();
    });
    const reason = pressable(text("button", "Why?", "link"), null);
    reason.setAttribute("commandfor", why.id);
    reason.setAttribute("command", "toggle-popover");
    nodes.push(hint(keyed(retry, "check again"), "Check once more what landed"), hint(keyed(reason, "check why"), "What this means for the map, and what to do"));
  } else {
    const starting = startWith(parts, week?.start, state.next);
    const summary = summaryOf(week ?? {});
    if (summary) say(starting ? `${summary}.` : summary, starting ? `${summary}. ${starting.label}` : summary);
    else if (week && !starting) say("Nothing changed this week");
    const words = [summary, starting?.label].filter(Boolean).join();
    if (words && (words !== weekWords || line.getAttribute("aria-live") === "polite")) live = "polite";
    weekWords = words;
    if (summary && starting) nodes.push(document.createTextNode(" "));
    if (starting) nodes.push(cut(startButton(starting, says)));
  }
  const now = document.activeElement;
  const held = line.contains(now) || why.contains(now);
  if (check?.state === "failed") drawWhy(why, check);
  else hideWhy();
  line.setAttribute("aria-live", live);
  patch(line, nodes);
  // The button that was pressed may be gone: the focus stays in the row.
  if (held && !line.contains(document.activeElement) && !why.contains(document.activeElement)) line.focus({ preventScroll: true });
  if (check?.state === "failed" && told !== state.project) {
    told = state.project;
    sayAction(failedWords);
  } else if (!check) told = null;
}

/** A project with no map, a past commit and Timeline mode have no row. */
export function hideMapRow() {
  element("map-week").hidden = true;
  hideWhy();
}

function hideWhy() {
  const why = element("map-check-why");
  if (why.matches(":popover-open")) why.hidePopover();
}

// What the failure means for the map, what happened and what to do, with its command: the server's words.
function drawWhy(why: HTMLElement, check: Extract<LandedCheck, { state: "failed" }>) {
  if (!why.dataset.wired) {
    why.dataset.wired = "true";
    // A press elsewhere closes it too, and only a press on another control takes the focus.
    why.addEventListener("toggle", (event) => {
      const now = document.activeElement as HTMLElement | null;
      if (event.newState === "closed" && (!now || now.tabIndex < 0 || now.matches(".map-canvas"))) {
        element("map-week").querySelector<HTMLElement>("[commandfor]")?.focus({ preventScroll: true });
      }
    });
  }
  const nodes: Node[] = [check.means, check.why].map((words) => text("p", words));
  nodes.push(prose("p", check.fix));
  command = check.command ?? "";
  if (command) {
    const row = text("div", "", "map-check-command");
    const line = text("code", command);
    line.setAttribute("translate", "no");
    row.append(line, keyed(copyButton("Copy the command", "Copy this command, to run in a terminal", () => command), "copy check command"));
    nodes.push(row);
  }
  patch(why, nodes);
}

const date = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", year: "numeric" });

// Both build details and the live sheet use the same landed PR panel as the history strip.
let openPr: (project: string, number: number, landed: string) => void;
export function onWeekPr(open: typeof openPr) {
  openPr = open;
}

// PR numbers come only from subjects. Leave ungrouped commits in log order.
export function weekList(project: string, commits: WeekCommit[]) {
  const list = text("div", "", "week-list");
  const groups = new Map<number, WeekCommit[]>();
  for (const commit of commits) {
    if (commit.pr === null) continue;
    const group = groups.get(commit.pr) ?? [];
    group.push(commit);
    groups.set(commit.pr, group);
  }
  for (const commit of commits) {
    if (commit.pr === null) list.append(commitRow(project, commit));
    else {
      const group = groups.get(commit.pr);
      if (group?.[0] !== commit) continue;
      const number = commit.pr;
      const button = pressable(text("button", `#${number}, from the commit message`, "link week-pr"), null,
        () => openPr(project, number, commit.sha));
      list.append(hint(keyed(button, `pr:${project}:${commit.sha}`), `Open PR #${number} at ${commit.sha.slice(0, 7)}`));
      for (const member of group) list.append(commitRow(project, member));
    }
  }
  return list;
}

function commitRow(project: string, commit: WeekCommit) {
  const row = keyed(text("div", ""), commit.sha);
  const subject = commit.subject || commit.sha.slice(0, 7);
  if (commit.url?.startsWith("https://github.com/")) {
    const link = text("a", subject);
    link.href = commit.url;
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    row.append(hint(link, "Open the commit on GitHub"));
  } else row.append(subject);
  const when = new Date(commit.at * 1000);
  const time = text("time", date.format(when));
  time.dateTime = when.toISOString();
  const meta = text("div", "", "week-meta");
  meta.append(time, ` · ${counted(commit.lines, "line", "lines")}`);
  row.append(meta);
  for (const path of commit.files) row.append(keyed(pathLink(project, path), path));
  return row;
}

export function unreadList(project: string, entries: UnreadCommit[], stepLaw?: string): HTMLOListElement {
  const list = text("ol", "", "week-list");
  list.setAttribute("role", "list");
  for (const entry of entries) {
    const row = keyed(text("li", "", "catch-up-source"), entry.commit);
    row.append(Object.assign(text("span", fogSource(entry, stepLaw)), { translate: false }));
    for (const path of entry.paths ?? []) row.append(keyed(pathLink(project, path), path));
    list.append(row);
  }
  return list;
}
