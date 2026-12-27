// The page (spec #380, ticket #386): Treatment C's frame, a top bar over a project's map, the page's base, with the session list on the
// right. Everything read beside the map opens in the left panel over it (`panel.ts`): a session's story (`story.ts` with `questions.ts` and
// `cards.ts`), History, a turn's diff, a worker's log (`panes.ts`) and Settings. The core decides what the page shows; this file wires the
// server's events to the regions and lays the list out by the width rule in `layout.ts`.

import "./transport.js";
import { dropUnreachable, notRecording, setSettingsErrors, showError, showServerError } from "./notice.js";
import { writerNotices } from "./writer-notice.js";
import { savedDiffs } from "./saved-diffs.js";
import { startWatching } from "./answer.js";
import { otherAgent, drawConnect } from "./connect.js";
import { forgetAsks } from "./ask.js";
import { forgetReplies } from "./session-panel.js";
import { recheckSeen } from "./seen.js";
import { diffRequest, newestDiff } from "./diff.js";
import { cut, element, failure, hint, invoke, listen, logUncaught, stopEvents, watchConnection } from "./dom.js";
import { type Actions, dismiss, newestUnseen, nextNeedsYou, paletteEntries, run, stepLine, stepSession, titled, windowBinding } from "./keys.js";
import { hover, realClock } from "./hover.js";
import { arrange, listOverlaid, type LayoutMode } from "./layout.js";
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
import { drawSidebar, holdList, listedAway, listOrder, listUnread, sessionsRead, showSessions, staleDots, startList } from "./list.js";
import { listSpace, secondLine, sessionName, sidebarSessions } from "./list-model.js";
import { deselect, openTurn, pressSession, select, sessionKept, show } from "./selection.js";
import { diffIn, logIn, startPanes } from "./panes.js";
import { YES as DELETE_YES, readDeletions } from "./erase.js";
import { drawHistory, historyChanged, readHistory } from "./history.js";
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
import { claudeFound, startWriters } from "./writers.js";
import { onBriefWriters, startBriefWriter } from "./brief-writer.js";
import { jumpToTerminal } from "./jump.js";
import { jumpToNeedsYou, showToast, showWhatsNewToast, watchToasts } from "./toast.js";
import { askOnce, notifyIfAway, type Alert } from "./alerts.js";
import { type Copied, finishedNote, showCopyToast, showNote, watchNotes } from "./notes.js";
import { startInstallHint, startLaunchQueue, startPortLine } from "./install-hint.js";
import { startWhatsNew } from "./whats-new.js";
import type { HistoryCounts, SavedProject, Selection, Session, SessionCards, SettingsFiles } from "./types.js";
import { explanationsApplied, startExplanations, toggleExplanations } from "./explanations.js";

