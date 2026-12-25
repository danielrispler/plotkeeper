import { element, glyphOnly, hint, keyed, pageStore, patch, pressable, prose, text } from "./dom.js";
const more = {
    claude: "Nothing after a prompt? Run /reload-plugins in that session.",
    codex: "Codex counts new hooks: with exactly 8, all of them are plotkeeper's; with more, some are not.",
};
const SHOWS = "It shows on the map when it first reads a file.";
const alone = {
    codex: "Trust plotkeeper's hooks in Codex to see its sessions",
    qwen: "Open Qwen Code sessions need `/reload-plugins`",
    copilot: "Open Copilot sessions need `/new`",
    cline: "Open Cline sessions need `/new`",
};
const needStep = (names) => names.length === 1 ? `${names[0]} needs one step` : `${names.slice(0, -1).join(", ")} and ${names.at(-1)} each need a step`;
function closed(waiting) {
    const ready = waiting.filter((agent) => !agent.step).map((agent) => agent.name);
    const steps = waiting.filter((agent) => agent.step);
    const left = steps.length ? needStep(steps.map((agent) => agent.name)) : "";
    if (!ready.length)
        return { lead: "One step left.", words: (steps.length === 1 && alone[steps[0]?.id ?? ""]) || left };
    const where = ready.length > 2 ? "one of your agents" : ready.join(" or ");
    return { lead: "Connected.", words: `Send your next prompt in ${where} to see it in the session list${left && `. ${left}`}` };
}
function lastBegun(session) {
    const onlyEnded = session.state === "ended" && session.last_event_at === session.started_at;
    return Math.max(onlyEnded ? 0 : session.started_at, session.turn_span?.start ?? 0);
}
export function connectLine(agents, sessions, kept) {
    const all = agents.map((agent) => {
        const key = `${agent.id}@${agent.connected_at}`;
        const was = kept(key);
        const counts = (session) => (agent.step ? [agent] : agents).some(({ id }) => id === session.capabilities.agent);
        const appeared = was === "appeared" || sessions.some((session) => counts(session) && lastBegun(session) >= agent.connected_at);
        return { agent, key, was, appeared };
    });
    const gone = all.filter((one) => one.appeared);
    const waiting = all.filter((one) => one.was === null && !one.appeared);
    return {
        appeared: gone.filter(({ was }) => was !== "appeared").map(({ key }) => key),
        line: waiting.length
            ? {
                ...closed(waiting.map(({ agent }) => agent)),
                fresh: !gone.length,
                rows: waiting.map(({ agent, key }) => ({ key, name: agent.name, lines: agent.next.split("\n").concat(SHOWS, more[agent.id] ?? []) })),
            }
            : null,
    };
}
const settled = new Map();
const settledAs = (key) => settled.get(key) ?? pageStore(`connect:${key}`).get();
function settle(key, as) {
    settled.set(key, as);
    pageStore(`connect:${key}`).set(as);
}
let agents = [];
let sessions = null;
let drawn = "null";
export function drawConnect(news) {
    agents = news.agents ?? agents;
    sessions = news.sessions ?? sessions;
    if (!sessions)
        return;
    const { appeared, line } = connectLine(agents, sessions, settledAs);
    for (const key of appeared)
        settle(key, "appeared");
    const now = JSON.stringify(line);
    if (now === drawn)
        return;
    drawn = now;
    const box = element("map-connect");
    const summary = element("map-connect-line");
    const focused = box.contains(document.activeElement);
    element("map-connect-status").textContent = line ? `${line.lead} ${line.words.replaceAll("`", "")}` : "";
    box.hidden = !line;
    patch(element("map-connect-rows"), (line?.rows ?? []).map(rowNode));
    if (!line) {
        box.open = false;
        if (focused)
            element("map").focus();
        return;
    }
    box.classList.toggle("fresh", line.fresh);
    patch(summary, [
        ...(line.lead === "Connected." ? [glyphOnly("✓", "map-connect-tick")] : []),
        text("strong", `${line.lead} `),
        prose("span", line.words),
    ]);
    if (focused && !box.contains(document.activeElement))
        summary.focus();
}
function rowNode({ key, name, lines }) {
    const row = keyed(text("li", "", "map-connect-row"), key);
    const words = text("div", "");
    words.append(text("strong", name), ...lines.map((line) => text("p", line)));
    const dismiss = keyed(pressable(text("button", "Dismiss", "quiet small"), null, () => {
        settle(key, "dismissed");
        drawConnect({});
    }), `connect-dismiss-${key}`);
    dismiss.setAttribute("aria-label", `Dismiss ${name}`);
    row.append(words, hint(dismiss, `Stop waiting for ${name}; it stays connected`));
    return row;
}
