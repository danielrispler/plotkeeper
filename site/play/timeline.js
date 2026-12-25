import { failure, glyphOnly, hint, invoke, keyed, patch, pressable, text, unseenWords, element } from "./dom.js";
import { currentMap, registerLayer, revealParts, setTimelineView } from "./map.js";
import { markMoment } from "./map-agents.js";
import { recheckSeen } from "./seen.js";
import { cameBack } from "./session-panel-model.js";
import { AGAIN_MS, callsOf, cleanReply, commandLabel, entryTurn, ledgerAsk, pushed, relPath, stepMarks, stepsCount, stepsOf, stripOf, turnMarks, turnTitle } from "./timeline-model.js";
import { plural, withoutAgentSays } from "./words.js";
let on = null;
let input = null;
export const timelineOn = (session) => on !== null && (session === undefined || on.session === session);
let wanted = null;
export function wantTimeline(session, turn = null) {
    wanted = { session, turn };
}
export function unwantTimeline(session) {
    if (wanted?.session === session)
        wanted = null;
}
export function enterWanted(given) {
    if (wanted?.session !== given.session.id)
        return;
    const { turn } = wanted;
    wanted = null;
    enterTimeline(given, false, turn);
}
export function enterTimeline(given, redraw = true, at = null) {
    const turn = entryTurn(given.session.turns, given.session.seen, at);
    if (turn === null)
        return;
    if (!on) {
        window.addEventListener("keydown", onKey);
        window.addEventListener("wheel", onWheel, { passive: true });
    }
    on = { session: given.session.id, turn, step: null, key: null, saw: false };
    input = given;
    focusCard = true;
    document.body.classList.add("timeline-on");
    setTimelineView(true);
    arrive(redraw);
}
export function leaveTimeline(redraw = true) {
    if (!on)
        return;
    on = null;
    wheel = undefined;
    panned = "";
    topOf = "";
    shownStep = "";
    window.removeEventListener("keydown", onKey);
    window.removeEventListener("wheel", onWheel);
    markMoment(null);
    document.body.classList.remove("timeline-on");
    for (const id of ["map-timeline", "map-timeline-banner"]) {
        const node = document.getElementById(id);
        if (!node)
            continue;
        node.hidden = true;
        node.replaceChildren();
    }
    setTimelineView(false);
    recheckSeen();
    if (!redraw)
        return;
    const active = document.activeElement;
    const lost = !active || active === document.body || !active.isConnected || (active.closest?.("#map-panel, #map-timeline, #map-timeline-banner") ?? null) !== null;
    input?.redraw();
    if (lost)
        document.querySelector("#session-panel .since-timeline")?.focus();
}
registerLayer("timeline", { open: () => on !== null, close: () => leaveTimeline() });
function go(turn, step = null) {
    if (!on || !input)
        return;
    const next = Math.max(0, Math.min(input.session.turns.length - 1, turn));
    if (next === on.turn && step === on.step)
        return;
    on.turn = next;
    on.step = step;
    on.key = step === null ? null : (stepsAt(input, next)[step]?.key ?? null);
    arrive();
}
const move = (turn) => go(turn);
function walk(by) {
    if (!on || !input)
        return;
    const { turn, step } = on;
    const count = stepsAt(input, turn).length;
    if (by > 0) {
        if (step === null ? count > 0 : step < count - 1)
            return go(turn, step === null ? 0 : step + 1);
        return go(turn + 1);
    }
    if (step !== null)
        return go(turn, step === 0 ? null : step - 1);
    if (turn === 0)
        return;
    const before = stepsAt(input, turn - 1).length;
    go(turn - 1, before ? before - 1 : null);
}
function arrive(redraw = true) {
    if (!on || !input)
        return;
    if (on.turn === input.session.turns.length - 1 && !on.saw) {
        on.saw = true;
        invoke("see_session", { id: on.session }).catch(failure("see_session"));
    }
    if (redraw)
        input.redraw();
}
function onKey(event) {
    const by = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
    if (!on || by === 0 || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
        return;
    const target = event.target;
    if (target?.isContentEditable || target?.matches?.("input, textarea, select") === true)
        return;
    event.preventDefault();
    walk(by);
}
const scrollerOf = (node) => node.closest("#story");
let wheel;
const LINE = 16;
function onWheel(event) {
    const target = event.target;
    if (!on || !target?.closest?.("#session-panel"))
        return;
    const scroller = scrollerOf(target);
    const top = !scroller || scroller.scrollTop <= 0;
    const end = !scroller || scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1;
    const dy = event.deltaMode === 1 ? event.deltaY * LINE : event.deltaY;
    const got = pushed(wheel, { dy, top, end, t: event.timeStamp });
    wheel = got.state;
    if (got.by)
        move(on.turn + got.by);
}
const ledgers = new Map();
const asking = new Set();
function ledgerOf(session) {
    const got = ledgers.get(session.id);
    const key = ledgerAsk(session, got, Date.now());
    if (key !== null && !asking.has(session.id)) {
        asking.add(session.id);
        invoke("session_calls", { id: session.id })
            .then((calls) => ledgers.set(session.id, { key, calls, at: Date.now(), failed: false }), (e) => {
            failure("session_calls")(e);
            ledgers.set(session.id, { key, calls: got?.calls ?? [], at: Date.now(), failed: true });
        })
            .then(() => {
            asking.delete(session.id);
            if (on?.session === session.id)
                input?.redraw();
        });
    }
    return got?.calls ?? [];
}
let placed = { key: "", project: "", found: {} };
let placing = "";
function placementOf(session, calls) {
    const project = currentMap()?.project;
    if (!project)
        return {};
    const paths = new Set();
    for (const turn of session.turns)
        for (const file of turn.files?.files ?? [])
            paths.add(file.path);
    for (const call of calls) {
        const path = relPath(call.file, session);
        if (path)
            paths.add(path);
    }
    const key = JSON.stringify([project, [...paths].sort()]);
    if (placed.key !== key && placing !== key && paths.size) {
        placing = key;
        invoke("map_place", { project, groups: Object.fromEntries([...paths].map((path) => [path, [path]])) })
            .then((found) => {
            if (placing !== key)
                return;
            placed = { key, project, found };
            input?.redraw();
        })
            .catch((e) => {
            failure("map_place")(e);
            if (placing === key)
                placing = "";
        });
    }
    return placed.project === project ? placed.found : {};
}
function stepsAt(given, index) {
    const calls = ledgerOf(given.session);
    return stepsOf(callsOf(calls, index), given.session, placementOf(given.session, calls), given.name);
}
const outputs = new Map();
const unread = new Map();
function outputOf(session, call) {
    const key = `${session} ${call.agent ?? ""} ${call.call}`;
    const failedAt = unread.get(key);
    if (!outputs.has(key) && (failedAt === undefined || Date.now() - failedAt >= AGAIN_MS)) {
        outputs.set(key, undefined);
        invoke("check_output", { session, agent: call.agent, call: call.call })
            .then((got) => {
            unread.delete(key);
            outputs.set(key, got);
        }, (e) => {
            failure("check_output")(e);
            outputs.delete(key);
            unread.set(key, Date.now());
        })
            .then(() => {
            if (on?.session === session)
                input?.redraw();
        });
    }
    return outputs.has(key) ? outputs.get(key) : "unread";
}
const replies = new Map();
function replyOf(session, index) {
    if (index === session.turns.length - 1) {
        const newest = session.transcript.responses.filter((one) => one.trim()).join("\n\n");
        if (newest)
            return newest;
    }
    const key = `${session.id} ${index} ${session.turns[index]?.ended_at ?? "live"}`;
    if (!replies.has(key)) {
        replies.set(key, null);
        invoke("turn_reply", { id: session.id, index })
            .then((said) => {
            replies.set(key, said);
            if (on?.session === session.id)
                input?.redraw();
        })
            .catch(failure("turn_reply"));
    }
    return replies.get(key) ?? null;
}
const readAll = new Set();
const long = new Map();
let topOf = "";
let focusCard = false;
let panned = "";
const openSteps = new Set();
const openOutputs = new Set();
let shownStep = "";
const clock = (ms, now) => {
    const at = new Date(ms);
    const time = at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return at.toDateString() === new Date(now).toDateString() ? time : `${at.toLocaleDateString([], { month: "short", day: "numeric" })}, ${time}`;
};
const titleOf = (given, index) => {
    const turn = given.session.turns[index];
    if (!turn)
        return "";
    return turnTitle({ headline: given.read(index).headline, prompt: turn.prompt, wake: turn.wake_up === true, back: turn.wake_up ? cameBack(given.session.agents, [turn]) : [] });
};
export function timelineNodes(given) {
    input = given;
    const { session } = given;
    if (!on || on.session !== session.id)
        return [];
    on.turn = Math.min(on.turn, session.turns.length - 1);
    const index = on.turn;
    const turn = session.turns[index];
    if (!turn)
        return [];
    const calls = ledgerOf(session);
    const found = placementOf(session, calls);
    const mine = callsOf(calls, index);
    const steps = stepsOf(mine, session, found, given.name);
    if (on.step !== null) {
        const at = steps.findIndex((one) => one.key === on?.key);
        on.step = at < 0 ? null : at;
    }
    const step = on.step;
    const marks = step === null ? turnMarks(session, turn, mine, found) : stepMarks({ where: session, steps, at: step, calls, agents: session.agents, placed: found, now: given.now });
    markMoment(marks);
    const where = `${session.id} ${index}`;
    const moment = `${where} ${step ?? ""}`;
    const toward = step === null ? marks.map((mark) => mark.part) : [steps[step]?.part ?? null].filter((part) => part !== null);
    if (toward.length && panned !== moment) {
        panned = moment;
        revealParts(toward);
    }
    const failed = new Set(calls.filter((call) => call.failed && call.turn !== null).map((call) => call.turn));
    drawBanner(index, session.turns.length, step, steps.length);
    drawStrip(given, failed, step === null ? null : (steps[step]?.calls[0]?.at ?? null));
    const nodes = [near(given, index - 1, "prev"), card(given, index, mine, marks, steps), near(given, index + 1, "next")];
    if (focusCard)
        queueMicrotask(focusOnCard);
    requestAnimationFrame(() => settle(where, moment));
    return nodes;
}
function focusOnCard() {
    const node = on && focusCard ? document.querySelector("#session-panel .tl-card") : null;
    if (!node)
        return;
    focusCard = false;
    node.focus({ preventScroll: true });
}
function settle(where, moment) {
    const panel = document.getElementById("session-panel");
    if (!panel || !on)
        return;
    if (topOf !== where) {
        topOf = where;
        const scroller = scrollerOf(panel);
        if (scroller)
            scroller.scrollTop = 0;
    }
    else if (shownStep !== moment)
        panel.querySelector('.tl-step[aria-current="step"]')?.scrollIntoView({ block: "nearest" });
    shownStep = moment;
    const said = panel.querySelector(".tl-said-text");
    if (!said || readAll.has(where))
        return;
    const over = said.scrollHeight > said.clientHeight + 1;
    if (long.get(where) === over)
        return;
    long.set(where, over);
    input?.redraw();
}
function near(given, index, side) {
    const { session } = given;
    const button = keyed(pressable(text("button", "", `tl-near ${side}`), null, () => {
        if (button.getAttribute("aria-disabled") === "true" || !button.dataset.turn)
            return;
        move(Number(button.dataset.turn));
    }), `tl-near ${side} ${session.id}`);
    const turn = session.turns[index];
    if (!turn) {
        button.setAttribute("aria-disabled", "true");
        button.append(text("span", side === "prev" ? "First turn" : session.state === "running" ? "Latest turn, still running" : "Latest turn", "tl-near-end"));
        return hint(button, side === "prev" ? "No turn came before this one" : "No turn came after this one yet", "end");
    }
    const title = titleOf(given, index);
    button.dataset.turn = String(index);
    button.setAttribute("aria-label", `${side === "prev" ? "Earlier" : "Later"}: turn ${index + 1}, ${title}`);
    button.append(glyphOnly(side === "prev" ? "↑" : "↓", "tl-arrow"), text("span", String(index + 1), "tl-n"), text("span", title, "tl-near-line"));
    return hint(button, `${side === "prev" ? "Go to the turn before (←)" : "Go to the turn after (→)"}\nTurn ${index + 1}: ${title}`, "end");
}
function card(given, index, calls, marks, steps) {
    const { session } = given;
    const turn = session.turns[index];
    const node = keyed(document.createElement("article"), `tl-card ${session.id}`);
    node.className = "tl-card";
    node.tabIndex = -1;
    node.setAttribute("aria-labelledby", "tl-card-title");
    if (!turn)
        return node;
    const title = titleOf(given, index);
    const head = text("header", "", "tl-card-head");
    const where = text("p", `Turn ${index + 1} of ${session.turns.length} · ${clock(turn.started_at, given.now)}`, "tl-where");
    const fails = calls.filter((call) => call.failed).length;
    if (fails) {
        const mark = text("span", "", "tl-fail");
        mark.append(" · ", glyphOnly("✗ "), `${fails} failed`);
        where.append(mark);
    }
    const heading = text("h3", title, "tl-title");
    heading.id = "tl-card-title";
    head.append(where, heading);
    node.append(head);
    const body = given.read(index).body;
    if (body.length) {
        const list = text("ul", "", "tl-body");
        list.append(...body.map((line) => text("li", withoutAgentSays(line.text))));
        node.append(list);
    }
    const asked = turn.prompt.trim();
    const said = cleanReply(replyOf(session, index) ?? "");
    const talk = [...(!turn.wake_up && asked && asked !== title ? [text("dt", "You"), text("dd", asked, "tl-you")] : []), ...(said ? [text("dt", "Agent"), reply(session.id, index, said)] : [])];
    if (talk.length) {
        const list = text("dl", "", "tl-talk");
        list.append(...talk);
        node.append(list);
    }
    if (steps.length)
        node.append(didSection(given, index, calls, steps));
    if (marks.length)
        node.append(unseenWords(`Marked on the map: ${plural(marks.length, "part")}`));
    return node;
}
function didSection(given, index, calls, steps) {
    const { session } = given;
    const box = keyed(text("section", "", "tl-did"), `tl-did ${session.id}`);
    box.setAttribute("aria-labelledby", "tl-did-head");
    const head = text("h4", "What it did ", "tl-did-head");
    head.id = "tl-did-head";
    head.append(text("span", stepsCount(steps.length, calls.length), "tl-did-count"));
    const list = text("ol", "", "tl-steps");
    list.append(...steps.map((step, k) => stepItem(given, index, step, k)));
    box.append(head, list);
    return box;
}
function stepItem(given, index, step, k) {
    const { session } = given;
    const current = on?.step === k;
    const open = openSteps.has(`${session.id} ${index} ${step.key}`);
    const item = keyed(text("li", "", `tl-step-item${current ? " on" : ""}${step.failed ? " failed" : ""}`), `tl-step-item ${session.id} ${index} ${step.key}`);
    const button = keyed(pressable(text("button", "", "tl-step"), null, () => {
        if (!on || !button.dataset.step)
            return;
        const at = Number(button.dataset.step);
        if (on.step !== at)
            return go(on.turn, at);
        const key = `${on.session} ${on.turn} ${button.dataset.group}`;
        if (!openSteps.delete(key))
            openSteps.add(key);
        input?.redraw();
    }), `tl-step ${session.id} ${index} ${step.key}`);
    button.dataset.step = String(k);
    button.dataset.group = step.key;
    button.setAttribute("aria-expanded", String(open));
    if (current)
        button.setAttribute("aria-current", "step");
    const title = text("span", step.title, "tl-step-title");
    if (step.failed) {
        const fail = text("span", "", "tl-fail");
        fail.append(" ", glyphOnly("✗ "), "failed");
        title.append(fail);
    }
    button.append(glyphOnly(open ? "▾" : "▸", "tl-caret"), title, ...(step.sub ? [Object.assign(text("span", step.sub, "tl-step-sub"), { translate: false })] : []), ...(step.calls.length > 1 ? [text("span", String(step.calls.length), "tl-step-n")] : []));
    item.append(hint(button, [step.sub, current ? (open ? "Fold this step's calls" : "List this step's calls") : "Go to this step"].filter(Boolean).join("\n")));
    const failedCall = step.calls.filter((call) => call.failed).at(-1);
    if (current && failedCall)
        item.append(outputBox(session.id, failedCall));
    if (open) {
        const calls = text("ol", "", "tl-calls");
        calls.append(...step.calls.map((call) => callRow(session, call)));
        item.append(calls);
    }
    return item;
}
function callRow(session, call) {
    const verb = call.kind === "Edit" ? "Edited" : call.command ? "Ran" : call.kind === "Spawn" ? "Started" : call.file ? "Read" : call.tool;
    const what = call.command ? commandLabel(call.command) : (relPath(call.file, session) ?? call.file ?? "");
    const row = text("li", "", `tl-call${call.failed ? " failed" : ""}`);
    row.append(text("span", verb, "tl-call-verb"), Object.assign(text("code", what, "tl-call-what"), { translate: false }));
    const agent = call.agent === null ? null : (session.agents.find((one) => one.id === call.agent)?.name ?? "a subagent");
    if (agent)
        row.append(text("span", agent, "tl-call-agent"));
    if (call.failed) {
        const fail = text("span", "", "tl-fail");
        fail.append(glyphOnly("✗"), unseenWords("failed"));
        row.append(fail);
    }
    return row;
}
function outputBox(session, call) {
    const key = `${session} ${call.agent ?? ""} ${call.call}`;
    const box = keyed(text("div", "", "tl-out"), `tl-out ${key}`);
    const got = outputOf(session, call);
    const lines = got === "unread" ? [] : (got?.tail ?? "").split("\n").filter((line) => line.trim());
    if (got === undefined)
        box.append(text("p", "Reading its output…", "tl-out-note"));
    else if (got === "unread")
        box.append(text("p", "Could not read its output", "tl-out-note"));
    else if (!lines.length)
        box.append(text("p", "Output no longer kept", "tl-out-note"));
    else {
        box.append(Object.assign(text("pre", lines.slice(-2).join("\n"), "tl-out-tail"), { translate: false }));
        if (lines.length > 2) {
            const fold = keyed(document.createElement("details"), `tl-out-full ${key}`);
            fold.className = "tl-out-full";
            fold.dataset.out = key;
            fold.open = openOutputs.has(key);
            fold.addEventListener("toggle", () => {
                const at = fold.dataset.out ?? "";
                if (fold.open)
                    openOutputs.add(at);
                else
                    openOutputs.delete(at);
            });
            fold.append(text("summary", `Kept output · ${plural(lines.length, "line")}`), Object.assign(text("pre", lines.join("\n"), "tl-out-all"), { translate: false }));
            box.append(fold);
        }
    }
    return box;
}
function reply(id, index, said) {
    const key = `${id} ${index}`;
    const open = readAll.has(key);
    const box = text("dd", "", "tl-said");
    const words = text("div", "", `tl-said-text${open ? " open" : ""}${long.get(key) ? " long" : ""}`);
    words.append(...said.split(/\n{2,}/).map((part) => text("p", part)));
    box.append(words);
    if (!long.get(key))
        return box;
    const more = keyed(pressable(text("button", open ? "Show less" : "Read all", "btn quiet small tl-more"), null, () => {
        const turn = on?.turn;
        if (turn === undefined || !on)
            return;
        const now = `${on.session} ${turn}`;
        if (!readAll.delete(now))
            readAll.add(now);
        input?.redraw();
    }), `tl-more ${id}`);
    more.setAttribute("aria-expanded", String(open));
    box.append(hint(more, open ? "Cut the reply back to its first 4 lines" : "Show the agent's whole reply here"));
    return box;
}
function drawBanner(index, count, step, steps) {
    const bar = element("map-timeline-banner");
    bar.hidden = false;
    const badge = text("span", "Timeline", "tl-badge");
    const where = keyed(text("span", `Turn ${index + 1} of ${count}${step === null ? "" : ` · step ${step + 1} of ${steps}`}`, "tl-banner-where"), "tl-banner-where");
    where.setAttribute("role", "status");
    const keys = keyed(text("span", "", "tl-keys"), "tl-keys");
    keys.append(text("kbd", "←"), text("kbd", "→"), unseenWords(" move through the steps and turns"));
    const exit = keyed(pressable(text("button", "", "btn small tl-exit"), null, () => leaveTimeline()), "tl-exit");
    exit.append("Exit ", text("kbd", "Esc"));
    exit.setAttribute("aria-label", "Exit Timeline mode (Esc)");
    patch(bar, [badge, where, keys, hint(exit, "Leave Timeline mode: the map shows now again (Esc)")]);
}
function drawStrip(given, failed, at) {
    if (!on)
        return;
    const { session, now } = given;
    const strip = stripOf({ turns: session.turns, agents: session.agents, current: on.turn, now, failed });
    const box = element("map-timeline");
    box.hidden = false;
    const grid = keyed(text("div", "", "tl-lanes"), `tl-lanes ${session.id}`);
    const names = keyed(text("div", "", "tl-names"), "tl-names");
    const tracks = keyed(text("div", "", "tl-tracks"), "tl-tracks");
    strip.lanes.forEach((lane, row) => {
        names.append(hint(keyed(text("span", lane.name, "tl-lane-name"), `tl-lane-name ${session.id} ${row}`), lane.title));
        const track = text("div", "", "tl-lane");
        track.setAttribute("role", "group");
        track.setAttribute("aria-label", lane.title);
        lane.segs.forEach((seg, i) => {
            const turn = seg.turn;
            const words = row === 0 && turn !== null ? `Turn ${turn + 1}: ${titleOf(given, turn)}` : `${lane.name}${turn === null ? "" : `, from turn ${turn + 1}`}`;
            const button = keyed(pressable(text("button", "", `tl-seg${seg.on ? " on" : ""}${seg.live ? " live" : ""}${seg.failed ? " failed" : ""}`), null, () => {
                if (button.dataset.turn)
                    move(Number(button.dataset.turn));
            }), `tl-seg ${session.id} ${row} ${i}`);
            if (turn !== null)
                button.dataset.turn = String(turn);
            button.style.insetInlineStart = `${seg.x}%`;
            button.style.inlineSize = `${seg.w}%`;
            button.setAttribute("aria-label", `${words}${seg.failed ? ", a call failed" : ""}`);
            if (seg.on)
                button.setAttribute("aria-current", row === 0 ? "step" : "true");
            if (turn === null)
                button.setAttribute("aria-disabled", "true");
            track.append(hint(button, words));
        });
        if (row === 0)
            for (const gap of strip.gaps) {
                const fold = hint(keyed(text("span", gap.label, "tl-gap"), `tl-gap ${session.id} ${gap.x}`), `${gap.label} idle`);
                fold.append(unseenWords(" idle"));
                fold.style.insetInlineStart = `${gap.x}%`;
                fold.style.inlineSize = `${gap.w}%`;
                track.append(fold);
            }
        tracks.append(track);
    });
    if (strip.more)
        names.append(text("span", `+${strip.more} more`, "tl-more-lanes"));
    const play = text("i", "", "tl-play");
    play.setAttribute("aria-hidden", "true");
    play.style.insetInlineStart = `${at === null ? strip.at : strip.x(at)}%`;
    tracks.append(play);
    const axis = text("div", "", "tl-axis");
    axis.append(text("span", clock(strip.from, now), "tl-axis-from"), text("span", strip.live ? "now" : clock(strip.to, now), "tl-axis-to"));
    grid.append(names, tracks, axis);
    patch(box, [grid]);
}
