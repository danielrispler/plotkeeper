import { cut, failure, hint, invoke, keyed, pageStore, pressable, text } from "./dom.js";
import { branchOf } from "./history.js";
import { studio } from "./state.js";
import { currentMap, mapShown, onDraw, onMapLanded, registerLayer, showsNow, syncSide } from "./map.js";
import { briefProblem, setRowNote } from "./map-brief.js";
import { counted } from "./map-model.js";
import { openPrPanel } from "./pr-panel.js";
import { saysWriting } from "./pr-panel-model.js";
import { introduce } from "./introduce.js";
import { watchSeen } from "./seen.js";
import { logStop } from "./stop-rules.js";
import { briefsWritten } from "./writers.js";
export const trayRows = (ready, consent, briefs = true) => ready.flatMap((pr) => {
    const title = pr.title || `PR #${pr.number}`;
    const brief = pr.brief;
    const row = (note) => [{ number: pr.number, title, note: `#${pr.number} · ${note}` }];
    if (brief?.quiet)
        return brief.chapters.length ? row("nothing to explain at the newest push") : [];
    if (!brief || brief.chapters.length === 0) {
        if (!briefs)
            return row("briefs need Claude");
        if (saysWriting(brief, consent))
            return brief?.asked ? row("writing the brief…") : [];
        if (brief?.failed)
            return row("the brief could not be written; open it to try again");
        return row(consent === "on" ? "the brief is written when you open it" : "not explained yet");
    }
    const total = brief.chapters.length;
    const read = brief.chapters_read?.length ?? 0;
    const progress = brief.read || read >= total ? "read" : read > 0 ? `${read} of ${total} chapters read` : brief.short ? "map changed" : "brief ready";
    const behind = consent === "on" ? "a newer push; rewritten when opened" : "explained at an older push";
    const state = saysWriting(brief, consent) ? "writing it again…" : brief.failed ? "it could not be rewritten; open it to try again" : brief.stale ? behind : (brief.note ?? progress);
    return row(state);
});
let asked = null;
const dismissed = new Set();
const dismissal = (project) => pageStore(`pr-to-try-dismissed:${project}`);
const isDismissed = (project) => dismissed.has(project) || dismissal(project).get() !== null;
function askOnce({ project, state }) {
    const key = JSON.stringify([project, state.history]);
    if (asked?.key === key || isDismissed(project))
        return;
    asked = { project, key, offer: asked?.project === project ? asked.offer : null, pending: false, again: false };
    void ask(asked);
}
async function ask(mine) {
    mine.again = mine.pending;
    if (mine.pending)
        return;
    mine.pending = true;
    let offer;
    do {
        mine.again = false;
        offer = await invoke("pr_to_try", { project: mine.project }).catch((e) => {
            failure("pr_to_try")(e);
            return mine.offer;
        });
    } while (mine.again && asked === mine);
    mine.pending = false;
    if (JSON.stringify(offer) === JSON.stringify(mine.offer))
        return;
    mine.offer = offer;
    const view = currentMap();
    if (view)
        paint(view, isOpen());
}
const offerKey = "pr-to-try";
function offerNodes(view, { number, title, landed, parts }, under) {
    const button = keyed(pressable(text("button", "", under ? "tray-merged small link" : "tray-row row"), null, () => openPrPanel(view.project, number, undefined, landed)), offerKey);
    if (under) {
        button.append(cut(text("span", `Or merged: #${number} ${title}`)));
        hint(button, `Open #${number}: ${title}`);
    }
    else {
        button.append(text("span", title, "tray-title"), text("span", "", "tray-note"));
        setRowNote(button, number, `#${number} · merged · changed ${counted(parts, "part", "parts")}`);
    }
    const dismiss = keyed(pressable(text("button", "×", "quiet small"), null, () => {
        dismissed.add(view.project);
        dismissal(view.project).set("1");
        paint(view, isOpen());
        focusPastOffer(view);
    }), `${offerKey}-dismiss`);
    dismiss.setAttribute("aria-label", "Dismiss the merged PR");
    hint(dismiss, "Offer no merged PR in this project again");
    const box = text("div", "", "tray-offer");
    box.append(button, dismiss);
    return under ? [box] : [text("h3", "Try it on a PR you may know", "side-title"), box];
}
const focusPastOffer = ({ slots }) => ([...slots.tray.querySelectorAll(".tray-row")].at(-1) ?? slots.canvas).focus({ preventScroll: true });
let watching = [];
const limit = 2;
function paint(view, expanded = false) {
    watching.forEach((stop) => stop());
    watching = [];
    const branches = new Set(studio.listed.filter((session) => session.project === view.project).map(branchOf));
    const local = (pr) => Number(!!pr.branch && branches.has(pr.branch));
    const ready = showsNow(view) ? [...(view.state.ready ?? [])] : [];
    ready.sort((a, b) => local(b) - local(a) || b.number - a.number);
    const rows = trayRows(ready, view.state.pr_consent, briefsWritten());
    const offer = showsNow(view) && asked?.project === view.project && !isDismissed(view.project) ? asked.offer : null;
    const { tray } = view.slots;
    const previous = tray.querySelector(".tray-list");
    const scroll = expanded ? previous?.scrollTop ?? 0 : 0;
    const focused = tray.contains(document.activeElement) ? document.activeElement : null;
    tray.replaceChildren();
    if (rows.length)
        tray.append(...rowNodes(view, ready, rows, expanded));
    if (offer)
        tray.append(...offerNodes(view, offer, rows.length > 0));
    const list = tray.querySelector(".tray-list");
    if (list && scroll)
        list.scrollTop = scroll;
    if (focused) {
        const { pr, key } = focused.dataset;
        const same = tray.querySelector(pr ? `[data-pr="${pr}"]` : key ? `[data-key="${key}"]` : ".tray-toggle");
        if (same)
            same.focus({ preventScroll: true });
        else if (key)
            focusPastOffer(view);
    }
    syncSide(view.slots);
}
function rowNodes(view, ready, rows, expanded) {
    const head = text("div", "", "tray-head");
    head.append(text("h3", "Ready for review", "side-title"));
    if (rows.length > limit) {
        const toggle = pressable(text("button", expanded ? "Show fewer" : `Show all (${rows.length})`, "tray-toggle"), null);
        toggle.setAttribute("aria-expanded", String(expanded));
        hint(toggle, expanded ? "Show only the first two PRs" : "Show every PR ready for review");
        toggle.addEventListener("click", () => {
            paint(view, !expanded);
            view.slots.tray.querySelector(".tray-toggle")?.focus();
        });
        head.append(toggle);
    }
    const list = text("div", "", "tray-list");
    const byNumber = new Map(ready.map((pr) => [pr.number, pr]));
    for (const row of expanded ? rows : rows.slice(0, limit)) {
        const item = pressable(text("button", "", "tray-row row"), null);
        item.dataset.pr = String(row.number);
        const pr = byNumber.get(row.number);
        const brief = pr?.brief;
        if (brief?.chapters.length && !brief.stale && !brief.writing && !brief.failed && !brief.read && !brief.chapters_read?.length)
            introduce("story");
        const problem = pr ? briefProblem(pr) : null;
        item.append(text("span", row.title, "tray-title"), text("span", "", "tray-note"));
        setRowNote(item, row.number, problem ?? row.note);
        item.addEventListener("click", () => openPrPanel(view.project, row.number));
        watching.push(watchSeen(item, { active: mapShown, onSeen: () => logStop("brief-offered", view.project, row.number) }));
        list.append(item);
    }
    return [head, list];
}
const toggleNow = () => currentMap()?.slots.tray.querySelector(".tray-toggle");
const isOpen = () => toggleNow()?.getAttribute("aria-expanded") === "true";
export function startMapTray() {
    onDraw((view) => {
        paint(view, isOpen());
        if (showsNow(view))
            askOnce(view);
    });
    onMapLanded((project) => {
        if (asked?.project === project && (asked.offer || asked.pending) && !isDismissed(project))
            void ask(asked);
    });
    registerLayer("tray", {
        open: isOpen,
        close: () => toggleNow()?.click(),
        holdsFocus: () => currentMap()?.slots.tray.contains(document.activeElement) ?? false,
    });
}
