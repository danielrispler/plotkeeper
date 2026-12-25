import "./transport.js";
import { dropUnreachable, notRecording, setSettingsErrors, showError, showServerError } from "./notice.js";
import { writerNotices } from "./writer-notice.js";
import { startWatching } from "./answer.js";
import { drawConnect } from "./connect.js";
import { forgetAsks } from "./ask.js";
import { forgetReplies } from "./session-panel.js";
import { recheckSeen } from "./seen.js";
import { diffRequest, newestDiff } from "./diff.js";
import { cut, element, failure, hint, invoke, listen, logUncaught, stopEvents, watchConnection } from "./dom.js";
import { dismiss, newestUnseen, nextNeedsYou, paletteEntries, run, stepLine, stepSession, titled, windowBinding } from "./keys.js";
import { hover, realClock } from "./hover.js";
import { arrange, listOverlaid } from "./layout.js";
import { currentMap, firstMapShows, fitMap, freeFacts, listRead, mapEscape, onDraw, onUnread, openMap, projectsChanged, reloadMap, shownAnswer, shownProject, startMap } from "./map.js";
import { startMapHistory } from "./map-history.js";
import { startMapSheet } from "./map-sheet.js";
import { startRuledOut } from "./map-ruled-out.js";
import { startMapTray } from "./map-tray.js";
import { startMapRuns } from "./map-runs.js";
import { startMicroWorld } from "./micro-world.js";
import { briefOpen } from "./map-brief-player.js";
import { openPreFlight, startPreFlight } from "./map-pre-flight.js";
import { startMapAgents } from "./map-agents.js";
import { refreshHereNow, startMapHere } from "./map-here.js";
import { startMapLegend } from "./map-legend.js";
import { drawSidebar, holdList, listedAway, listOrder, listUnread, showSessions, staleDots, startList } from "./list.js";
import { listSpace, secondLine, sessionName, sidebarSessions } from "./list-model.js";
import { deselect, openTurn, pressSession, select, sessionKept, show } from "./selection.js";
import { diffIn, historyIn, logIn, startPanes } from "./panes.js";
import { besideSheet, closePanel, panelShown, showHistory, showPanel, startPanel } from "./panel.js";
import { followProject, openPrPanel, prPanelIn } from "./pr-panel.js";
import { showPalette } from "./palette.js";
import { selectedProject } from "./projects.js";
import { narrowBelow, selectedView } from "./map-model.js";
import { answerKey } from "./questions.js";
import { answerPlace, drawPlanView, goTo, startPlanView } from "./plan-view.js";
import { wantRoundFull } from "./rounds.js";
import { startPlanLight } from "./map-plan-light.js";
import { reload } from "./settings.js";
import { setFocus, setMissed, setProjects, setSettings, studio } from "./state.js";
import { askAboutNewest, askHide, drawFeed, forgetStories, lastHeadline, showCards, showTurn, showView, startStory, turnHeadline } from "./story.js";
import { startRailBriefs } from "./rail-brief.js";
import { barKeyDown } from "./story-bar.js";
import { startWriters } from "./writers.js";
import { jumpToTerminal } from "./jump.js";
import { jumpToNeedsYou, showToast, showWhatsNewToast, watchToasts } from "./toast.js";
import { askOnce, notifyIfAway } from "./alerts.js";
import { finishedNote, showCopyToast, showNote, watchNotes } from "./notes.js";
import { startInstallHint, startLaunchQueue, startPortLine } from "./install-hint.js";
import { startWhatsNew } from "./whats-new.js";
import { explanationsApplied, startExplanations, toggleExplanations } from "./explanations.js";
let folded = false;
function layout() {
    const { mode, list } = arrange(window.innerWidth, { focus: studio.focus, folded });
    document.documentElement.style.setProperty("--list-column", `${list}px`);
    document.body.dataset.layout = mode;
    document.body.classList.toggle("narrow", window.innerWidth < narrowBelow);
    showToast();
}
logUncaught(window);
window.addEventListener("resize", layout);
const listHover = hover(realClock, (open) => document.body.classList.toggle("list-peek", open));
const syncHover = () => {
    const { classList } = document.body;
    if (classList.contains("list-peek") !== listHover.open)
        classList.contains("list-peek") ? listHover.toggle() : listHover.dismiss();
    recheckSeen();
};
new MutationObserver(syncHover).observe(document.body, { attributes: true, attributeFilter: ["class", "data-layout", "data-panel"] });
const held = (event) => event.buttons !== 0;
window.addEventListener("pointerdown", () => listHover.pressed(true), true);
for (const type of ["pointerup", "pointercancel"])
    window.addEventListener(type, () => listHover.pressed(false), true);