// The list's width by the window's (`layout.ts`): in full from 1007 px, else its strip; focus mode folds it, and Toggle list in a wide
// window folds it to its strip (`folded`, page state like focus mode). The body is `narrow` below 1007 px in every mode, for what the map
// hides there.
let folded = false;
function layout() {
  const { mode, list } = arrange(window.innerWidth, { focus: studio.focus, folded });
  // The list's column; `--list` stays the full list's width, which the list open over the map from its strip takes.
  document.documentElement.style.setProperty("--list-column", `${list}px`);
  document.body.dataset.layout = mode;
  document.body.classList.toggle("narrow", window.innerWidth < narrowBelow);
  showToast();
}
logUncaught(window);
window.addEventListener("resize", layout);
// The list's strip opens over the map on a rest of the pointer (hover.ts); a click, `[` and Esc keep working. They change the body's classes,
// which the observer below hands to the machine.
const listHover = hover(realClock, (open) => document.body.classList.toggle("list-peek", open));
const syncHover = () => {
  const { classList } = document.body;
  if (classList.contains("list-peek") !== listHover.open) classList.contains("list-peek") ? listHover.toggle() : listHover.dismiss();
  recheckSeen();
};
new MutationObserver(syncHover).observe(document.body, { attributes: true, attributeFilter: ["class", "data-layout", "data-panel"] });
// A mouse button held down never opens an overlay, so a drag across the edge or a text selection leaves them be.
const held = (event: PointerEvent) => event.buttons !== 0;
window.addEventListener("pointerdown", () => listHover.pressed(true), true);
for (const type of ["pointerup", "pointercancel"]) window.addEventListener(type, () => listHover.pressed(false), true);
const list = document.querySelector<HTMLElement>(".list");
if (!list) throw new Error(".list is not on the page");
// The list holds its order while the pointer is in it, the strip and the list open over the map included, as they are inside `.list`
// (spec #659, `holdList` in `list.ts`). Its redraws patch its children, so the `.list` under the pointer stays and fires no leave.
list.addEventListener("pointerenter", (event) => {
  listHover.pressed(held(event as PointerEvent));
  listHover.enter("list");
  holdList(true);
});
// A hint opens in `#hints`, outside `.list`, and a project dot's over the list's rows: the pointer on the hint of something in the list is
// still in it, and the hold ends when it leaves a hint for somewhere else, also one whose row went while the pointer rested on it. A hint is
// reached while held only from the list, so leaving any hint is that.
const listsHint = (node: EventTarget | null) => {
  const open = node instanceof Element ? node.closest(".hint") : null;
  return open !== null && list.querySelector(`[interestfor="${CSS.escape(open.id)}"], [data-hint="${CSS.escape(open.id)}"]`) !== null;
};
const inList = (node: EventTarget | null) => (node instanceof Node && list.contains(node)) || listsHint(node);
list.addEventListener("pointerleave", (event) => {
  listHover.leave("list");
  if (!listsHint(event.relatedTarget)) holdList(false);
});
element("hints").addEventListener("pointerout", (event) => {
  if (event.target instanceof Element && event.target.closest(".hint") && !inList(event.relatedTarget)) holdList(false);
});
// Leaving focus mode from the toast.
window.addEventListener("layout", layout);
layout();

// The page's shortcuts, from `keymap.json` (danielrispler/Falinks#524). By default `[` toggles the list (`studio::ToggleList`), Esc closes it and
// peels the map's layers, ⌘⇧↩ toggles focus mode. A needs-you only toasts (danielrispler/Falinks#573).
const toggle = (name: string) => document.body.classList.toggle(name);
// The keyboard spine (danielrispler/Falinks#575): ⌘] and ⌘[ step through the sessions, ⌘J goes to the next needs-you, else the next unseen, ↑
// and ↓ move in the list, 1–4 answer the docked card and ⌘⇧P opens the palette of every action here. The steps follow the list's order on
// screen, held while the pointer is in it (spec #659); ↑ and ↓ read its rows.
const inSidebar = () => listOrder();
const selectedId = () => studio.selection?.session.id ?? null;
const go = (id: string | null) => void (id && select(id));

// Focuses and selects the visible row `by` from the focused one, else from the selected one.
function moveInList(by: 1 | -1) {
  const rows = [...element("groups").querySelectorAll<HTMLButtonElement>("button.row")].filter((row) => row.offsetParent !== null);
  const focused = rows.indexOf(document.activeElement as HTMLButtonElement);
  const current = focused === -1 ? rows.findIndex((row) => row.ariaPressed === "true") : focused;
  const at = stepLine(rows.map((row, i) => ({ classes: [...row.classList], current: i === current })), by);
  const next = at === null ? undefined : rows[at];
  next?.focus();
  next?.click(); // a click without a pointer selects (`list.ts`)
}

// The open request the keys answer, if any, on screen: the plan view's bar while it shows, else the docked card (`answerPlace`). Only then
// are its answers drawn (a question's choices, a plan's or a permission's buttons), and focus mode (`visibility`) or a closed overlay
// (`display`) hides the rail.
const answerable = () => {
  const place = answerPlace();
  return (
    !place.hidden &&
    place.offsetParent !== null &&
    getComputedStyle(place).visibility === "visible" &&
    place.querySelector(".answer-buttons, .choices button") !== null
  );
};

// Dismiss with no hint or menu open (`dismiss`, spec #1035): Esc peels the map's layers (`map.ts`) and on the bare map does nothing (#386),
// the list open over it closing first. The palette and a modal dialog close on Esc themselves (#458).
function peelLayers() {
  // The list is overlaid only where it is drawn over the map; the full layout's column has nothing to close (#1047).
  if (!listOverlaid(document.body.classList, document.body.dataset.layout as LayoutMode)) return mapEscape();
  document.body.classList.remove("list-open", "list-peek");
}

