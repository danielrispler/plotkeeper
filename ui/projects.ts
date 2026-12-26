// The projects the list groups by (#97, #326, #381): each session's project folder, which the core sets once from the folder it started
// in (spec #659: git's top level, else that folder, a task's worktree's main checkout), so a `cd` never moves a session to another
// project. The page never derives a project from a session's folder. The server keeps them as the saved project list
// (`server/src/projects.rs`), so a project keeps its header after its sessions go; the Map view lists the same.

import { sidebarSessions } from "./list-model.js";
import { pathKey, samePath } from "./paths.js";
import { studio } from "./state.js";
import type { SavedProject, Session, SessionState } from "./types.js";
import { shownState } from "./words.js";

const liveStates: SessionState[] = ["needs_you", "running", "your_turn", "idle"];
type Rollup = "needs_you" | "running" | null;
type StateGroup<S> = { state: SessionState; sessions: S[] };
export type ProjectGroup<S> = {
  // The repository's main checkout.
  key: string;
  name: string;
  rollup: Rollup;
  states: StateGroup<S>[];
  // Its folder was moved or deleted.
  gone: boolean;
  // It has a live session, also one Clear landed took off the list.
  live: boolean;
};

const lastSegment = (path: string) => path.split("/").filter(Boolean).pop() ?? "";

// A project's name: its folder's, else "~".
const projectName = (path: string) => lastSegment(path) || "~";

// The name of the project a session belongs to.
export const sessionProjectName = (session: Pick<Session, "project">): string => projectName(session.project);

const urgency = (sessions: Parameters<typeof shownState>[0][]): Rollup =>
  sessions.some(({ state }) => state === "needs_you") ? "needs_you" : sessions.some((session) => shownState(session) === "running") ? "running" : null;

type Row = Pick<Session, "project" | "state" | "id"> & Partial<Pick<Session, "off_list" | "transcript">>;

// The sidebar's groups: one per repository, in the order its first live session is listed, then each saved project with no
// live session, as a header only, in the saved order, but for one that is gone or temporary (spec #659), which the server still lists so a
// gone one comes back with its folder. Inside a group the sessions are by state, and the header's rollup is its most urgent state. Ended
// sessions are in History. Those Clear landed took off the list (`hidden` in its Undo window, #382, then `off_list`) are left out of the
// groups, but still make their project live.
// A Windows folder is one group whichever case each spelled it in (`pathKey`, #936), keyed by the saved project's spelling, else by its
// first session's.
export function projectGroups<S extends Row>(sessions: S[], saved: SavedProject[] = [], hidden: ReadonlySet<string> = new Set()): ProjectGroup<S>[] {
  const by = new Map<string, { key: string; members: S[] }>();
  const live = new Set<string>();
  const spelled = new Map(saved.map((project) => [pathKey(project.path), project.path]));
  const shown = new Set(sidebarSessions(sessions, hidden));
  for (const session of sessions.filter(({ state }) => liveStates.includes(state))) {
    const folded = pathKey(session.project);
    live.add(folded);
    if (!shown.has(session)) continue;
    const group = by.get(folded) ?? { key: spelled.get(folded) ?? session.project, members: [] };
    by.set(folded, { ...group, members: [...group.members, session] });
  }
  const gone = new Set(saved.filter((project) => project.gone).map((project) => pathKey(project.path)));
  for (const project of saved) {
    const folded = pathKey(project.path);
    if (!by.has(folded) && (live.has(folded) || !(project.gone || project.temporary))) by.set(folded, { key: project.path, members: [] });
  }
  return [...by].map(([folded, { key, members }]) => ({
    key,
    name: projectName(key),
    rollup: urgency(members),
    states: liveStates.flatMap((state) => {
      const here = members.filter((session) => session.state === state);
      return here.length ? [{ state, sessions: here }] : [];
    }),
    gone: gone.has(folded),
    live: live.has(folded),
  }));
}

// The groups drawn while the list is held (spec #659): `now`'s groups, in `last`'s places. A group keeps its place, its sessions theirs, each in
// the state group it was drawn in, while its glyph shows its state now. A new session joins the end of its project's group, in the last state
// group when that is its state, else in one of its own; a new project joins the end of the groups. What `now` no longer has is left out.
export function holdGroups<S extends Pick<Session, "state" | "id">>(last: ProjectGroup<S>[], now: ProjectGroup<S>[]): ProjectGroup<S>[] {
  const was = new Map(last.map((group) => [group.key, group]));
  const order = [...last.filter((group) => now.some(({ key }) => key === group.key)), ...now.filter((group) => !was.has(group.key))];
  return order.map(({ key }) => {
    const group = now.find((group) => group.key === key) as ProjectGroup<S>;
    const held = was.get(key);
    if (!held) return group;
    const sessions = new Map(group.states.flatMap(({ sessions }) => sessions.map((session) => [session.id, session] as const)));
    const states = held.states.flatMap(({ state, sessions: rows }) => {
      const kept = rows.flatMap((row) => sessions.get(row.id) ?? []);
      return kept.length ? [{ state, sessions: kept }] : [];
    });
    const placed = new Set(states.flatMap(({ sessions }) => sessions.map(({ id }) => id)));
    for (const session of sessions.values()) {
      if (placed.has(session.id)) continue;
      const end = states.at(-1);
      if (end?.state === session.state) end.sessions.push(session);
      else states.push({ state: session.state, sessions: [session] });
    }
    return { ...group, states };
  });
}

// The sessions in the sidebar's real order: project by project, by state, without ended or cleared ones, as the map's agents are listed. The
// session keys step over the list's order on screen instead, which holds under the pointer (`listOrder` in `list.ts`).
export const sidebarOrder = <S extends Row>(sessions: S[]): S[] =>
  projectGroups(sessions).flatMap((group) => group.states.flatMap((state) => state.sessions));

// The saved projects, so the Map view reaches a project whose sessions all ended or were hidden.
export const knownProjects = (): string[] => studio.projects.map((project) => project.path);

// The saved projects the list shows, in the saved order: not one that is gone or temporary with no live session (spec #659), for the
// Map view to fall back to.
export function listedProjects(): string[] {
  const shown = new Set(projectGroups(studio.listed, studio.projects).map(({ key }) => key));
  return knownProjects().filter((path) => shown.has(path));
}

// Whether `path` is a saved project whose folder was moved or deleted.
export const projectGone = (path: string): boolean => studio.projects.some((project) => samePath(project.path, path) && project.gone);

// The project the selected session belongs to, in the saved project's spelling when one is the same folder (#936).
export function selectedProject(): string | null {
  const own = studio.selection?.session.project;
  if (!own) return null;
  return studio.projects.find((project) => samePath(project.path, own))?.path ?? own;
}