const list = document.querySelector(".list");
if (!list)
    throw new Error(".list is not on the page");
list.addEventListener("pointerenter", (event) => {
    listHover.pressed(held(event));
    listHover.enter("list");
    holdList(true);
});
const listsHint = (node) => {
    const open = node instanceof Element ? node.closest(".hint") : null;
    return open !== null && list.querySelector(`[interestfor="${CSS.escape(open.id)}"], [data-hint="${CSS.escape(open.id)}"]`) !== null;
};
const inList = (node) => (node instanceof Node && list.contains(node)) || listsHint(node);
list.addEventListener("pointerleave", (event) => {
    listHover.leave("list");
    if (!listsHint(event.relatedTarget))
        holdList(false);
});
element("hints").addEventListener("pointerout", (event) => {
    if (event.target instanceof Element && event.target.closest(".hint") && !inList(event.relatedTarget))
        holdList(false);
});
window.addEventListener("layout", layout);
layout();
const toggle = (name) => document.body.classList.toggle(name);
const inSidebar = () => listOrder();
const selectedId = () => studio.selection?.session.id ?? null;
const go = (id) => void (id && select(id));
function moveInList(by) {
    const rows = [...element("groups").querySelectorAll("button.row")].filter((row) => row.offsetParent !== null);
    const focused = rows.indexOf(document.activeElement);
    const current = focused === -1 ? rows.findIndex((row) => row.ariaPressed === "true") : focused;
    const at = stepLine(rows.map((row, i) => ({ classes: [...row.classList], current: i === current })), by);
    const next = at === null ? undefined : rows[at];
    next?.focus();
    next?.click();
}
const answerable = () => {
    const place = answerPlace();
    return (!place.hidden &&
        place.offsetParent !== null &&
        getComputedStyle(place).visibility === "visible" &&
        place.querySelector(".answer-buttons, .choices button") !== null);
};
function peelLayers() {
    if (!listOverlaid(document.body.classList, document.body.dataset.layout))
        return mapEscape();
    document.body.classList.remove("list-open", "list-peek");
}
const named = {
    "studio::ToggleList": () => {
        if (window.innerWidth < narrowBelow || studio.focus)
            return void toggle("list-open");
        folded = !folded;
        document.body.classList.remove("list-open", "list-peek");
        layout();
    },
    "studio::ToggleRail": () => {
        const id = selectedId();
        if (panelShown()?.kind === "story")
            showPanel(null, true);
        else if (id)
            showPanel({ kind: "story", session: id });
    },
    "studio::AskAbout": () => {
        const session = selectedId();
        if (!studio.selection?.session.turns.length || session === null)
            return;
        showPanel({ kind: "story", session });
        askAboutNewest();
    },
    "studio::Dismiss": () => void dismiss(document, peelLayers),
    "studio::ToggleFocus": () => {
        setFocus(!studio.focus);
        document.body.classList.remove("list-open", "list-peek");
        layout();
    },
    "studio::NextSession": () => go(stepSession(inSidebar(), selectedId(), 1)),
    "studio::PreviousSession": () => go(stepSession(inSidebar(), selectedId(), -1)),
    "studio::NextNeedsYou": () => void (jumpToNeedsYou() || go(nextNeedsYou(inSidebar(), selectedId()))),
    "studio::SelectNext": () => moveInList(1),
    "studio::SelectPrevious": () => moveInList(-1),
    "studio::Answer": (n) => answerKey(answerPlace(), Number(n)),
    "studio::OpenFullDiff": () => {
        const session = studio.selection?.session;
        const turn = session ? newestDiff(session.turns, session.capabilities) : null;
        if (session && turn !== null)
            diffRequest.open(session.id, turn);
    },
    "studio::JumpToUnseen": () => void go(newestUnseen(inSidebar())),
    "studio::JumpToTerminal": () => jumpToTerminal(),
    "studio::ShowMap": () => closePanel(),
    "studio::FitMap": () => fitMap(),
    "studio::PreFlight": () => openPreFlight(),
    "studio::ShowHistory": () => showHistory(),
    "studio::ShowSettings": () => void openSettings(),
    "studio::RefreshLanded": () => void invoke("refresh_landed_tasks").catch(failure("refresh_landed_tasks")),
    "studio::ToggleExplanations": () => toggleExplanations(),
    "studio::Palette": () => {
        updatePalette = showPalette(paletteEntries(studio.files.keymap, [...actions.keys()]), (binding) => run(actions, binding), !!currentMap());
    },
};
const actions = new Map(Object.entries(named));
let updatePalette;
onDraw(() => updatePalette?.(true));
onUnread(() => updatePalette?.(false));
for (const dialog of document.querySelectorAll("dialog")) {
    dialog.addEventListener("keydown", (event) => {
        if (event.key === "Escape")
            event.stopPropagation();
    });
}
window.addEventListener("keydown", (event) => {
    const target = event.target;
    const typing = document.querySelector("dialog:modal") !== null || target.isContentEditable || target.matches?.("input, textarea, select") === true;
    const inList = target.closest?.(".list") != null;
    const choosing = target.matches?.('input[type="radio"], input[type="checkbox"]') === true;
    if (!answerable() && barKeyDown(event, typing && !choosing))
        return void event.preventDefault();
    const action = windowBinding(studio.files.keymap, event, typing, inList, !typing && answerable());
    if (action === "studio::Dismiss") {
        if (dismiss(document, peelLayers) === "popover")
            event.preventDefault();
        return;
    }
    if (!run(actions, action))
        return;
    event.preventDefault();
});
let applied = false;
function applySettings(files) {
    if (applied && files.settings === studio.texts.settings && files.keymap === studio.texts.keymap)
        return;
    applied = true;
    setSettings(files, reload(studio.files, files));
    const { settings, errors } = studio.files;
    setSettingsErrors(errors);
    layout();
    const { model, effort, on_open: onOpen, writer } = settings.summaries;
    invoke("summary_settings", { model, effort, writer, onOpen }).catch(failure("summary_settings"));
    invoke("check_lists", { lists: settings.checks }).catch(failure("check_lists"));
    explanationsApplied();
    window.dispatchEvent(new Event("settings"));
}
listen("settings-files", applySettings);
element("rail-actions").addEventListener("click", () => element("rail-actions").hidePopover());
document.addEventListener("visibilitychange", recheckSeen);
window.addEventListener("focus", recheckSeen);
window.addEventListener("blur", recheckSeen);
window.addEventListener("focus", () => actions.get("studio::RefreshLanded")?.());
startMicroWorld();
startMapHistory({ openPrPanel });
startRuledOut({ kept: sessionKept, open: openTurn });
startMapSheet({ besideSheet, panelShown, headline: turnHeadline, show: showTurn, openPrPanel });
startMapTray();
startMapRuns();
startPanes(select);
startStory((id, agent) => void select(id, agent));
startPlanView({
    mapOf: (project) => {
        const view = currentMap();
        return view?.project === project ? view.doc : null;
    },
});
onDraw(() => drawPlanView(studio.selection));
startPlanLight({ briefOpen, goTo });
startList({
    pressSession,
    askHide,
    lastHeadline,
    forget: (sessions) => {
        forgetStories(sessions);
        const listed = new Set(sessions.map((session) => session.id));
        forgetAsks(listed);
        forgetReplies(listed);
    },
    drawn: () => {
        placeNotice();
        refreshHereNow();
    },
});
startRailBriefs();
startMap({ selectedProject, removeProject, shown: () => {
        drawSidebar();
        followProject(shownProject());
    }, select, history: showHistory });
