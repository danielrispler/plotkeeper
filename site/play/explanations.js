import { failure, hint, invoke, pressable, text } from "./dom.js";
import { studio } from "./state.js";
export const SHEET = {
    holds: "What this part owns: its files, and notes on them.",
    tier: "How much of this part you keep in your head.",
    tiers: {
        core: "Core: shows when anything here changes.",
        interface: "Shows only when its laws, links or flows change.",
        "black-box": "Never shows changes; you trust it without following it.",
    },
    personalInterface: "Doesn't show changes on a map kept on this machine.",
    laws: "What must stay true here; a test can stand behind each.",
    talksTo: "Its links to other parts: → it uses them, ← they use it.",
    kinds: {
        file: "file: one reads or writes the other's files.",
        spawn: "spawn: one starts the other as a program.",
        http: "http: one calls the other over the network.",
        import: "import: one's code imports the other's code.",
    },
    notYet: "Not yet ratified: a PR added it; Accept keeps, Overturn undoes it.",
    ruled: "Paths earlier sessions rejected for this part, and why",
    history: "Commits that changed this part, newest first.",
    here: "The open session's turns that changed this part, newest first.",
};
export const SHEET_FOLDS = {
    laws: SHEET.laws,
    talks: SHEET.talksTo,
    week: "Commits that changed this part in the last seven days.",
    here: SHEET.here,
    holds: SHEET.holds,
    ruled: SHEET.ruled,
    history: SHEET.history,
};
export const ZONE_FOLDS = {
    parts: "Its parts, and which have changes you haven't caught up on.",
    laws: "What must stay true on its parts and links.",
    talks: "Its links to parts and actors outside this zone.",
    inside: "Its links between its own parts.",
};
export const BRIEF = {
    steps: {
        "What landed": "Every change since you last caught up, biggest first.",
        Where: "Where this change sits on your map.",
        Before: "How it worked before this change.",
        Now: "How it works after this change.",
        "Must stay true": "A law this change must keep true.",
        "Could break": "What this change might break, and the cheapest way to see it.",
        "Not in the plan": "What this PR did that the spec didn't ask for.",
        "Your turn": "A question for you; answer it to check your reading.",
        "Also changed": "Smaller changes here that the story leaves out.",
    },
    also: "Other files this PR changed, grouped by kind.",
};
export const PR_PANEL = {
    whatsNew: "What changed since you last read this PR, one story each.",
    chapters: "The brief's chapters; each one you read to its end is marked.",
    map: "How this PR changes your map.",
    decisions: "Choices made in this PR that you may accept or overturn.",
    also: BRIEF.also,
    files: "Every file this PR changed; each opens in your editor.",
    writing: "Claude is writing this PR's brief; its chapters show here when it lands. The map stays yours meanwhile.",
    failed: "The writer stopped before the brief was stored; the plotkeeper log says why. Try again writes it from the start.",
};
export const RATIFY = {
    accept: "Map changes, and text the review doubts; say whether each stands.",
    guard: "A law with a test keeps this bug from coming back.",
    head: "How the map stands at this PR's head.",
    notYet: SHEET.notYet,
};
export const BRIEF_HEADINGS = { ...BRIEF.steps, "Also touched": BRIEF.also };
export const RATIFY_HEADINGS = { "Accept or overturn": RATIFY.accept, "Guard with a law": RATIFY.guard, "The map at this head": RATIFY.head };
export const stepLine = (step) => (step.k === "Ratify" ? RATIFY_HEADINGS[step.h] : BRIEF.steps[step.k]);
export const explanationsOn = () => studio.files.settings.explanations;
let saved = () => { };
export function startExplanations(apply) {
    saved = apply;
}
export const settingsSaved = (settings) => saved(settings);
const redraws = [];
export const onExplanations = (redraw) => void redraws.push(redraw);
let shown = null;
export function explanationsApplied() {
    if (shown !== null && shown !== explanationsOn())
        redraws.forEach((redraw) => redraw());
    shown = explanationsOn();
}
let asked = null;
let queued = null;
function setExplanations(on) {
    if (asked !== null) {
        queued = on;
        return;
    }
    asked = on;
    invoke("set_explanations", { on, expected: studio.texts.settings })
        .then((settings) => {
        saved(settings);
        return true;
    })
        .catch((e) => {
        failure("set_explanations")(e);
        return false;
    })
        .then((wrote) => {
        const next = queued;
        [asked, queued] = [null, null];
        if (wrote && next !== null && next !== explanationsOn())
            setExplanations(next);
    });
}
export const toggleExplanations = () => setExplanations(!(queued ?? asked ?? explanationsOn()));
export function explainToggle(on) {
    const button = pressable(text("button", "?", "quiet explain-toggle"), on, toggleExplanations);
    button.setAttribute("aria-label", "Explanations");
    return pressToggle(button, on);
}
let toggles = 0;
export function pressToggle(button, on) {
    button.setAttribute("aria-pressed", String(on));
    if (!button.hasAttribute("data-key"))
        button.setAttribute("data-key", `explain-toggle-${++toggles}`);
    hint(button, on ? "Hide explanations" : "Show explanations");
    return button;
}
let lines = 0;
export function explainLine(words, className = "") {
    const node = text("p", words, `explain${className ? ` ${className}` : ""}`);
    node.id = `explain-${++lines}`;
    return node;
}
export function explained(heading, words, on) {
    if (!on)
        return [heading];
    const note = explainLine(words);
    heading.setAttribute("aria-describedby", note.id);
    return [heading, note];
}
export function explainedChoice(choice, selected, words, on) {
    if (!on)
        return [choice];
    const note = explainLine(words, "explain-choice");
    selected?.setAttribute("aria-describedby", note.id);
    return [choice, note];
}
export function explainedLinks(rows, links, on) {
    if (!on)
        return rows;
    const told = new Set();
    rows.forEach((row, at) => {
        const { kind, unratified } = links[at] ?? { unratified: false };
        if (kind && !told.has(kind)) {
            told.add(kind);
            row.append(explainLine(SHEET.kinds[kind], "explain-link"));
        }
        if (unratified && !told.has("not-yet")) {
            told.add("not-yet");
            row.append(explainLine(SHEET.notYet, "explain-link"));
        }
    });
    return rows;
}
