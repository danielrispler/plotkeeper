// This week's placements survive the trip from scan to live map. New words
// don't change ownership. Keep one request and give its answer to the latest
// draw only, so Git never holds up a plate or a group of words.
import { pathLink } from "./editor-link.js";
import { failure, hint, invoke, keyed, pressable, text } from "./dom.js";
import { counted, fogSource, own, type Part } from "./map-model.js";
import type { MapState, MapWeek, UnreadCommit, WeekCommit } from "./types.js";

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

export function readWeek(state: MapState, map: string, paint: Reading["paint"]) {
  if (reading?.project !== state.project || reading.map !== map || reading.head !== state.commit) {
    const { parts, links, ignored } = JSON.parse(map) as { parts: Part[]; links: unknown; ignored: unknown };
    const key = JSON.stringify([state.project, state.commit, parts.map(({ id, paths }) => [id, paths]), links, ignored]);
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

export function scanWeekLine() {
  const line = text("p", "", "map-scan-sub week-line");
  line.dataset.key = "week";
  line.setAttribute("aria-live", "polite");
  line.hidden = true;
  return line;
}

export function paintScanWeek(body: HTMLElement, week: MapWeek) {
  const line = body.querySelector<HTMLElement>(".week-line");
  if (!line) return;
  line.hidden = week.areas_changed === 0;
  line.textContent = line.hidden ? "" : `Your project changed in ${counted(week.areas_changed, "area", "areas")} this week`;
  for (const plate of body.querySelectorAll<HTMLElement>(".plate[data-id]")) {
    plate.classList.toggle("week-bracket", !!own(week.parts, plate.dataset.id ?? "")?.lines);
  }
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