startLaunchQueue();
startInstallHint();
startPortLine();
startPreFlight();
element("fit-map-button").addEventListener("click", () => fitMap());
const hintFit = () => hint(element("fit-map-button"), titled(studio.files.keymap, "Fit the whole map in view", "studio::FitMap"));
hintFit();
window.addEventListener("settings", hintFit);
startMapAgents({
    sessions: () => studio.listed,
    select: (id, agent) => void pressSession(id, agent),
    briefOpen,
    name: sessionName,
    line: (session) => secondLine(session, lastHeadline),
    placed: () => {
        drawFeed();
        drawSidebar();
    },
});
startMapHere({ facts: freeFacts, besideSheet });
startMapLegend({ live: currentMap, unread: () => freeFacts()?.unread ?? [] });
startPanel({ history: historyIn, diff: diffIn, log: logIn, pr: prPanelIn, deselect: () => void deselect() });
const openSettings = () => showPanel({ kind: "settings" });
hint(element("skip-link"), "Jump past the session list into the map");
hint(element("settings-button"), "Settings");
for (const [id, words] of [
    ["remove-project", "Take this project off the list; its sessions stay in History"],
    ["rail-more", "Rename, mark unseen or hide this session"],
    ["rename", "Give this session a name of your own"],
    ["mark-unseen", "Mark this session unseen, to come back to it"],
    ["hide", "Take this session off the list and out of History; its data stays"],
    ["keep-current-button", "Snippets for your agent instructions and CI that keep the map true"],
    ["pre-flight-button", "Before you start: the parts this work will likely cross"],
    ["rename-dialog-save", "Save this name (↩)"],
    ["rename-dialog-cancel", "Keep the old name (Esc)"],
    ["hide-dialog-hide", "Take it off the list and out of History"],
    ["hide-dialog-cancel", "Keep it (Esc)"],
    ["confirm-yes", "Go ahead; this cannot be undone"],
    ["confirm-dialog-cancel", "Keep it (Esc)"],
    ["map-connect-line", "What each connected agent needs before its sessions show"],
    ["connection-reload", "Load this tab again from the plotkeeper that runs now"],
])
    hint(element(id), words);
