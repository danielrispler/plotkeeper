import { releaseMode, shownHold } from "./banner.js";
import { copyText } from "./copy-button.js";
import { availability, cut, element, failure, glyphOnly, hint, invoke, isUnavailable, keyed, logLine, messageOf, pressable, prose, statusLine, text } from "./dom.js";
import { inHerdr, jump, jumpLabel, jumpReason } from "./jump.js";
import { sessionName } from "./list-model.js";
import { rendered, renderedInline } from "./markdown.js";
import { studio } from "./state.js";
const rounds = new Map();
const fresh = new Set();
export function askRounds(session, arrived, selected = false) {
    if (selected)
        fresh.delete(session);
    invoke("rounds", { session })
        .then((given) => {
        const known = fresh.has(session);
        fresh.add(session);
        if (known && JSON.stringify(given) === JSON.stringify(rounds.get(session)))
            return;
        rounds.set(session, given);
        carryJoins(given);
        arrived();
    })
        .catch(failure("rounds"));
}
export const roundsOf = (session) => rounds.get(session) ?? [];
const roundsKnown = (session) => fresh.has(session);
export const labelOf = (question, i) => question.label?.trim() || `${i + 1}.`;
export function pickWords(question, pick) {
    if (!pick || pick.kind === "skipped")
        return null;
    if (pick.kind === "own")
        return pick.text.trim() ? pick.text : null;
    const option = pick.kind === "recommended" ? question.recommended : pick.option;
    const name = option === null ? undefined : question.options[option]?.name;
    if (pick.kind === "recommended")
        return name ?? question.recommendation ?? "Your recommendation";
    return name ?? null;
}
const keyOf = (round) => `${round.session_id}\n${round.turn}`;
const forms = new Map();
const back = new Set();
let preferred = "";
const sent = new Set();
let showing = null;
let seenHold = null;
let atSelection = null;
let heldWithRounds = false;
let full = null;
let wanted = null;
let drawn = "";
let drawnFull = "";
let redraw = () => { };
let pressed = false;
let opensAfterPress = false;
const dialogOf = () => element("round-full");
export function startRounds(again) {
    redraw = again;
    const dialog = dialogOf();
    dialog.addEventListener("close", closed);
    lightDismiss(dialog);
    document.addEventListener("pointerdown", () => {
        pressed = true;
    }, true);
    const released = () => {
        pressed = false;
        if (opensAfterPress)
            setTimeout(() => redraw(), 0);
    };
    document.addEventListener("pointerup", released, true);
    document.addEventListener("pointercancel", released, true);
}
function closed() {
    const dialog = dialogOf();
    if (dialog.open || full === null)
        return;
    const step = forms.get(full)?.step ?? 0;
    full = null;
    drawnFull = "";
    dialog.replaceChildren();
    redraw();
    const away = document.activeElement === null || document.activeElement === document.body;
    if (away)
        element("plan-view").querySelector(`[data-key="round-line-${step}"]`)?.focus({ preventScroll: true });
}
function shut(dialog) {
    full = null;
    opensAfterPress = false;
    drawnFull = "";
    if (dialog.open)
        dialog.close();
    dialog.replaceChildren();
}
function lightDismiss(dialog) {
    if (typeof HTMLDialogElement === "undefined" || "closedBy" in HTMLDialogElement.prototype)
        return;
    const outside = (event) => {
        const box = dialog.getBoundingClientRect();
        return event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom;
    };
    let pressed = false;
    dialog.addEventListener("pointerdown", (event) => {
        pressed = outside(event);
    });
    dialog.addEventListener("pointerup", (event) => {
        if (pressed && outside(event))
            dialog.close();
        pressed = false;
    });
}
export function wantRoundFull(id) {
    wanted = id;
}
function settleWanted(selected) {
    if (wanted === null)
        return;
    const session = selected?.agent === null ? selected.session : null;
    if (session?.id !== wanted) {
        if (studio.pending === null)
            wanted = null;
        return;
    }
    if (!roundsKnown(session.id))
        return;
    wanted = null;
    const live = liveRound(session);
    if (live?.status === "open" && live.questions.length > 0)
        openFromSession(live);
}
function openFromSession(round) {
    const key = keyOf(round);
    back.delete(key);
    preferred = key;
    if (round.questions.length > 0)
        full = key;
    releaseMode();
}
function openFull(round, form, step) {
    form.step = step;
    full = keyOf(round);
    redraw();
}
const formOf = (round) => {
    const key = keyOf(round);
    let form = forms.get(key);
    if (!form) {
        form = { answers: [], step: 0, why: false, scroll: false, notes: "", reply: null, asked: "", sending: false, copied: false, guard: null, error: null, followUps: {}, followed: null };
        forms.set(key, form);
    }
    while (form.answers.length < round.questions.length)
        form.answers.push({ pick: null, open: null, writing: false, text: "" });
    return form;
};
function liveRound(session) {
    const round = roundsOf(session.id).at(-1);
    if (!round || sent.has(keyOf(round)) || !["extracting", "open", "failed"].includes(round.status))
        return null;
    const at = session.turns.map((turn) => turn.id).lastIndexOf(round.turn);
    if (at < 0)
        return null;
    const later = session.turns.slice(at + 1);
    return later.length === 0 || (round.status === "open" && later.every((turn) => turn.wake_up === true)) ? round : null;
}
function carryJoins(given) {
    given.forEach((older, i) => {
        const newer = given[i + 1];
        if (!older.joined || newer === undefined)
            return;
        const [from, to] = [keyOf(older), keyOf(newer)];
        const form = forms.get(from);
        if (form && !forms.has(to))
            forms.set(to, carried(form, older, newer));
        if (showing === from)
            showing = to;
        if (full === from)
            full = to;
        if (preferred === from)
            preferred = to;
        if (atSelection === from)
            atSelection = to;
        if (back.has(from))
            back.add(to);
    });
}
const labelKey = (question) => (question.label ?? "").trim().replace(/[.:]+$/, "").toLowerCase();
const sameQuestion = (a, b) => (labelKey(a) !== "" && labelKey(a) === labelKey(b)) || bare(a.question) === bare(b.question);
function bare(text) {
    const marker = (line) => {
        const head = line.trimStart().replace(/^[#>]+/, "").trimStart();
        const rest = /^(?:[-*+]|\d+[.)])(\s[\s\S]*)$/.exec(head)?.[1];
        return rest ?? head;
    };
    return text.split("\n").map(marker).join("").replace(/[\s*_`|]/g, "").toLowerCase();
}
function carried(form, older, newer) {
    const answers = newer.questions.map((question) => {
        const at = older.questions.findIndex((was) => sameQuestion(was, question));
        const answer = form.answers[at];
        const was = older.questions[at];
        if (answer === undefined || was === undefined)
            return { pick: null, open: null, writing: false, text: "" };
        const picked = answer.pick;
        if (picked?.kind !== "option" && picked?.kind !== "recommended")
            return { ...answer, open: null };
        const words = pickWords(was, picked);
        const option = question.options.findIndex((one) => one.name === words);
        const same = picked.kind === "recommended" && option < 0 && pickWords(question, picked) === words;
        const pick = same ? picked : option < 0 ? null : option === question.recommended ? { kind: "recommended" } : { kind: "option", option };
        return { ...answer, open: null, pick };
    });
    return { ...form, answers, reply: null, asked: "", sending: false, guard: null, error: null, followUps: {}, followed: null };
}
function shownRound(selected) {
    if (selected === null || selected.agent !== null)
        return null;
    const session = selected.session;
    const live = liveRound(session);
    const hold = shownHold();
    const known = roundsKnown(session.id);
    if (hold !== seenHold || (known && !heldWithRounds)) {
        seenHold = hold;
        heldWithRounds = known;
        atSelection = live && keyOf(live);
    }
    if (live) {
        const key = keyOf(live);
        const opens = hold?.mode === "decision" || key === atSelection || key === preferred || key === showing;
        if (!back.has(key) && opens) {
            showing = key;
            return live;
        }
    }
    const kept = showing === null ? null : (roundsOf(session.id).find((round) => keyOf(round) === showing) ?? null);
    const asks = kept !== null && kept.questions.length > 0;
    if (kept && asks && !sent.has(showing ?? "") && !back.has(showing ?? "") && (kept.status === "answered" || kept.status === "closed"))
        return kept;
    showing = null;
    return null;
}
export function roundRows(session) {
    const round = liveRound(session);
    if (round === null)
        return [];
    const key = keyOf(round);
    const n = round.questions.length;
    const words = round.status === "open" ? `${n} ${n === 1 ? "question" : "questions"} waiting: open the planning view` : round.status === "extracting" ? "Reading the questions: open the planning view" : "The questions could not be read: open the planning view";
    const row = pressable(text("button", words, "plan-row round-row"), null, () => openLive(round));
    row.dataset.plan = key;
    return [hint(row, "Answer the agent's questions one by one")];
}
function openLive(round) {
    openFromSession(round);
    redraw();
}
export function liveRoundOf(session) {
    const round = liveRound(session);
    return round === null ? null : { questions: round.questions.length, open: () => openLive(round) };
}
export const roundRowState = (session) => {
    const round = liveRound(session);
    return round === null ? "" : `${keyOf(round)} ${round.status} ${round.questions.length}`;
};
export function leaveRoundView(selected) {
    drawn = "";
    element("plan-view").classList.remove("round-mini");
    shut(dialogOf());
    if (wanted !== null && wanted === selected?.session.id)
        wanted = null;
}
function numberOf(question, i) {
    const label = (question.label ?? "").trim().replace(/^Q/i, "").replace(/[.:)]+$/, "");
    return label && label.length <= 3 ? label : String(i + 1);
}
function rowsOf(question) {
    const recommended = question.recommended ?? -1;
    return question.options.map((option, i) => ({ ...option, outcome: option.outcome ?? "", pick: i === recommended ? { kind: "recommended" } : { kind: "option", option: i }, recommended: i === recommended }));
}
const unmatched = (question) => (question.recommended === null || question.recommended < 0 ? question.recommendation : null);
function pickOf(question, answer) {
    if (question.terminal)
        return { kind: "skipped" };
    const pick = answer.pick ?? (question.recommendation === null ? { kind: "skipped" } : { kind: "recommended" });
    return pick.kind === "own" && !pick.text.trim() ? { kind: "skipped" } : pick;
}
const picksOf = (round, form) => round.questions.map((question, i) => pickOf(question, form.answers[i] ?? { pick: null, open: null, writing: false, text: "" }));
const samePick = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const noteOf = (form) => (form.notes.trim() === "" ? null : form.notes);
const askedOf = (picks, form) => JSON.stringify([picks, noteOf(form)]);
const untouched = (form, i) => (form.answers[i]?.pick ?? null) === null;
function askReply(round, form) {
    const picks = picksOf(round, form);
    const asked = askedOf(picks, form);
    if (asked === form.asked)
        return;
    form.asked = asked;
    form.reply = null;
    invoke("round_reply", { session: round.session_id, turn: round.turn, picks, note: noteOf(form) })
        .then((reply) => {
        if (form.asked === asked)
            form.reply = reply;
    })
        .catch(failure("round_reply"));
}
function askFollowUps(round, form) {
    round.questions.forEach((question, i) => {
        if (question.terminal || question.recommendation !== null || form.followUps[i] !== undefined)
            return;
        form.followUps[i] = "";
        invoke("round_follow_up", { session: round.session_id, turn: round.turn, question: i })
            .then((prompt) => {
            form.followUps[i] = prompt;
        })
            .catch(failure("round_follow_up"));
    });
}
function askGuard(round, form, session) {
    if (!inHerdr(session) || form.guard !== null)
        return;
    form.guard = { passes: false, reason: "Checking the terminal…" };
    invoke("send_guard", { session: session.id })
        .then((guard) => {
        form.guard = guard;
    })
        .catch((e) => {
        form.guard = { passes: false, reason: String(e) };
    })
        .then(() => {
        if (showing === keyOf(round))
            redraw();
    });
}
export function drawRoundView(selected) {
    settleWanted(selected);
    const round = shownRound(selected);
    const dialog = dialogOf();
    if (round === null || selected === null) {
        drawn = "";
        shut(dialog);
        return null;
    }
    const session = selected.session;
    const form = formOf(round);
    const key = keyOf(round);
    if (round.status === "open") {
        askReply(round, form);
        askGuard(round, form, session);
        askFollowUps(round, form);
    }
    const asks = round.questions.length > 0;
    if (full !== null && (full !== key || !asks))
        shut(dialog);
    const message = session.transcript.responses.at(-1) ?? "";
    const copied = form.copied || round.copied !== null;
    const state = JSON.stringify([key, round, form.answers, form.step, form.why, form.notes, form.sending, form.error, form.followed, copied, form.guard, message, session.terminal, sessionName(session), session.work.planning]);
    const view = element("plan-view");
    view.setAttribute("aria-label", "Questions");
    view.classList.toggle("round-mini", asks);
    if (state !== drawn) {
        drawn = state;
        swap(view, asks ? miniOf(round, form, session, copied) : [toStoryOf(key, round), bodyOf(round, form, session, message), barOf(round, form, session, copied)]);
    }
    if (full === key) {
        if (state !== drawnFull) {
            drawnFull = state;
            swap(dialog, [fullHeadOf(round, session), bodyOf(round, form, session, message), barOf(round, form, session, copied)]);
        }
        if (!dialog.open) {
            opensAfterPress = pressed;
            if (!pressed)
                dialog.showModal();
        }
    }
    return key;
}
function swap(host, nodes) {
    const active = host.contains(document.activeElement) ? document.activeElement : null;
    const focused = active?.getAttribute("data-key") ?? null;
    const field = active?.tagName === "TEXTAREA" ? active : null;
    const caret = field ? [field.selectionStart, field.selectionEnd] : null;
    host.replaceChildren(...nodes);
    const again = focused === null ? null : ([...host.querySelectorAll("[data-key]")].find((node) => node.getAttribute("data-key") === focused) ?? null);
    again?.focus({ preventScroll: true });
    if (caret && again?.tagName === "TEXTAREA")
        again.setSelectionRange(caret[0], caret[1]);
}
function backToStory(key) {
    back.add(key);
    showing = null;
    redraw();
    const row = element("dock").querySelector(".round-row");
    if (row?.dataset.plan === key)
        row.focus({ preventScroll: true });
}
function toStoryOf(key, round) {
    const toStory = pressable(text("button", "Back to the story", "plan-back small quiet"), null, () => backToStory(key));
    return hint(toStory, round.status === "answered" || round.status === "closed" ? "Show the session's story" : "Show the session's story; the questions wait in the dock");
}
function miniOf(round, form, session, copied) {
    const key = keyOf(round);
    const open = round.status === "open";
    const n = round.questions.length;
    const head = text("div", "", "round-mini-head");
    const expand = keyed(pressable(text("button", "⤢", "round-expand quiet"), null, () => openFull(round, form, form.step)), "round-expand");
    expand.setAttribute("aria-label", "Open the questions full size");
    head.append(toStoryOf(key, round), text("p", `${n} ${n === 1 ? "question" : "questions"}${open ? " · ★ the agent's pick" : ""}`, "round-mini-count"), hint(expand, "Answer the questions in a large view over the map (Esc goes back)"));
    const list = text("ol", "", "round-lines");
    list.setAttribute("aria-label", "Questions");
    list.append(...round.questions.map((question, i) => {
        const [answer, star, mine] = lineAnswer(round, form, question, i);
        const title = question.title?.trim() || question.question;
        const line = keyed(pressable(text("button", "", `round-line${mine ? " mine" : ""}`), null, () => openFull(round, form, i)), `round-line-${i}`);
        const said = text("span", "", "round-line-answer");
        said.append(cut(text("span", answer, "round-line-said")), ...(star ? [glyphOnly(" ★", "round-star")] : []));
        line.append(text("span", numberOf(question, i), "round-line-n"), cut(renderedInline("span", title, "round-line-title")), said);
        line.setAttribute("aria-label", `${labelOf(question, i)} ${title}: ${answer}${star ? " (the agent's pick)" : ""}`);
        const item = document.createElement("li");
        item.append(hint(line, "Open this question full size"));
        return item;
    }));
    return [head, list, barOf(round, form, session, copied)];
}
function lineAnswer(round, form, question, i) {
    if (round.status !== "open")
        return [round.answer?.raw != null ? "Typed in the terminal" : (pickWords(question, answeredPick(round, i)) ?? "Not answered"), false, false];
    if (question.terminal)
        return ["In the terminal", false, false];
    const answer = form.answers[i] ?? { pick: null, open: null, writing: false, text: "" };
    const pick = pickOf(question, answer);
    if (pick.kind === "skipped")
        return [answer.pick?.kind === "skipped" ? "Skipped" : "No answer", false, answer.pick !== null];
    const words = (pickWords(question, pick) ?? "").split("\n")[0] ?? "";
    return [words, answer.pick === null && pick.kind === "recommended", answer.pick !== null];
}
function fullHeadOf(round, session) {
    const head = text("header", "", "round-full-head");
    const titles = text("div", "", "round-full-titles");
    const title = cut(text("h2", sessionName(session), "round-full-title"));
    const n = round.questions.length;
    titles.append(title, text("p", [session.work.planning, `${n} ${n === 1 ? "question" : "questions"}`].filter(Boolean).join(" · "), "round-full-meta"));
    const shrink = keyed(pressable(text("button", "⤡", "round-shrink quiet"), null, () => dialogOf().close()), "round-shrink");
    shrink.setAttribute("aria-label", "Minimize the questions");
    head.append(titles, hint(shrink, "Back to one line per question in the panel (Esc, or a click outside)"));
    return head;
}
function bodyOf(round, form, session, message) {
    const body = text("div", "", "plan-body round-body");
    if (round.status === "extracting" || round.status === "failed") {
        const step = text("article", "", "plan-step");
        if (round.status === "failed")
            step.append(text("p", `The questions could not be read: ${round.reason}`, "round-notice"));
        step.append(...sectionsElement(message));
        body.classList.add("solo");
        body.append(step);
        return body;
    }
    form.step = Math.min(form.step, Math.max(0, round.questions.length - 1));
    body.append(stepperOf(round, form), stepOf(round, form, session, message));
    return body;
}
function stepperOf(round, form) {
    const rail = document.createElement("nav");
    rail.className = "plan-steps";
    rail.setAttribute("aria-label", "Questions");
    rail.append(...round.questions.map((question, i) => {
        const touched = !untouched(form, i) && round.status === "open";
        const button = keyed(pressable(text("button", numberOf(question, i), touched ? "answered" : ""), null, () => goTo(form, i)), `round-step-${i}`);
        button.setAttribute("aria-label", `${labelOf(question, i)} ${question.question}${touched ? " (answered)" : ""}`);
        if (i === form.step)
            button.setAttribute("aria-current", "step");
        hint(button, `${labelOf(question, i)} ${question.question}`);
        return button;
    }));
    return rail;
}
function goTo(form, step) {
    form.step = step;
    form.scroll = form.why;
    redraw();
}
function answeredPick(round, i) {
    return round.answer?.picks[i] ?? null;
}
function stepOf(round, form, session, message) {
    const i = form.step;
    const question = round.questions[i];
    const answer = form.answers[i];
    const open = round.status === "open";
    const node = keyed(text("article", "", "plan-step round-step"), "round-step");
    node.tabIndex = -1;
    node.autofocus = true;
    const tags = text("p", "", "plan-tags");
    tags.append(text("span", `Question ${i + 1} of ${round.questions.length}`), ...(session.work.planning ? [text("span", session.work.planning, "tag")] : []));
    if (question.label)
        tags.append(text("span", question.label, "tag"));
    if (question.kind)
        tags.append(text("span", kinds[question.kind] ?? question.kind, "tag kind"));
    if (question.added)
        tags.append(text("span", "new", "tag new"));
    node.append(tags, renderedInline("h2", question.title?.trim() || question.question, "plan-title"));
    if (open && question.dilemma)
        node.append(text("p", question.dilemma, "round-dilemma"));
    if (open && question.example) {
        const example = text("p", "", "round-example");
        example.append(text("b", "Example:"), ` ${question.example}`);
        node.append(example);
    }
    if (round.status === "answered" || round.status === "closed") {
        node.append(answeredElement(round, i));
        node.append(movesOf(round, form));
        return node;
    }
    const notice = noticeOf(round);
    if (notice)
        node.prepend(notice);
    if (!question.terminal && question.context)
        node.append(contextElement(form, i, question.context));
    if (question.terminal) {
        node.append(text("p", "plotkeeper could not check this question against the agent's message: answer it in the terminal. The reply leaves it out.", "plan-lead"));
    }
    else {
        const pick = pickOf(question, answer);
        const rows = rowsOf(question);
        if (rows.length)
            node.append(rowsElement(form, i, rows, pick));
        const said = unmatched(question);
        if (said !== null)
            node.append(unmatchedElement(form, i, said, pick));
        const reason = whyLine(question);
        if (reason)
            node.append(reason);
        if (question.recommendation === null)
            node.append(noRecommendation(round, form, session, i));
        if (question.dropped)
            node.append(text("p", `${question.dropped} ${question.dropped === 1 ? "option" : "options"} could not be checked against the message and ${question.dropped === 1 ? "is" : "are"} left out.`, "plan-lead"));
        if (answer.writing || answer.pick?.kind === "own")
            node.append(ownField(form, i, labelOf(question, i)));
        if (answer.pick?.kind === "skipped")
            node.append(text("p", "Skipped: left out of the reply, so the agent asks again.", "plan-lead"));
        if (!rows.length && question.recommendation === null && answer.pick === null && !answer.writing)
            node.append(text("p", "The agent gave no options: write your own, or it is left out.", "plan-lead"));
        node.append(linksOf(form, i, answer, open, sectionFor(message, question) >= 0));
    }
    if (form.why)
        node.append(whyElement(form, message, question));
    node.append(movesOf(round, form));
    return node;
}
function noticeOf(round) {
    const terminal = round.questions.filter((question) => question.terminal).length;
    const dropped = round.questions.reduce((n, question) => n + question.dropped, 0);
    if (!terminal && !dropped && round.accept_all)
        return null;
    const parts = [
        ...(terminal ? [`${terminal} ${terminal === 1 ? "question" : "questions"} could not be checked against the message: answer ${terminal === 1 ? "it" : "them"} in the terminal`] : []),
        ...(dropped ? [`${dropped} ${dropped === 1 ? "option was" : "options were"} left out`] : []),
    ];
    const off = round.accept_all ? "" : " Accept all is off.";
    return text("p", `${parts.join("; ") || "Part of the round could not be checked"}.${off}`.replace(/^./, (c) => c.toUpperCase()), "round-notice");
}
const kinds = { product: "Product", ux: "UX/UI", workflow: "Workflow", technical: "Technical", docs: "Docs", scope: "Scope" };
function rowsElement(form, i, rows, pick) {
    const answer = form.answers[i];
    const list = text("ul", "", "round-rows");
    list.setAttribute("aria-label", "Options");
    list.append(...rows.map((row, n) => {
        const on = samePick(row.pick, pick);
        const mine = on && answer.pick !== null;
        const item = text("li", "", ["round-option", on ? "on" : "", mine ? "mine" : on ? "default" : ""].filter(Boolean).join(" "));
        const name = text("span", "", "round-name");
        name.append(text("span", row.name, "nm"), ...(row.recommended ? [text("span", "recommended", "round-pill")] : []));
        item.append(name);
        if (row.hint)
            item.append(text("span", row.hint, "round-hint"));
        if (row.outcome) {
            const outcome = text("span", "", "round-outcome");
            outcome.append(text("span", "In the example", "round-lead"), row.outcome);
            item.append(outcome);
        }
        const foot = text("span", "", "round-foot");
        foot.append(pickButton(form, i, `round-pick-${i}-${n}`, row.pick, on, mine, `Answer with ${row.name}`));
        const more = keyed(pressable(text("button", answer.open === n ? "−" : "+", "round-more"), null, () => {
            form.answers[i] = { ...answer, open: answer.open === n ? null : n };
            redraw();
        }), `round-more-${i}-${n}`);
        more.setAttribute("aria-expanded", String(answer.open === n));
        more.setAttribute("aria-label", `The trade-off of ${row.name}`);
        hint(more, "Read this option in the agent's words");
        foot.append(more);
        item.append(foot);
        if (answer.open === n)
            item.append(rendered("blockquote", row.quote, "round-quote"));
        return item;
    }));
    return list;
}
function pickButton(form, i, key, pick, on, mine, hover) {
    const button = keyed(pressable(text("button", mine ? "Picked" : "Pick", "round-pick"), on, () => {
        form.answers[i] = { ...form.answers[i], pick, writing: false, text: "" };
        redraw();
    }), key);
    button.setAttribute("aria-label", `${mine ? "Picked" : "Pick"}: ${hover.replace(/^Answer with /, "")}`);
    return hint(button, hover);
}
function unmatchedElement(form, i, said, pick) {
    const on = pick.kind === "recommended";
    const mine = on && form.answers[i].pick !== null;
    const line = text("p", "", ["round-agent-says", on ? "on" : "", mine ? "mine" : on ? "default" : ""].filter(Boolean).join(" "));
    const words = renderedInline("span", said, "round-said");
    words.prepend(text("b", "Agent recommends: "));
    line.append(words, pickButton(form, i, `round-pick-${i}-agent`, { kind: "recommended" }, on, mine, "Answer with the agent's recommendation"));
    return line;
}
function whyLine(question) {
    const named = question.options[question.recommended ?? -1]?.name;
    if (!question.why || (named === undefined && unmatched(question) === null))
        return null;
    return text("p", `${named ? `Why ${named}` : "Why"}: ${question.why}`, "round-why-line");
}
function contextElement(form, i, context) {
    const answer = form.answers[i];
    const node = text("div", "", "round-context-box");
    const quote = rendered("blockquote", context, "round-context");
    quote.classList.toggle("whole", answer.context === true);
    node.append(quote);
    if (context.length > FOLD) {
        const more = keyed(pressable(text("button", answer.context ? "Show less" : "Show more", "link"), null, () => {
            const now = form.answers[i];
            form.answers[i] = { ...now, context: !now.context };
            redraw();
        }), `round-context-${i}`);
        more.setAttribute("aria-expanded", String(answer.context === true));
        node.append(more);
    }
    return node;
}
const FOLD = 90;
function noRecommendation(round, form, session, i) {
    const line = text("p", "", "round-no-recommendation");
    line.append(text("span", "The agent gave no recommendation"));
    const question = round.questions[i];
    const sendable = inHerdr(session) && form.guard?.passes === true;
    const canJump = jumpLabel(session.terminal) !== null;
    const named = labelOf(question, i).replace(/[:.]$/, "");
    const ask = keyed(pressable(text("button", "Ask for a recommendation", "link"), null, () => {
        if (form.sending)
            return;
        const deliver = (prompt) => {
            form.error = null;
            if (sendable) {
                form.sending = true;
                redraw();
                invoke("see_session", { id: session.id }).catch(failure("see_session"));
                invoke("send", { session: session.id, text: prompt })
                    .then(() => {
                    form.followed = `Asked the agent for a recommendation on ${named}`;
                })
                    .catch((e) => {
                    form.guard = null;
                    failedOn(form, "send")(e);
                })
                    .finally(() => {
                    form.sending = false;
                    redraw();
                });
                return;
            }
            copyText(prompt);
            form.followed = `Copied the request for a recommendation on ${named}: paste it in the terminal`;
            if (canJump)
                jump(session.id, failedOn(form, "jump"));
            redraw();
        };
        const held = form.followUps[i];
        if (held)
            deliver(held);
        else
            void invoke("round_follow_up", { session: round.session_id, turn: round.turn, question: i }).then(deliver).catch(failedOn(form, "round_follow_up"));
    }), `round-ask-${i}`);
    line.append(hint(ask, sendable ? "Send the agent a short request for its recommendation" : "Copy a short request for the agent's recommendation to paste in its terminal"));
    return line;
}
function ownField(form, i, label) {
    const answer = form.answers[i];
    const field = keyed(document.createElement("textarea"), `round-own-${i}`);
    field.className = "field round-own";
    field.name = `round-own-${i}`;
    field.autocomplete = "off";
    field.placeholder = "Write your own answer…";
    field.setAttribute("aria-label", `Your own answer to ${label}`);
    field.value = answer.text;
    field.addEventListener("input", () => {
        const now = form.answers[i];
        form.answers[i] = { ...now, text: field.value, writing: true, pick: field.value.trim() ? { kind: "own", text: field.value } : null };
        dialogOf().querySelector(".plan-steps")?.children[i]?.classList.toggle("answered", field.value.trim() !== "");
        const round = roundsOf(studio.selection?.session.id ?? "").find((one) => forms.get(keyOf(one)) === form);
        if (round)
            askReply(round, form);
    });
    return field;
}
function linksOf(form, i, answer, open, part) {
    const links = text("p", "", "round-links");
    if (!open)
        return links;
    const link = (words, hover, click, key) => keyed(hint(pressable(text("button", words, "link"), null, click), hover), key);
    if (!answer.writing && answer.pick?.kind !== "own") {
        links.append(link("write my own", "Answer in your own words", () => {
            form.answers[i] = { ...answer, writing: true };
            redraw();
        }, `round-write-${i}`));
    }
    const skipped = answer.pick?.kind === "skipped";
    links.append(link(skipped ? "undo skip" : "skip", skipped ? "Answer this question after all" : "Leave this question out of the reply; the agent asks again", () => {
        form.answers[i] = { ...answer, pick: skipped ? null : { kind: "skipped" }, writing: false, text: "" };
        redraw();
    }, `round-skip-${i}`));
    const why = link(part ? "why?" : "full reply", part ? "Read this question's part of the agent's message" : "Read the agent's whole message", () => {
        form.why = !form.why;
        form.scroll = form.why;
        redraw();
    }, `round-why-${i}`);
    why.setAttribute("aria-expanded", String(form.why));
    links.append(why);
    return links;
}
function sectionFor(message, question) {
    const { sections } = sectionsOf(message);
    const label = labelKey(question);
    const title = (question.title ?? "").trim().toLowerCase();
    const found = (own) => sections.findIndex((section) => own(section.title.toLowerCase()));
    const byLabel = label === "" ? -1 : found((heading) => new RegExp(`(^|[^a-z0-9])${label.replace(/[^a-z0-9]/g, "\\$&")}([^a-z0-9]|$)`).test(heading));
    return byLabel >= 0 || title === "" ? byLabel : found((heading) => heading.includes(title));
}
function whyElement(form, message, question) {
    const node = text("section", "", "round-why-text");
    node.setAttribute("aria-label", "The agent's message");
    const at = sectionFor(message, question);
    if (at < 0) {
        node.append(rendered("div", message, "response"));
        return node;
    }
    const parts = sectionsElement(message, at);
    node.append(...parts);
    const part = parts.find((one) => one.open && one.classList.contains("round-section"));
    if (form.scroll && typeof requestAnimationFrame === "function")
        requestAnimationFrame(() => part?.scrollIntoView?.({ block: "nearest" }));
    form.scroll = false;
    return node;
}
function movesOf(round, form) {
    const moves = text("p", "", "plan-moves");
    const at = form.step;
    if (at > 0)
        moves.append(hint(pressable(text("button", "Back"), null, () => goTo(form, at - 1)), "The question before"));
    const next = round.questions[at + 1];
    if (next)
        moves.append(hint(pressable(text("button", `Next: ${labelOf(next, at + 1)}`, "next"), null, () => goTo(form, at + 1)), "The next question"));
    return moves;
}
function answeredElement(round, i) {
    const question = round.questions[i];
    const raw = round.answer?.raw ?? null;
    if (raw !== null) {
        const node = text("div", "", "plan-callout");
        node.append(text("p", "Typed in the terminal", "ct"), prose("p", raw));
        return node;
    }
    return prose("p", pickWords(question, answeredPick(round, i)) ?? "Not answered");
}
function barOf(round, form, session, copied) {
    const bar = text("div", "", "decision plan-bar");
    if (round.status === "answered" || round.status === "closed") {
        const source = round.answer?.source;
        const said = round.status === "closed" && round.answer === null ? "Closed: a later prompt or round came first" : source === "form" ? "Answered on the page" : "Answered in the terminal";
        const notes = round.answer?.note?.trim();
        if (notes) {
            const said = prose("p", `Notes: ${notes}`);
            said.className = "plan-notes";
            bar.append(said);
        }
        bar.append(text("p", said, "plan-answered"));
        return bar;
    }
    if (round.status === "extracting") {
        bar.append(statusLine("loading", "Reading the questions…"));
        return bar;
    }
    if (round.status === "failed") {
        bar.append(statusOf("Answer in the terminal"), ...jumpButtons(session));
        return bar;
    }
    bar.append(notesField(round, form), statusOf(statusWords(round, form, session, copied)), answersOf(round, form, session));
    return bar;
}
function notesField(round, form) {
    const field = keyed(document.createElement("textarea"), "round-notes");
    field.className = "field round-notes";
    field.name = "round-notes";
    field.autocomplete = "off";
    field.rows = 1;
    field.placeholder = "Notes for the agent (optional)…";
    field.setAttribute("aria-label", "Notes for the agent, sent after your answers");
    field.value = form.notes;
    field.addEventListener("input", () => {
        form.notes = field.value;
        askReply(round, form);
    });
    return field;
}
function statusWords(round, form, session, copied) {
    if (form.error !== null)
        return form.error;
    if (form.sending)
        return "Sending…";
    if (form.followed !== null)
        return form.followed;
    if (copied)
        return "Copied: paste it in the terminal";
    if (inHerdr(session) && form.guard?.passes !== true)
        return `Send is off: ${form.guard?.reason ?? "the terminal isn't checked yet"}`;
    if (!inHerdr(session) && jumpLabel(session.terminal) === null)
        return `No jump: ${jumpReason()}`;
    const picked = round.questions.filter((_, i) => !untouched(form, i)).length;
    return picked === 0 ? "Waiting for your answers" : `${picked} of ${round.questions.length} answered`;
}
const statusOf = (words) => {
    const status = text("span", words, "plan-status");
    status.setAttribute("role", "status");
    status.prepend(glyphOnly("", "live"));
    return status;
};
function jumpButtons(session) {
    const label = jumpLabel(session.terminal);
    if (label === null)
        return [text("p", jumpReason(), "round-why")];
    return [hint(pressable(text("button", label, "btn"), null, () => jump(session.id)), "Bring this session's terminal to the front")];
}
function answersOf(round, form, session) {
    const row = text("p", "", "answer-buttons");
    const herdr = inHerdr(session);
    const canJump = jumpLabel(session.terminal) !== null;
    const guard = form.guard;
    const sendable = herdr && guard?.passes === true;
    const button = (words, primary, hover, why, click) => {
        const node = keyed(pressable(text("button", words, primary ? "btn primary" : "btn"), null), `round-bar-${words}`);
        availability(node, hover, form.sending ? "Sending the reply…" : why);
        node.addEventListener("click", () => {
            if (!isUnavailable(node))
                click();
        });
        return node;
    };
    const copy = () => copyReply(round, form, session, canJump);
    row.append(button(canJump ? "Copy & Jump" : "Copy reply", !sendable, canJump ? "Copy the reply and bring the session's terminal to the front" : "Copy the reply to paste in the session's terminal", null, copy));
    if (herdr)
        row.append(button("Send in Herdr", sendable, "Type the reply into the session's terminal in Herdr", sendable ? null : (guard?.reason ?? "Checking the terminal…"), () => send(round, form, session)));
    row.append(button("Accept all", false, "Take every recommendation you haven't changed, then answer", round.accept_all ? null : "Part of the round could not be read: answer it in the terminal", () => {
        round.questions.forEach((question, i) => {
            const answer = form.answers[i];
            if (answer && answer.pick === null && question.recommendation !== null && !question.terminal)
                answer.pick = { kind: "recommended" };
        });
        if (sendable)
            send(round, form, session);
        else
            copyReply(round, form, session, canJump, true);
    }));
    return row;
}
const failedOn = (form, command) => (e) => {
    if (full === null)
        return failure(command, "error")(e);
    const reason = messageOf(e);
    form.error = `${failedWords[command] ?? "Failed"}: ${reason}`;
    logLine("error", `${command}: ${reason}`, false);
    redraw();
};
const failedWords = { round_send: "Not sent", send: "Not sent", round_follow_up: "Not asked", round_reply: "Not copied", round_copied: "Not kept as copied", jump: "No jump" };
function copyReply(round, form, session, andJump, returnToStory = false) {
    const picks = picksOf(round, form);
    const held = form.asked === askedOf(picks, form) ? form.reply : null;
    const args = { session: round.session_id, turn: round.turn, picks, note: noteOf(form) };
    form.error = null;
    form.followed = null;
    const deliver = (reply) => {
        copyText(reply);
        invoke("round_copied", args).catch(failedOn(form, "round_copied"));
        form.copied = true;
        const key = keyOf(round);
        if (showing === key) {
            releaseMode();
            if (returnToStory)
                backToStory(key);
            else
                redraw();
        }
        if (andJump)
            jump(session.id, failedOn(form, "jump"));
    };
    if (held === null)
        void invoke("round_reply", args).then(deliver).catch(failedOn(form, "round_reply"));
    else
        deliver(held);
}
function send(round, form, session) {
    const picks = picksOf(round, form);
    form.sending = true;
    form.error = null;
    form.followed = null;
    redraw();
    invoke("see_session", { id: session.id }).catch(failure("see_session"));
    invoke("round_send", { session: session.id, turn: round.turn, picks, note: noteOf(form) })
        .then(() => {
        sent.add(keyOf(round));
        showing = null;
        releaseMode();
    })
        .catch((e) => {
        form.guard = null;
        failedOn(form, "round_send")(e);
    })
        .finally(() => {
        form.sending = false;
        redraw();
    });
}
function sectionsOf(message) {
    const sections = [];
    const lead = [];
    let fence = false;
    for (const line of message.split("\n")) {
        if (/^\s*(```|~~~)/.test(line))
            fence = !fence;
        const heading = fence ? null : /^#{1,6}\s+(.*?)\s*#*\s*$/.exec(line);
        if (heading)
            sections.push({ title: heading[1] ?? "", body: [] });
        else
            (sections.at(-1)?.body ?? lead).push(line);
    }
    return { lead: lead.join("\n").trim(), sections: sections.map(({ title, body }) => ({ title, body: body.join("\n").trim() })) };
}
function sectionsElement(message, unfolded) {
    const { lead, sections } = sectionsOf(message);
    if (!sections.length)
        return [rendered("div", message, "response round-message")];
    const asking = sections.map((section) => `${section.title}\n${section.body}`.includes("?")).lastIndexOf(true);
    const open = unfolded ?? (asking >= 0 ? asking : sections.length - 1);
    return [
        ...(lead ? [rendered("div", lead, "response round-message")] : []),
        ...sections.map((section, i) => {
            const fold = document.createElement("details");
            fold.className = "round-section";
            fold.open = i === open;
            fold.append(hint(text("summary", section.title), "Show or hide this part of the agent's message"), rendered("div", section.body, "response"));
            return fold;
        }),
    ];
}
