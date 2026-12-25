import { logStop, markMap } from "./stop-rules.js";
import { age, closeButton, cut, element, failure, hint, invoke, keyed, messageOf, pageStore, patch, pressable, prose, statusLine, text, unseenWords } from "./dom.js";
import { currentMap, lawMark, nameIn, onBuildRead, onDraw, onWeek, onMapLanded, onPlateClick, onZoneClick, openZone, openZones, reloadMap, registerLayer, sheetLawRow, showsNow, syncSide } from "./map.js";
import { partLawDraft } from "./law-draft.js";
import { zoneSheetCard } from "./map-zone-sheet.js";
import { openUpdateEstimate } from "./map-update.js";
import { editable, partEditActions, setMapTier } from "./map-edits.js";
import { openDrawer } from "./map-drawer.js";
import { holdsFocus, keepFocusIn, overlayFocus } from "./overlay-focus.js";
import { drawStrip } from "./map-history.js";
import { overturnNote, ratifyActions } from "./map-ratify.js";
import { sheetLinkItem, sheetPending, statusWords } from "./ratify.js";
import { currentPlacement } from "./map-agents.js";
import { closeFreePart, freePart, hereSlot } from "./map-here.js";
import { sessionHere } from "./map-live.js";
import { studio } from "./state.js";
import { enterRefresher, refresherNode, staleWhy } from "./map-stale.js";
import { changesLine, fogActions, olderLine, unreadCommits } from "./map-catch-up.js";
import { fold, openAsKept, partDetails, partFolds } from "./map-sheet-folds.js";
import { fillRuled } from "./map-ruled-out.js";
import { drawWeekHead, unreadList, weekList } from "./map-week.js";
import { pathLink } from "./editor-link.js";
import { counted, ciDrawer, ciWord, effectiveTier, flagLine, foldOrder, own, proofDrawer, sheetCi, sheetGlances, sheetOf, talksTo } from "./map-model.js";
import { openCatchUpOf } from "./map-brief.js";
import { lawAction, lawActionNodes, patchActs } from "./patch-review.js";
import { explainedChoice, explainedLinks, explanationsOn, explainToggle, onExplanations, SHEET } from "./explanations.js";
let open = null;
let openedZone = null;
let openSentences = null;
const openLinks = new Set();
const offered = new Set();
let remembered = null;
let refreshing = null;
let lawDraft = null;
const pressingLaws = new Set();
function leaveLaws() {
    if (lawDraft?.busy())
        pressingLaws.add(lawDraft);
    lawDraft = null;
}
const lifted = (node) => new Promise((done) => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches)
        return done();
    node.addEventListener("animationend", () => done(), { once: true });
    setTimeout(done, 1500);
});
async function know(view, part) {
    await invoke("map_know", { project: view.project, part });
    logStop("know", view.project);
    const mist = view.slots.canvas.querySelector(`.plate[data-id="${CSS.escape(part)}"] .plate-fog`);
    if (mist) {
        mist.classList.add("lifting");
        await lifted(mist);
    }
    await reloadMap();
}
async function setTier(view, part, tier) {
    await setMapTier(view.project, part, tier);
    await reloadMap();
}
const [firstWidth, leastWidth, widthStep] = [360, 300, 16];
const kept = pageStore("map-sheet-width");
const keptWidth = () => Number(kept.get()) || firstWidth;
const showWidth = (px) => element("map-side").style.setProperty("--sheet-w", `${px}px`);
function resize(px) {
    const side = element("map-side");
    const most = Math.max(leastWidth, (side.parentElement?.clientWidth ?? 0) / 2);
    const width = px === null ? firstWidth : Math.round(Math.min(most, Math.max(leastWidth, px)));
    showWidth(width);
    if (px === null)
        kept.remove();
    else
        kept.set(String(width));
}
let resizeHandle = null;
function handle() {
    if (resizeHandle)
        return resizeHandle;
    const bar = pressable(text("button", "", "btn quiet sheet-resize"), null);
    bar.setAttribute("aria-label", "Resize the sheet: the left arrow widens it, the right arrow narrows it");
    hint(bar, "Drag to resize the sheet; double-click for its first width");
    const width = () => element("map-side").getBoundingClientRect().width;
    let from = { x: 0, width: 0 };
    bar.addEventListener("pointerdown", (event) => {
        if (event.button !== 0)
            return;
        from = { x: event.clientX, width: width() };
        bar.setPointerCapture(event.pointerId);
        bar.classList.add("dragging");
        document.body.classList.add("resizing");
    });
    bar.addEventListener("pointermove", (event) => {
        if (bar.hasPointerCapture(event.pointerId))
            resize(from.width + from.x - event.clientX);
    });
    bar.addEventListener("lostpointercapture", () => {
        bar.classList.remove("dragging");
        document.body.classList.remove("resizing");
    });
    bar.addEventListener("dblclick", () => resize(null));
    bar.addEventListener("keydown", (event) => {
        const step = { ArrowLeft: widthStep, ArrowRight: -widthStep }[event.key];
        if (step === undefined)
            return;
        event.preventDefault();
        event.stopPropagation();
        resize(width() + step);
    });
    resizeHandle = bar;
    return bar;
}
export function sheetPlate() {
    if (freePart() !== null)
        return freePart();
    const project = currentMap()?.project;
    if (open && open.project === project)
        return open.part;
    return openedZone && openedZone.project === project ? openedZone.zone : null;
}
export function closeSheet() {
    if (freePart() !== null)
        return closeFreePart();
    const view = currentMap();
    open = null;
    openedZone = null;
    refreshing = null;
    tierOpen = null;
    if (view)
        drawSheet(view);
    else
        overlayFocus("sheet", element("map-sheet"), null, undefined, false);
}
function drawSheet(view, take) {
    const slot = view.slots.sheet;
    view.slots.canvas.querySelectorAll(".plate.open, .zone-frame.open").forEach((node) => node.classList.remove("open"));
    const zone = openedZone && openedZone.project === view.project ? view.doc.zones.find((each) => each.id === openedZone?.zone) : undefined;
    if (zone) {
        leaveLaws();
        tierOpen = null;
        return drawZoneSheet(view, zone, take);
    }
    openedZone = null;
    openSentences = null;
    const asked = open && open.project === view.project ? open.part : null;
    const there = asked === null ? undefined : view.doc.parts.find((each) => each.id === asked);
    if (there && !view.scrub)
        remembered = there;
    const part = there ?? (view.scrub && open?.project === view.project && remembered?.id === open.part ? remembered : undefined);
    if (!part) {
        leaveLaws();
        open = null;
        tierOpen = null;
        slot.replaceChildren();
        overlayFocus("sheet", slot, null);
        return syncSide(view.slots);
    }
    view.slots.canvas.querySelector(`.plate[data-id="${CSS.escape(part.id)}"]`)?.classList.add("open");
    const focused = document.activeElement;
    const keepFocus = focused instanceof HTMLElement && focused.classList.contains("explain-toggle") && slot.contains(focused);
    const previous = slot.querySelector(".sheet");
    const samePart = previous?.dataset.part === part.id;
    const top = view.slots.side.scrollTop;
    const stripTop = samePart ? previous.querySelector(".hist")?.scrollTop : 0;
    const refocus = keepFocusIn("sheet", slot, `part ${part.id}`);
    const { card, extra, toggle } = sheetCard(view, part);
    const lawFocus = appendLawDraft(card, view, part, focused);
    showWidth(keptWidth());
    const bar = handle();
    if (bar.parentElement === slot)
        [...slot.children].forEach((child) => child !== bar && child.remove());
    else
        slot.replaceChildren(bar);
    slot.append(card);
    lawFocus?.focus({ preventScroll: true });
    if (keepFocus)
        toggle.focus();
    drawStrip(view, part.id, extra, stripTop);
    refocus();
    syncSide(view.slots);
    if (samePart)
        view.slots.side.scrollTop = top;
    overlayFocus("sheet", slot, `part ${part.id}`, undefined, take);
}
function appendLawDraft(card, view, part, focused) {
    if (!showsNow(view) || view.diff) {
        leaveLaws();
        return null;
    }
    if (lawDraft?.project !== view.project || lawDraft.part !== part.id) {
        leaveLaws();
        for (const draft of pressingLaws) {
            if (draft.project === view.project && draft.part === part.id)
                lawDraft = draft;
            if (draft === lawDraft || !draft.busy())
                pressingLaws.delete(draft);
        }
        lawDraft ??= partLawDraft(view.project, part.id);
        void lawDraft.refresh();
    }
    const targets = view.state.from === "checkout" || view.state.from === "default-branch"
        ? new Set([`part:${part.id}`, ...view.doc.links.filter((link) => link.from === part.id).map((link) => `link:${link.id}`)])
        : new Set();
    lawDraft.show(targets);
    const keep = focused instanceof HTMLElement && lawDraft.node.contains(focused) ? focused : null;
    card.append(lawDraft.node);
    return keep;
}
function drawZoneSheet(view, zone, take) {
    const slot = view.slots.sheet;
    view.slots.canvas.querySelector(`.plate[data-id="${CSS.escape(zone.id)}"], .zone-frame[data-id="${CSS.escape(zone.id)}"]`)?.classList.add("open");
    if (openSentences?.project !== view.project || openSentences.zone !== zone.id)
        openSentences = { project: view.project, zone: zone.id, keys: new Set() };
    const { keys } = openSentences;
    const refocus = keepFocusIn("sheet", slot, `zone ${zone.id}`);
    const card = zoneSheetCard(view, zone, { show: showPart, close: closeSheet, opened: keys, flipped: (key, open) => (open ? keys.add(key) : keys.delete(key)) });
    showWidth(keptWidth());
    const bar = handle();
    if (bar.parentElement === slot)
        [...slot.children].forEach((child) => child !== bar && child.remove());
    else
        slot.replaceChildren(bar);
    slot.append(card);
    refocus();
    syncSide(view.slots);
    overlayFocus("sheet", slot, `zone ${zone.id}`, undefined, take);
}
function showPart(part) {
    const view = currentMap();
    if (!view)
        return;
    const zone = view.zoneOf[part.id];
    if (zone && !openZones().has(zone))
        openZone(zone);
    const now = currentMap() ?? view;
    openedZone = null;
    refreshing = null;
    open = { project: now.project, part: part.id };
    deps?.besideSheet(part.id);
    markMap("interact", now.project);
    logStop("map-action", now.project);
    drawSheet(now);
}
export function sheetCard(view, part) {
    const tier = effectiveTier(part, view.state.user.tiers);
    const sheet = sheetOf(part, view.doc.laws, tier, view.scrub ? undefined : own(view.state.fog, part.id));
    const closer = closeButton("Close the sheet", closeSheet, "sheet-close");
    const explain = explanationsOn();
    const header = text("div", "", "sheet-header");
    const actions = text("div", "", "sheet-header-actions");
    const details = pressable(text("button", "Details", "btn quiet sheet-details"), null);
    const toggle = explainToggle(explain);
    hint(details, "Show or hide the tier, CI, edits and what changed", "start");
    actions.append(details, toggle, closer);
    header.append(text("h2", sheet.name, "sheet-name"), actions);
    const ci = view.scrub ? null : sheetCi(view.state.ci, part.id, sheet.laws.some((law) => law.backing === "check"));
    if (!tierShown(view, part.id))
        tierOpen = null;
    const { folds, empty, extra } = sheetFolds(view, part, sheet, explain);
    const { catchUp, source } = view.scrub ? {} : catchUpCard(view, part.id, sheet);
    const passing = view.state.ci?.status === "passed";
    const chip = ci ? ciChip(view, ci) : null;
    const warning = chip && !passing ? text("div", "", "sheet-status") : null;
    if (warning && chip)
        warning.append(chip);
    const content = text("div", "", "sheet-details-content");
    content.id = "part-sheet-details";
    content.append(...statusRow(view, part, sheet, passing ? chip : null, explain), ...(showsNow(view) && editable(view.state) ? [partEditActions(view.project, part, view.doc.parts, reloadMap)] : []), ...(source ? [source] : []));
    const description = sheet.purpose ? Object.assign(prose("p", sheet.purpose), { className: "sheet-purpose whole" })
        : text("p", sheet.caption, "sheet-caption");
    const card = text("div", "", "sheet");
    card.dataset.part = part.id;
    card.append(header, description, hereSlot(part.id), ...verificationNotes(view, part.id), ...driftedNotes(view, part.id), ...(catchUp ? [catchUp] : []), ...(warning ? [warning] : []), folds, content);
    bindDetails(details, content, empty);
    const overturned = overturnNote(view.project, (item) => item.kind === "law" ? sheet.laws.some((law) => law.id === item.id) : item.kind === "link" && view.doc.links.some((link) => link.id === item.id && (link.from === part.id || link.to === part.id)));
    if (overturned)
        card.append(overturned);
    return { card, extra, toggle };
}
function bindDetails(details, content, empty) {
    let expanded = partDetails.get();
    details.setAttribute("aria-controls", [content.id, ...empty.map(({ node }) => node.id)].join(" "));
    const showDetails = () => {
        details.setAttribute("aria-expanded", String(expanded));
        content.hidden = !expanded;
        for (const { node } of empty)
            node.hidden = !expanded && !node.open;
    };
    for (const { node, summary } of empty) {
        node.addEventListener("toggle", () => {
            if (!expanded && !node.open && document.activeElement === summary)
                details.focus({ preventScroll: true });
            node.hidden = !expanded && !node.open;
        });
    }
    showDetails();
    details.addEventListener("click", () => {
        const side = document.getElementById("map-side");
        const scroll = side?.scrollTop ?? 0;
        expanded = !expanded;
        partDetails.set(expanded);
        showDetails();
        details.focus({ preventScroll: true });
        if (side)
            side.scrollTop = scroll;
    });
}
function verificationNotes(view, part) {
    const reason = showsNow(view) ? own(view.state.not_verified, part) : undefined;
    if (reason === undefined)
        return [];
    const note = text("div", "", "sheet-verification");
    const words = text("p", "", "sheet-verification-reason");
    words.append(text("strong", "Not verified"), " · ", reason);
    const status = text("p", "", "sheet-verification-reason");
    status.setAttribute("role", "status");
    const keep = pressable(text("button", "Keep this text", "btn small"), null, async () => {
        if (keep.getAttribute("aria-disabled") === "true")
            return;
        keep.setAttribute("aria-disabled", "true");
        status.textContent = "Keeping…";
        try {
            await invoke("map_keep_text", { project: view.project, part });
            await reloadMap();
        }
        catch (why) {
            keep.removeAttribute("aria-disabled");
            status.textContent = `Could not keep this text. ${messageOf(why)}. Try again.`;
            failure("map_keep_text")(why);
        }
    });
    hint(keep, "Clear Not verified and leave this purpose as written", "start");
    const rewrite = pressable(text("button", "Rewrite with Update map", "btn small quiet sheet-rewrite"), null, () => openUpdateEstimate(view.project));
    rewrite.setAttribute("aria-controls", "map-update");
    hint(rewrite, "See the parts and estimated cost before starting Update map", "start");
    note.append(words, keep, rewrite, status);
    return [note];
}
function driftedNotes(view, part) {
    if (view.scrub || !view.state.drifted?.includes(part))
        return [];
    const note = Object.assign(text("p", "Drifted: its text may be out of date. Update map re-checks it.", "sheet-drifted"), { role: "note" });
    const flags = view.state.drift_flags?.filter((flag) => flag.part === part) ?? [];
    if (!flags.length)
        return [note];
    return [note, listOf("map-drift-flags", flags.map((flag) => text("li", flagLine(flag))))];
}
function sheetFolds(view, part, sheet, explain) {
    const unratified = view.scrub ? sheetPending([], part.id, []) : sheetPending(view.state.ratify ?? [], part.id, view.doc.links);
    const talks = talksRows(view, part.id, unratified, explain);
    const skippedTests = !view.scrub && view.state.skipped_test_parts?.includes(part.id);
    const talksBody = talks.length ? [listOf("sheet-links", talks)] : [];
    if (skippedTests)
        talksBody.push(statusLine("empty", "Imports in test files aren't shown."));
    else if (!talks.length)
        talksBody.push(statusLine("empty", "No link at this part"));
    const glances = sheetGlances(sheet, talks.length);
    const here = text("div", "", "sheet-here");
    const extra = text("div", "", "sheet-extra");
    const make = {
        week: () => fold(partFolds, "week", "", explain, [text("div", "", "week-commits")]),
        laws: () => fold(partFolds, "laws", glances.laws, explain, lawsBody(view, part.id, sheet, unratified)),
        talks: () => fold(partFolds, "talks", glances.talks, explain, talksBody),
        here: () => fold(partFolds, "here", "", explain, [here]),
        holds: () => fold(partFolds, "holds", glances.holds, explain, [heldList(view.project, sheet.holds)]),
        ruled: () => fold(partFolds, "ruled", "", explain, [text("div", "", "sheet-ruled")]),
        history: () => fold(partFolds, "history", "", explain, [extra]),
    };
    const drawn = new Map(foldOrder(sheet.holds.length > 0).map((key) => [key, make[key]()]));
    const week = drawn.get("week");
    if (week)
        fillWeek(week.node, view, part.id);
    const herefold = drawn.get("here");
    if (herefold)
        fillHere(herefold.node, part.id, !view.scrub, explain);
    const ruled = drawn.get("ruled");
    if (ruled) {
        ruled.node.hidden = true;
        fillRuled(ruled.node, view.project, part.id, part.name, !view.scrub);
    }
    const folds = text("div", "", "sheet-folds");
    folds.append(...[...drawn.values()].map((each) => each.node));
    const empty = [
        ...(sheet.laws.length ? [] : [drawn.get("laws")]),
        ...(talks.length || skippedTests ? [] : [drawn.get("talks")]),
    ].filter((each) => each !== undefined);
    for (const { node } of empty)
        node.id = `part-sheet-${node.dataset.fold}`;
    return { folds, empty, extra };
}
function listOf(className, rows, tag = "ul") {
    const list = text(tag, "", className);
    list.setAttribute("role", "list");
    list.append(...rows);
    return list;
}
let tierOpen = null;
const tierShown = (view, part) => tierOpen?.project === view.project && tierOpen.part === part;
function statusRow(view, part, sheet, chip, explain) {
    const row = text("div", "", "sheet-status");
    const label = sheet.tiers.find((each) => each.pressed)?.label ?? "";
    if (view.scrub) {
        row.append(text("span", label, "sheet-tier"));
        return [row];
    }
    const tier = pressable(text("button", label, "btn sheet-tier"), null);
    hint(tier, SHEET.tier);
    const panel = text("div", "", "sheet-tier-panel");
    panel.append(...tierChoice(view, part.id, sheet, explain));
    const show = (opened) => {
        tier.setAttribute("aria-expanded", String(opened));
        panel.hidden = !opened;
    };
    show(tierShown(view, part.id));
    tier.addEventListener("click", () => {
        tierOpen = tierShown(view, part.id) ? null : { project: view.project, part: part.id };
        show(tierShown(view, part.id));
    });
    row.append(tier, ...(chip ? [chip] : []));
    return [row, panel];
}
function ciChip(view, state) {
    const found = view.state.ci;
    const open = found && state.drill ? () => openDrawer(ciDrawer(found)) : null;
    if (state.broken) {
        const row = text("span", "", "sheet-ci-fail");
        row.setAttribute("role", "status");
        const log = pressable(text("button", "Log", "btn quiet sheet-ci-log"), null, open ?? undefined);
        hint(log, state.line);
        row.append(text("span", "✕ A law's test failed on main", "sheet-ci-words"), log);
        return row;
    }
    const words = found?.status === "passed" ? "✓ CI passing" : `CI ${ciWord(found)}`;
    if (!open)
        return hint(text("span", words, "sheet-ci-chip"), state.line);
    return hint(pressable(text("button", words, `btn sheet-ci-chip${found?.status === "passed" ? "" : " failed"}`), null, open), state.line);
}
function tierChoice(view, part, sheet, explain) {
    const tiers = text("div", "", "sheet-tiers");
    const meaning = (tier) => (view.state.personal && tier === "interface" ? SHEET.personalInterface : SHEET.tiers[tier]);
    let selected;
    for (const each of sheet.tiers) {
        const button = pressable(text("button", each.label, "btn"), each.pressed, () => setTier(view, part, each.tier).catch(failure("map_set_tier")));
        hint(button, meaning(each.tier));
        if (each.pressed)
            selected = button;
        tiers.append(button);
    }
    return explainedChoice(tiers, selected, meaning(sheet.tier), explain);
}
function lawsBody(view, part, sheet, unratified) {
    const ratified = () => void reloadMap().catch(failure("map_state"));
    const rows = sheet.laws.map((law) => {
        const row = sheetLawRow({ id: law.id, on: part, backing: law.backing, text: law.text }, `sheet-${part}-${law.id}`);
        const acts = text("span", "", "sheet-law-actions");
        row.append(text("span", law.label, "sheet-law-backing"), acts);
        if (law.backing === "check" && !view.scrub) {
            const proof = pressable(text("button", "See the proof", "btn quiet"), null);
            hint(proof, "Show the test that stands behind this law, read from the default branch");
            proof.addEventListener("click", () => {
                invoke("map_proof", { project: view.project, law: law.id })
                    .then((proofs) => openDrawer(proofDrawer(law.id, proofs)))
                    .catch(failure("map_proof"));
            });
            acts.append(proof);
        }
        if (law.backing === "trust" && !view.scrub)
            acts.append(...lawActionNodes(lawAction(law.id, view.state.law_patches), patchActs, "Back a law", view.state.law_estimate));
        const pr = unratified.laws.get(law.id);
        if (pr !== undefined) {
            row.classList.add("unratified");
            row.append(text("span", statusWords["not-yet"], "ratify-mark"), ratifyActions(view.project, { pr, kind: "law", id: law.id, text: law.text, change: "" }, ratified));
        }
        return row;
    });
    return rows.length ? [listOf("sheet-laws", rows)] : [statusLine("empty", "No laws on this part")];
}
function talksRows(view, part, unratified, explain) {
    const ratified = () => void reloadMap().catch(failure("map_state"));
    const nameOf = (id) => nameIn(view, id);
    const pending = new Map(unratified.links.map((link) => [link.id, sheetLinkItem(link, link.pr)]));
    const talks = talksTo(part, view.doc.links, nameOf);
    const rows = talks.map((talk) => {
        const row = text("li", "", "sheet-link");
        row.dataset.link = talk.link;
        const item = pending.get(talk.link);
        const line = text(talk.reason || item ? "summary" : "div", "", "sheet-link-line");
        const arrow = text("span", talk.out ? "→" : "←", "sheet-link-dir");
        arrow.setAttribute("role", "img");
        arrow.setAttribute("aria-label", talk.out ? "to" : "from");
        line.append(arrow, cut(text("span", talk.other, "sheet-link-text")));
        if (talk.kind)
            line.append(Object.assign(text("span", talk.kind, "sheet-link-kind"), { translate: false }));
        if (!talk.reason && !item) {
            row.append(line);
            return row;
        }
        const key = JSON.stringify([view.project, part, talk.link]);
        const disclosure = text("details", "", "sheet-link-disclosure");
        const body = text("div", "", "sheet-link-body");
        if (talk.reason)
            body.append(text("p", talk.reason, "sheet-link-reason"));
        if (item) {
            row.classList.add("unratified");
            const mark = text("span", "Not yet", "ratify-mark");
            mark.append(unseenWords(" ratified"));
            line.append(mark);
            body.append(ratifyActions(view.project, item, ratified));
        }
        hint(keyed(line, `sheet-link-${key}`), talk.reason ? "Read why this link exists" : "Review this map change");
        disclosure.append(line, body);
        openAsKept(disclosure, openLinks.has(key), (isOpen) => (isOpen ? openLinks.add(key) : openLinks.delete(key)));
        row.append(disclosure);
        return row;
    });
    return explainedLinks(rows, talks.map((talk) => ({ kind: talk.kind, unratified: pending.has(talk.link) })), explain);
}
function catchUpCard(view, part, sheet) {
    const shown = own(view.state.fog, part);
    if (!shown)
        return { catchUp: caughtUp(view, part, sheet) };
    const card = text("article", "", `catch-up-card ${shown}`);
    const entries = unreadCommits(view.state, part);
    const offer = own(view.state.catch_ups, part);
    const outline = offer?.kind === "catch-up" && offer.ready ? offer.outline : undefined;
    const law = outline?.steps.find((step) => step.k === "Must stay true");
    card.append(text("p", changesLine(Math.max(1, entries.length)), "catch-up-eyebrow"));
    const source = entries.length ? unreadList(view.project, entries, law?.law) : undefined;
    if (outline)
        card.append(text("h3", outline.title, "catch-up-title"), ...(law ? [lawRow(sheet, law)] : []));
    card.append(...catchUpActions(view, part, fogActions(shown, offer)));
    const older = offer?.kind === "catch-up" && !offer.ready ? offer.older : undefined;
    if (older)
        card.append(olderNodes(view, part, older));
    return { catchUp: card, source };
}
function lawRow(sheet, step) {
    const row = text("p", "", "catch-up-law");
    const on = step.law ? sheet.laws.find((each) => each.id === step.law) : undefined;
    row.append(text("span", "Must stay true", "catch-up-law-label"), " ");
    if (on && step.law)
        row.append(lawMark({ id: on.id, on: "", backing: on.backing, text: on.text }, `catch-up-${step.law}`), " ");
    row.append(text("span", step.h, "catch-up-law-text"));
    return row;
}
function caughtUp(view, part, sheet) {
    const card = text("article", "", "catch-up-card clear");
    const showing = () => refreshing === part;
    const refresher = showing() ? refresherNode(view, part, showing) : null;
    if (refresher) {
        card.append(refresher);
        return card;
    }
    const stale = staleWhy(view, part);
    const said = text("p", "", "catch-up-caught");
    said.append(text("span", "Caught up", "catch-up-word"), ...(stale ? [text("span", ` · ${stale.line}`, "sheet-stale")] : []));
    const enter = pressable(text("button", "Refresher", "btn quiet sheet-refresher"), null);
    hint(enter, "The flows through this part, hop by hop");
    enter.addEventListener("click", () => {
        refreshing = part;
        enterRefresher(view, part);
        const opened = refresherNode(view, part, showing);
        if (opened)
            card.replaceChildren(opened);
    });
    const row = text("div", "", "catch-up-row");
    row.append(said, enter);
    const tierLine = view.state.personal && sheet.tier === "interface" ? SHEET.personalInterface : sheet.fogLine;
    card.append(row, ...(sheet.tier !== "core" ? [text("p", tierLine, "catch-up-line")] : []));
    return card;
}
function catchUpActions(view, part, actions) {
    const buttons = [];
    if (actions.main) {
        const { open: opens, label, title } = actions.main;
        const main = pressable(text("button", label, "btn primary light sheet-catch-up"), null);
        hint(main, title);
        main.addEventListener("click", () => {
            if (opens.kind === "chapter")
                return deps?.openPrPanel(view.project, opens.pr, opens.chapter, unreadCommits(view.state, part)[0]?.commit);
            void openCatchUpOf(view.project, part);
        });
        buttons.push(main);
        const key = `${view.project}|${part}`;
        if (opens.kind === "catch-up" && !offered.has(key)) {
            offered.add(key);
            logStop("catch-up-offered", view.project);
        }
    }
    if (actions.second) {
        const clear = pressable(text("button", actions.second, "btn quiet sheet-know"), null);
        hint(clear, "Takes the mist off without reading what changed. Your code is untouched.");
        clear.addEventListener("click", () => {
            clear.disabled = true;
            know(view, part).catch(failure("map_know"));
        });
        buttons.push(clear);
    }
    const row = text("div", "", "catch-up-actions");
    row.append(...buttons);
    return [row, ...(actions.main?.note ? [text("p", actions.main.note, "sheet-catch-up-note")] : [])];
}
let olderLines = 0;
function olderNodes(view, part, older) {
    const box = text("div", "", "catch-up-older");
    const read = pressable(text("button", "Read the one you have", "btn quiet sheet-catch-up-older"), null);
    hint(read, "Play the catch-up written before the newest change; reading it to the end clears only what it covers");
    read.addEventListener("click", () => void openCatchUpOf(view.project, part, true));
    const line = text("p", olderLine(older, unreadCommits(view.state, part)), "catch-up-older-line");
    line.id = `catch-up-older-${++olderLines}`;
    read.setAttribute("aria-describedby", line.id);
    box.append(read, line);
    return box;
}
const hereEmpty = "No turn of this session changed this part in the last 7 days";
const hereOlder = "Turns older than 7 days aren't listed";
const day = 24 * 60 * 60 * 1000;
const hereAge = (from, now) => (now - from >= day ? `${Math.floor((now - from) / day)}d` : age(from, now));
let deps = null;
function storyBeside() {
    const shown = deps?.panelShown() ?? null;
    const selected = studio.selection;
    if (shown?.kind !== "story" || selected === null || selected.agent !== null || selected.session.id !== shown.session)
        return null;
    return selected.session;
}
function fillHere(fold, part, live, explain) {
    const box = fold.querySelector(".sheet-here");
    const value = fold.querySelector(".sheet-fold-value");
    if (!box || !value)
        return;
    const given = deps;
    const session = live && given ? storyBeside() : null;
    const now = Date.now();
    const found = session ? sessionHere(session, part, currentPlacement(), now) : null;
    const rows = (session && found ? found.rows : []).map(({ turn, index, number }) => ({
        index,
        number: String(number),
        headline: (session ? given?.headline(session, index) : null) ?? (turn.prompt.trim().split("\n")[0] || "No headline"),
        age: hereAge(turn.ended_at ?? turn.started_at, now),
    }));
    const drawn = JSON.stringify([session?.id ?? null, rows, found?.older, found?.pending, explain]);
    if (box.dataset.drawn === drawn)
        return;
    box.dataset.drawn = drawn;
    const focused = box.contains(document.activeElement) ? document.activeElement.dataset.turn : undefined;
    fold.hidden = found === null;
    if (found === null) {
        box.replaceChildren();
        return;
    }
    value.textContent = rows.length ? `${rows.length} ${rows.length === 1 ? "turn" : "turns"}` : found.pending ? "" : "None";
    const list = text("ul", "", "sheet-here-turns");
    list.setAttribute("role", "list");
    for (const row of rows) {
        const button = pressable(text("button", "", "sheet-here-turn"), null, () => deps?.show(row.index));
        button.dataset.turn = String(row.index);
        hint(button, "Show this turn in the story");
        button.append(text("span", row.number, "sheet-here-number"), cut(text("span", row.headline, "sheet-here-headline")), text("span", row.age, "sheet-here-age"));
        const item = text("li", "");
        item.append(button);
        list.append(item);
    }
    box.replaceChildren(...(rows.length ? [list] : found.pending ? [] : [statusLine("empty", hereEmpty)]), ...(found.older ? [text("p", hereOlder, "sheet-here-older")] : []));
    if (focused !== undefined)
        box.querySelector(`[data-turn="${focused}"]`)?.focus();
}
export function refreshHere() {
    const view = currentMap();
    const fold = view?.slots.sheet.querySelector(".sheet-fold-here");
    const part = fold?.closest(".sheet")?.dataset.part;
    if (view && fold && part)
        fillHere(fold, part, !view.scrub, explanationsOn());
}
export function heldList(project, holds) {
    const list = text("ul", "", "sheet-holds");
    list.setAttribute("role", "list");
    for (const item of holds) {
        const note = !item.files.length;
        const row = text("li", "", note ? "sheet-held sheet-held-note" : "sheet-held");
        const name = text("span", item.name, "sheet-held-name");
        if (note) {
            const head = text("span", "", "sheet-held-head");
            head.append(name, " ", text("span", "· note", "sheet-held-kind"));
            row.append(head);
        }
        else
            row.append(name);
        row.append(text("span", item.text, "sheet-held-text"));
        if (!note) {
            const files = text("span", "", "sheet-held-files");
            files.append(...item.files.map((file) => (file.endsWith("/") ? Object.assign(text("code", file), { translate: false }) : pathLink(project, file))));
            row.append(files);
        }
        list.append(row);
    }
    return list;
}
function fillWeek(node, view, part) {
    const activity = own(view.week?.parts, part);
    node.hidden = !activity?.commits.length;
    if (!activity?.commits.length)
        return;
    const value = node.querySelector(".sheet-fold-value");
    if (value)
        value.textContent = counted(activity.commits.length, "commit", "commits");
    const slot = node.querySelector(".week-commits");
    if (slot)
        patch(slot, [weekList(view.project, activity.commits)]);
}
export function startMapSheet(given) {
    deps = given;
    onPlateClick(({ view, part }) => {
        if (open?.part !== part.id)
            refreshing = null;
        openedZone = null;
        open = { project: view.project, part: part.id };
        given.besideSheet(part.id);
        markMap("interact", view.project);
        logStop("map-action", view.project);
        drawSheet(view);
    });
    onZoneClick(({ view, zone }) => {
        open = null;
        refreshing = null;
        openedZone = { project: view.project, zone: zone.id };
        given.besideSheet(zone.id);
        logStop("map-action", view.project);
        drawSheet(view);
    });
    onDraw((view) => drawSheet(view));
    onBuildRead((view, id, take) => {
        const zone = view.doc.zones.some((each) => each.id === id);
        open = zone ? null : { project: view.project, part: id };
        openedZone = zone ? { project: view.project, zone: id } : null;
        given.besideSheet(id);
        drawSheet(view, take);
    });
    onWeek((view) => {
        drawWeekHead(view.doc.parts, view.week, showsNow(view) ? view.state.next : null, (part) => `Open ${part.name}’s sheet`, showPart);
        const node = view.slots.sheet.querySelector(".sheet-fold-week");
        if (node && open)
            fillWeek(node, view, open.part);
    });
    onMapLanded((project) => {
        if (lawDraft?.project === project)
            void lawDraft.refresh();
    });
    onExplanations(() => {
        const view = currentMap();
        if (view && open)
            drawSheet(view);
    });
    registerLayer("sheet", {
        open: () => freePart() !== null || ((open !== null || openedZone !== null) && currentMap() !== null),
        close: closeSheet,
        holdsFocus: () => holdsFocus(element("map-sheet")),
    });
}
