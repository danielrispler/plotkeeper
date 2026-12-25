# The shared snap browser: the proof

The proof of spec #1575 (ticket #1582), run on 24 December 2026: the runner that renders every fixture in one shared browser (`npm run snap:shared`, #1579) may replace the one that starts a Chrome per fixture (`npm run snap:all` before #1583).

Everything here is **verified** by the runs it names. The scripts and raw output are in `local-evidence/2026-12-24-faster-checks/` on Daniel's machine.

## Result

- **42 planted bugs:** both runners catch every one, in exactly the same fixtures.
- **30 clean runs in a row on the Mac and 30 on GitHub's Ubuntu**, all 536 fixtures each time.
- **Time of the render on Ubuntu:** median 167.5 s, slowest 196 s. The whole job, with its setup, took 3 min 8 s on #1581's last commit.

## Planted bugs

Each bug was put into a copy of the built page (or the runner's page script) for a moment, and the named fixtures were rendered in both runners, each at its own size. In every row the two runners fail the same fixtures. The line is the first one the new runner gives. No planted bug is in the repository: all were made in scratch copies.

### Scripted: a condition or key in the page turned around

| Broken | Fixtures that fail, in both runners | The first line the new runner gives |
|---|---|---|
| `map-update.js:150`: `if (now.busy)` turned around | `mapUpdateRunsRefused`, `mapUpdateNoClaude`, `mapUpdateEstimateNarrow`, `mapUpdateEstimate`, `mapStopped` | Update map gives the wrong reason: undefined |
| `map-update.js:23`: `if (project)` turned around | `mapUpdateRunsRefused`, `mapUpdateNoClaude`, `mapUpdateEstimate`, `mapUpdateRewrites`, `mapUpdateEstimateNarrow` | Update map gives the wrong reason: undefined |
| `map-progress.js:56`: `if (before?.[0] === "checking" && group.state === "done")` turned around | `mapUpdateRunsRefused`, `mapUpdateNoClaude`, `mapSheetNotVerified`, `mapUpdateEstimate`, `mapUpdateEstimateNarrow` | Uncaught (in promise) TypeError: Cannot read properties of undefined (reading '1') |
| `map-brief-model.js:206`: `if (kind === "no_pr")` turned around | `mapPastStoryCommitOnly` | the line under the title: Written from the commit and diff only, without the PR's descript |
| `pr-panel-model.js:37`: `if (brief && !brief.brief.short)` turned around | `mapPastStoryButton`, `mapPastStoryMuted`, `mapPastStoryNoGh` | the button: undefined |
| `pr-panel.js:307`: `if (!cost)` turned around | `mapPastStoryButton`, `mapPrPanelAskNarrow`, `mapPastStoryFailedMuted`, `mapPrPanelAskOffNarrow`, `mapPrPanelAskStaleNarrow`, `mapPastStoryMuted`, `mapPastStoryAgain` | the cost line: undefined |
| `pr-panel.js:351`: `if (!ask.question)` turned around | `mapPrPanelAskNarrow`, `mapPrPanelAskStaleNarrow`, `mapPrPanelAskOffNarrow` | the choices: Explain this PR |
| `pr-panel.js:149`: `if (!wanted() \|\| shown !== at)` turned around | `mapPastStoryButton`, `mapPrPanelAskNarrow`, `mapPastStoryFailedMuted`, `mapPastStoryCommitOnly`, `launchReview`, `mapPrPanelPlaying`, `mapPrPanelPlayingNarrow` | the button: undefined |
| `pr-panel.js:400`: `if (story.note)` turned around | `mapPastStoryButton`, `mapPastStoryNoGh` | a gh note with an account |
| `rounds.js:403`: `if (showing === keyOf(round))` turned around | `railRoundBusy`, `railRoundSent`, `railRoundAcceptAll` | the status line is Send is off: Checking the terminal… |
| `decisions.js:68`: `if (!note)` turned around | `railRoundBusy`, `railRoundRow`, `railRoundFull`, `railRoundStep`, `railRoundCardB`, `railRoundCardEmpty`, `railRoundCardUnmatched` | Uncaught (in promise) TypeError: Cannot read properties of undefined (reading 'state') |
| `plan-view.js:38`: `if (session !== undefined)` turned around | `railPlanTerminal`, `railPlanApproved` | the script threw: Error: no plan view |
| `plan-rules.js:43`: `if (f)` turned around | `railPlanTerminal`, `railPlanTimedOut`, `railPlanAsk`, `railPlanWithPermission`, `railPlanRefused` | Uncaught TypeError: Cannot read properties of null (reading '1') |
| `plan-rules.js:130`: `if (/^files to modify$/i.test(s.title))` turned around | `railPlanTerminal`, `railPlanAsk`, `railPlanTimedOut`, `railPlanWithPermission`, `railPlanRefused` | the step rail holds 1 |
| `map-brief.js:464`: `if (briefOpen())` turned around | `mapCatchUpWritingStage`, `mapCatchUpCheckingStage`, `mapCatchUpFixingStage`, `mapBriefWriting`, `mapCatchUpWriting`, `mapCatchUpStopped` | the waiting card is not shown |
| `map-catch-up.js:53`: `if (stage?.kind === "checking")` turned around | `mapCatchUpCheckingStage`, `mapCatchUpWritingStage`, `mapCatchUpFixingStage`, `mapCatchUpWriting`, `mapCatchUpOlder`, `mapCatchUpStopped` | the stage reads: Writing… |
| `map-brief.js:292`: `if (got.draft)` turned around | `mapCatchUpWritingStage`, `mapCatchUpCheckingStage`, `mapCatchUpFixingStage`, `mapCatchUpWriting`, `mapCatchUpStopped`, `mapCatchUpStream` | Uncaught (in promise) TypeError: Cannot read properties of undefined (reading 'catch_up') |
| `timeline.js:146`: the key `"ArrowRight"` is another | `launchReplay`, `launchTimeline`, `mapSessionPanelTimelineRunningAgent`, `mapSessionPanelTimelineFailedStep`, `mapSessionPanelTimelineKeys`, `mapSessionPanelTimelineOpenStep` | → goes to Turn 4 of 9, not Turn 4 of 9 · step 1 of 2 |
| `timeline-model.js:34`: `if (!file)` turned around | `launchReplay`, `launchTimeline`, `mapSessionPanelTimeline`, `mapSessionPanelTimelineNeighbour`, `mapSessionPanelTimelineKeys`, `mapSessionPanelTimelineSubagents` | Uncaught (in promise) TypeError: Cannot read properties of null (reading 'slice') |
| `timeline-model.js:12`: `if (asked >= 0)` turned around | `launchReplay`, `launchTimeline`, `mapSessionPanelTimelineNoMap`, `mapSessionPanelTimelineNeighbour`, `mapSessionPanelTimeline`, `mapSessionPanelTimelineKeys` | ▶ entered at |
| `pr-panel-model.js:32`: `if (past.state === "failed")` turned around | `mapPastStoryFailedMuted`, `mapPastStoryButton`, `mapPastStoryCommitOnly`, `mapPastStoryNoGh`, `mapPastStoryFailed`, `mapPastStoryAgain` | the muted Try again |
| `writers.js:407`: `if (list === null)` turned around | `writersUnread` | no failed-read line: Looking for writers… |
| `writers.js:461`: `if (list && !testing)` turned around | `writersUnread`, `writersBriefsNeedClaudeNarrow`, `writersBriefsNeedClaude` | Uncaught TypeError: Cannot read properties of null (reading 'summaries_on') |
| `settings.js:131`: `if (value === undefined \|\| typeof value === typeof fallback)` turned around | `writersBriefsNeedClaudeNarrow`, `mapSheetExplainedOff`, `writersBriefsNeedClaude`, `mapBriefExplainedOff`, `mapPrPanelAskOffNarrow`, `mapTalksToStill` | the model in effect is not shown |

### Aimed at one behaviour

| Broken | Fixtures that fail, in both runners | The first line the new runner gives |
|---|---|---|
| Map-sheet part muted: draft?.muted_parts ignored | `mapSheetDraftLawsPartMuted` | the Draft laws availability is wrong |
| A broken part has no mark | `mapBroken`, `mapBrokenSheet`, `mapProof`, `mapBrokenLog` | the broken-law mark is on |
| A broken part's plate has no class | `mapZoneMarks` | Terminals lacks the broken law's dot and rim |
| A brief step's title | `mapBriefStart`, `mapBriefSince` | first step |
| Map runs: the total | `mapRunsTotal` | the area draws Background runs7-day cost× |
| The Test that could not run | `writersTestUnrun` | a Test that could not run says nothing: Failed: Planted: the server is down |
| Frame mode's call is gone | `snapFrames` | the script threw: ReferenceError: __snapFrame is not defined |
| Not recording shows while wired | `recording`, `connectOpen`, `connectClosed` | a not-recording line is on the page |
| The blocked hook's words | `hookBlocked` | recording status: |

### For the hover check

| Broken | Fixtures that fail, in both runners | The first line the new runner gives |
|---|---|---|
| The tray's dismiss has no hint | `mapTrayMergedAlone` | hover: no hover on button.quiet.small.btn "×" |
| A hint repeats its button's label | `mapHistoryShowOlder`, `mapHistoryLookFurther` | hover: repeats its label on button.quiet.hist-more.btn "Show older" |
| A title is left on a plate | `mapCheckout`, `mapFog`, `mapSheetFocus` | hover: a title is left on button.btn.plate-open "CoreTurns events into session state" |
| A hinted control the pointer cannot reach | `mapSheetHereNow`, `mapSheetStill`, `mapSheetFocus` | hover: out of the pointer's reach on button.btn.quiet.sheet-resize "" |
| An avatar's tag stays closed | `mapAgentDense`, `mapPartKeys` | hover: no tag over button.avatar.btn.found.tagged "" Portal keeps the cart: needs you |

### For the contrast check

| Broken | Fixtures that fail, in both runners | The first line the new runner gives |
|---|---|---|
| The quiet text is too dark | `mapSheetHereNow`, `mapLegend`, `writersOpenAI`, `mapPreFlight` | contrast: 2.57 < 4.5 on span.name "plotkeeper" |
| One line of a dialog is too dark | `writersOpenAI` | contrast: 2.26 < 4.5 on p.writer-hint "The program that writes the turn summari" |
| A brief's title is too dark | `mapBriefStory`, `mapBriefPickRight` | contrast: 1.96 < 4.5 on h3.brief-title "A new head only marks the brief stale" |
| A plate's name on its fog is too dark | `mapFog`, `mapFogPlates`, `mapQuiet` | contrast: 2.17 < 4.4 on span.plate-name "Core" |

Two first attempts showed a difference or no failure, and neither was the runner's fault:

- `mapPrPanelAskOffNarrow` failed only in the new runner while the old one drew it at the default size: `snap:all` gives a fixture its own size through `SNAP_SIZE`, and `npm run snap <fixture>` does not.
- Two plants changed nothing that any fixture could see (a class the page sets again elsewhere, and a hint on a button whose text says the same). They were aimed again and are in the table as they ran then.

## 30 runs on GitHub's Ubuntu

Ten jobs at once, three runs in a row in each ([the run](https://github.com/danielrispler/plotkeeper/actions/runs/51658786141), 24 December 2026, times in UTC). All 30 passed.

| Job | Start | Render, s |
|---|---|---|
| 1 | 20:09 | 171, 173, 171 |
| 2 | 20:09 | 185, 183, 183 |
| 3 | 20:09 | 155, 156, 155 |
| 4 | 20:09 | 187, 185, 185 |
| 5 | 20:09 | 151, 151, 152 |
| 6 | 20:09 | 190, 184, 187 |
| 7 | 20:09 | 154, 153, 153 |
| 8 | 20:09 | 154, 153, 154 |
| 9 | 20:09 | 195, 194, 196 |
| 10 | 20:09 | 163, 164, 164 |

## 30 runs on the Mac

A 10-core Mac, 24 December 2026, times in UTC. `npm run check` ran beside some of them. The last ten ran beside 8 busy processes. All 30 passed.

| Run | Beside | End | Load average | Render, s |
|---|---|---|---|---|
| 1 | the machine as it was | 20:10 | 8.38 | 73 |
| 2 | the machine as it was | 20:11 | 11.04 | 73 |
| 3 | the machine as it was | 20:12 | 10.54 | 72 |
| 4 | the machine as it was | 20:13 | 8.19 | 72 |
| 5 | the machine as it was | 20:14 | 9.94 | 72 |
| 6 | the machine as it was | 20:16 | 10.54 | 73 |
| 7 | the machine as it was | 20:17 | 11.02 | 72 |
| 8 | the machine as it was | 20:18 | 7.50 | 73 |
| 9 | the machine as it was | 20:19 | 7.15 | 72 |
| 10 | the machine as it was | 20:20 | 4.82 | 72 |
| 11 | the machine as it was | 20:22 | 8.17 | 72 |
| 12 | the machine as it was | 20:23 | 7.69 | 72 |
| 13 | the machine as it was | 20:24 | 10.66 | 73 |
| 14 | the machine as it was | 20:25 | 9.47 | 73 |
| 15 | the machine as it was | 20:27 | 13.47 | 73 |
| 16 | the machine as it was | 20:28 | 11.30 | 73 |
| 17 | the machine as it was | 20:29 | 9.94 | 72 |
| 18 | the machine as it was | 20:30 | 11.11 | 73 |
| 19 | the machine as it was | 20:31 | 10.12 | 73 |
| 20 | the machine as it was | 20:33 | 10.37 | 72 |
| 21 | 8 busy processes | 20:35 | 11.86 | 76 |
| 22 | 8 busy processes | 20:36 | 13.12 | 76 |
| 23 | 8 busy processes | 20:37 | 14.76 | 77 |
| 24 | 8 busy processes | 20:38 | 14.81 | 76 |
| 25 | 8 busy processes | 20:40 | 13.26 | 76 |
| 26 | 8 busy processes | 20:41 | 15.14 | 76 |
| 27 | 8 busy processes | 20:42 | 13.67 | 76 |
| 28 | 8 busy processes | 20:44 | 16.88 | 76 |
| 29 | 8 busy processes | 20:45 | 15.61 | 76 |
| 30 | 8 busy processes | 20:46 | 14.74 | 76 |

Median 72.5 s for the first 20 and 76 s for the last ten.

## What started a count again

| Where | What failed | Cause | Fix (all in #1581) |
|---|---|---|---|
| Ubuntu, 3 of the first 30 runs | `mapResizeBandTouch` | While any hint is open the next one opens at once, and it lay over the agent the fixture was about to drag | The two band fixtures check their hint first, and then no hint opens while they press |
| Mac, runs 2 and 22 of the second count | `mapResizeBand`, `mapResizeBandTouch` | A first fix waited for the hints to close, and one stays open while its control has the focus | The same |

The first Mac count was stopped after 6 clean runs, since the fixture changed.

## macOS CI

On GitHub's Macs a page on virtual time could stop for good in the middle of a real press. It happened to nine fixtures, a different one or two in most runs, and neither on Daniel's Mac nor on Ubuntu. The cause, found in #1583 (**verified** there by a trial that logged each stopped page):

- The page waits for an answer that the runner has sent. Chrome counts that request as open, holds virtual time while any request is open, and delivers the answer only once time moves.
- Giving the page more time woke none that stood so. Letting time move for a moment without waiting for requests woke every one it was tried on.

The runner now does the latter to a page that stands still while no answer is owed to it, and says at its end which pages that were and how often. Two self-check pages, whose answer is held on purpose, prove that such a page goes on and still reports its failures.

That does not save a fixture with many real presses. On virtual time a single mouse move there could also wait up to 15 s and more for Chrome to take it, in the headless shell as in full Chrome, so `mapResize`, with its 154 inputs, ran past 90 s in all 31 runs tried, alone in the browser. Only with Chrome's frame-rate limit off did it pass (3 of 3, in 50 to 54 s), and with that the self-check fails. Why Chrome holds such a move back is **unknown**. It is not the display's timing, the GPU, a sleeping screen or a slow machine alone: each was tried ([one](https://github.com/danielrispler/plotkeeper/actions/runs/51688236075), [two](https://github.com/danielrispler/plotkeeper/actions/runs/51692813297)). On the real clock no input waited longer than 0.8 s, and `mapResize` took 26 to 40 s in 6 of 6 runs.

So `mapResize` and `mapArrange` stay on the real clock. Two things had failed them there:

- With 5 pages at once on 3 cores, `mapResize` took 88 to 108 s of its 90. GitHub's Macs now draw 3 at once.
- `mapArrange` waited for set times, which were too short on a slow Mac. It now waits for each save and for the map to stand still. It also had to press Undo within 400 ms of a pan, before the page saves the camera, and failed 2 of 10 runs where the Mac was later than that. The fixture now holds that save, and checks that Undo takes it back.

<!-- A line for the proof of #1585, never to merge. -->
