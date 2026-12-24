// Studio state for `npm run snap`: each fixture maps a server command (`POST /api/<command>`) to what it returns.
// A fixture is a function so that its times are relative to the moment it renders.
// The fixtures live by area in the `fixtures-*.ts` files beside this one; this file lists them, in the order `snap:all` renders and
// shards them.

import type { Fixture } from "./base.ts";
import { railFixtures } from "./rail-fixtures.ts";
import { list, withSaved } from "./fixtures-shared.ts";
import { failedSave, alerts, listEmpty, listUnread, listUnreadHealed, cutText, cutTextStill, hints, installHint, listClearLanded, listHeld, listHints, listNarrow, listSecondLines, logDone, logFixture, logos, noticeErrors, notRecording, paletteFocus, paletteOpen, portLine, projectChevron, projectMenuScript, projectsSaved, railJumpHerdr, recording, skipLink, snapFrames, snapRealKeys, storeMoved, streamAboutFailed, streamRefused, streamRestarted, streamRetrying, toastKeys, whatsNewToast, listEsc, listEscNarrow, longNameDialogs, longNameDialogsPhone, permissionCommand, renameCap, topBarNarrow, topBarPhone, topBarSmall, streamOpenedAfterTheRead, hookBlocked, connectClosed, connectOpen, connectScan } from "./fixtures-page.ts";
import { mapBuildPaused, mapBadgeList, mapNowSubagents, mapBase, mapCheckout, mapDefaultNoBanner, mapNotGit, mapBriefPairLight, mapBriefSwitch, mapBroken, mapBusy, mapCalm, mapCamera, mapFirstCamera, mapSemanticZoom, mapSemanticZoomNames, mapSignedDrag, mapSelection, mapArrange, mapResize, mapResizeBand, mapDotsOrder, mapDotsRetry, mapEmpty, mapFog, mapFogPlates, mapFresh, mapGlassMotion, mapGoneFocus, mapHeaderDot, mapMarkHints, mapScan, mapScanMerge, mapScanNoPart, mapScanNoPartNoClaude, mapScanReload, mapScanReloadChanged, mapScanPlaced, mapScanCost, mapScanNoClaude, mapScanSwitch, mapScanZone, mapScanDissolved, mapScanDissolvedNone, mapDraftSteps, mapDraftReload, mapDrafting, mapDraftingNotice, mapDraftFlags, mapDraftReview, mapDraftRound, mapDraftZoneSteps, mapDraftZoneFailed, mapDraftCost, mapCommit, mapCommitChanges, mapNewFiles, mapNewFilesPlaced, mapUpdateEstimate, mapUpdateNoClaude, mapUpdateRewrites, mapUpdateLawFlag, mapWeekLive, mapWeekMist, mapWeekScan, mapReadyReads, mapPersonal, mapUnsaved, mapStopped, mapDraftSaveFailed, mapDraftAppeared, mapAppearedSwitch, mapScanBecomesUnreadable, mapSheetDrifted, mapSheetNotVerified, mapSheetDraftLaws, mapPartEdits, mapEditsBar, mapMenu, mapRestore, mapKeepCurrent, mapPendingClosed, mapPendingOpen, mapPendingSteps, mapPartKeys, mapPartRedraw, mapSheetFocus, mapProjectGone, mapProjectRemoved, mapRefresher, mapPurposeWhole, mapSheetLongName, mapCaughtUp, mapCatchUpOlder, mapUsage, mapQuiet, mapSmallGaps, mapSpotlight, mapStale, mapSwitchSavesViews, mapTalksTo, mapRuledOut, mapZones, mapZoneMarks, mapZoneOpen, mapPlanLight, mapZoneSheet, mapZoneSheetNarrow, mapDiffZones, mapUnread, mapBadgeSwitch, mapScanRunsRefused, mapUpdateRunsRefused } from "./fixtures-map.ts";
import { mapHistoryUnread, mapPersonalHistory, mapScrubbed, historyFixtures } from "./fixtures-history.ts";
import { readmeFixtures } from "./fixtures-readme.ts";
import { readmeBriefFixtures } from "./fixtures-readme-brief.ts";
import { launchFixtures } from "./fixtures-launch.ts";
import { permissionEditFixtures, trayFixtures, mapStoryIntroduction, mapFootprint, mapLatePlace, mapPanelBrief, mapPanelDiff, mapNotPlacedHint, mapPanelFieldHints, mapPanelFocus, mapPanelHead, mapPanelHistory, mapPanelHistoryTimeline, mapPanelLine2, mapPanelNoSession, mapPanelPeel, mapPanelMenuEsc, mapPanelChangeEsc, mapPanelLightDismiss, mapListFold, mapPanelSettings, mapPanelStory, mapPanelToggle, mapSheetClose, mapSheetWeek, mapSheetDetails, mapSheetExplained, mapSheetHere, mapSheetHolds, mapSheetKeptWidth, mapSheetResizeRedraw, mapSheetScrollShort, mapSheetStill, mapSheetUnratified, mapSheetWidth, mapToastBeside, mapTurnLight, mapPanelPatched, mapPanelAskStays, mapPanelBriefFoot, mapPrPanel, mapPrPanelAskNarrow, mapPrPanelAskOffNarrow, mapPrPanelAskStaleNarrow, mapPrPanelPlaying, mapPrPanelRatify, mapPrPanelRewriting, mapPastStoryButton, mapPastStoryMuted, mapPastStoryNoGh, mapPastStoryWriting, mapPastStoryFailed, mapPastStoryFailedMuted, mapPastStoryCommitOnly, mapPastStoryAgain, mapPrPanelWriting, panelCaughtUp, panelDetails, panelExpanded, panelNeedsYou, panelFirstOpen, panelNoTrees, panelRunning, panelTimelineEnter, panelTimelineEsc, panelTimelineFailedStep, panelTimelineKeys, panelTimelineLive, panelTimelineNeighbour, panelTimelineNoMap, panelTimelineNoLedger, panelTimelineOpenStep, panelTimelineReadAll, panelTimelineRetry, panelTimelineRunningAgent, panelTimelineSubagents, panelTurnCard, panelTurnCardOpen, panelTurnCardFailed, panelWhy, panelYourTurn } from "./fixtures-panel.ts";
import { mapBackLaw, mapBackLawRefused, mapMicroWorld, mapMicroWorldBuilding, mapPreFlight, mapPreFlightOutside, mapPreFlightOutsideKept, mapPreFlightPalette, mapPreFlightPick, mapPreFlightStatus, mapRuns, mapRunsAnnounced, mapRunsBesideSheet, mapRunsCost, mapRunsPaused, mapRunsTotal, mapTray, mapTrayAfterPush, mapPreFlightIssuesFailed } from "./fixtures-runs.ts";
import { mapBriefAlsoGroups, mapBriefAnnounce, mapBriefBar, mapBriefBold, mapBriefBoldUnpaired, mapBriefChapterLast, mapBriefChapterMid, mapBriefChapters, mapBriefCopied, mapBriefCopyByHand, mapBriefExplainBack, mapBriefExplained, mapBriefFigure, mapBriefGuard, mapBriefHeights, mapBriefMapCheck, mapBriefNoFacts, mapBriefReview, mapBriefStillTrue, mapBriefNoStaleBase, mapBriefOrderRight, mapBriefOrderSlots, mapBriefOrderWrong, mapBriefOverturn, mapBriefPartialFacts, mapBriefPick, mapBriefRatify, mapBriefRatifyDetail, mapBriefRatifyEvidence, mapBriefShort, mapBriefSince, mapBriefStaleBase, mapBriefStart, mapBriefStepCode, mapBriefStory, mapBriefTall, mapBriefTaller, mapBriefTallScroll, mapBriefUnconfirmed, mapBriefWhy, mapBriefWhyDecision, mapBriefWriting, mapCatchUp, mapCatchUpBold, mapCatchUpCard, mapCatchUpStage, mapCatchUpStopped, mapCatchUpOtherWrite, mapCatchUpStream, mapCatchUpSummarising, mapCatchUpUnwritten, mapCatchUpWriting, mapDiffClosed, mapDiffLitGhost, mapDiffRatifyLit, mapDiffRemoval, mapDiffRemovalBrief, mapDiffSplit, mapDiffSplitBrief, listBriefMark, railBriefReady } from "./fixtures-brief.ts";
import { summariesOff, summariesOffScan, writersBriefsNeedClaude, writersFailed, writersKeyError, writersTestUnrun, writersUnread, writersKeyNotSet, writersKeySet, writersList, writersOpenAI, writersPassed, writersPlanConfirmed, writersPlanDetected, writersSecretService } from "./fixtures-writers.ts";

