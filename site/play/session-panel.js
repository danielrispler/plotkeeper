import { askAnchor, whyAnswer } from "./ask.js";
import { copyText } from "./copy-button.js";
import { age, availability, code, cut, failure as failed, glyphOnly, held as heldNode, hint, invoke, isUnavailable, keepOnly, keyed, messageOf, onEnter, pressable, stamp, storedDisclosure, text } from "./dom.js";
import { inHerdr, jump, jumpLabel, jumpReason } from "./jump.js";
import { shortPaths } from "./paths.js";
import { cameBack, groupLit, groupsOf, litOf, partAnchor, partRows, rowLine, snapshotOf } from "./session-panel-model.js";
import { enterTimeline, enterWanted, leaveTimeline, timelineNodes, timelineOn } from "./timeline.js";
import { stateLabels } from "./types.js";
import { plural, withoutAgentSays } from "./words.js";
let held = null;
export const sessionDetails = storedDisclosure("session-panel-details");
export function forgetPanel() {
    held = null;
    leaveTimeline(false);
}
function heldFor(session) {
    const from = session.seen_at_selection;
    if (held?.session !== session.id)
        held = { session: session.id, base: from ?? session.seen, from, purpose: false, why: null, earlier: false, rows: new Set() };
    else if (from !== undefined && from !== held.from)
        Object.assign(held, { base: from, from });
    return held;
}
function change(session, redraw, act) {
    if (held?.session !== session)
        return;
    act(held);
    redraw();
}
const partLines = new Map();
export function askPartLines(session, arrived) {
    invoke("part_lines", { id: session })
        .then((given) => {
        if (JSON.stringify(given) === JSON.stringify(partLines.get(session) ?? []))
            return;
        partLines.set(session, given);
        arrived();
    })
        .catch(failed("part_lines"));
}
const membersOf = (group) => [group.lead, ...group.wakes];
const turnsOf = (session, indexes) => indexes.map((i) => session.turns[i]).filter((turn) => turn !== undefined);
function failure(tag, words) {
    const node = text(tag, "", "since-fail");
    const mark = text("span", "✗ ");
    mark.setAttribute("aria-hidden", "true");
    node.append(mark, words);
    return node;
}
const failedIn = (turns) => turns.flatMap((turn) => turn.checks.filter((check) => check.status === "failed"));
export function unfoldTurn(session, index) {
    const kept = heldFor(session);
    const { shown, earlier } = snapshotOf(session.turns.length, kept.base);
    const before = earlier.includes(index);
    const group = groupsOf(session.turns, before ? earlier : shown).find((one) => membersOf(one).includes(index));
    if (!group)
        return null;
    kept.rows.add(group.lead);
    if (before)
        kept.earlier = true;
    return group.lead;
}
export function panelElement(input) {
    const { session } = input;
    const kept = heldFor(session);
    const snapshot = snapshotOf(session.turns.length, kept.base);
    if (timelineOn() && !timelineOn(session.id))
        leaveTimeline(false);
    enterWanted(input);
    const node = keyed(document.createElement("section"), `session-panel ${session.id}`);
    node.id = "session-panel";
    node.className = "session-panel";
    node.setAttribute("aria-label", "Where the session stands");
    if (timelineOn(session.id))
        node.append(...timelineNodes(input));
    else
        node.append(...turnCard(input), card(input, kept, snapshot.recent ? 0 : kept.base), ...timeline(input, kept, snapshot));
    return node;
}
function turnCard(input) {
    const { session, turn } = input;
    if (!turn || (session.state !== "your_turn" && session.state !== "idle"))
        return [];
    const { card: said, fold } = turn;
    const reply = replyOf(input);
    const turnNumber = session.turns.length;
    const key = `turn-card ${session.id} ${turnNumber} ${stamp(JSON.stringify(said))}`;
    const node = keyed(document.createElement("section"), key);
    node.className = "turn-card";
    node.setAttribute("aria-label", "This turn");
    node.addEventListener("focusout", () => {
        if (!document.documentElement.matches(":active"))
            return;
        node.classList.add("pressed");
        window.addEventListener("pointerup", () => setTimeout(() => node.classList.remove("pressed")), { once: true });
    });
    if (said.headline)
        node.append(text("p", said.headline, "turn-card-line"));
    if (said.next !== null) {
        node.append(text("h3", "You next", "turn-card-label"));
        if (said.next.length > 1)
            node.append(turnList(said.next, "turn-card-next"));
        else if (said.next[0] !== undefined)
            node.append(text("p", said.next[0], "turn-card-next"));
        else
            node.append(text("p", "Nothing waiting on you", "turn-card-nothing"));
    }
    if (said.workLine) {
        if (reply.work?.key !== key) {
            const work = reply.work?.fold ?? workFold(`${session.id} ${turnNumber}`);
            const [line, ...lists] = work.children;
            if (line)
                line.textContent = said.workLine;
            for (const list of lists)
                list.remove();
            if (said.did?.length)
                work.append(text("h3", "Agent did", "turn-card-label"), turnList(said.did, "turn-card-did"));
            for (const open of said.notDone)
                work.append(text("p", `Not done: ${open}`, "turn-card-open"));
            reply.work = { key, fold: work };
        }
        node.append(heldNode(reply.work.fold));
    }
    if (fold)
        node.append(fold);
    node.append(...replyNodes(reply, said.prompts ?? []));
    return [node];
}
function workFold(turn) {
    const work = document.createElement("details");
    work.className = "fold turn-card-work";
    work.append(hint(keyed(document.createElement("summary"), `turn-work-summary ${turn}`), "Show or hide what the agent finished and what remains", "end"));
    return work;
}
function turnList(items, className) {
    const list = text("ol", "", className);
    list.append(...items.map((item) => text("li", item)));
    return list;
}
const replies = new Map();
export function forgetReplies(listed) {
    keepOnly(replies, (id) => listed.has(id));
}
const sendable = (reply) => inHerdr(reply.input.session) && reply.guard?.passes === true;
const offReason = (reply) => (inHerdr(reply.input.session) ? (reply.guard?.reason ?? "Checking the terminal…") : "This session doesn't run in Herdr.app");
const copyLabel = (session) => (jumpLabel(session.terminal) === null ? "Copy reply" : "Copy & Jump");
function replyOf(input) {
    const { session } = input;
    const reply = replies.get(session.id) ?? { work: null, field: replyField(session.id), turns: session.turns.length, guard: null, sending: false, said: null, input };
    if (reply.turns !== session.turns.length)
        Object.assign(reply, { turns: session.turns.length, work: null, guard: null, said: null });
    reply.input = input;
    replies.set(session.id, reply);
    return reply;
}
function replyField(id) {
    const field = keyed(document.createElement("textarea"), `turn-reply ${id}`);
    field.className = "field turn-reply";
    field.rows = 1;
    field.name = "turn-reply";
    field.autocomplete = "off";
    field.placeholder = "Write my own…";
    field.setAttribute("aria-label", "Your reply to the agent");
    onEnter(field, () => submit(id), true);
    field.addEventListener("input", () => {
        const reply = replies.get(id);
        if (reply?.said == null)
            return;
        reply.said = null;
        reply.input.redraw();
    });
    return field;
}
function replyNodes(reply, prompts) {
    askGuard(reply);
    reply.field.readOnly = reply.sending;
    const nodes = [];
    const ordered = [...prompts.filter((one) => one.from === "agent"), ...prompts.filter((one) => one.from === "suggested")];
    if (ordered.length) {
        const row = text("div", "", "turn-pills");
        row.append(...ordered.map((prompt) => pill(reply.input.session.id, prompt)));
        nodes.push(row);
    }
    nodes.push(heldNode(reply.field), replyFoot(reply));
    return nodes;
}
function pill(id, prompt) {
    const suggested = prompt.from === "suggested";
    const node = keyed(pressable(text("button", "", `turn-pill${suggested ? " suggested" : ""}`), null, () => fill(id, prompt.text)), `turn-pill ${id} ${prompt.from} ${stamp(prompt.text)}`);
    if (suggested)
        node.append(glyphOnly("✦ "));
    node.append(prompt.text);
    return hint(node, `${suggested ? "Suggested by plotkeeper, not in the agent's reply" : "Proposed in the agent's reply"}: ${prompt.text}`);
}
function fill(id, words) {
    const reply = replies.get(id);
    if (!reply || reply.sending)
        return;
    reply.field.value = words;
    reply.field.focus();
    if (reply.said === null)
        return;
    reply.said = null;
    reply.input.redraw();
}
function askGuard(reply) {
    const { session } = reply.input;
    if (!inHerdr(session) || reply.guard !== null)
        return;
    const asking = { passes: false, reason: "Checking the terminal…" };
    reply.guard = asking;
    invoke("send_guard", { session: session.id })
        .catch((e) => ({ passes: false, reason: messageOf(e) }))
        .then((guard) => {
        if (reply.guard !== asking)
            return;
        reply.guard = guard;
        reply.input.redraw();
    });
}
function replyFoot(reply) {
    const { session } = reply.input;
    const id = session.id;
    const can = sendable(reply);
    const foot = text("div", "", "turn-reply-foot");
    if (reply.sending || reply.said !== null)
        foot.classList.add("has-status");
    const words = reply.said ?? (reply.sending ? "Sending…" : can ? "Enter sends · Shift+Enter new line" : !inHerdr(session) && jumpLabel(session.terminal) === null ? `No jump: ${jumpReason()}` : `Send is off: ${offReason(reply)}`);
    const status = text("span", words, "turn-reply-status");
    status.setAttribute("role", "status");
    const buttons = text("span", "", "turn-reply-buttons");
    const button = (words, primary, hover, why, click) => {
        const node = keyed(pressable(text("button", words, primary ? "btn small primary" : "btn small"), null), `turn-reply-${words} ${id}`);
        availability(node, hover, reply.sending ? "Sending the reply…" : why);
        node.addEventListener("mousedown", (event) => {
            if (event.button === 0 && !replies.get(id)?.field.value)
                event.preventDefault();
        });
        node.addEventListener("click", () => {
            if (!isUnavailable(node))
                click();
        });
        return node;
    };
    const jumps = jumpLabel(session.terminal) !== null;
    buttons.append(button(copyLabel(session), !can, jumps ? "Copy the reply and bring the session's terminal to the front" : "Copy the reply to paste in the session's terminal", null, () => copy(id)));
    if (inHerdr(session))
        buttons.append(button("Send in Herdr", can, "Type the reply into the session's terminal in Herdr (Enter)", can ? null : offReason(reply), () => submit(id)));
    foot.append(status, buttons);
    return foot;
}
function copy(id) {
    const reply = replies.get(id);
    if (!reply)
        return;
    const { session, redraw } = reply.input;
    const words = reply.field.value;
    if (!words.trim()) {
        reply.said = "Nothing to copy: write a reply, or press a pill";
        return redraw();
    }
    copyText(words);
    reply.said = "Copied: paste it in the terminal";
    if (jumpLabel(session.terminal) !== null) {
        jump(id, (e) => {
            reply.said = `No jump: ${messageOf(e)}`;
            reply.input.redraw();
        });
    }
    redraw();
}
function submit(id) {
    const reply = replies.get(id);
    if (!reply || reply.sending)
        return;
    const words = reply.field.value;
    if (!words.trim())
        return;
    if (!sendable(reply)) {
        reply.said = `Not sent: ${offReason(reply)}; use ${copyLabel(reply.input.session)}`;
        return reply.input.redraw();
    }
    reply.sending = true;
    reply.said = null;
    reply.input.redraw();
    invoke("see_session", { id }).catch(failed("see_session"));
    invoke("send", { session: id, text: words })
        .then(() => {
        reply.field.value = "";
        reply.said = "Sent";
    })
        .catch((e) => {
        reply.guard = null;
        reply.said = `Not sent: ${messageOf(e)}`;
    })
        .finally(() => {
        reply.sending = false;
        reply.input.redraw();
    });
}
function card(input, kept, base) {
    const { session } = input;
    const node = keyed(document.createElement("div"), `session-card ${session.id}`);
    node.className = "session-card";
    const purpose = keyed(pressable(text("button", "", "card-purpose"), null, () => change(session.id, input.redraw, (now) => {
        now.purpose = !now.purpose;
    })), `card-purpose ${session.id}`);
    purpose.setAttribute("aria-expanded", String(kept.purpose));
    const caret = text("span", kept.purpose ? "▾" : "▸", "card-caret");
    caret.setAttribute("aria-hidden", "true");
    purpose.append(text("span", input.purpose, "card-purpose-text"), caret);
    hint(purpose, kept.purpose ? "Hide the Goal, your last decision and the facts" : "Show the Goal, your last decision and the facts", "end");
    node.append(purpose);
    if (kept.purpose && input.opened.length) {
        const opened = text("div", "", "card-goal");
        opened.append(...input.opened);
        node.append(opened);
    }
    node.append(stateLine(input));
    if (session.capabilities.turn_trees)
        node.append(...partNodes(input, kept, base));
    if (input.foot.length) {
        const foot = text("div", "", "card-foot");
        foot.append(...input.foot);
        node.append(foot);
    }
    return node;
}
function stateLine(input) {
    const { session, now } = input;
    const line = text("p", "", "card-state");
    line.dataset.state = session.state;
    const last = session.turns.at(-1);
    if (session.state === "needs_you") {
        const n = input.up.questions;
        const up = keyed(pressable(text("button", "↑", "card-up quiet small"), null, input.up.open), `card-up ${session.id}`);
        up.setAttribute("aria-label", "Go to the questions");
        line.append(`Needs you${n ? ` · ${plural(n, "question")}` : ""} `, hint(up, "Open what the agent asks you, as its line in the dock does"));
        return line;
    }
    if (session.state === "running") {
        const running = session.agents.filter((agent) => agent.ended_at === null).length;
        line.textContent = [stateLabels.running, ...(last ? [age(last.started_at, now)] : []), ...(running ? [plural(running, "subagent")] : [])].join(" · ");
        return line;
    }
    const ago = last ? age(last.ended_at ?? last.started_at, now) : null;
    line.textContent = [stateLabels[session.state], ...(ago === null ? [] : [ago === "0m" ? "just now" : `${ago} ago`])].join(" · ");
    return line;
}
function partNodes(input, kept, base) {
    const { session } = input;
    const { rows, more } = partRows(session.turns, base, input.lit, partLines.get(session.id) ?? []);
    if (!rows.length)
        return [];
    const list = text("ul", "", "card-parts");
    list.setAttribute("aria-label", "Parts this session changed");
    for (const row of rows) {
        const open = kept.why?.part === row.part;
        const name = input.name(row.part);
        const key = `${session.id} ${row.part} ${row.from} ${row.to} ${stamp(JSON.stringify(row.files))}`;
        const item = keyed(document.createElement("li"), `card-part-item ${key}`);
        const button = keyed(pressable(text("button", "", `card-part${row.recent ? " recent" : ""}`), null, () => change(session.id, input.redraw, (now) => {
            now.why = now.why?.part === row.part ? null : partAnchor(row);
        })), `card-part ${key}`);
        button.setAttribute("aria-expanded", String(open));
        const since = row.mark === "◆" ? ", new since you looked" : row.recent ? ", changed since you looked" : "";
        button.setAttribute("aria-label", `${name}${since}: ${row.stale ? "(earlier) " : ""}${row.line}`);
        const dot = text("span", row.mark, `part-dot${row.mark === "◆" ? " new" : ""}`);
        dot.setAttribute("aria-hidden", "true");
        const why = text("span", open ? "close" : "why?", "part-why");
        why.setAttribute("aria-hidden", "true");
        const does = text("span", row.line, `part-does${row.made ? " made" : ""}${row.stale ? " stale" : ""}`);
        if (row.stale)
            does.prepend(text("span", "(earlier)", "part-earlier"), " ");
        button.append(dot, text("span", name, "part-name"), why, does);
        hint(button, open ? `Hide why the session went into ${name}` : `Ask why the session went into ${name}, and show its files`, "end");
        item.append(button);
        if (open && kept.why)
            item.append(whyOf(session.id, kept.why, row, name));
        input.lights(item, litOf(session.turns.filter((turn) => turn.files?.files.some((file) => row.files.includes(file.path))), (path) => row.files.includes(path)));
        list.append(item);
    }
    const nodes = [list];
    const foot = text("div", "", "card-parts-foot");
    if (more)
        foot.append(text("p", `+ ${plural(more, "more part")}`, "card-more"));
    const lit = litOf(session.turns.filter((turn) => input.lit(turn).length > 0));
    const show = keyed(pressable(text("button", "Show on map", "quiet small card-show"), null, () => input.reveal(lit)), `card-show ${session.id} ${stamp(JSON.stringify(lit))}`);
    foot.append(hint(show, "Pan the map so the parts this session changed show beside the story"));
    nodes.push(foot);
    return nodes;
}
function whyOf(session, asked, row, name) {
    const box = filesOf(row.files, "part-files");
    const later = row.to !== asked.to ? [text("p", "(earlier) The part changed since this answer: close and open it for a fresh one.", "why-earlier")] : [];
    box.prepend(whyAnswer(session, asked, name), ...later);
    return box;
}
function filesOf(paths, className) {
    const box = text("div", "", className);
    const list = text("ul", "", "panel-files");
    list.append(...paths.slice(0, 8).map((path) => {
        const item = document.createElement("li");
        item.append(code(shortPaths(path)[0]));
        return item;
    }));
    box.append(list);
    if (paths.length > 8)
        box.append(text("p", `+ ${paths.length - 8} more`, "panel-k"));
    return box;
}
function timeline(input, kept, snapshot) {
    const { session } = input;
    const groups = groupsOf(session.turns, snapshot.shown);
    const alwaysShown = (group) => kept.rows.has(group.lead) || membersOf(group).some((i) => i === session.turns.length - 1 || session.turns[i]?.checks.some((check) => check.status === "failed"));
    const head = text("div", "", "since-head");
    head.append(text("h3", `${snapshot.recent ? "Recent" : "Since you looked"} · ${groups.length}`, "since-lead"), ...timelineControl(input));
    const nodes = [head];
    if (groups.length)
        nodes.push(rowsOf(input, kept, sessionDetails.get() ? groups : groups.filter(alwaysShown), "since-turns"));
    else if (!snapshot.recent)
        nodes.push(text("p", "Nothing new since you looked", "since-nothing"));
    if (snapshot.earlier.length) {
        const earlier = groupsOf(session.turns, snapshot.earlier);
        const toggle = keyed(pressable(text("button", "", "since-earlier quiet small"), null, () => change(session.id, input.redraw, (now) => {
            now.earlier = !now.earlier;
        })), `since-earlier ${session.id}`);
        toggle.setAttribute("aria-expanded", String(kept.earlier));
        const caret = text("span", kept.earlier ? "▾" : "▸", "card-caret");
        caret.setAttribute("aria-hidden", "true");
        toggle.append(caret, ` ${plural(earlier.length, "earlier turn")}`);
        nodes.push(hint(toggle, kept.earlier ? "Hide the turns before these" : "Show the turns before these, grouped the same way", "end"));
        const visible = kept.earlier ? earlier : earlier.filter(alwaysShown);
        if (visible.length)
            nodes.push(rowsOf(input, kept, visible, "since-turns earlier"));
    }
    return nodes;
}
function timelineControl(input) {
    const { session } = input;
    if (!session.turns.length)
        return [];
    const start = keyed(pressable(text("button", "", "since-timeline quiet small"), null, () => enterTimeline(input)), `since-timeline ${session.id}`);
    start.append(glyphOnly("▶ "), "timeline");
    return [hint(start, "Step through this session's turns on the map; ← → move, Esc leaves", "end")];
}
function rowsOf(input, kept, groups, className) {
    const list = keyed(text("ol", "", className), className);
    list.append(...[...groups].reverse().map((group) => row(input, kept, group)));
    return list;
}
function stepWords(tool, detail) {
    const mcp = /^mcp__(.+?)__(.+)$/.exec(tool);
    const name = mcp ? `${mcp[1]}: ${mcp[2]}` : tool;
    const first = (detail ?? "").split("\n")[0]?.replace(/^(\s*\w+=\S+\s+)+/, "").replace(/^cd\s+\S+\s*(&&|;)\s*/, "") ?? "";
    return first ? `${name} · ${shortPaths(first)[0]}` : name;
}
function row(input, kept, group) {
    const { session } = input;
    const members = membersOf(group);
    const turns = turnsOf(session, members);
    const lead = turns[0];
    const last = turns.at(-1);
    const live = session.state === "running" && members.includes(session.turns.length - 1) && last.ended_at === null;
    const lit = groupLit(session.turns, group);
    const files = lit.files?.files ?? [];
    const parts = session.capabilities.turn_trees ? input.lit(lit) : [];
    const said = input.read(group.lead);
    const back = cameBack(session.agents, lead.wake_up ? turns : []);
    const line = live && !group.wakes.length
        ? { words: session.transcript.intention ?? "Working…", made: false }
        : rowLine({ headline: said.headline, prompt: lead.prompt, wake: lead.wake_up === true, back, parts: parts.map(input.name), files: new Set(files.map((f) => f.path)).size });
    const failed = failedIn(turns).length;
    const open = kept.rows.has(group.lead);
    const stamped = stamp(JSON.stringify([members, turns.map((turn) => [turn.files, turn.ended_at]), line, failed, live]));
    const item = keyed(document.createElement("li"), `since-turn ${session.id} ${group.lead} ${stamped}`);
    item.className = `since-turn${live ? " live" : ""}${open ? " open" : ""}${input.flash !== null && members.includes(input.flash) ? " flash" : ""}`;
    item.dataset.turn = String(group.lead);
    const button = keyed(pressable(text("button", "", "since-line"), null, () => {
        const focused = document.activeElement === button;
        const slot = document.getElementById("context-slot");
        const earlier = slot?.querySelector(".earlier")?.contains(button);
        change(session.id, input.redraw, (now) => {
            if (!now.rows.delete(group.lead))
                now.rows.add(group.lead);
        });
        if (focused && !button.isConnected) {
            const toggle = earlier ? slot?.querySelector(".since-earlier") : document.getElementById("session-details");
            toggle?.focus({ preventScroll: true });
        }
    }), `since-line ${session.id} ${group.lead}`);
    button.setAttribute("aria-expanded", String(open));
    button.append(text("span", String(group.lead + 1), "since-n"), text("span", line.words, `since-h${line.made ? " made" : ""}`));
    if (failed)
        button.append(failure("span", `${failed} failed`));
    item.append(hint(button, open ? "Hide this turn's detail" : "Show what was asked, said and changed in this turn", "end"));
    if (live) {
        const step = session.last_step;
        if (step)
            item.append(cut(text("p", "", "since-step"), stepWords(step.tool, step.detail)));
        const running = session.agents.filter((agent) => agent.ended_at === null && agent.turn !== null && members.includes(agent.turn));
        if (running.length)
            item.append(subagents(input, running));
    }
    if (open)
        item.append(detail(input, group, turns, line));
    input.lights(item, lit);
    return item;
}
function subagents(input, agents) {
    const list = text("ul", "", "since-subs");
    list.setAttribute("aria-label", "Subagents");
    for (const agent of agents) {
        const status = agent.ended_at === null ? `running · ${age(agent.started_at, input.now)}` : agent.failed ? `✗ ${agent.status}` : "✓ done";
        const button = keyed(pressable(text("button", "", "since-sub"), null, () => input.select(agent.id)), `since-sub ${input.session.id} ${agent.id}`);
        button.append(text("span", agent.name, "since-sub-name"), text("span", status, agent.failed ? "panel-k failed" : "panel-k"));
        const item = document.createElement("li");
        item.append(hint(button, `Open ${agent.name}'s own view`, "end"));
        list.append(item);
    }
    return list;
}
function detail(input, group, turns, line) {
    const { session } = input;
    const lead = turns[0];
    const box = text("div", "", "since-detail");
    const asked = lead.prompt.trim();
    if (!lead.wake_up && asked && !(line.made && line.words.startsWith("You: "))) {
        const said = text("p", "", "since-asked");
        said.append(text("span", "You asked ", "panel-k"), asked);
        box.append(said);
    }
    const lines = input.read(group.lead).body;
    if (lines.length) {
        const list = text("ul", "", "since-said");
        list.append(...lines.map((one) => text("li", withoutAgentSays(one.text))));
        box.append(list);
    }
    const paths = [...new Set(turns.flatMap((turn) => (turn.files?.files ?? []).map((file) => file.path)))];
    if (paths.length)
        box.append(text("p", plural(paths.length, "file"), "panel-k"), filesOf(paths, "since-files"));
    for (const check of failedIn(turns))
        box.append(failure("p", `${check.suite}${check.foreign ? ` in ${check.worktree}` : ""} failed`));
    const members = membersOf(group);
    const spawned = session.agents.filter((agent) => agent.turn !== null && members.includes(agent.turn));
    const back = lead.wake_up && line.made ? [] : cameBack(session.agents, turns.filter((turn) => turn.wake_up)).filter((name) => !spawned.some((agent) => name === agent.name || name.startsWith(`${agent.name} ×`)));
    if (back.length) {
        const came = text("p", "", "since-back");
        came.append(text("span", "Came back ", "panel-k"), back.join(" · "));
        box.append(came);
    }
    if (spawned.length)
        box.append(subagents(input, spawned));
    box.append(askAnchor(session.id, { kind: "headline", turn: group.lead }, "this turn"));
    return box;
}