element("settings-button").addEventListener("click", () => (panelShown()?.kind === "settings" ? showPanel(null) : void openSettings()));
list.addEventListener("click", (event) => listSpace(event.target) && closePanel());
element("needs-you").addEventListener("click", () => {
    const first = sidebarSessions(studio.listed).find((session) => session.state === "needs_you");
    if (!first)
        return;
    wantRoundFull(first.id);
    void select(first.id);
});
const showProjects = (projects) => {
    setProjects(projects);
    staleDots();
    drawSidebar();
    projectsChanged();
    if (!studio.pending)
        showView(studio.selection);
};
function removeProject(path) {
    invoke("remove_project", { path }).then(showProjects).catch(failure("remove_project"));
}
listen("projects", showProjects);
element("remove-project").addEventListener("click", () => {
    const menu = element("project-actions");
    menu.hidePopover();
    if (menu.dataset.project)
        removeProject(menu.dataset.project);
});
const unseen = new Map();
const whenSeen = (draw, away) => (value) => {
    if (!document.hidden)
        return draw(value);
    unseen.set(draw, () => draw(value));
    away?.(value);
};
document.addEventListener("visibilitychange", () => {
    if (document.hidden)
        return;
    const draws = [...unseen.values()];
    unseen.clear();
    for (const draw of draws)
        draw();
});
const showList = (sessions) => {
    listUnread(null);
    showSessions(sessions);
    drawConnect({ sessions });
    showToast();
};
listen("sessions", whenSeen(showList, listedAway));
watchToasts(select);
watchNotes();
window.addEventListener("copy-for-agent", (event) => {
    const { outcome, prompt } = event.detail;
    showCopyToast(outcome, prompt);
});
let start;
invoke("about")
    .then((about) => {
    start = about.start;
    startWhatsNew(about.version, showWhatsNewToast);
})
    .catch(failure("about"));
