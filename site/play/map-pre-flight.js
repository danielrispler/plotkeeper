import { drawWithStatus, element, failure, hint, invoke, messageOf, pressable, statusLine, text } from "./dom.js";
import { currentMap, onDraw, onPlate, onZone, registerLayer, reloadMap, shownProject } from "./map.js";
import { own } from "./map-model.js";
import { staleWords } from "./refresher.js";
import { logStop } from "./stop-rules.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";
const fogWords = { thin: "its files changed", thick: "its laws, links or flows changed" };
export function preFlightRows(pre, doc, state) {
    return pre.parts.flatMap((id) => {
        const part = doc.parts.find((each) => each.id === id);
        if (!part)
            return [];
        const trust = doc.laws.filter((law) => law.on === id && law.backing === "trust").map((law) => law.text);
        const mist = own(state.fog, id);
        const band = own(state.stale, id);
        return [{ id, name: part.name, trust, fog: mist ? fogWords[mist] : null, stale: band ? staleWords(band) : null }];
    });
}
export async function settle(asked) {
    try {
        return { kind: "result", pre: await asked };
    }
    catch (e) {
        return { kind: "pick", why: messageOf(e) };
    }
}
export async function issuesOf(read) {
    try {
        return await read;
    }
    catch (e) {
        failure("pre_flight_issues")(e);
        return { failed: messageOf(e).split("\n")[0] ?? "" };
    }
}
export function expectedLine(expected, doc) {
    if (!expected)
        return null;
    const names = (ids) => (ids.length ? ids.map((id) => doc?.parts.find((part) => part.id === id)?.name ?? id).join(", ") : "nothing");
    return `You expected ${names(expected.expected)}; it touched ${names(expected.touched)}`;
}
const button = (words, title, click, kind = "") => {
    const node = pressable(text("button", words, `btn ${kind}`.trim()), null);
    hint(node, title);
    node.addEventListener("click", click);
    return node;
};
function statusWords(phase) {
    if (phase.kind === "start" && phase.issues !== null && "failed" in phase.issues)
        return `The open issues could not be read: ${phase.issues.failed}`;
    if (phase.kind === "start" && phase.issues === null)
        return "Reading the open issues…";
    if (phase.kind === "predicting")
        return "Asking the writer which parts this will cross…";
    if (phase.kind === "pick" && phase.why)
        return `No prediction: ${phase.why}. Pick the parts by hand.`;
    return "";
}
function startNodes(issues, act) {
    const list = text("div", "", "pre-flight-issues");
    if (issues === null)
        list.append(statusLine("loading", statusWords({ kind: "start", issues })));
    else if ("failed" in issues)
        list.append(statusLine("error", statusWords({ kind: "start", issues })));
    else if (!issues.length)
        list.append(statusLine("empty", "No open issues"));
    else
        list.append(...issues.map((issue) => button(`#${issue.number} ${issue.title}`, "Predict the parts this issue will cross", () => act.predict(issue.number, ""), "quiet pre-flight-issue")));
    const field = document.createElement("textarea");
    field.className = "pre-flight-text";
    field.rows = 2;
    field.maxLength = 400;
    field.name = "about-to-build";
    field.autocomplete = "off";
    field.placeholder = "Or one or two lines of what you are about to build…";
    field.setAttribute("aria-label", "What you are about to build");
    const predict = button("Predict", "Predict the parts these lines will cross", () => {
        const words = field.value.trim();
        if (words)
            act.predict(null, words);
    }, "primary");
    const foot = text("div", "", "pre-flight-foot");
    foot.append(predict, button("Pick parts by hand", "Choose the parts yourself", act.byHand, "quiet"));
    return [text("h3", "Open issues", "side-title"), list, field, foot];
}
function pickNodes(why, doc, act) {
    const nodes = [];
    if (why)
        nodes.push(text("p", statusWords({ kind: "pick", why }), "pre-flight-why"));
    const boxes = doc.parts.map((part) => {
        const box = document.createElement("input");
        box.type = "checkbox";
        box.name = "part";
        box.value = part.id;
        const label = text("label", "", "pre-flight-part");
        label.append(box, text("span", part.name));
        return { box, label };
    });
    const list = text("div", "", "pre-flight-parts");
    list.append(...boxes.map(({ label }) => label));
    const show = button("Show these parts", "Frame the parts ticked on the map", () => {
        const parts = boxes.filter(({ box }) => box.checked).map(({ box }) => box.value);
        if (parts.length)
            act.pick(parts);
    }, "primary");
    const foot = text("div", "", "pre-flight-foot");
    foot.append(show);
    return [...nodes, list, foot];
}
function resultNodes(pre, doc, state, act) {
    const what = pre.issue !== null ? `#${pre.issue} ${pre.title}` : pre.title;
    const nodes = [text("p", pre.predicted ? "Predicted" : "Picked by hand", "pre-flight-kind")];
    if (what)
        nodes.push(text("p", what, "pre-flight-what"));
    const rows = preFlightRows(pre, doc, state).map((row) => {
        const node = text("div", "", "pre-flight-row");
        node.dataset.part = row.id;
        node.append(text("span", row.name, "pre-flight-name"));
        for (const law of row.trust)
            node.append(text("span", `On trust: ${law}`, "pre-flight-law"));
        if (row.fog)
            node.append(text("span", row.fog, "pre-flight-fog"));
        if (row.stale)
            node.append(text("span", row.stale, "pre-flight-stale"));
        return node;
    });
    const foot = text("div", "", "pre-flight-foot");
    foot.append(button("Clear", "Take the pre-flight off the map", act.clear, "quiet"));
    return [...nodes, ...rows, foot];
}
export function preFlightNodes(phase, doc, state, act) {
    const head = text("h2", "Pre-flight", "pre-flight-title");
    switch (phase.kind) {
        case "start":
            return [head, ...startNodes(phase.issues, act)];
        case "predicting":
            return [head, statusLine("loading", statusWords(phase))];
        case "pick":
            return [head, ...pickNodes(phase.why, doc, act)];
        case "result":
            return [head, ...resultNodes(phase.pre, doc, state, act)];
    }
}
const painted = new WeakMap();
export function paintPreFlight(box, phase, doc, state, act) {
    const was = painted.get(box);
    box.hidden = false;
    if (was === phase && phase.kind !== "result")
        return;
    const field = box.querySelector?.("textarea.pre-flight-text") ?? null;
    const typed = was?.kind === "start" && phase.kind === "start" && field ? { value: field.value, focused: document.activeElement === field } : null;
    drawWithStatus(box, preFlightNodes(phase, doc, state, act), statusWords(phase));
    painted.set(box, phase);
    const next = typed && box.querySelector?.("textarea.pre-flight-text");
    if (typed && next) {
        next.value = typed.value;
        if (typed.focused)
            next.focus();
    }
}
let phase = null;
const overlay = () => element("map-pre-flight");
function paint() {
    const view = currentMap();
    const box = overlay();
    if (!view || view.scrub)
        phase = null;
    if (phase === null || !view) {
        box.hidden = true;
        box.replaceChildren();
        painted.delete(box);
        overlayFocus("pre-flight", box, null);
        return;
    }
    paintPreFlight(box, phase, view.doc, view.state, acts);
    overlayFocus("pre-flight", box, "open", () => box.querySelector("textarea, input, button"));
}
function show(next) {
    phase = next;
    paint();
}
function framed(pre, project) {
    logStop("pre-flight-run", project);
    reloadMap().catch(failure("reload the map"));
    return pre;
}
const acts = {
    predict: (issue, words) => {
        const project = shownProject();
        if (project === null)
            return;
        show({ kind: "predicting" });
        void settle(invoke("pre_flight_predict", { project, issue, text: issue === null ? words : null }).then((pre) => framed(pre, project))).then((next) => {
            if (phase?.kind === "predicting" && shownProject() === project)
                show(next);
        });
    },
    byHand: () => show({ kind: "pick", why: null }),
    pick: (parts) => {
        const project = shownProject();
        if (project === null)
            return;
        invoke("pre_flight_pick", { project, parts })
            .then((pre) => show({ kind: "result", pre: framed(pre, project) }))
            .catch(failure("pre_flight_pick", "error"));
    },
    clear: () => {
        const project = shownProject();
        if (project === null)
            return;
        invoke("pre_flight_clear", { project })
            .then(() => {
            reloadMap().catch(failure("map_state"));
            openPreFlight(true);
        })
            .catch(failure("pre_flight_clear", "error"));
    },
};
export function openPreFlight(fresh = false) {
    const view = currentMap();
    const project = shownProject();
    if (!fresh && phase !== null)
        return show(null);
    if (!view || project === null || view.scrub)
        return;
    const pre = view.state.pre_flight;
    if (pre && !fresh)
        return show({ kind: "result", pre });
    show({ kind: "start", issues: null });
    void issuesOf(invoke("pre_flight_issues", { project })).then((issues) => {
        if (phase?.kind === "start" && shownProject() === project)
            show({ kind: "start", issues });
    });
}
export function startPreFlight() {
    const button = element("pre-flight-button");
    button.addEventListener("click", () => openPreFlight());
    document.addEventListener("pointerdown", (event) => {
        const target = event.target;
        const outside = !overlay().contains(target) && !button.contains(target) && !target.closest("#palette, dialog:modal");
        if ((phase?.kind === "start" || phase?.kind === "result") && outside)
            show(null);
    }, true);
}
onPlate(({ view, part, plate, marks }) => {
    const pre = view.state.pre_flight;
    if (view.scrub || !pre?.parts.includes(part.id))
        return;
    plate.classList.add("predicted");
    marks.prepend(text("span", pre.predicted ? "predicted" : "picked", "plate-predicted"));
});
onZone(({ view, parts, plate, marks }) => {
    const pre = view.state.pre_flight;
    if (view.scrub || !pre || !parts.some((part) => pre.parts.includes(part.id)))
        return;
    plate.classList.add("predicted");
    marks.prepend(text("span", pre.predicted ? "predicted" : "picked", "plate-predicted"));
});
let drawnFor = null;
onDraw((view) => {
    if (view.project !== drawnFor)
        phase = null;
    drawnFor = view.project;
    paint();
});
registerLayer("pre-flight", { open: () => phase !== null, close: () => show(null), holdsFocus: () => holdsFocus(overlay()) });