export const fixtures = {
  ...railFixtures,
  ...permissionEditFixtures,
  // The session panel: the rail's Context mode as a card and a "since you looked" timeline (#1023).
  mapSessionPanel: (): Fixture => ({ ...panelYourTurn(), contrast: true }),
  // The turn card above the session card at Your turn (spec #1062, #1068).
  mapSessionPanelTurnCard: panelTurnCard,
  mapSessionPanelTurnCardOpen: panelTurnCardOpen,
  mapSessionPanelTurnCardFailed: panelTurnCardFailed,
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
  writersBriefsNeedClaude,
  writersKeyError,
  writersSecretService,
  writersUnread,
  writersTestUnrun,
  writersPlanDetected,
  writersPlanConfirmed,
  listUnread,
  listUnreadHealed,
  listEmpty,
  mapUnread,
  mapHistoryUnread,
  writersListNarrow: (): Fixture => fixtures.writersList(),
  writersPassedNarrow: (): Fixture => fixtures.writersPassed(),
  writersFailedNarrow: (): Fixture => fixtures.writersFailed(),
  writersBriefsNeedClaudeNarrow: (): Fixture => fixtures.writersBriefsNeedClaude(),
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
  // Run cost (spec #1056): the list with figures and its head with only the total, Draft the map's estimate, the Map draft's spent line and a brief's Back this law estimate.
  mapRunsCost,
  mapRunsTotal,
  mapRunsAnnounced,
  mapRunsBesideSheet,
  mapBackLaw,
  // A failed Claude Code refuses Back a law (#1291).
  mapBackLawRefused,
  railBriefRow: () => railBriefReady(false),
  railBriefOpened: () => railBriefReady(true),
  // The session row's PR brief mark (#630).
  listBriefMark,
  mapBriefStart,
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
  mapBriefExplained: () => mapBriefExplained("where"),
  mapBriefRatifyExplained: () => mapBriefExplained("ratify"),
  mapBriefExplainedOff: () => mapBriefExplained("off"),
  mapBriefRatifyDetail,
  mapBriefRatifyEvidence: () => mapBriefRatifyEvidence("line"),
  mapBriefRatifyEvidenceList: () => mapBriefRatifyEvidence("list"),
  mapBriefRatifyEvidenceSite: () => mapBriefRatifyEvidence("site"),
  mapBriefMapCheck: () => mapBriefMapCheck(false),
  mapBriefMapCheckAlone: () => mapBriefMapCheck(true),
  mapBriefReviewFlag: () => mapBriefReview("flag"),
  mapBriefReviewRunning: () => mapBriefReview("running"),
  mapBriefStillTrueRow: () => mapBriefStillTrue("row"),
  mapBriefStillTrueAlone: () => mapBriefStillTrue("alone"),
  mapBriefGuard: () => mapBriefGuard(false),
  mapBriefGuardConfirm: () => mapBriefGuard(true),
  mapBriefGuardCost: () => mapBriefGuard(false, true),
  mapBriefBar,
  mapBriefExplainBack: () => mapBriefExplainBack(false),
  mapBriefExplainBackDone: () => mapBriefExplainBack(true),
  mapBriefOverturnCopied: () => mapBriefOverturn("copies"),
  mapBriefOverturnFallback: () => mapBriefOverturn("refuses"),
  mapBriefWriting,
  mapDiffSplit,
  mapDiffSplitBrief,
  mapDiffRemoval,
  mapDiffRemovalBrief,
  mapDiffLitGhost,
  mapDiffRatifyLit,
  mapDiffClosed,
  mapBriefShort,
  mapCatchUp,
  mapCatchUpWriting,
  mapCatchUpWritingStage: () => mapCatchUpStage({ kind: "writing" }, "Writing…"),
  mapCatchUpCheckingStage: () => mapCatchUpStage({ kind: "checking" }, "Checking claims…"),
  mapCatchUpFixingStage: () => mapCatchUpStage({ kind: "fixing", claims: 2 }, "Fixing 2 problems…"),
  mapCatchUpStream,
  mapCatchUpStopped,
  mapCatchUpOtherWrite,
  mapCatchUpSummarising,
  mapCatchUpBold,
  mapCatchUpCard: (): Fixture => ({ ...mapCatchUpCard(), contrast: true }),
  mapCatchUpUnwritten: (): Fixture => ({ ...mapCatchUpUnwritten(), contrast: true }),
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
  mapSheetExplained: () => mapSheetExplained(true),
  mapSheetExplainedOff: () => mapSheetExplained(false),
  mapBriefPairLight,
  mapBriefChapters,
  mapBriefChapterMid,
  mapBriefChapterLast,
  logRunning: () => logFixture("running"),
  logDone,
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
  summariesOffScan1440: summariesOffScan,
  // A store file moved aside at the start (#912).
  storeMoved,
  notRecording,
  hookBlocked,
  // What makes a connected agent show (#1552), on a map and on the free map from the scan.
  connectClosed,
  connectOpen: () => connectOpen(),
  connectDismissed: () => connectOpen(true),
  connectScan: () => connectScan(),
  connectScanOpen: () => connectScan(true),
  recording,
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
  mapProjectGone,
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
  mapFog,
  mapPreFlightPick,
  mapFogPlates,
  mapFogClear: () => mapFogPlates("reduce"),
  // The Map view busy (#311, #562): a badge on each part a session's latest turn touched, a Worker's part counting its session, a Needs-you
  // badge, and the not placed line for the one that needs Daniel (the others have no files yet, are agy, status-only Codex or ignored-only edits); a Helper and a finished session never show.
  mapBusy,
  mapSheetStill,
  // Session badges (#562): an accented badge and its open list, and the spotlight's view with a dimmed and a full Needs-you badge.
  mapBadgeList,
  // A seen Your-turn orchestrator whose Worker and Helper still run (spec #999): their parts badged in normal colours, the open list under them.
  mapNowSubagents,
  mapSpotlight,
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
  mapPanelHistory,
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
  mapPrPanelAskNarrow,
  mapPrPanelAskOffNarrow,
  mapPrPanelAskStaleNarrow,
  // A merged PR's story button (#1422): ready, muted, without gh, writing, failed, from the commit only, and Write it again.
  mapPastStoryButton,
  mapPastStoryMuted,
  mapPastStoryNoGh,
  mapPastStoryWriting,
  mapPastStoryFailed,
  mapPastStoryFailedMuted,
  mapPastStoryCommitOnly,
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
  // The free scan of a repository with no map (#760): its grey plates and lines, Draft the map muted without claude, and the layout following the payload.
  mapWeekSessions: () => mapWeekLive("sessions"),
  mapWeekGit: () => mapWeekLive("git"),
  mapWeekMist,
  mapWeekQuiet: () => mapWeekLive("quiet"),
  mapWeekScan: () => mapWeekScan(false),
  mapWeekBuild: () => mapWeekScan(true),
  mapReadyReads,
  mapScan,
  mapScanBecomesUnreadable,
  // Ready, the first mist, and reading a Personal map's catch-up to the end.
  mapPersonal,
  mapPersonalZone: () => mapPersonal(true),
  mapUnsaved,
  mapStopped,
  mapDraftSaveFailed,
  mapDraftAppeared,
  mapAppearedSwitch,
  mapScanNarrow: mapScan,
  mapScanMerge,
  // Placed for you (#1092, ticket #1100): the card's line and the list of loose folders placed by the scan's rule.
  mapScanNoPart,
  mapScanNoPartNoClaude,
  mapScanReload,
  mapScanReloadChanged,
  mapScanPlaced,
  mapScanPlacedNarrow: mapScanPlaced,
  mapScanNoClaude,
  mapScanRunsRefused,
  mapScanCost,
  mapScanCost1280: mapScanCost,
  mapScanCost1440: mapScanCost,
  mapScanCostNarrow: () => mapScanCost(true),
  mapScanSwitch,
  // Zones on the scan screen (spec #855): the open frame with Split's hints and Back to one part, and the line when an edit removes a zone,
  // with one part left or none.
  mapScanZone,
  mapScanDissolved,
  mapScanDissolvedNone,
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
  mapCheckoutNarrow: mapCheckout,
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
  mapUpdateRunsRefused,
  mapUpdateRewrites,
  mapUpdateLawFlag,
  mapUpdateRewritesNarrow: mapUpdateRewrites,
  // Light edits on a part's card and the pending edits bar (#1103).
  mapPartEdits,
  mapPartEditsNarrow: mapPartEdits,
  mapEditsBar,
  // Map menu and the agent setup card (#1282).
  mapMenu,
  mapPersonalHistory,
  mapRestore,
  mapRestoreAside: () => mapRestore(true),
  mapKeepCurrent,
  mapKeepPersonal: () => mapKeepCurrent(true),
  mapKeepCurrentNarrow: mapKeepCurrent,
} satisfies Record<string, () => Fixture>;
