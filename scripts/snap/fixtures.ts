// Studio state for `npm run snap`: each fixture maps a server command (`POST /api/<command>`) to what it returns.
// A fixture is a function so that its times are relative to the moment it renders.
// The fixtures live by area in the `fixtures-*.ts` files beside this one; this file lists them, those files' own groups included, in the order `snap:all` renders and
// shards them.

import type { Fixture } from "./base.ts";
import { railFixtures } from "./rail-fixtures.ts";
import { list, withSaved } from "./fixtures-shared.ts";
import { failedSave, alerts, listEmpty, listUnread, listUnreadHealed, cutText, cutTextStill, hints, installHint, listClearLanded, listHeld, listHints, listNarrow, listSecondLines, logDone, logFixture, logFollows, logos, noticeErrors, notRecording, paletteFocus, paletteOpen, portLine, projectChevron, projectMenuScript, projectsSaved, railJumpHerdr, skipLink, snapFrames, snapRealKeys, storeMoved, streamAboutFailed, streamRefused, streamRestarted, streamRetrying, toastKeys, whatsNewToast, savedDiffsQuestion, listEsc, listEscNarrow, longNameDialogs, longNameDialogsPhone, permissionCommand, renameCap, topBarNarrow, topBarPhone, topBarSmall, streamOpenedAfterTheRead, connectClosed, connectOpen, connectScan } from "./fixtures-page.ts";
import { agentFixtures } from "./fixtures-agents.ts";
import { freeMapFixtures } from "./fixtures-free-map.ts";
import { mapBuildPaused, mapBase, mapMarkCaughtUp, mapCheckout, mapDefaultNoBanner, mapNotGit, mapBriefPairLight, mapBriefSwitch, mapBroken, mapCalm, mapCamera, mapFirstCamera, mapSemanticZoom, mapSemanticZoomNames, mapSignedDrag, mapSelection, mapArrange, mapResize, mapResizeBand, mapDotsOrder, mapDotsRetry, mapEmpty, mapFog, mapFogPlates, mapFresh, mapGlassMotion, mapGoneFocus, mapHeaderDot, mapMarkHints, mapDraftSteps, mapDraftReload, mapDrafting, mapDraftingNotice, mapDraftFlags, mapDraftReview, mapDraftRound, mapDraftZoneSteps, mapDraftZoneFailed, mapDraftCost, mapCommit, mapCommitChanges, mapNewFiles, mapNewFilesPlaced, mapUpdateEstimate, mapUpdateNoClaude, mapUpdateRewrites, mapUpdateLawFlag, mapWeekLive, mapWeekMist, mapDrawsEarly, mapLandedRow, mapReadyReads, mapPersonal, mapUnsaved, mapStopped, mapDraftSaveFailed, mapDraftAppeared, mapAppearedSwitch, mapSheetDrifted, mapSheetNotVerified, mapSheetDraftLaws, mapPartEdits, mapEditsBar, mapMenu, mapRestore, mapShare, mapWaits, mapPendingClosed, mapPendingOpen, mapPendingSteps, mapPartKeys, mapPartRedraw, mapSheetFocus, mapProjectRemoved, mapRefresher, mapPurposeWhole, mapSheetLongName, mapCaughtUp, mapCatchUpOlder, mapUsage, mapQuiet, mapSmallGaps, mapStale, mapSwitchSavesViews, mapTalksTo, mapRuledOut, mapZones, mapZoneMarks, mapZoneOpen, mapPlanLight, mapZoneSheet, mapZoneSheetNarrow, mapDiffZones, mapUnread, mapBadgeSwitch } from "./fixtures-map.ts";
import { mapHistoryUnread, mapPersonalHistory, mapScrubbed, historyFixtures } from "./fixtures-history.ts";
import { readmeFixtures } from "./fixtures-readme.ts";
import { readmeBriefFixtures } from "./fixtures-readme-brief.ts";
import { launchFixtures } from "./fixtures-launch.ts";
import { permissionEditFixtures, trayFixtures, mapStoryIntroduction, mapFootprint, mapLatePlace, mapPanelBrief, mapPanelDiff, mapNotPlacedHint, mapPanelFieldHints, mapPanelFocus, mapPanelHead, mapDeletionNotice, mapPanelDelete, mapPanelDeleteLines, mapPanelHidden, mapPanelHiddenEmpty, mapPanelHistory, mapPanelHistoryStored, mapPanelHistoryTimeline, mapPanelLine2, mapPanelNoSession, mapPanelPeel, mapPanelMenuEsc, mapPanelChangeEsc, mapPanelLightDismiss, mapListFold, mapPanelSettings, mapPanelStory, mapPanelToggle, mapSheetClose, mapSheetWeek, mapSheetDetails, mapSheetExplained, mapSheetHere, mapSheetHolds, mapSheetKeptWidth, mapSheetResizeRedraw, mapSheetScrollShort, mapSheetStill, mapSheetUnratified, mapSheetWidth, mapToastBeside, mapTurnLight, mapPanelPatched, mapPanelAskStays, mapPanelBriefFoot, mapPrPanel, mapPrPanelAskAgain, mapPrPanelAskAgainNarrow, mapPrPanelAskOffNarrow, mapPrPanelAskStaleNarrow, mapPrPanelInsteadNarrow, mapPrPanelPlaying, mapPrPanelRatify, mapPrPanelRewriting, mapPastStoryMuted, mapPastStoryNoGh, mapPastStoryWriting, mapPastStoryFailed, mapPastStoryFailedMuted, mapPastStoryAgain, mapPrPanelWriting, panelCaughtUp, panelDetails, panelExpanded, panelNeedsYou, panelFirstOpen, panelNoTrees, panelRunning, panelTimelineEnter, panelTimelineEsc, panelTimelineFailedStep, panelTimelineKeys, panelTimelineLive, panelTimelineNeighbour, panelTimelineNoMap, panelTimelineNoLedger, panelTimelineOpenStep, panelTimelineReadAll, panelTimelineRetry, panelTimelineRunningAgent, panelTimelineSubagents, panelTurnCard, panelTurnCardOpen, panelTurnCardRemoved, panelTurnCardFailed, panelTurnError, panelWhy, panelYourTurn } from "./fixtures-panel.ts";
import { mapBackLaw, mapBackLawRefused, mapMicroWorld, mapMicroWorldBuilding, mapPreFlight, mapPreFlightOutside, mapPreFlightOutsideKept, mapPreFlightPalette, mapPreFlightPick, mapPreFlightStatus, mapRuns, mapRunsAnnounced, mapRunsBesideSheet, mapRunsCost, mapRunsPaused, mapTray, mapTrayAfterPush, mapPreFlightIssuesFailed } from "./fixtures-runs.ts";
import { mapBriefAlsoGroups, mapBriefAnnounce, mapBriefBar, mapBriefBold, mapBriefBoldUnpaired, mapBriefChapterLast, mapBriefChapterMid, mapBriefChapters, mapBriefCopied, mapBriefCopyByHand, mapBriefExplainBack, mapBriefExplained, mapBriefFigure, mapBriefGuard, mapBriefHeights, mapBriefMapCheck, mapBriefNoFacts, mapBriefReview, mapBriefStillTrue, mapBriefNoStaleBase, mapBriefOrderRight, mapBriefOrderSlots, mapBriefOrderWrong, mapBriefOverturn, mapBriefPartialFacts, mapBriefPick, mapBriefRatify, mapBriefRatifyDetail, mapBriefRatifyEvidence, mapBriefShort, mapBriefSince, mapBriefStaleBase, mapBriefStepCode, mapBriefStory, mapBriefTall, mapBriefTaller, mapBriefTallScroll, mapBriefUnconfirmed, mapBriefWhy, mapBriefWhyDecision, mapBriefWriting, mapCatchUp, mapCatchUpBold, mapCatchUpCard, mapCatchUpStage, mapCatchUpStopped, mapCatchUpMuted, mapCatchUpOtherWrite, mapCatchUpStream, mapCatchUpSummarising, mapCatchUpUnwritten, mapCatchUpWriting, mapDiffClosed, mapDiffLitGhost, mapDiffRatifyLit, mapDiffRemovalBrief, mapDiffSplitBrief, listBriefMark, railBriefReady } from "./fixtures-brief.ts";
import { summariesOff, summariesOffScan, writersOnlyCodex, writersFailed, writersKeyError, writersUnread, writersKeyNotSet, writersKeySet, writersList, writersOpenAI, writersPassed, writersPlanConfirmed, writersPlanDetected, writersSecretService } from "./fixtures-writers.ts";

