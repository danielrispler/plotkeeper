import { logStop } from "./stop-rules.js";
import { age, cut, element, failure, glyphOnly, hint, invoke, keepOnly, keyed, mark, newest, patch, pressable, prose, statusLine, stepText, text } from "./dom.js";
import { setBadge } from "./install-hint.js";
import { hideClearToast, showClearToast } from "./toast.js";
import { counts } from "./times.js";
import { logo, logoKey, noContextNote } from "./logos.js";
import { holdGroups, knownProjects, projectGroups } from "./projects.js";
import { openMap, shownProject } from "./map.js";
import { pressHeader } from "./map-model.js";
import { closePanel, panelShown, redrawPanel, showHistory } from "./panel.js";
import { isSelected, setListed, studio } from "./state.js";
import { titled } from "./keys.js";
import { stateLabels } from "./types.js";
import { hoverAgents, isFound, refreshAgents, rowNote } from "./map-agents.js";
import { showTitle } from "./alerts.js";
import { briefMarkFor, openBriefOnMap, waitingOf } from "./rail-brief.js";
import { agentLine, agentState, childrenOf, chipText, clearing, contextTitle, doneCount, drawn, folds, heldAgents, inHistory, landedToClear, rowMark, rowText, rowTime, secondLine, sessionName, sidebarSessions, status, stripLabels, withNote, } from "./list-model.js";
let deps = { pressSession: () => { }, askHide: async () => { }, lastHeadline: () => null, forget: () => { }, drawn: () => { } };
export function startList(given) {
    deps = given;
    window.addEventListener("focus", () => {
        staleDots();
        drawSidebar();
    });
    document.addEventListener("animationstart", ({ animationName, target }) => {
        if (animationName === "spin")
            for (const turn of target.getAnimations())
                turn.startTime = 0;
    });
}
const marks = new Map();
let marksStale = true;
const whyText = { broken: "A test that backs a law failed on main", brief: "A PR brief is waiting" };
const dotTitle = (why) => why.map((reason) => whyText[reason]).join("\n");
export const staleDots = () => {
    marksStale = true;
};
const latestDots = newest();
async function readDots() {
    marksStale = false;
    let now;
    try {
        now = await latestDots(invoke("map_marks", { projects: knownProjects() }));
    }
    catch (e) {
        marksStale = true;
        throw e;
    }
    if (!now)
        return;
    const key = (entries) => JSON.stringify(entries);
    if (key(now.map((mark) => [mark.project, mark.why])) === key([...marks]))
        return;
    marks.clear();
    for (const mark of now)
        marks.set(mark.project, mark.why);
    drawSidebar();
}
function pressHead(path) {
    const projectOf = (id) => studio.listed.find((s) => s.id === id)?.project ?? null;
    const next = pressHeader({ project: shownProject(), panel: panelShown() }, path, projectOf);
    if (next.panel === null && panelShown() !== null)
        closePanel();
    openMap(next.project);
}
const collapsed = ["idle"];
const opened = new Set();
const shut = new Set();
const projectOpen = (key) => !shut.has(key);
function nameTitle(session) {
    const [name, identity] = [sessionName(session), session.identity.name];
    return session.name || !identity || name === identity ? "" : `${name} · ${identity}`;
}
function nameNode(session) {
    const node = keyed(cut(text("span", sessionName(session), "name")), `name-${session.id}`);
    const full = nameTitle(session);
    return full ? hint(node, full, "start") : node;
}
function markNode(session) {
    const node = text("span", rowMark(session), "id");
    node.setAttribute("data-key", `mark-${session.id}`);
    const context = contextTitle(session.transcript.context);
    return context ? mark(node, context, "start") : node;
}
function glyph(where, state, unseen = false, landed = false, unwatched = false) {
    const [shape, word] = status(state, unseen, landed, unwatched);
    const node = text("span", "", "glyph");
    node.dataset.glyph = shape;
    node.setAttribute("role", "img");
    node.setAttribute("aria-label", word);
    if (shape === "check") {
        node.setAttribute("data-key", `glyph ${where}`);
        return mark(node, word, "start");
    }
    return node;
}
const rowKey = (session, id) => `${session.id} ${id}`;
const folded = new Set();
const foldedIn = (session) => ({ has: (id) => folded.has(rowKey(session, id)) });
function done(all, children = []) {
    const faded = doneCount(all, children);
    return faded ? [text("span", `${faded} done`, "id")] : [];
}
function rowLines(button, state, name, below, unseen = false, landed = false, unwatched = false, note = null) {
    const first = text("span", "", "l1");
    first.append(...name, glyph(button.getAttribute("data-key") ?? "", state, unseen, landed, unwatched));
    button.append(first);
    button.classList.toggle("unseen", unseen);
    if (below) {
        const second = text("span", "", "l2");
        second.append(...below);
        button.append(second);
    }
    hint(button, withNote(`${name[0]?.textContent ?? ""} · ${status(state, unseen, landed, unwatched)[1]}`, note), "start");
    return first;
}
function selecting(id, agent, key = `${id} ${agent ?? ""}`) {
    const button = pressable(document.createElement("button"), isSelected(id, agent), (event) => {
        if (event.detail === 0)
            void deps.pressSession(id, agent);
    });
    button.dataset.key = key;
    button.addEventListener("pointerdown", (event) => event.button === 0 && deps.pressSession(id, agent));
    return button;
}
export function row(session, children, token = null) {
    const button = selecting(session.id, null);
    button.classList.add("row", "session-row");
    button.classList.toggle("found", isFound(session.id));
    const line = secondLine(session, deps.lastHeadline);
    const turn = line === null ? null : rowTime(session, isSelected(session.id));
    const clock = text("span", "", "clock");
    const first = rowLines(button, session.state, [nameNode(session), markNode(session), ...(token ? [cut(text("span", token, "id token"))] : [])], line === null
        ? null
        : [...done(children, children.get("session")), rowLine(line, session.id), ...(turn ? [hint(counts(clock, turn[1], `row ${session.id}`), turn[0], "start")] : [])], session.unseen, session.landed, !session.pid, rowNote(session.id));
    button.addEventListener("pointerenter", () => hoverAgents(session.id, button));
    button.addEventListener("pointerleave", () => hoverAgents(null));
    first.prepend(logo(logoKey(session), noContextNote(session) || undefined, `row-${session.id}`, "start"));
    return button;
}
function rowLine(line, key) {
    const [shown, full] = rowText(line);
    const node = prose("span", shown);
    node.className = "row-step";
    node.dir = "auto";
    cut(node);
    if (!full)
        return node;
    node.setAttribute("data-key", `step-${key}`);
    return hint(node, full, "start");
}
export function agentRow(session, children, agent, depth) {
    const button = selecting(session.id, agent.id);
    button.classList.add("row", agent.kind);
    button.style.paddingInlineStart = `calc(var(--sp-4) + var(--indent) * ${depth + 1})`;
    const [, stateName] = agentState(session, agent);
    const details = agent.kind === "worker"
        ? [stepText(agent.last_step)]
        : [agent.agent_type, age(agent.started_at, agent.ended_at ?? Date.now()), agent.result];
    const line = agentLine(stateName, details);
    const first = rowLines(button, stateName, [text("span", agent.name, "name")], line === null ? null : [...done(children, children.get(agent.id)), rowLine(line, agent.id)]);
    first.classList.toggle("failed", agent.failed && !agent.opened);
    return button;
}
const CHEVRON = '<path d="M5 3l4 4-4 4"/>';
const CROSS = '<path d="M3.5 3.5l7 7M10.5 3.5l-7 7"/>';
function icon(name, path, click) {
    const button = pressable(text("button", "", name), null, click);
    button.innerHTML = `<svg viewBox="0 0 14 14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">${path}</svg>`;
    return button;
}
export function item(key, depth, toggle, row, remove, brief = null) {
    const node = document.createElement("div");
    node.className = "item";
    node.dataset.key = key;
    if (toggle) {
        const fold = icon("fold", CHEVRON, () => {
            if (!folded.delete(key))
                folded.add(key);
            drawSidebar();
        });
        fold.dataset.key = `${key} fold`;
        fold.setAttribute("aria-label", `Subagents of ${row.querySelector(".name")?.textContent || "Subagent"}`);
        fold.setAttribute("aria-expanded", String(toggle.open));
        hint(fold, "Show or hide its subagents", "start");
        if (toggle.hiding)
            row.querySelector(".name")?.after(text("span", `${toggle.hiding} hidden`, "id"));
        fold.style.insetInlineStart = `calc(var(--indent) * ${depth})`;
        node.append(fold);
    }
    node.append(row, ...(brief ? [brief] : []), ...(remove ? [remove] : []));
    return node;
}
export function hiding(session) {
    const now = () => studio.listed.find((listed) => listed.id === session.id) ?? session;
    const button = icon("hide", CROSS, () => void deps.askHide(now()).catch(failure("hide", "error")));
    button.dataset.key = `${session.id} hide`;
    button.setAttribute("aria-label", `Hide ${sessionName(session)}…`);
    hint(button, "Hide this session from the list and History…", "start");
    return button;
}
function tree(session, token) {
    const agents = holding ? heldAgents(session, (agent) => knownAgents.has(rowKey(session, agent.id))) : session.agents;
    if (holding)
        for (const agent of agents)
            knownAgents.add(rowKey(session, agent.id));
    const children = childrenOf({ agents });
    const shut = foldedIn(session);
    const rows = (parent, depth, under) => drawn(session, children, parent, depth, shut, under).map(({ agent, depth }) => item(rowKey(session, agent.id), depth, folds(session, children, [agent.id], shut), agentRow(session, children, agent, depth), null));
    const under = shut.has("session");
    const unattached = rows("unattached", 2, under);
    const label = text("p", "Unattached", "unattached");
    const brief = briefMarkFor(session, waitingOf(session, drawSidebar), openBriefOnMap);
    const top = item(rowKey(session, "session"), 0, folds(session, children, ["session", "unattached"], shut), row(session, children, token), hiding(session), brief);
    return [top, ...rows("session", 1, under), ...(unattached.length ? [label, ...unattached] : [])];
}
function idle(count, toggle) {
    const button = pressable(text("button", `${count} idle`), null, toggle);
    button.dataset.key = "strip idle";
    return hint(button, titled(studio.files.keymap, "Open the session list, idle sessions among it", "studio::ToggleList"), "start");
}
export function strip(sessions, shown = sessions.filter((session) => !collapsed.includes(session.state))) {
    const toggle = () => document.body.classList.toggle("list-open");
    const open = pressable(document.createElement("button"), null, toggle);
    open.classList.add("open");
    open.setAttribute("aria-label", "Session list");
    open.append(glyphOnly("☰"));
    open.dataset.key = "strip open";
    hint(open, titled(studio.files.keymap, "Open the session list", "studio::ToggleList"), "start");
    const labels = stripLabels(shown);
    const rest = sessions.length - shown.length;
    return [
        open,
        ...shown.map((session, i) => {
            const button = selecting(session.id, null, `strip ${session.id}`);
            button.setAttribute("aria-pressed", String(isSelected(session.id)));
            button.append(glyph(`strip ${session.id}`, session.state, session.unseen, session.landed), labels[i] ?? "");
            return hint(button, `${sessionName(session)} · ${status(session.state, session.unseen, session.landed)[1]}`, "start");
        }),
        ...(rest ? [idle(rest, toggle)] : []),
    ];
}
const stillLanded = (id) => landedToClear(studio.listed).find((s) => s.id === id);
const landedClear = clearing({ set: (run, ms) => setTimeout(run, ms), clear: (id) => clearTimeout(id) }, {
    landed: stillLanded,
    commit: (session) => invoke("clear_session", { id: session.id, lastEventAt: session.last_event_at }).catch((e) => {
        failure("clear_session", "error")(e);
        throw e;
    }),
    changed: (pending) => {
        if (pending.length)
            showClearToast(pending.length, () => landedClear.undo());
        else
            hideClearToast();
        drawShown();
    },
});
function projectMore(group) {
    const openHere = () => element("project-actions").matches(":popover-open") && element("project-actions").dataset.project === group.key;
    let wasOpen = false;
    const more = pressable(text("button", "⋯", "project-more link"), null, () => {
        const menu = element("project-actions");
        const close = wasOpen || openHere();
        wasOpen = false;
        if (close)
            return menu.hidePopover();
        menu.dataset.project = group.key;
        menu.showPopover({ source: more });
    });
    more.addEventListener("pointerdown", () => (wasOpen = openHere()));
    more.dataset.key = `more ${group.key}`;
    more.setAttribute("aria-label", `More actions for ${group.name}`);
    return hint(more, "Project", "start");
}
export function projectHead(group) {
    const head = document.createElement("div");
    head.className = ["project-head", ...(group.gone ? ["gone"] : []), ...(group.key === shownProject() ? ["current"] : [])].join(" ");
    head.dataset.key = `head ${group.key}`;
    head.dataset.project = group.key;
    const name = pressable(text("button", "", "project-toggle quiet"), null, () => pressHead(group.key));
    name.dataset.key = `toggle ${group.key}`;
    name.append(text("span", group.name, "name"));
    if (group.rollup)
        name.append(glyph(`head ${group.key}`, group.rollup));
    const why = marks.get(group.key);
    if (why?.length) {
        name.append(mark(keyed(text("span", "", "project-dot mist-swatch"), `dot ${group.key}`), dotTitle(why), "start"));
    }
    hint(name, `${group.gone ? `${group.key} is gone` : group.key || group.name}\nShow its map`, "start");
    const fold = group.live ? icon("fold", CHEVRON, () => {
        if (!shut.delete(group.key))
            shut.add(group.key);
        drawSidebar();
    }) : null;
    if (fold) {
        fold.dataset.key = `fold ${group.key}`;
        fold.setAttribute("aria-label", `Sessions of ${group.name}`);
        fold.setAttribute("aria-expanded", String(projectOpen(group.key)));
        hint(fold, "Fold or unfold its sessions", "start");
    }
    head.append(...(fold ? [fold] : []), name, ...(group.live ? [] : [projectMore(group)]));
    return head;
}
function projectNode(group) {
    const node = document.createElement("section");
    node.className = "project";
    node.dataset.key = group.key;
    node.append(projectHead(group));
    if (!projectOpen(group.key) || !group.states.length)
        return node;
    const body = document.createElement("div");
    body.className = "project-body";
    body.dataset.key = "body";
    const seen = new Map();
    for (const { state, sessions } of group.states) {
        const rows = sessions.flatMap((session) => tree(session, null));
        const nth = seen.get(state) ?? 0;
        seen.set(state, nth + 1);
        const key = nth ? `${state} ${nth}` : state;
        if (!collapsed.includes(state)) {
            const states = document.createElement("div");
            states.dataset.key = key;
            states.append(...rows);
            body.append(states);
            continue;
        }
        const folded = document.createElement("details");
        folded.dataset.key = key;
        const id = `${group.key} ${state}`;
        folded.open = opened.has(id);
        folded.addEventListener("toggle", () => (folded.open ? opened.add(id) : opened.delete(id)));
        folded.append(hint(text("summary", `${stateLabels[state]} · ${sessions.length}`), `Show or hide the ${stateLabels[state].toLowerCase()} sessions`, "start"), ...rows);
        body.append(folded);
    }
    node.append(body);
    return node;
}
let holding = false;
let shownGroups = [];
let stripped = [];
let knownAgents = new Set();
export function holdList(held) {
    if (holding === held)
        return;
    holding = held;
    if (!held)
        drawShown();
}
export const listOrder = () => shownGroups.flatMap((group) => group.states.flatMap(({ sessions }) => sessions));
let listRead = "waiting";
export function listUnread(again) {
    if (again === null)
        listRead = "read";
    else if (listRead !== "read") {
        listRead = again;
        drawSidebar();
    }
}
export function drawSidebar() {
    if (marksStale && studio.projects.length)
        readDots().catch(failure("map_marks"));
    const groups = projectGroups(studio.listed, studio.projects, landedClear.hidden);
    shownGroups = holding ? holdGroups(shownGroups, groups) : groups;
    if (!holding)
        knownAgents = new Set(studio.listed.flatMap((session) => session.agents.map((agent) => rowKey(session, agent.id))));
    const line = typeof listRead === "function" ? statusLine("error", "The sessions could not be read.", listRead) : listRead === "read" && !shownGroups.length ? statusLine("empty", "No sessions") : null;
    patch(element("groups"), [...(line ? [keyed(line, "status")] : []), ...shownGroups.map(projectNode)]);
    patch(element("history-link"), [...historyLink(studio.listed), ...clearLanded(landedToClear(studio.listed, landedClear.hidden))]);
}
function historyLink(sessions) {
    const count = sessions.filter(inHistory).length;
    if (!count)
        return [];
    const link = pressable(text("button", `History · ${count}`, "history-link"), null, showHistory);
    link.dataset.key = "history";
    return [hint(link, "Show the ended and cleared sessions", "start")];
}
function clearLanded(landed) {
    if (!landed.length)
        return [];
    const button = pressable(text("button", "Clear landed", "clear-landed quiet"), null, () => landedClear.clear(landedToClear(studio.listed, landedClear.hidden)));
    button.dataset.key = "clear";
    return [hint(button, "Clear every landed session; Undo for a few seconds", "start")];
}
export function showSessions(sessions) {
    setListed(sessions);
    keepOnly(folded, (key) => sessions.some((session) => key.startsWith(`${session.id} `)));
    deps.forget(sessions);
    if (sessions.length)
        logStop("session");
    void refreshAgents();
    landedClear.sync();
    redrawPanel();
    drawShown();
    drawChip(sidebarSessions(sessions));
}
export function listedAway(sessions) {
    setListed(sessions);
    if (sessions.length)
        logStop("session");
    countUnseen();
    drawChip(sidebarSessions(sessions));
}
const countUnseen = (live = sidebarSessions(studio.listed, landedClear.hidden)) => showTitle(live.filter((session) => session.unseen).length);
export function drawChip(sessions) {
    const chip = element("needs-you");
    chip.textContent = chipText(sessions);
    chip.hidden = chip.textContent === "";
    setBadge(sessions.filter((session) => session.state === "needs_you").length);
    hint(chip, "Go to the first session that needs you");
}
function drawShown() {
    const live = sidebarSessions(studio.listed, landedClear.hidden);
    drawSidebar();
    const now = listOrder().filter((session) => !collapsed.includes(session.state));
    const kept = holding ? stripped.flatMap((id) => live.find((session) => session.id === id) ?? []) : [];
    const shown = [...kept, ...now.filter((session) => !kept.includes(session))];
    stripped = shown.map(({ id }) => id);
    patch(element("strip"), strip(live, shown));
    countUnseen(live);
    deps.drawn();
}
