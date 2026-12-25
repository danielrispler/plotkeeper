import { copyButton } from "./copy-button.js";
import { failure, hint, invoke, pressable, text } from "./dom.js";
let turns = null;
export function startRuledOut(given) {
    turns = given;
}
const day = 24 * 60 * 60 * 1000;
export function ruledAge(at, now = Date.now()) {
    const days = Math.max(0, Math.floor((now - at) / day));
    if (days < 7)
        return `${days}d`;
    return days < 30 ? `${Math.floor(days / 7)}w` : `${Math.floor(days / 30)}mo`;
}
function whoOf(note) {
    const you = note.you;
    if (note.tag === "agent" || !you)
        return "Agent said";
    if ("picked" in you)
        return `You picked ${you.picked} · ${you.round}`;
    if ("agreed" in you)
        return `You agreed · ${you.agreed}`;
    return "sent_back" in you ? "You sent back" : "You said";
}
const copyTag = (note) => {
    const you = note.you;
    if (note.tag === "agent" || !you)
        return "Agent said, unverified";
    return "said" in you ? "You said" : "picked" in you ? "You picked" : "agreed" in you ? "You agreed" : "You sent back";
};
export function ruledCopy(part, notes) {
    const live = notes.filter((note) => note.dismissed_at === undefined).sort((a, b) => b.at - a.at);
    const lines = [...live.filter((note) => note.tag === "you"), ...live.filter((note) => note.tag === "agent")].slice(0, 10).map((note) => {
        const date = new Date(note.at).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
        return `- ${note.text} (${copyTag(note)}, ${date})`;
    });
    return [`Before changing ${part}: earlier sessions ruled these out. Don't retry them without a new reason.`, ...lines].join("\n");
}
const seen = new Map();
const kept = new Map();
const drawers = new Map();
const quote = (who, words, className) => {
    const block = text("blockquote", "", `sheet-ruled-quote ${className}`);
    block.append(text("span", who, "sheet-ruled-q-who"), text("span", `“${words}”`, "sheet-ruled-q-text"));
    return block;
};
export function fillRuled(fold, project, part, name, live) {
    const box = fold.querySelector(".sheet-ruled");
    const value = fold.querySelector(".sheet-fold-value");
    if (!box || !value || !live)
        return;
    const key = `${project}\0${part}`;
    const state = kept.get(key) ?? { open: new Set(), dismissed: false };
    kept.set(key, state);
    const draw = (notes) => {
        const now = notes.filter((note) => note.dismissed_at === undefined);
        const gone = notes.filter((note) => note.dismissed_at !== undefined);
        fold.hidden = notes.length === 0;
        value.textContent = String(now.length);
        const list = text("ul", "", "sheet-ruled-list");
        list.setAttribute("role", "list");
        for (const note of [...now, ...(state.dismissed ? gone : [])])
            list.append(row(note, state, act));
        const foot = text("div", "", "sheet-ruled-foot");
        if (now.length)
            foot.append(copyButton("Copy for agent: what was ruled out here", "Copy a prompt for your agent: these notes, so it doesn't retry them", () => ruledCopy(name, notes)));
        if (gone.length) {
            const more = pressable(text("button", `${gone.length} dismissed`, "btn quiet sheet-ruled-more"), null, () => {
                state.dismissed = !state.dismissed;
                draw(notes);
            });
            more.setAttribute("aria-expanded", String(state.dismissed));
            hint(more, state.dismissed ? "Hide the notes you dismissed" : "Show the notes you dismissed, to restore them");
            foot.append(more);
        }
        box.replaceChildren(list, ...(foot.childNodes.length ? [foot] : []));
    };
    drawers.set(key, draw);
    const load = () => invoke("ruled_out", { project, part })
        .then((found) => {
        const notes = Array.isArray(found) ? found : [];
        seen.set(key, notes);
        drawers.get(key)?.(notes);
    })
        .catch(failure("ruled_out"));
    const act = (command, id) => void invoke(command, { id }).then(load, failure(command));
    const earlier = seen.get(key);
    if (earlier)
        draw(earlier);
    void load();
}
function row(note, state, act) {
    const gone = note.dismissed_at !== undefined;
    const item = text("li", "", gone ? "sheet-ruled-note dismissed" : "sheet-ruled-note");
    const line = pressable(text("button", "", "sheet-ruled-line"), null, () => {
        if (!state.open.delete(note.id))
            state.open.add(note.id);
        show();
    });
    const date = new Date(note.at).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
    hint(line, `Ruled out on ${date}\nShow or hide what was said, and its actions`);
    const meta = text("span", "", "sheet-ruled-meta");
    meta.append(text("span", whoOf(note), note.tag === "agent" ? "sheet-ruled-who agent" : "sheet-ruled-who"), ` · ${ruledAge(note.at)}`);
    line.append(text("span", note.text, "sheet-ruled-text"), meta);
    item.append(line);
    const show = () => {
        const opened = state.open.has(note.id);
        line.setAttribute("aria-expanded", String(opened));
        item.replaceChildren(line, ...(opened ? [detailOf(note, gone, act)] : []));
    };
    show();
    return item;
}
function detailOf(note, gone, act) {
    const detail = text("div", "", "sheet-ruled-detail");
    const you = note.you;
    if (note.tag === "agent" || !you)
        detail.append(quote("Agent said · unverified", note.agent_quote ?? note.quote, "sheet-ruled-agent"));
    else {
        const block = text("p", "", "sheet-ruled-you");
        block.append(text("span", "You", "sheet-ruled-q-who"));
        if ("said" in you)
            block.append(text("span", `“${you.said}”`, "sheet-ruled-q-text"));
        else if ("sent_back" in you)
            block.append(text("span", `Sent back: “${you.sent_back}”`, "sheet-ruled-q-text"));
        else {
            const pick = text("span", "picked" in you ? `Picked ${you.picked}` : `Agreed (${you.agreed})`, "sheet-ruled-pick");
            if (you.raw)
                hint(pick, `Your reply: “${you.raw}”`);
            block.append(pick);
        }
        detail.append(block);
        if (note.agent_quote)
            detail.append(quote("Agent's reason", note.agent_quote, "sheet-ruled-agent"));
    }
    if (note.was)
        detail.append(text("p", `Replaced an earlier note: ${note.was}`, "sheet-ruled-was"));
    const actions = text("div", "", "sheet-ruled-actions");
    if (turns?.kept(note.session)) {
        const open = pressable(text("button", "Open turn", "btn quiet sheet-ruled-open"), null, () => turns?.open(note.session, note.turn));
        hint(open, "Open this turn in the session's Timeline");
        actions.append(open);
    }
    else
        actions.append(text("span", "(session no longer kept)", "sheet-ruled-gone"));
    const [word, command, words] = gone
        ? ["Restore", "ruled_out_restore", "Show this note again, on every part it is on"]
        : ["Dismiss", "ruled_out_dismiss", "Hide this note on every part it is on"];
    const button = pressable(text("button", word, "btn quiet sheet-ruled-dismiss"), null, () => act(command, note.id));
    hint(button, words);
    actions.append(button);
    detail.append(actions);
    return detail;
}
