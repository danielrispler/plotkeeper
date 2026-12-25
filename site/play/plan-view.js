import { asksKnown, openDecisions, sentTo, timedOutPlans } from "./answer.js";
import { railMode, releaseMode, shownMode } from "./banner.js";
import { planLine } from "./decisions.js";
import { code, element, failure, glyphOnly, hint, invoke, keyed, pressable, prose, statusLine, text } from "./dom.js";
import { pathLink } from "./editor-link.js";
import { namedInStep, planRules } from "./plan-rules.js";
import { planAnswers, timedOutLine } from "./questions.js";
import { drawRoundView, leaveRoundView } from "./rounds.js";
import { setPlan, setPlanPreview, studio } from "./state.js";
import { askKind } from "./types.js";
const keyOf = (session, plan) => `${session}\n${plan}`;
const back = new Set();
let preferred = "";
let pinned = null;
let following = null;
let open = null;
let drawn = "";
const placements = new Map();
let deps = { mapOf: () => null };
export function startPlanView(given) {
    deps = given;
    element("plan-link").addEventListener("click", () => {
        const session = studio.selection?.session.id;
        if (session !== undefined)
            openAnswered(session, "latest");
    });
    hint(element("plan-link"), "Read the session's latest plan, as it was answered");
}
const planDecisions = () => studio.cards.decisions.filter((decision) => askKind(decision.tool) === "plan").sort((a, b) => a.at - b.at);
export function openAnswered(session, decision) {
    pinned = { session, decision: decision === "latest" ? decision : { call: decision.call, at: decision.at } };
    redraw();
    element("plan-view").querySelector(".plan-back")?.focus({ preventScroll: true });
}
function plansOf(session) {
    const asked = openDecisions()
        .filter((ask) => askKind(ask.tool_name) === "plan")
        .map((ask) => ({ session, plan: String(ask.tool_input.plan ?? ""), ask, answered: null }));
    const stopped = timedOutPlans().map((call) => ({ session, plan: String(call.input.plan ?? ""), ask: null, answered: null }));
    return [...asked, ...stopped];
}
function answeredLine(nonce) {
    const reply = nonce === null ? null : sentTo(nonce);
    if (reply === null || !("decision" in reply))
        return "Answered in the terminal";
    const { decision, mode = null, message = null } = reply;
    return planLine({ answer: decision, mode, message, source: "card" });
}
function shownPlan(selected) {
    if (selected === null)
        return null;
    const session = selected.session;
    const reading = open?.key.startsWith(`${session.id}\n`) ?? false;
    const held = shownMode(session.id) === "context" && !reading;
    const plans = plansOf(session).filter((one) => {
        const key = keyOf(one.session.id, one.plan);
        return !back.has(key) && (!held || key === preferred);
    });
    const waiting = plans.find((one) => keyOf(one.session.id, one.plan) === preferred) ?? plans[0];
    if (waiting) {
        following = waiting;
        pinned = null;
        return waiting;
    }
    if (following?.session.id === session.id) {
        if (!asksKnown(session))
            return { ...following, session };
        const { plan, ask } = following;
        pinned = { session: session.id, decision: { plan, since: ask?.asked_ms ?? 0, nonce: ask?.nonce ?? null } };
    }
    following = null;
    if (pinned?.session !== session.id) {
        pinned = null;
        return null;
    }
    const { decision: wanted } = pinned;
    const answered = planDecisions();
    if (typeof wanted === "object" && "plan" in wanted) {
        const decision = answered.filter((one) => String(one.input.plan ?? "") === wanted.plan && one.at >= wanted.since).at(-1);
        return { session, plan: wanted.plan, ask: null, answered: decision ? planLine(decision) : answeredLine(wanted.nonce) };
    }
    const decision = wanted === "latest" ? answered.at(-1) : answered.find((one) => one.call === wanted.call && one.at === wanted.at);
    return decision ? { session, plan: String(decision.input.plan ?? ""), ask: null, answered: planLine(decision) } : null;
}
const redraw = () => drawPlanView(studio.selection);
const rulesOf = (plan, root) => planRules(plan, { root });
const candidates = (rules) => [...new Set([...rules.steps.flatMap((step) => step.files), ...rules.alsoNamed])];
async function place(key, session, plan) {
    let root = session.cwd;
    for (let tries = 0; tries < 2; tries++) {
        const placed = await invoke("plan_files", { session: session.id, paths: candidates(rulesOf(plan, root)) });
        if (placed.root === root || tries === 1)
            return void placements.set(key, { root, files: placed.files });
        root = placed.root;
    }
}
export function drawPlanView(selected) {
    const view = element("plan-view");
    const shown = shownPlan(selected);
    if (shown === null)
        return drawNoPlan(view, selected);
    leaveRoundView(selected);
    view.hidden = false;
    syncDock(keyOf(shown.session.id, shown.plan));
    element("plan-link").hidden = true;
    view.setAttribute("aria-label", "Plan");
    const { session, plan } = shown;
    const key = keyOf(session.id, plan);
    if (open?.key !== key)
        open = { key, step: 0, seen: new Set([0]) };
    if (!placements.has(key)) {
        placements.set(key, "asking");
        void place(key, session, plan)
            .catch((e) => {
            placements.set(key, "failed");
            failure("plan_files")(e);
        })
            .then(redraw);
    }
    const placed = placements.get(key);
    const files = placed === undefined || placed === "asking" || placed === "failed" ? null : placed;
    const failed = placed === "failed";
    const map = deps.mapOf(session.project);
    const { step: at, seen } = open;
    const names = map?.parts.map((part) => [part.id, part.name]) ?? null;
    const line = shown.answered;
    const signature = JSON.stringify([key, shown.ask?.nonce ?? null, line, at, [...seen], files !== null, failed, names, map?.laws ?? null]);
    if (signature === drawn)
        return;
    drawn = signature;
    const rules = rulesOf(plan, files?.root ?? session.cwd);
    const unread = () => {
        placements.delete(key);
        drawn = "";
        redraw();
    };
    const context = { session, map, files, unread: failed ? unread : null, steps: rules.steps, alsoNamed: rules.alsoNamed };
    setPlan({ session: session.id, project: session.project, step: at, steps: rules.steps.map((step, i) => ({ title: step.title, parts: lightOf(stepFiles(context, i)) })) });
    const toStory = pressable(text("button", "Back to the story", "plan-back small quiet"), null, () => {
        if (line !== null)
            pinned = null;
        else {
            back.add(key);
            following = null;
        }
        redraw();
        if (line !== null)
            element("plan-link").focus({ preventScroll: true });
    });
    hint(toStory, line !== null ? "Show the session's story" : "Show the session's story; the plan still waits in the dock");
    const body = text("div", "", "plan-body");
    body.append(railOf(rules.steps, at, seen), ...(rules.steps[at] ? [stepElement(context, at)] : []));
    const barFocused = view.querySelector(".plan-bar")?.contains(document.activeElement) ?? false;
    view.replaceChildren(toStory, body, barOf(shown, line));
    if (barFocused && line !== null)
        view.querySelector(".plan-answered")?.focus({ preventScroll: true });
}
function drawNoPlan(view, selected) {
    const round = drawRoundView(selected);
    view.hidden = round === null;
    syncDock(round);
    element("plan-link").hidden = !view.hidden || selected === null || planDecisions().length === 0;
    open = null;
    drawn = "";
    setPlan(null);
}
export function goTo(n) {
    if (open === null)
        return;
    open.step = n;
    open.seen.add(n);
    redraw();
}
function railOf(steps, at, seen) {
    const rail = document.createElement("nav");
    rail.className = "plan-steps";
    rail.setAttribute("aria-label", "Steps");
    rail.append(...steps.map((step, i) => {
        const button = keyed(pressable(text("button", String(i + 1), seen.has(i) ? "seen" : ""), null, () => goTo(i)), `plan-step-${i}`);
        button.setAttribute("aria-label", `Step ${i + 1}: ${step.title}`);
        if (i === at)
            button.setAttribute("aria-current", "step");
        hint(button, `${i + 1}. ${step.title}`);
        for (const on of ["pointerenter", "focus"])
            button.addEventListener(on, () => setPlanPreview(i));
        for (const off of ["pointerleave", "blur"])
            button.addEventListener(off, () => setPlanPreview(null));
        return button;
    }));
    return rail;
}
const filesOf = (context, paths) => paths.flatMap((path) => context.files?.files.find((one) => one.path === path && one.file) ?? []);
const stepFiles = (context, i) => ({
    own: filesOf(context, context.steps[i]?.files ?? []),
    also: i === context.steps.length - 1 ? filesOf(context, context.alsoNamed) : [],
});
const partsOf = (files) => [...new Set(files.flatMap((one) => (one.part === null ? [] : [one.part])))];
const lightOf = ({ own, also }) => partsOf([...own, ...also]).map((id) => ({ id, fresh: [...own, ...also].flatMap((one) => (one.part === id && !one.exists ? [one.path] : [])) }));
const partName = (context, id) => context.map?.parts.find((part) => part.id === id)?.name ?? id;
function section(label, ...content) {
    const node = text("section", "", "plan-section");
    node.append(text("h3", label, "label"), ...content);
    return node;
}
function list(items, className) {
    const node = text("ul", "", className);
    node.append(...items.map((item) => prose("li", item)));
    return node;
}
function callout(title, body, className = "plan-callout") {
    const node = text("div", "", className);
    node.append(text("p", title, "ct"), body);
    return node;
}
function stepElement(context, at) {
    const { steps } = context;
    const step = steps[at];
    const { own, also } = stepFiles(context, at);
    const parts = partsOf([...own, ...also]);
    const node = text("article", "", "plan-step");
    const tags = text("p", "", "plan-tags");
    tags.append(text("span", `Step ${at + 1} of ${steps.length}`), ...parts.map((id) => text("span", partName(context, id), "tag")));
    node.append(tags, text("h2", step.title, "plan-title"));
    if (step.lead !== null) {
        const lead = prose("p", step.lead);
        lead.className = "plan-lead";
        node.append(lead);
    }
    const changes = [
        ...(step.points.length ? [list(step.points, "plan-points")] : []),
        ...step.changes.map((line) => callout("Changes how it works", prose("p", line))),
        ...step.code.map((block) => {
            const pre = text("pre", "", "plan-code");
            pre.translate = false;
            pre.append(code(block.text));
            return pre;
        }),
    ];
    if (changes.length)
        node.append(section("What changes", ...changes));
    if (step.runs.length)
        node.append(section("Runs", runsOf(step.runs)));
    if (step.checks.length)
        node.append(section("Checks", list(step.checks, "plan-checks")));
    const names = step.files.length > 0 || (at === steps.length - 1 && context.alsoNamed.length > 0);
    const lines = context.unread
        ? names ? [statusLine("error", "The plan's files could not be read.", context.unread)] : []
        : [...filesByPart(context, own), ...(also.length ? [fileLine(context, "Also named", also)] : [])];
    if (lines.length)
        node.append(section("Files", ...lines));
    const laws = (context.map?.laws ?? []).filter((law) => parts.includes(law.on));
    if (laws.length)
        node.append(section("Laws on these parts", ...laws.map((law) => lawElement(context, law, namedInStep(law.text, step.text)))));
    const moves = text("p", "", "plan-moves");
    if (at > 0)
        moves.append(hint(pressable(text("button", "Back"), null, () => goTo(at - 1)), "The step before"));
    const next = steps[at + 1];
    if (next)
        moves.append(hint(pressable(text("button", `Next: ${next.title}`, "next"), null, () => goTo(at + 1)), "The next step"));
    node.append(moves);
    return node;
}
function runsOf(runs) {
    const pre = text("pre", "", "plan-runs");
    pre.translate = false;
    runs.forEach((run, i) => {
        if (i > 0)
            pre.append("\n");
        pre.append(glyphOnly("$ ", "prompt"), run);
    });
    return pre;
}
function filesByPart(context, files) {
    const groups = new Map();
    for (const one of files)
        groups.set(one.part, [...(groups.get(one.part) ?? []), one]);
    const order = [...groups.keys()].sort((a, b) => Number(a === null) - Number(b === null));
    return order.map((part) => fileLine(context, part === null ? "Not on the map" : partName(context, part), groups.get(part) ?? []));
}
function fileLine(context, label, files) {
    const line = text("p", "", "plan-files");
    const root = context.files?.root;
    const list = text("span", "", "list");
    line.append(text("span", label, "part"), list);
    list.append(...files.map((one) => {
        const path = one.relative ?? one.path;
        if (one.exists)
            return pathLink(context.session.project, path, root === undefined ? {} : { root });
        const fresh = text("span", "", "plan-new");
        const name = code(path);
        name.translate = false;
        fresh.append(name, text("span", "new", "tag"));
        return fresh;
    }));
    return line;
}
function lawElement(context, law, named) {
    const backing = law.backing === "check" ? "checked" : "trusted";
    const node = callout(`Law on ${partName(context, law.on)} · ${backing}`, text("p", law.text), named ? "plan-law named" : "plan-law");
    if (named)
        node.querySelector(".ct")?.append(" · ", text("span", "named in the plan", "tag light"));
    return node;
}
function barOf(shown, line) {
    const bar = text("div", "", "decision plan-bar");
    if (line !== null) {
        const said = text("p", line, "plan-answered");
        said.tabIndex = -1;
        bar.append(said);
    }
    else if (shown.ask) {
        const status = text("span", "Waiting", "plan-status");
        status.prepend(glyphOnly("", "live"));
        bar.append(status, ...planAnswers(shown.ask));
    }
    else
        bar.append(timedOutLine());
    return bar;
}
export const answerPlace = () => (element("plan-view").hidden ? element("dock") : element("plan-view"));
function syncDock(shown) {
    const dock = element("dock");
    for (const row of dock.querySelectorAll(".plan-row"))
        row.hidden = row.dataset.plan === shown;
    dock.hidden = ![...dock.children].some((node) => !node.hidden);
}
export function planRow(session, plan) {
    const key = keyOf(session, plan);
    const row = pressable(text("button", "Plan waiting: open the plan view", "plan-row"), null, () => {
        back.delete(key);
        preferred = key;
        releaseMode();
        if (studio.selection)
            railMode(studio.selection.session);
        redraw();
    });
    row.dataset.plan = key;
    return hint(row, "Read the plan step by step and answer it");
}
