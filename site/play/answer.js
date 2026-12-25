import { releaseMode, shownMode } from "./banner.js";
import { failure, invoke, listen } from "./dom.js";
import { studio } from "./state.js";
import { askKind } from "./types.js";
export const cardShown = (ask, agent) => askKind(ask.tool_name) !== "question" || (ask.agent_id ?? null) === agent;
let current = null;
let redraw = () => { };
const sent = new Set();
let lastSent = null;
let answeredPermission = null;
export const sentTo = (nonce) => (lastSent?.nonce === nonce ? lastSent.reply : null);
const canonical = (value) => {
    if (Array.isArray(value))
        return value.map(canonical);
    if (value === null || typeof value !== "object")
        return value;
    const entries = Object.entries(value).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return Object.fromEntries(entries.map(([key, item]) => [key, canonical(item)]));
};
const same = (a, b) => JSON.stringify(canonical(a)) === JSON.stringify(canonical(b));
export const askFor = (question) => here().find((ask) => askKind(ask.tool_name) === "question" &&
    (ask.agent_id ?? null) === question.agent &&
    same(ask.tool_input.questions, question.questions)) ?? null;
export const openDecisions = () => here().filter((ask) => askKind(ask.tool_name) !== "question");
const here = () => (current !== null && current.session === shown().session ? current.asks : []);
export const asksKnown = (session) => current !== null && current.session === (session.resume_id || session.id) && current.session === shown().session;
const answersHere = (session) => session?.capabilities.agent === "claude";
const permissionFor = (ask, agent) => askKind(ask.tool_name) === "permission" && (ask.agent_id ?? null) === agent;
export function permissionInTerminal(session) {
    const asker = session.asker;
    if (asker?.on !== "permission")
        return false;
    if (!answersHere(session))
        return true;
    if (!asksKnown(session))
        return false;
    const answered = answeredPermission;
    if (answered?.session === (session.resume_id || session.id) && answered.agent === asker.agent && answered.since === asker.since)
        return false;
    return !here().some((ask) => permissionFor(ask, asker.agent));
}
const stopped = () => {
    const session = studio.selection?.session;
    return answersHere(session) ? (session?.stopped_waiting ?? []) : [];
};
export const timedOut = (question) => stopped().some((call) => askKind(call.tool) === "question" && call.agent === question.agent && same(call.input.questions, question.questions));
export const timedOutPlans = () => stopped().filter((call) => askKind(call.tool) === "plan");
const watch = (session) => invoke("watch", { session }).catch((e) => {
    failure("watch")(e);
    return [];
});
let watched = "";
const shown = () => {
    const selection = document.visibilityState === "visible" ? studio.selection : null;
    const selected = answersHere(selection?.session) ? selection?.session : undefined;
    const session = selected ? selected.resume_id || selected.id : null;
    return { session, agent: selection?.agent ?? null };
};
function take(asks) {
    const { session, agent } = shown();
    for (const nonce of sent)
        if (!asks.some((ask) => ask.nonce === nonce))
            sent.delete(nonce);
    const open = asks.filter((ask) => cardShown(ask, agent) && !sent.has(ask.nonce));
    const next = session === null ? null : { session, asks: open };
    const nonces = (asked) => asked?.asks.map((ask) => ask.nonce).join() ?? "";
    if (nonces(next) === nonces(current) && next?.session === current?.session)
        return;
    current = next;
    redraw();
}
export async function rewatch() {
    const { session, agent } = shown();
    const key = JSON.stringify([session, agent]);
    if (key === watched)
        return;
    watched = key;
    take(await watch(session));
}
export function startWatching(draw) {
    redraw = draw;
    listen("ask", (asks) => take(asks));
    document.addEventListener("visibilitychange", rewatch);
    rewatch().catch(failure("watch"));
    setInterval(() => {
        if (document.visibilityState === "visible")
            invoke("alive").catch(() => { });
    }, 1000);
}
export async function sendAnswer(ask, reply) {
    if (current === null || !here().some((open) => open.nonce === ask.nonce))
        return;
    const { session } = current;
    sent.add(ask.nonce);
    lastSent = { nonce: ask.nonce, reply };
    const asker = studio.selection?.session.asker;
    if (asker?.on === "permission" && permissionFor(ask, asker.agent)) {
        answeredPermission = { nonce: ask.nonce, session, agent: asker.agent, since: asker.since };
    }
    const row = studio.selection?.session.id;
    if (row !== undefined && shownMode(row) === "decision")
        releaseMode();
    if (row !== undefined)
        invoke("see_session", { id: row }).catch(failure("see_session"));
    current = { session, asks: current.asks.filter((open) => open.nonce !== ask.nonce) };
    redraw();
    const args = { session, nonce: ask.nonce, answers: null, decision: null, mode: null, message: null, ...reply };
    await invoke("answer", args).catch((e) => {
        if (lastSent?.nonce === ask.nonce)
            lastSent = null;
        if (answeredPermission?.nonce === ask.nonce)
            answeredPermission = null;
        redraw();
        failure("answer", "error")(e);
    });
}
