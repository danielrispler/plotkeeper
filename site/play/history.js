import { cut, glyphOnly, hint, patch, pressable, statusLine, text } from "./dom.js";
import { hiding, item, row } from "./list.js";
import { childrenOf, inHistory, sessionName } from "./list-model.js";
import { studio } from "./state.js";
import { sessionProjectName } from "./projects.js";
export const projectName = (session) => sessionProjectName(session);
export const branchOf = (session) => session.transcript?.branch ?? session.identity?.branch ?? "";
export function matches(session, query) {
    const needle = query.trim().toLowerCase();
    return !needle || [sessionName(session), projectName(session), branchOf(session)].some((field) => field.toLowerCase().includes(needle));
}
export const historyRows = (sessions, query) => sessions.filter((session) => inHistory(session) && matches(session, query)).sort((a, b) => b.last_event_at - a.last_event_at);
let opening = () => { };
export function onPlay(open) {
    opening = open;
}
function play(session) {
    const button = pressable(text("button", "", "play"), null, () => opening(session.id));
    button.dataset.key = `${session.id} play`;
    button.setAttribute("aria-label", `Timeline of ${sessionName(session)}`);
    button.append(glyphOnly("▶"));
    return hint(button, "Step through this session's turns on the map", "start");
}
let query = "";
export function drawHistory(box, sessions) {
    box.classList.add("history");
    const search = document.createElement("input");
    search.classList.add("field");
    search.type = "search";
    search.name = "history-search";
    search.autocomplete = "off";
    search.placeholder = "Search by name, project or branch…";
    search.setAttribute("aria-label", "Search history");
    search.dataset.key = "search";
    search.value = query;
    search.oninput = () => {
        query = search.value;
        drawHistory(box, studio.listed);
    };
    const rows = historyRows(sessions, query);
    const empty = statusLine("empty", query.trim() ? "No session matches" : "No ended or cleared sessions");
    empty.dataset.key = "none";
    patch(box, [
        search,
        ...(rows.length ? [] : [empty]),
        ...rows.map((session) => {
            const line = row(session, childrenOf(session));
            const detail = [projectName(session), branchOf(session)].filter(Boolean).join(" · ");
            line.append(cut(text("span", detail, "l2")));
            return item(session.id, 0, null, line, hiding(session), session.turns.length ? play(session) : null);
        }),
    ]);
}