const named: Record<string, (arg?: string) => void> = {
  // Wide, the full list and its strip swap, and the overlay's classes go, so the full list never stays fixed over the map (spec #658);
  // the strip then opens over the map as at narrow widths. Narrow, or in focus mode, the list opens over the map or closes.
  "studio::ToggleList": () => {
    if (window.innerWidth < narrowBelow || studio.focus) return void toggle("list-open");
    folded = !folded;
    document.body.classList.remove("list-open", "list-peek");
    layout();
  },
  // The selected session's story, which lives in the left panel over the map (#386): shown, or closed back to the bare map with the
  // session still selected, so Toggle rail (`]`) opens it again.
  "studio::ToggleRail": () => {
    const id = selectedId();
    if (panelShown()?.kind === "story") showPanel(null, true);
    else if (id) showPanel({ kind: "story", session: id });
  },
  // Ask (danielrispler/plotkeeper#125) on the selected session's newest turn: its Headline's box, in the rail, opened.
  "studio::AskAbout": () => {
    const session = selectedId();
    if (!studio.selection?.session.turns.length || session === null) return;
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
  // The toast's session first, which also leaves focus mode (danielrispler/Falinks#573).
  "studio::NextNeedsYou": () => void (jumpToNeedsYou() || go(nextNeedsYou(inSidebar(), selectedId()))),
  "studio::SelectNext": () => moveInList(1),
  "studio::SelectPrevious": () => moveInList(-1),
  "studio::Answer": (n) => answerKey(answerPlace(), Number(n)),
  // The selected session's newest turn's whole diff (danielrispler/plotkeeper#131); none for an agent without trees.
  "studio::OpenFullDiff": () => {
    const session = studio.selection?.session;
    const turn = session ? newestDiff(session.turns, session.capabilities) : null;
    if (session && turn !== null) diffRequest.open(session.id, turn);
  },
  "studio::JumpToUnseen": () => void go(newestUnseen(inSidebar())),
  // The selected session's terminal (spec #873), as its header's "Open in <app>"; nothing where the header has none.
  "studio::JumpToTerminal": () => jumpToTerminal(),
  // Back to the map (#386): the left panel closes. A keymap's `studio::GoHome` is read as this (`settings.ts`).
  "studio::ShowMap": () => closePanel(),
  // The whole map in view (#383).
  "studio::FitMap": () => fitMap(),
  // Pre-flight (#394): the parts a piece of work will likely cross, framed on the map; again, it closes.
  "studio::PreFlight": () => openPreFlight(),
  // History (#94), in the left panel over the map (#385): the ended and cleared sessions, searchable.
  "studio::ShowHistory": () => showHistory(),
  // Settings (#385), in the left panel over the map; the gear in the top bar toggles it.
  "studio::ShowSettings": () => void openSettings(),
  // Asks GitHub again which tasks have landed (#53); it is otherwise asked at a turn's end and at the page's focus.
  "studio::RefreshLanded": () => void invoke("refresh_landed_tasks").catch(failure("refresh_landed_tasks")),
  // The page's explanations on or off (#522), as the `?` beside an explained panel's × does.
  "studio::ToggleExplanations": () => toggleExplanations(),
  "studio::Palette": () => {
    updatePalette = showPalette(paletteEntries(studio.files.keymap, [...actions.keys()]), (binding) => run(actions, binding), !!currentMap());
  },
};
// Looked up by the name `keymap.json` gives, so a Map (`keys.ts`, `Actions`).
const actions: Actions = new Map(Object.entries(named));
let updatePalette: ReturnType<typeof showPalette>;
onDraw(() => updatePalette?.(true));
onUnread(() => updatePalette?.(false));
// Esc in a modal dialog (rename, hide, confirm) is the dialog's, as the palette's is (#458): it closes the dialog, and the window's Esc,
// which peels the map's layers, does not see it (#452's outside review).
for (const dialog of document.querySelectorAll("dialog")) {
  dialog.addEventListener("keydown", (event) => {
    if (event.key === "Escape") event.stopPropagation();
  });
}
window.addEventListener("keydown", (event) => {
  const target = event.target as HTMLElement;
  // A modal dialog open (rename, hide, confirm) holds the keys without Cmd as a text field does, so none acts on the page under it.
  const typing = document.querySelector("dialog:modal") !== null || target.isContentEditable || target.matches?.("input, textarea, select") === true;
  const inList = target.closest?.(".list") != null;
  // The end-of-story bar on screen takes its digits and its skip key (#393), after a docked card's answer keys. A picked
  // explain-back mark (a radio) takes no letters, so S still skips the bar from it (#443 review).
  const choosing = target.matches?.('input[type="radio"], input[type="checkbox"]') === true;
  if (!answerable() && barKeyDown(event, typing && !choosing)) return void event.preventDefault();
  const action = windowBinding(studio.files.keymap, event, typing, inList, !typing && answerable());
  // A popover Dismiss hid takes the key whole: the browser's own Esc then closes nothing under it.
  if (action === "studio::Dismiss") {
    if (dismiss(document, peelLayers) === "popover") event.preventDefault();
    return;
  }
  if (!run(actions, action)) return;
  event.preventDefault();
});

// `settings.json` and `keymap.json`, at start and each time one is saved. A file that does not parse
// is reported in the settings toast and the last good one stays in effect.
let applied = false;
function applySettings(files: SettingsFiles) {
  // A write's returned text and then the watcher's report of the same file are one change: the second does nothing.
  if (applied && files.settings === studio.texts.settings && files.keymap === studio.texts.keymap) return;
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
listen<SettingsFiles>("settings-files", applySettings);
// The rail's "⋯" menu (danielrispler/Falinks#574) closes once an action in it is chosen.
element("rail-actions").addEventListener("click", () => element("rail-actions").hidePopover());

document.addEventListener("visibilitychange", recheckSeen);
window.addEventListener("focus", recheckSeen);
window.addEventListener("blur", recheckSeen);
window.addEventListener("focus", () => actions.get("studio::RefreshLanded")?.());

// The Map view's overlays hook into its draws and Esc's layers, in the order their imports gave them.
startMicroWorld();
startMapHistory({ openPrPanel });
startRuledOut({ kept: sessionKept, open: openTurn });
startMapSheet({ besideSheet, panelShown, headline: turnHeadline, show: showTurn, openPrPanel });
startMapTray();
startMapRuns();
startPanes(select);
startStory((id, agent) => void select(id, agent));
// The plan view (#899) reads the shown map's parts and laws, for the session's project only.
startPlanView({
  mapOf: (project) => {
    const view = currentMap();
    return view?.project === project ? view.doc : null;
  },
});
// A map that loaded after the plan view drew names its parts and laws: the view draws again, only when they changed.
onDraw(() => drawPlanView(studio.selection));
// The plan's light on the map (#900): its step's parts, a press on one going to a step, aside while a PR brief plays.
startPlanLight({ briefOpen, goTo });
startList({
  pressSession,
  askHide,
  lastHeadline,
  forget: (sessions) => {
    forgetStories(sessions);
    const held = new Set(sessions.map((session) => session.id));
    forgetAsks(held);
    forgetReplies(held);
  },
  drawn: () => {
    placeNotice();
    // A rename changes no agent's place, so `onAgents` does not tell of it.
    refreshHereNow();
  },
});
startRailBriefs();
// A project switch closes a PR panel of the project left (#961).
startMap({ selectedProject, removeProject, shown: () => {
    drawSidebar();
    followProject(shownProject());
  }, select, history: showHistory });
// The installed app window (#885): a link Chrome sends to the open window applies like one opened in the page, so it starts after the map's address handling.
startLaunchQueue();
startInstallHint();
startPortLine();
startPreFlight();
// The map head's Fit (#669) runs `studio::FitMap`; its hint names the keys the keymap binds that to now.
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
// Who is on a part (#1564), after the agents it reads.
startMapHere({ facts: freeFacts, besideSheet });
startMapLegend({ live: currentMap, unread: () => freeFacts()?.unread ?? [], agent: () => (claudeFound() ? "claude" : (otherAgent() ?? "generic")) });
// The left panel over the map (#385): History, a turn's diff and a worker's log; closing a story or a log selects none and leaves the bare map.
startPanel({ history: drawHistory, diff: diffIn, log: logIn, pr: prPanelIn, deselect: () => void deselect() });
const openSettings = () => showPanel({ kind: "settings" });
hint(element("skip-link"), "Jump past the session list into the map");
hint(element("settings-button"), "Settings");
// The buttons the page's HTML holds, with the words their titles had.
for (const [id, words] of [
  ["remove-project", "Take this project off the list; its sessions stay in History"],
  ["rail-more", "Rename, mark unseen or hide this session"],
  ["rename", "Give this session a name of your own"],
  ["mark-unseen", "Mark this session unseen, to come back to it"],
  ["hide", "Take this session off the list and out of History, into Hidden; its data stays"],
  ["pre-flight-button", "Before you start: the parts this work will likely cross"],
  ["rename-dialog-save", "Save this name (↩)"],
  ["rename-dialog-cancel", "Keep the old name (Esc)"],
  ["hide-dialog-hide", "Take it off the list and out of History, into Hidden"],
  ["hide-dialog-cancel", "Keep it (Esc)"],
  ["delete-dialog-delete", DELETE_YES],
  ["delete-dialog-cancel", "Keep it (Esc)"],
  ["confirm-yes", "Go ahead; this cannot be undone"],
  ["confirm-dialog-cancel", "Keep it (Esc)"],
  ["share-write", "Write into your checkout, uncommitted"],
  ["share-pr", "Open a draft PR on a new branch, leaving your checkout as it is"],
  ["share-cancel", "Close without writing (Esc)"],
  ["map-connect-line", "What each connected agent needs before its sessions show"],
  ["connection-reload", "Load this tab again from the plotkeeper that runs now"],
] as const)
  hint(element(id), words);
element("settings-button").addEventListener("click", () => (panelShown()?.kind === "settings" ? showPanel(null) : void openSettings()));
// A click on the session list's empty space goes back to the bare map, as `studio::ShowMap` does.
list.addEventListener("click", (event) => listSpace(event.target as HTMLElement) && closePanel());
// The needs-you chip (danielrispler/Falinks#572) selects the first session that needs Daniel, and opens its round full size when it waits
// on one (spec #998, ticket #1005).
element("needs-you").addEventListener("click", () => {
  const first = sidebarSessions(studio.listed).find((session) => session.state === "needs_you");
  if (!first) return;
  wantRoundFull(first.id);
  void select(first.id);
});

// The saved project list (#381): the list's headers and the map follow it; its first arrival opens the last viewed project's map (#386).
const showProjects = (projects: SavedProject[]) => {
  setProjects(projects);
  staleDots();
  drawSidebar();
  projectsChanged();
  // A turn file's Open in editor shows only for a saved project.
  if (!studio.pending) showView(studio.selection);
};
function removeProject(path: string) {
  invoke("remove_project", { path }).then(showProjects).catch(failure("remove_project"));
}
listen<SavedProject[]>("projects", showProjects);
element("remove-project").addEventListener("click", () => {
  const menu = element("project-actions");
  menu.hidePopover();
  if (menu.dataset.project) removeProject(menu.dataset.project);
});

// A tab nobody sees draws nothing (#1565): of each event `whenSeen` draws, whole in itself, it keeps the last and draws it as the tab shows
// again. `away` is what happens meanwhile.
const unseen = new Map<unknown, () => void>();
const whenSeen = <T>(draw: (value: T) => void, away?: (value: T) => void) => (value: T) => {
  if (!document.hidden) return draw(value);
  unseen.set(draw, () => draw(value));
  away?.(value);
};
document.addEventListener("visibilitychange", () => {
  if (document.hidden) return;
  const draws = [...unseen.values()];
  unseen.clear();
  for (const draw of draws) draw();
});

const showList = (sessions: Session[]) => {
  listUnread(null);
  showSessions(sessions);
  drawConnect({ sessions });
  showToast();
};
listen<Session[]>("sessions", whenSeen(showList, listedAway));
// The server also sends it when an unfinished deletion changes, so the notice follows (#1542).
const showHistoryCounts = (counts: HistoryCounts) => {
  historyChanged(counts);
  readDeletions();
};
listen<HistoryCounts>("history", whenSeen(showHistoryCounts));
// The toasts' presses keep the keyboard's focus, and a modal dialog holds them back (#457).
watchToasts(select);
// A turn that ended off screen in the focused window (the server's notices): the note toast names it.
watchNotes();
// Copy for the agent (#493): the copy icons (`copy-button.ts`), in the brief and on "No map yet" (#669), say what they copied, and the copy
// toast shows it.
window.addEventListener("copy-for-agent", (event) => {
  const { outcome, prompt } = (event as CustomEvent<Copied>).detail;
  showCopyToast(outcome, prompt);
});
// After an update to a new version, once (#527): "Updated to X.Y.Z" and a link to its GitHub Release. The start's id is kept, for the
// stream's reopen to tell a restart from a drop (#909).
let start: number | undefined;
invoke("about")
  .then((about) => {
    start = about.start;
    startWhatsNew(about.version, showWhatsNewToast);
  })
  .catch(failure("about"));
listen<string[]>("finished", (ids) => {
  const note = finishedNote(ids, studio.listed);
  if (note) showNote(note);
});
// While a press waits for its reply, the reply draws the rail once, with its cards; an event between
// would draw it with the last session's cards for a frame (danielrispler/Falinks#570).
// The press's settling fetches what it held back.
const showSelected = (selected: Selection | null) => {
  if (studio.pending) setMissed(true);
  else show(selected);
};
listen<Selection | null>("selected", whenSeen(showSelected));
const showCardsOf = (cards: SessionCards) => {
  if (studio.pending) setMissed(true);
  else showCards(cards);
};
listen<SessionCards>("cards", whenSeen(showCardsOf));
// A notice the server found due while no tab was focused (#331): the browser notification. The permission is asked once, on the first press.
listen<Alert>("notification", (alert) => notifyIfAway(alert, select));
window.addEventListener("pointerdown", () => void askOnce(), { once: true });
window.addEventListener("keydown", () => void askOnce(), { once: true });
// The server marks failed saves. The toast keeps the original diagnostic under Details.
listen<{ message: string; save: boolean }>("server-error", showServerError);
// No card writer can run, or one can again (danielrispler/plotkeeper#51).
const writerNotice = writerNotices(openSettings);
// The saved diffs' question and its button in Settings, for the project on screen. Made after the writer's notice, under which it stacks.
const diffs = savedDiffs(shownAnswer);
// The gate follows the session list and the map's screens (spec #1499); the question waits for the sessions' read and the first map's screen.
const placeNotice = () => {
  const firstMap = firstMapShows();
  writerNotice.place(listOrder().length > 0, firstMap);
  diffs.place(sessionsRead() && firstMap === false);
};
onDraw(placeNotice);
onUnread(placeNotice);
listen<string | null>("writer-notice", writerNotice.report);
// Install may have wired a harness since the last focus. The same reply carries any hook refusal from this start.
const checkWired = () =>
  invoke("wired")
    .then((wired) => {
      const line = element("map-wiring");
      const message = notRecording(wired);
      line.hidden = !message;
      if (line.textContent !== message) line.textContent = message;
      // Not recording comes first: only one of the two lines shows.
      drawConnect({ agents: message ? [] : wired.agents });
    })
    .catch(failure("wired"));
window.addEventListener("focus", checkWired);
// Who writes PR explanations and Catch up (#1774): the map's state says what a catch-up needs, so a change reads it again.
onBriefWriters(() => void reloadMap().catch(failure("map")));
startBriefWriter();
// The writer section in the Settings panel (spec #320, #387): its gate shares the writer toast, and a passed Test's save applies as one.
startWriters({
  summaries: () => studio.files.settings.summaries,
  openFilesIn: () => studio.files.settings.openFilesIn,
  answer: shownAnswer,
  // Every draw, with a map or without one, so the switch follows a project change and an answer given elsewhere (`map-landed`).
  onMap: (run) => {
    onDraw(run);
    onUnread(run);
  },
  reload: reloadMap,
  plan: () => studio.files.settings.plan,
  texts: () => studio.texts,
  saved: (settings) => applySettings({ settings, keymap: studio.texts.keymap }),
  gate: writerNotice.gate,
  savedDiffs: diffs.section,
});
// The `?` and `studio::ToggleExplanations` write `explanations` (#522); the returned text applies at once, as a passed Test's save does.
startExplanations((settings) => applySettings({ settings, keymap: studio.texts.keymap }));
// The answer hook waits for the card only while its session shows (danielrispler/Falinks#461, decision 16).
startWatching(() => showView(studio.selection));

// The page's reads of data, at load and again when its stream reopens to the same start of plotkeeper (#909), so a tab that was away shows what
// happened meanwhile: the settings, the saved projects, the sessions, how many History holds, the selection, the writer's notice (a page opened after
// the writer failed has missed its event, danielrispler/plotkeeper#328), whether a harness is wired and the cards. The selection is returned for the load, which
// alone opens its panel and map, as it alone shows What's new and the store notice: a re-read leaves the view where Daniel left it.
function readSessions(): Promise<void> {
  return invoke("sessions")
    .then(showList)
    .catch((e: unknown) => {
      failure("sessions")(e);
      listUnread(() => void readSessions());
    });
}
function readData(): Promise<Selection | null> {
  // What it reads is newer than what a hidden tab kept.
  unseen.clear();
  // A `saved-diffs` event may have been missed.
  diffs.again();
  invoke("settings_files").then(applySettings).catch(failure("settings_files"));
  invoke("projects").then(showProjects).catch(failure("projects"));
  const sessions = readSessions();
  readHistory();
  readDeletions();
  const selected = invoke("selected").then((selected) => {
    showSelected(selected);
    return selected;
  });
  invoke("writer_notice")
    .then(writerNotice.report)
    .catch(failure("writer_notice"));
  void checkWired();
  invoke("cards").then(showCardsOf).catch(failure("cards"));
  // The selection settles once the sessions are read too, so the load's choice of the address's session (#879) follows both.
  return Promise.all([sessions, selected]).then(([, selected]) => selected);
}
// A store file that did not read at the start was moved aside, and its store opened empty (#912): a line Daniel dismisses, so only the load
// shows it, never a reopen's re-read.
invoke("store_notice")
  .then((notice) => notice && showError(notice))
  .catch(failure("store_notice"));
// A session selected before the page opened opens in the left panel, its story or its worker's log, over its project's map.
void readData()
  .then((selected) => {
    if (selected) openMap(selected.session.project);
    if (selected) showPanel(selectedView(selected.session.id, selected.session.project, selected.agent).panel);
  })
  .catch(failure("selected"))
  // The address's session (#879) is chosen once the list and the selection are read, so the selection read on load never draws over it.
  .then(listRead);

// The tab across a drop or a restart (#909), in the top bar's line. While the stream retries, the line says so, until it opens again. Each open,
// the first too, asks which start of plotkeeper answers: the same one, or any when the load's `about` failed and the page holds none (it keeps
// that one), and the data is read again with no word; another, as a stream the browser gave up on is too, and the tab is out of date. Its stream
// then closes, so the new build's events never reach this page's code, and a notice that stays offers Reload. Nothing is redrawn: the page keeps
// what it showed, and its actions stay. An open whose `about` fails is not live yet, so the line says it is retrying again.
// The first open reads again because the browser opens the stream after the load's reads (it allows six connections to a host): a change sent
// between them, such as the list the start's read sends when it ends, reached no stream, and the page would keep the list it read halfway (#1078).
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
  if (outOfDate) return;
  // An unreachable error drawn while the stream was live is stale now: the line says it, or plotkeeper is back (#1046).
  dropUnreachable();
  cut(connection, state === "retrying" ? RETRYING : "");
  if (state === "closed") return restarted();
  if (state === "retrying") return;
  invoke("about")
    .then((about) => {
      if (outOfDate) return;
      start ??= about.start;
      if (about.start === start) void readData().catch(failure("selected"));
      else restarted();
    })
    .catch((why: unknown) => {
      if (!outOfDate) cut(connection, RETRYING);
      failure("about")(why);
    });
});