listen("finished", (ids) => {
    const note = finishedNote(ids, studio.listed);
    if (note)
        showNote(note);
});
const showSelected = (selected) => {
    if (studio.pending)
        setMissed(true);
    else
        show(selected);
};
listen("selected", whenSeen(showSelected));
const showCardsOf = (cards) => {
    if (studio.pending)
        setMissed(true);
    else
        showCards(cards);
};
listen("cards", whenSeen(showCardsOf));
listen("notification", (alert) => notifyIfAway(alert, select));
window.addEventListener("pointerdown", () => void askOnce(), { once: true });
window.addEventListener("keydown", () => void askOnce(), { once: true });
listen("server-error", showServerError);
const writerNotice = writerNotices(openSettings);
const placeNotice = () => writerNotice.place(listOrder().length > 0, firstMapShows());
onDraw(placeNotice);
onUnread(placeNotice);
listen("writer-notice", writerNotice.report);
const checkWired = () => invoke("wired")
    .then((wired) => {
    const line = element("map-wiring");
    const message = notRecording(wired);
    line.hidden = !message;
    if (line.textContent !== message)
        line.textContent = message;
    drawConnect({ agents: message ? [] : wired.agents });
})
    .catch(failure("wired"));
window.addEventListener("focus", checkWired);
startWriters({
    summaries: () => studio.files.settings.summaries,
    openFilesIn: () => studio.files.settings.openFilesIn,
    answer: shownAnswer,
    onMap: (run) => {
        onDraw(run);
        onUnread(run);
    },
    reload: reloadMap,
    plan: () => studio.files.settings.plan,
    texts: () => studio.texts,
    saved: (settings) => applySettings({ settings, keymap: studio.texts.keymap }),
    gate: writerNotice.gate,
});
startExplanations((settings) => applySettings({ settings, keymap: studio.texts.keymap }));
startWatching(() => showView(studio.selection));
function readSessions() {
    return invoke("sessions")
        .then(showList)
        .catch((e) => {
        failure("sessions")(e);
        listUnread(() => void readSessions());
    });
}
function readData() {
    unseen.clear();
    invoke("settings_files").then(applySettings).catch(failure("settings_files"));
    invoke("projects").then(showProjects).catch(failure("projects"));
    const sessions = readSessions();
    const selected = invoke("selected").then((selected) => {
        showSelected(selected);
        return selected;
    });
    invoke("writer_notice")
        .then(writerNotice.report)
        .catch(failure("writer_notice"));
    void checkWired();
    invoke("cards").then(showCardsOf).catch(failure("cards"));
    return Promise.all([sessions, selected]).then(([, selected]) => selected);
}
invoke("store_notice")
    .then((notice) => notice && showError(notice))
    .catch(failure("store_notice"));
void readData()
    .then((selected) => {
    if (selected)
        openMap(selected.session.project);
    if (selected)
        showPanel(selectedView(selected.session.id, selected.session.project, selected.agent).panel);
})
    .catch(failure("selected"))
    .then(listRead);
const RETRYING = "Lost connection to plotkeeper — retrying";
const RESTARTED = "plotkeeper restarted — this tab is out of date";
const connection = cut(element("connection"));
const reloadButton = element("connection-reload");
reloadButton.addEventListener("click", () => location.reload());
let outOfDate = false;
function restarted() {
    outOfDate = true;
    stopEvents();
    cut(connection, RESTARTED);
    connection.classList.add("restarted");
    reloadButton.hidden = false;
}
watchConnection((state) => {
    if (outOfDate)
        return;
    dropUnreachable();
    cut(connection, state === "retrying" ? RETRYING : "");
    if (state === "closed")
        return restarted();
    if (state === "retrying")
        return;
    invoke("about")
        .then((about) => {
        if (outOfDate)
            return;
        start ??= about.start;
        if (about.start === start)
            void readData().catch(failure("selected"));
        else
            restarted();
    })
        .catch((why) => {
        if (!outOfDate)
            cut(connection, RETRYING);
        failure("about")(why);
    });
});