// The fixtures only `snap:some` renders, each with its reason. What the others check is checked in a fixture or a test beside them (#1575).
export const leftOut = {
  railIdleFail: "fails on purpose",
  railPlain: "railBriefOpened and listBriefMark are built on it",
  mapBusy: "mapPartKeys, mapPartRedraw and mapSheetFocus are built on it",
  mapBroken: "mapBrokenSheet, mapProof and mapBrokenLog are the same map, further on",
  railRunning: "snap:rail draws it",
  railIdle: "snap:rail draws it",
  railPlanTerminal: "snap:rail draws it",
  snapFrames: "the demo of frame mode, which a Node test runs",
};

export const fixtures = {
  ...railFixtures,
  ...permissionEditFixtures,
  ...agentFixtures,
  ...freeMapFixtures,
  // The session panel: the rail's Context mode as a card and a "since you looked" timeline (#1023).
  mapSessionPanel: (): Fixture => ({ ...panelYourTurn(), contrast: true }),
  // The turn card above the session card at Your turn (spec #1062, #1068).
  mapSessionPanelTurnCard: panelTurnCard,
  mapSessionPanelTurnCardOpen: panelTurnCardOpen,
  mapSessionPanelTurnCardRemoved: panelTurnCardRemoved,
  mapSessionPanelTurnCardFailed: panelTurnCardFailed,
  mapSessionPanelTurnError: panelTurnError,
  mapSessionPanelDetails: panelDetails,
  mapSessionPanelExpanded: panelExpanded,
  mapSessionPanelCaughtUp: panelCaughtUp,
  mapSessionPanelRunning: panelRunning,
  mapSessionPanelNeedsYou: panelNeedsYou,
  mapSessionPanelNoTrees: panelNoTrees,
  mapSessionPanelWhy: panelWhy,
  // Timeline mode (spec #1085, #1087): ▶ enters at the first unseen turn; ← →, a neighbour row and the strip move; Esc gives the map back.
  mapSessionPanelTimeline: panelTimelineEnter,
  mapSessionPanelTimelineNoMap: panelTimelineNoMap,
  mapSessionPanelTimelineKeys: panelTimelineKeys,
  mapSessionPanelTimelineNeighbour: panelTimelineNeighbour,
  mapSessionPanelTimelineEsc: panelTimelineEsc,
  mapSessionPanelTimelineNoLedger: panelTimelineNoLedger,
  mapSessionPanelTimelineSubagents: panelTimelineSubagents,
  mapSessionPanelTimelineReadAll: panelTimelineReadAll,
  // Steps inside a turn (#1088): ← → through them, a failed step's output, a step opened to its calls, a subagent running.
  mapSessionPanelTimelineFailedStep: panelTimelineFailedStep,
  mapSessionPanelTimelineOpenStep: panelTimelineOpenStep,
  mapSessionPanelTimelineRunningAgent: panelTimelineRunningAgent,
  mapSessionPanelTimelineLive: panelTimelineLive,
  mapSessionPanelTimelineRetry: panelTimelineRetry,
  mapSessionPanelFirstOpen: panelFirstOpen,
  // The saved diffs' clean-up.
  savedDiffsQuestion,
  // What's new after an update (#527).
  whatsNewToast,
  // The install line and the port line (#885).
  installHint,
  portLine,
  // The toasts from the keyboard (#457).
  toastKeys,
  // The header's jump to the session's terminal (#880).
  railJumpHerdr,
  // Real keys from a fixture (#454).
  snapRealKeys,
  // Frames for a moving picture (spec #893).
  snapFrames,
  // The palette as a popover listbox (#458).
  paletteFocus,
  // The small keyboard, pointer and layout gaps (#462).
  mapSmallGaps,
  listNarrow,
  // Esc and the list, and the top bar's buttons in a narrow window (#1047).
  listEsc,
  listEscNarrow,
  topBarPhone,
  topBarSmall,
  topBarNarrow,
  // Untrusted text has a bound (#1049).
  permissionCommand,
  renameCap,
  longNameDialogs,
  longNameDialogsPhone,
  // The page's structure: the skip link (#461).
  skipLink,
  // The hints (spec #582).
  hints,
  // The list's hints open left of the list (spec #658).
  listHints,
  // Cut text scrolls in place (spec #582).
  cutText,
  cutTextStill,
  writersList,
  writersPassed,
  writersFailed,
  writersKeyNotSet,
  writersKeySet,
  writersOpenAI,
  writersOnlyCodex,
  writersKeyError,
  writersSecretService,
  writersUnread,
  writersPlanDetected,
  writersPlanConfirmed,
  listUnread,
  listUnreadHealed,
  listEmpty,
  mapUnread,
  mapHistoryUnread,
  writersListNarrow: (): Fixture => fixtures.writersList(),
  // The contrast pass (#455) runs here too.
  mapTray: (): Fixture => ({ ...mapTray(), contrast: true }),
  mapTrayAfterPush,
  ...trayFixtures,
  mapRuns,
  // The contrast pass (#455) runs here too.
  mapPreFlight: (): Fixture => ({ ...mapPreFlight(), contrast: true }),
  mapPreFlightStatus,
  mapPreFlightIssuesFailed,
  mapPreFlightOutside,
  mapPreFlightOutsideKept,
  mapPreFlightPalette,
  mapMicroWorld,
  mapMicroWorldBuilding,
  mapRunsPaused,
  // Run cost (spec #1056): the list with figures, Draft the map's estimate, the Map draft's spent line and a brief's Back this law estimate.
  mapRunsCost,
  mapRunsAnnounced,
  mapRunsBesideSheet,
  mapBackLaw,
  // A failed Claude Code refuses Back a law (#1291).
  mapBackLawRefused,
  railBriefOpened: () => railBriefReady(true),
  // The session row's PR brief mark (#630).
  listBriefMark,
  // The contrast pass (#455) runs here too.
  mapBriefStory: (): Fixture => ({ ...mapBriefStory(), contrast: true }),
  mapBriefAnnounce,
  mapBriefStepCode,
  mapBriefAlsoGroups,
  mapBriefCopied,
  mapBriefCopyByHand,
  mapBriefSince,
  mapBriefStates: () => mapBriefFigure("states"),
  mapBriefSequence: () => mapBriefFigure("sequence"),
  mapBriefCompare: () => mapBriefFigure("compare"),
  mapBriefHeights,
  mapBriefTall,
  mapBriefTaller,
  mapBriefTallScroll,
  mapBriefUnconfirmed,
  mapBriefPartialFacts: () => mapBriefPartialFacts(false),
  mapBriefPartialFactsOpen: () => mapBriefPartialFacts(true),
  mapBriefNoFacts,
  mapBriefStaleBase,
  mapBriefNoStaleBase,
  mapBriefWhy: () => mapBriefWhy(false),
  mapBriefWhyEsc: () => mapBriefWhy(true),
  mapBriefWhyDecision,
  mapBriefPickRight: () => mapBriefPick(1),
  mapBriefPickWrong: () => mapBriefPick(0),
  mapBriefOrderSlots,
  mapBriefOrderWrong,
  mapBriefOrderRight,
  mapBriefRatify,
  mapBriefRatifyExplained: () => mapBriefExplained("ratify"),
  mapBriefExplainedOff: () => mapBriefExplained("off"),
  mapBriefRatifyDetail,
  mapBriefRatifyEvidenceList: () => mapBriefRatifyEvidence("list"),
  mapBriefRatifyEvidenceSite: () => mapBriefRatifyEvidence("site"),
  mapBriefMapCheck: () => mapBriefMapCheck(false),
  mapBriefMapCheckAlone: () => mapBriefMapCheck(true),
  mapBriefReviewFlag: () => mapBriefReview("flag"),
  mapBriefReviewRunning: () => mapBriefReview("running"),
  mapBriefStillTrueRow: () => mapBriefStillTrue("row"),
  mapBriefStillTrueAlone: () => mapBriefStillTrue("alone"),
  mapBriefGuardConfirm: () => mapBriefGuard(true),
  mapBriefGuardCost: () => mapBriefGuard(false, true),
  mapBriefBar,
  mapBriefExplainBack: () => mapBriefExplainBack(false),
  mapBriefExplainBackDone: () => mapBriefExplainBack(true),
  mapBriefOverturnCopied: () => mapBriefOverturn("copies"),
  mapBriefOverturnFallback: () => mapBriefOverturn("refuses"),
  mapBriefWriting,
  mapDiffSplitBrief,
  mapDiffRemovalBrief,
  mapDiffLitGhost,
  mapDiffRatifyLit,
  mapDiffClosed,
  mapBriefShort,
  mapCatchUp,
  mapCatchUpWriting,
  mapCatchUpFixingStage: () => mapCatchUpStage({ kind: "fixing", claims: 2 }, "Fixing 2 problems…"),
  mapCatchUpStream,
  mapCatchUpStopped,
  mapCatchUpOtherWrite,
  mapCatchUpSummarising,
  mapCatchUpBold,
  mapCatchUpCard: (): Fixture => ({ ...mapCatchUpCard(), contrast: true }),
  mapCatchUpUnwritten: (): Fixture => ({ ...mapCatchUpUnwritten(), contrast: true }),
  mapCatchUpMuted: (): Fixture => ({ ...mapCatchUpMuted(), contrast: true }),
  mapBriefBold,
  mapBriefBoldUnpaired,
  mapSheetUnratified,
  mapStale,
  mapMarkHints,
  mapRefresher,
  mapPurposeWhole,
  mapSheetDrifted,
  mapSheetNotVerified,
  mapSheetDraftLaws: (): Fixture => ({ ...mapSheetDraftLaws("estimate"), motion: "reduce" }),
  mapSheetDraftLawsPartMuted: (): Fixture => ({ ...mapSheetDraftLaws("part-muted"), motion: "reduce" }),
  mapSheetDraftLawsMuted: (): Fixture => ({ ...mapSheetDraftLaws("muted"), motion: "reduce" }),
  mapSheetDraftLawsFlagged: (): Fixture => ({ ...mapSheetDraftLaws("drafts"), motion: "reduce" }),
  mapSheetDraftLawsShared: (): Fixture => ({ ...mapSheetDraftLaws("shared"), motion: "reduce" }),
  mapSheetLongName: (): Fixture => ({ ...mapSheetLongName(), motion: "reduce" }),
  // No contrast pass: the slide needs the real clock, which ends before one. `mapBrokenSheet` checks the caught-up row's contrast.
  mapCaughtUp: () => mapCaughtUp(),
  mapCaughtUpStill: () => mapCaughtUp("reduce"),
  mapCatchUpOlder: (): Fixture => ({ ...mapCatchUpOlder(), contrast: true }),
  mapTalksTo,
  mapTalksToStill: () => mapTalksTo("reduce"),
  mapRuledOut,
  mapZones,
  mapZoneMarks,
  mapZoneOpen,
  mapZoneSheet,
  mapZoneSheetNarrow,
  mapDiffZones,
  mapSheetWeek,
  mapSheetDetails,
  mapSheetExplained,
  mapBriefPairLight,
  mapBriefChapters,
  mapBriefChapterMid,
  mapBriefChapterLast,
  logRunning: () => logFixture("running"),
  logDone,
  logFollows,
  // The contrast pass (#455) runs here too.
  list: (): Fixture => ({
    ...list(),
    projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }, { path: "/w/falinks", gone: false, temporary: false }],
    contrast: true,
    snapScript: `
      await new Promise((done) => setTimeout(done, 300));
      const name = (id) => document.querySelector('#groups .session-row[data-key="' + id + ' "] .name');
      const style = (id) => getComputedStyle(name(id));
      const selected = style("s1").color;
      if (style("s2").color === selected || style("s2").fontWeight !== "400" || style("s3").color !== style("s2").color) log("snap:fail seen, unselected session names are not plain and muted");
      const agents = [...document.querySelectorAll("#groups .row:is(.worker, .helper) .name")];
      if (!agents.length || agents.some((agent) => getComputedStyle(agent).color !== style("s2").color)) log("snap:fail a subagent's name is brighter than a seen session's");
      if (style("s4").color !== selected || Number(style("s4").fontWeight) < 600) log("snap:fail the unseen session name is not bright and bold");
      const project = document.querySelector('[data-project="/w/falinks"] .project-toggle .name');
      if (getComputedStyle(project).fontWeight !== "400") log("snap:fail the empty, inactive project name is not plain");
      const row = name("s2").closest("button");
      // Needs you is the "!" bubble, in the list and in the top bar (#1560), named in words.
      const bubble = row.querySelector('[data-glyph="bubble"]');
      for (const [where, mark] of [["the list", getComputedStyle(bubble)], ["the top bar", getComputedStyle(document.getElementById("needs-you"), "::before")]])
        if (!mark.backgroundImage.startsWith('url("data:image/svg+xml') || !(parseFloat(mark.width) >= 16) || !(parseFloat(mark.height) >= 14)) log("snap:fail no bubble in " + where + ": " + [mark.width, mark.height, mark.backgroundImage.slice(0, 40)]);
      if (bubble.getAttribute("aria-label") !== "Needs you") log("snap:fail the bubble is named " + bubble.getAttribute("aria-label"));
      row.focus();
      if (!row.matches(":focus-visible") || style("s2").color !== selected) log("snap:fail keyboard focus did not brighten the session name");
      row.blur();
      log("quiet list ok");`,
  }),
  listSecondLines,
  listClearLanded,
  listHeld,
  paletteOpen,
  logos,
  noticeErrors,
  failedSaveClosed1280: () => failedSave(false),
  failedSaveClosed1440: () => failedSave(false),
  failedSaveDetails1280: () => failedSave(true),
  failedSaveDetails1440: () => failedSave(true),
  summariesOff1280: summariesOff,
  summariesOff1440: summariesOff,
  summariesOffScan1280: summariesOffScan,
  // A store file moved aside at the start (#912).
  storeMoved,
  notRecording,
  // What makes a connected agent show (#1552), on a map and on the free map from the scan.
  connectClosed,
  connectOpen: () => connectOpen(),
  connectDismissed: () => connectOpen(true),
  connectScan: () => connectScan(),
  connectScanOpen: () => connectScan(true),
  // The tab across a drop or a restart (#909).
  streamRetrying,
  streamRestarted,
  streamAboutFailed,
  streamOpenedAfterTheRead,
  streamRefused,
  alerts,
  projectsSaved,
  projectChevron,
  // A header's "⋯" menu (#458) opens under its button and inside the window, and flips over it near the window's bottom edge.
  projectMenu: () => withSaved(projectMenuScript(false), { realPointer: true, snapDone: "project menu ok" }),
  projectMenuBottom: () => withSaved(projectMenuScript(true), { realPointer: true, snapDone: "project menu ok" }),
  mapProjectRemoved,
  mapCalm,
  mapCamera,
  mapFirstCamera,
  mapSemanticZoomBuild: () => mapSemanticZoom(true),
  mapSemanticZoomBuildNarrow: () => mapSemanticZoom(true),
  mapSemanticZoomLive: () => mapSemanticZoom(false),
  mapSemanticZoomLiveNarrow: () => mapSemanticZoom(false),
  mapSemanticZoomScan: () => mapSemanticZoomNames("scan"),
  mapSemanticZoomFlat: () => mapSemanticZoomNames("flat"),
  mapSemanticZoomClosed: () => mapSemanticZoomNames("closed"),
  mapSignedDrag,
  mapSelectionMac: () => mapSelection("mac"),
  mapSelectionLinux: () => mapSelection("linux"),
  mapArrange,
  mapResize,
  mapResizeBand,
  mapResizeBandTouch: () => mapResizeBand(true),
  mapMarkCaughtUp,
  mapFog,
  mapPreFlightPick,
  mapFogPlates,
  mapFogClear: () => mapFogPlates("reduce"),
  mapSheetStill,
  mapFootprint,
  // The plan's light (#900): a step's planned parts lit, dashed and dimmed, beside the open session's footprint, chip and fog.
  mapPlanLight,
  // "This session here" on a part's sheet beside the open story (#561), with and without its footer.
  mapSheetHere: () => mapSheetHere(false),
  mapSheetHereOlder: () => mapSheetHere(true),
  mapLatePlace,
  // Brief and Decisions open into view at the panel's foot (spec #661).
  mapPanelBriefFoot,
  mapTurnLight,
  mapStoryIntroduction,
  // The story patched in place (spec #661): a press right after a live update lands where it was aimed.
  mapPanelPatched,
  // A side question's answer stays with its turn's past row (spec #661).
  mapPanelAskStays,
  // The map from the keyboard (#460).
  mapPartKeys,
  mapPartRedraw,
  // A sheet opened from the keyboard takes the focus and gives it back (spec #1035).
  mapSheetFocus,
  mapGlassMotion,
  // The left panel over the map (#385): the story with a part's sheet, Esc's peel and a second press, the widened diff, History, Settings,
  // `]`'s toggle, and a brief over both panels. `mapPanelNarrow` is the story at 1000x800 (snap:all's size for it), where only one overlay opens.
  mapPanelStory,
  mapPanelHead,
  mapPanelLine2,
  mapPanelNoSession,
  mapPanelPeel,
  // One Esc per layer, an inline box's own Esc, and a click, not a drag, closing the panel (spec #1035).
  mapPanelMenuEsc,
  mapPanelChangeEsc,
  mapPanelLightDismiss,
  mapPanelToggle,
  // `[` in a wide window: the full list swaps for its strip and back (spec #658).
  mapListFold,
  mapListFoldNarrow: mapListFold,
  mapPanelDiff,
  mapPanelHidden,
  mapPanelHiddenEmpty,
  mapPanelDelete,
  mapPanelDeleteLines,
  mapDeletionNotice,
  mapPanelHistory,
  mapPanelHistoryStored,
  mapPanelHistoryTimeline,
  mapPanelSettings,
  mapPanelFieldHints,
  mapNotPlacedHint,
  mapToastBeside,
  mapPanelBrief,
  // The PR panel (#961): a chaptered PR partly read, and a chapter playing beside it.
  mapPrPanel,
  mapPrPanelPlaying,
  mapPrPanelPlayingNarrow: mapPrPanelPlaying,
  // Ratify on its own (#963), beside the PR panel.
  mapPrPanelRatify,
  // The PR panel while its brief is written (#962): none stored, and a stale brief being written again.
  mapPrPanelWriting,
  mapPrPanelRewriting,
  // Before a model reads the PR (#1487), at the panel's narrowest: the question, Not now's answer, and a stale brief.
  mapPrPanelAskOffNarrow,
  mapPrPanelInsteadNarrow,
  mapPrPanelAskAgain,
  mapPrPanelAskAgainNarrow,
  mapPrPanelAskStaleNarrow,
  // A merged PR's story button (#1422): ready, muted, without gh, writing, failed, from the commit only, and Write it again.
  mapPastStoryMuted,
  mapPastStoryNoGh,
  mapPastStoryWriting,
  mapPastStoryFailed,
  mapPastStoryFailedMuted,
  mapPastStoryAgain,
  mapPanelNarrow: mapPanelStory,
  mapPanelFocusNarrow: mapPanelFocus,
  // CI on the default branch broke a law (#312): the red mark on the shell next to a Needs you chip; then with "See the proof" open, and
  // with the broken-law drill-down open.
  mapBroken: () => mapBroken("none"),
  mapBrokenSheet: () => mapBroken("sheet"),
  // Laws left open in this browser (#637), so the law with its proof shows.
  mapProof: (): Fixture => ({ ...mapBroken("proof"), storage: { "map-sheet-folds": JSON.stringify(["laws"]) } }),
  mapBrokenLog: () => mapBroken("log"),
  ...historyFixtures,
  // A part's history strip scrubbed to an older commit, with the sheet open (#313).
  // The contrast pass (#455) runs here too.
  mapScrubbed: (): Fixture => ({ ...mapScrubbed(), contrast: true }),
  mapUsage,
  mapQuiet,
  // No map on the default branch: the empty state shows the drafting prompt to give to a session.
  // The map as the page's base (#386), each also below 1007 px, where the list is its strip.
  mapBase,
  mapBaseNarrow: mapBase,
  ...readmeFixtures,
  ...readmeBriefFixtures,
  ...launchFixtures,
  mapHeaderDot,
  mapHeaderDotNarrow: mapHeaderDot,
  // Switching projects: both views saved, a gone folder never read on focus, a PR brief closed.
  mapSwitchSavesViews,
  mapGoneFocus,
  mapBadgeSwitch,
  mapBriefSwitch,
  // The header dots: a failed read is tried again, and an older answer never lands over a newer one.
  mapDotsRetry,
  mapDotsOrder,
  mapFresh,
  mapFreshNarrow: mapFresh,
  mapWeekSessions: () => mapWeekLive("sessions"),
  mapWeekGit: () => mapWeekLive("git"),
  mapWeekMist,
  mapDrawsEarly,
  mapLandedRow,
  mapWeekQuiet: () => mapWeekLive("quiet"),
  mapReadyReads,
  // Ready, the first mist, and reading a Personal map's catch-up to the end.
  mapPersonal,
  mapPersonalZone: () => mapPersonal(true),
  mapUnsaved,
  mapStopped,
  mapDraftSaveFailed,
  mapDraftAppeared,
  mapAppearedSwitch,
  // The Map draft (#763): the layout steps from scan to review, drafting with a group in, one checking and one failed, the review screen
  // with a flag and the Core line, and Redraft this part relocking Accept, then Discard back to the scan.
  mapDraftSteps,
  mapDraftReload,
  mapBuildPaused,
  mapDrafting,
  mapDraftingNarrow: mapDrafting,
  mapDraftingNotice1440: mapDraftingNotice,
  mapDraftFlags,
  mapDraftReview,
  mapDraftRound,
  // Zones in the Map draft (spec #855): a zone's card and frame through each stage of the zone group, and a failed zone group with Retry.
  mapDraftZoneSteps,
  mapDraftZoneFailed,
  mapDraftCost,
  // Finish's dialog (#1101): the setup box's ticks across the draft's redraws and into the dialog, and Not yet.
  // Open a draft PR (#765): muted in Finish's dialog while gh is logged out, and its steps to the map waiting on the PR.
  // Files in no part: a part or off the map for each folder, Write muted until then, and a refusal kept beside the buttons until a press goes through.
  // The part sheet in the map: one scrolling column, a resizable width, and a click on the empty map closes it (#445).
  mapSheetScrollShort,
  // The sheet's purpose, then its held items with their key files (#483).
  mapSheetHolds,
  mapSheetWidth,
  mapSheetResizeRedraw,
  mapSheetKeptWidth,
  mapSheetClose,
  mapEmpty,
  // The map's sources (#753): a checkout map with its check's problems, the default branch's with none, and a folder in no git repository.
  mapCheckout,
  mapDefaultNoBanner,
  mapNotGit,
  // A map waiting on its draft PR, open, then closed unmerged with its ways forward, and those pressed (#765).
  mapPendingOpen,
  mapPendingClosed,
  mapPendingClosedNarrow: mapPendingClosed,
  mapPendingSteps,
  // Commit map (#1101): the head's labels for the checkout map's git state, Commit map and its refusal.
  mapCommit,
  mapCommitNarrow: mapCommit,
  mapCommitChanges,
  // The free check's chip and Place (#1102).
  mapNewFiles,
  mapNewFilesNarrow: mapNewFiles,
  mapNewFilesPlaced,
  // Drifted parts and Update map (#1106).
  mapUpdateEstimate,
  mapUpdateEstimateNarrow: mapUpdateEstimate,
  mapUpdateNoClaude,
  mapUpdateRewrites,
  mapUpdateLawFlag,
  mapUpdateRewritesNarrow: mapUpdateRewrites,
  // Light edits on a part's card and the pending edits bar (#1103).
  mapPartEdits,
  mapPartEditsNarrow: mapPartEdits,
  mapEditsBar,
  // Map menu, and Share with the team's dialog (#1751).
  mapMenu,
  mapPersonalHistory,
  mapRestore,
  mapRestoreAside: () => mapRestore(true),
  mapShare,
  mapWaits,
  mapWaitsNarrow: mapWaits,
  mapShareNarrow: mapShare,
  mapShareRoot: () => mapShare("root"),
  mapShareShared: () => mapShare("shared"),
  // Which agent files it names (#1789): Codex alone, and Claude Code with Codex.
  mapShareCodex: () => mapShare("personal", ["AGENTS.md"]),
  mapShareTwoAgents: () => mapShare("personal", ["CLAUDE.md", "AGENTS.md"]),
} satisfies Record<string, () => Fixture>;
