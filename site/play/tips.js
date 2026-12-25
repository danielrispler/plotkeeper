import { pageStore } from "./dom.js";
import { keysOf } from "./keys.js";
export const LINE = 56;
export const MAX_SHOWS = 5;
const LONGEST = 4;
export const TIPS = [
    { id: "palette", text: "Every action is in the palette ({key}).", action: "studio::Palette" },
    { id: "focus", text: "Focus mode ({key}) folds the list and rail away.", action: "studio::ToggleFocus" },
    { id: "needs-you", text: "Next needs you ({key}) jumps to a waiting session.", action: "studio::NextNeedsYou" },
    { id: "unseen", text: "Jump to unseen ({key}) opens the newest unseen.", action: "studio::JumpToUnseen" },
    { id: "next-session", text: "Next session ({key}) steps down the session list.", action: "studio::NextSession" },
    { id: "list", text: "Toggle list ({key}) opens or hides the list.", action: "studio::ToggleList" },
    { id: "history", text: "Show history ({key}): ended and cleared.", action: "studio::ShowHistory" },
    { id: "ask", text: "Ask about ({key}) asks a side question.", action: "studio::AskAbout" },
    { id: "fit-map", text: "Fit map ({key}) puts the whole map in view.", action: "studio::FitMap", when: "map" },
    { id: "pre-flight", text: "Pre-flight ({key}) frames a task's parts.", action: "studio::PreFlight", when: "map" },
    { id: "full-diff", text: "Open full diff ({key}): the newest turn.", action: "studio::OpenFullDiff", when: "trees" },
    { id: "part-sheet", text: "Click a part on the map to open its sheet.", when: "map" },
    { id: "fog", text: "A misted part changed since you caught up.", when: "map" },
    { id: "explanations", text: "A panel's ? toggles explanations ({key}).", action: "studio::ToggleExplanations", when: "map" },
    { id: "brief", text: "A PR brief waits in the map's tray; open it there.", when: "brief" },
];
export const cooldown = (eligible) => Math.max(1, Math.min(LONGEST, eligible - 1));
export function tipText(tip, keymap) {
    const keys = tip.action ? keysOf(keymap, tip.action) : [];
    return `Tip: ${tip.text.replace("{key}", keys.length ? keys.join(", ") : "in the palette")}`;
}
export function choose({ tips, shows, context, running, on }) {
    if (!running || !on)
        return { tip: null, shows };
    const stretch = shows.stretch + 1;
    const open = tips.filter((tip) => (tip.when === undefined || context[tip.when]) && (shows.tips[tip.id]?.count ?? 0) < MAX_SHOWS);
    const wait = cooldown(open.length);
    const last = (tip) => shows.tips[tip.id]?.last ?? -Infinity;
    const ready = open.filter((tip) => stretch - last(tip) > wait);
    const tip = ready.reduce((best, t) => (best === null || last(t) < last(best) ? t : best), null);
    const record = tip ? { [tip.id]: { count: (shows.tips[tip.id]?.count ?? 0) + 1, last: stretch } } : {};
    return { tip, shows: { stretch, tips: { ...shows.tips, ...record } } };
}
const KEY = "wait-tips";
export const tipStore = pageStore(KEY);
function load(store) {
    try {
        const shows = JSON.parse(store.get() ?? "");
        if (typeof shows?.stretch === "number" && typeof shows.tips === "object" && shows.tips !== null)
            return shows;
    }
    catch { }
    return { stretch: 0, tips: {} };
}
export function stretches(store, tips = TIPS) {
    const current = new Map();
    return (selected, listed, context, on) => {
        for (const session of [...listed, selected])
            if (session.state !== "running")
                current.delete(session.id);
        if (selected.state !== "running")
            return null;
        if (!current.has(selected.id)) {
            const picked = choose({ tips, shows: load(store), context, running: true, on });
            if (on)
                store.set(JSON.stringify(picked.shows));
            current.set(selected.id, picked.tip);
        }
        return on ? (current.get(selected.id) ?? null) : null;
    };
}
