import { sidebarSessions } from "./list-model.js";
import { pathKey, samePath } from "./paths.js";
import { studio } from "./state.js";
const liveStates = ["needs_you", "running", "your_turn", "idle"];
const lastSegment = (path) => path.split("/").filter(Boolean).pop() ?? "";
const projectName = (path) => lastSegment(path) || "~";
export const sessionProjectName = (session) => projectName(session.project);
const urgency = (sessions) => sessions.some(({ state }) => state === "needs_you") ? "needs_you" : sessions.some(({ state }) => state === "running") ? "running" : null;
export function projectGroups(sessions, saved = [], hidden = new Set()) {
    const by = new Map();
    const live = new Set();
    const spelled = new Map(saved.map((project) => [pathKey(project.path), project.path]));
    const shown = new Set(sidebarSessions(sessions, hidden));
    for (const session of sessions.filter(({ state }) => liveStates.includes(state))) {
        const folded = pathKey(session.project);
        live.add(folded);
        if (!shown.has(session))
            continue;
        const group = by.get(folded) ?? { key: spelled.get(folded) ?? session.project, members: [] };
        by.set(folded, { ...group, members: [...group.members, session] });
    }
    const gone = new Set(saved.filter((project) => project.gone).map((project) => pathKey(project.path)));
    for (const project of saved) {
        const folded = pathKey(project.path);
        if (!by.has(folded) && (live.has(folded) || !(project.gone || project.temporary)))
            by.set(folded, { key: project.path, members: [] });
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
export function holdGroups(last, now) {
    const was = new Map(last.map((group) => [group.key, group]));
    const order = [...last.filter((group) => now.some(({ key }) => key === group.key)), ...now.filter((group) => !was.has(group.key))];
    return order.map(({ key }) => {
        const group = now.find((group) => group.key === key);
        const held = was.get(key);
        if (!held)
            return group;
        const sessions = new Map(group.states.flatMap(({ sessions }) => sessions.map((session) => [session.id, session])));
        const states = held.states.flatMap(({ state, sessions: rows }) => {
            const kept = rows.flatMap((row) => sessions.get(row.id) ?? []);
            return kept.length ? [{ state, sessions: kept }] : [];
        });
        const placed = new Set(states.flatMap(({ sessions }) => sessions.map(({ id }) => id)));
        for (const session of sessions.values()) {
            if (placed.has(session.id))
                continue;
            const end = states.at(-1);
            if (end?.state === session.state)
                end.sessions.push(session);
            else
                states.push({ state: session.state, sessions: [session] });
        }
        return { ...group, states };
    });
}
export const sidebarOrder = (sessions) => projectGroups(sessions).flatMap((group) => group.states.flatMap((state) => state.sessions));
export const knownProjects = () => studio.projects.map((project) => project.path);
export function listedProjects() {
    const shown = new Set(projectGroups(studio.listed, studio.projects).map(({ key }) => key));
    return knownProjects().filter((path) => shown.has(path));
}
export const projectGone = (path) => studio.projects.some((project) => samePath(project.path, path) && project.gone);
export function selectedProject() {
    const own = studio.selection?.session.project;
    if (!own)
        return null;
    return studio.projects.find((project) => samePath(project.path, own))?.path ?? own;
}
