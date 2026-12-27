# Changelog

All notable changes to plotkeeper's npm package. Newest first; each version's section is the notes of its GitHub Release.

## 0.14.0

### Security

- plotkeeper keeps and sends less. It keeps and sends no contents of files whose name says they hold a secret, such as `.env` or `*.pem`; a file row, a permission request and the decisions history say so, and you answer a permission with its contents in your terminal. (#1737)
- Secrets with a fixed format are replaced in what plotkeeper sends to an AI provider and in the files it copies for a background run. The page says how many were removed and of which kind. (#1737)
- **Back a law** works in a copy of the newest commit, with no Git history. Your `setup` command still sees the project's `.npmrc`; the agent does not. (#1737)
- On macOS, **Back a law** can no longer read `~/.codex` and `~/.gemini`, where Codex and Antigravity keep their logins. A check that needs one of them now fails there. (#1780)
- You can delete the diffs plotkeeper saved in a repository, in Settings. After an update plotkeeper asks once for each repository that has some. (#1737)
- When Codex writes for plotkeeper, it can no longer run commands, search the web or use your ChatGPT account's connected apps. Codex has to confirm that these are off before plotkeeper sends it anything. (#1674, #1779)

### Breaking

- A map you haven't shared moves out of your project's files into the repository's `.git` folder, by itself, and the page says so. plotkeeper 0.12.0 and earlier doesn't see it there. (#1713)
- Codex older than about 0.155.0 can't confirm that its tools are off, so its summaries stop until you update it. An error in your Codex config stops them too. (#1779)
- A session that has ended or is hidden moves to a file of its own after 7 days of silence. History still lists it and opens it. plotkeeper 0.12.0 and earlier, started on the same data folder, doesn't show those sessions. (#1529)

### Added

- **Delete permanently**, on an ended session in History or Hidden, removes it from everything plotkeeper keeps, and its saved diffs from your repositories. Your branches and commits stay. (#1521)
- **Share with the team** lists the files it will write, then puts the map in your checkout or opens a draft PR. **Make it Personal again** takes it back until a commit holds it. (#1713)
- Keep a map of your own beside your team's, and switch between them. (#1713)
- Codex can write PR explanations and Catch up. You choose who writes them in Settings, and each button names who gets your code. (#1773, #1774)
- History lists every session you had, however old, and search finds them all. (#1530, #1531)
- **Hidden** in History lists the sessions you hid, each with **Unhide**. (#1536)
- A turn that ended on an error says so, with the agent's own reason, for Claude Code, Antigravity and Qwen Code. A Claude Code session at its usage limit says it waits for the reset. (#1672)
- Antigravity's subagents show under the session that started them, from Antigravity CLI 1.5.22. (#1786)
- Links between parts for Kotlin. (#1410)

### Changed

- The map shows within seconds of a start, and what takes longer arrives in its place. (#1683)
- plotkeeper uses less memory: old sessions no longer fill it, and a day of updates no longer makes it grow. The first start after the update moves old sessions, and needs more memory than later ones. (#1529, #1718)
- After you pick another program for PR explanations, each project is asked again before anything runs by itself. (#1781)
- Drafting laws on a shared map no longer opens a PR by itself. **Open a draft PR** is a press of its own. (#1713)
- Parts of a map you haven't shared are marked as drifted when their code changes, and **Update map** covers them. (#1713)
- On the free map, each .NET project is a part of its own. (#1411)
- Settings, costs and the privacy notice speak of the agents you have, not only of Claude Code. (#1673)
- Without Claude Code, the map's instructions for your agents go into `AGENTS.md`. You now add them when you share the map. (#1671, #1713)
- `summaries.json` no longer keeps a copy of each turn's diff. The next summary removes the ones it has. (#1546)

### Fixed

- A command that failed in Codex or Antigravity no longer shows as passed. When its result isn't known, its check says **Ran**. (#1670)
- A permission you allowed in the terminal stays in the decisions history when its command fails. (#1670)
- A finished subagent no longer shows as running again when a late step arrives. (#1786)
- A hidden session no longer raises a notice. (#1536)
- **Commit map** no longer leaves a map that fails its own check over the agent instructions and CI file plotkeeper added. (#1671)
- Ctrl+C right after the start stops plotkeeper, not only its launcher. (#1771)
- On Windows, git commands start faster, and none stays behind when its agent ends. (#1664)

## 0.12.0

### Breaking

- PR explanations and map text reviews no longer start by themselves. No pull request goes to a model until you press **Explain this PR**, or turn automatic explanations on for its project. Up to 0.11.2 they were on by default. A `settings.json` that already says `prBriefs.auto: true` keeps them on. (#1485)
- `plotkeeper install` in a terminal now asks which agents to connect, and the first start's question changed with it. `plotkeeper install --yes`, or install with no terminal, no longer connects an agent you said no to: name it, as in `plotkeeper install codex`. A script that reads this output needs to expect it. (#1548)
- `plotkeeper map check` can now fail on a map that passed: it follows imports through `tsconfig.json` and `jsconfig.json` path aliases. The failure names the link to add. (#1423)

### Added

- **See your agents at work on the map.** Each agent stands on the part of your code it last read or changed, with a mark when it needs you and a small square for each changed file. It works on the free map, before any model runs. (#1556)
- Choose which agents to connect, by number or name, and connect or disconnect one later: `plotkeeper install codex`, `plotkeeper uninstall codex`. The terminal and the page say what each one needs before its sessions show. (#1548)
- A part's history shows on every map, back to the first commit, and a merged PR's story is written when you ask for it. (#1271)
- What you haven't looked at yet also shows on a map kept on your machine. (#1371)
- A new map offers one merged PR to try an explanation on. (#1485)
- The free map cuts your code by size, up to 15 parts where it can, and knows 22 more languages. (#1403)
- Links between parts for Elixir. (#1451)
- Resize a part from any side. (#1498)
- Antigravity CLI can write summaries again, with its file, shell and MCP tools refused. (#1260)

### Changed

- The first map is one canvas from the first scan until it is ready, and you can explore it while its checks run. (#1360, #1471)
- **Allow** shows the edit or the new file it allows. (#1432)
- Long names show whole on large maps, and links are easier to see. (#1452)
- Every button that starts a model run says what it uses: your plan, or a price. (#1272)
- The build's time and price follow the size of your map. (#1409)
- **Delete** on a session is now **Hide**, and cleared sessions stay in History. (#1524)
- Uninstall asks before it deletes saved diffs, and says what it kept. (#1443)

### Fixed

- An upgrade or a break of over 30 days no longer loses your sessions. A saved state this version can't read is set aside, not overwritten. (#1522)
- Finding what changed no longer stalls the page, and sees changes in large files. (#1525)
- Claude Code's summary runs leave no transcript behind. (#1526)
- After a failed login or a usage limit, **Retry** runs once you have logged in, and **Resume** says how many runs it starts. (#1433)
- A summary knows the questions you answered, and no longer lists them as open. (#1431)
- Codex: "Needs you" shows for its questions, ends when the approved command does, and its subagents no longer open turns of their own. (#1430, #1435, #1463, #1601)
- The free map keeps folders such as `api/`, `client/` and `server/` that it used to leave out as copies. (#1409)
- A `settings.json` with a comment after a trailing comma no longer falls back to the defaults. (#1503)
- A press on a fold is no longer lost when the page redraws at that moment. (#1616, #1621)
- A running subagent's log shows new entries as they come. (#1643)
- A map written by a newer plotkeeper asks you to update, not to change the map. (#1520)
- A map or workspace file with a very long pattern no longer stops plotkeeper. (#1602)

## 0.11.2

### Fixed

- **Explore this** on Windows builds its micro-world. The page check read the page, the project's code and its own log as the Windows code page instead of UTF-8, and failed on common characters such as ” or ␣, or on a home folder whose name holds one. (#1391)
- **Explore this** fails less often on a quoted passage of code: the run is told that a passage ends on a later line than it starts, and that one line is cited on its own. (#1394)

## 0.11.1

### Fixed

- **Build my map** no longer fails on a project whose code is all in one folder, such as `src/` beside a root `package.json`. It used to take that folder for a copy of another project, leave it out, and end with no parts. (#1356)
- Back a law on a map that isn't in Git yet now says what to do: track the map with Git, then commit and push it. It used to answer with a server error. (#1357)
- On Linux systems whose AppArmor stops Claude Code's sandbox from running commands, such as Ubuntu 26.04, Back a law is now refused before it starts, with the reason. It used to start and fail. Runs without a shell keep working there. (#1329)
- When the map opens and the session panel closes, a map being drafted now recentres right away. Its parts no longer jump sideways later, for example at Stop. (#1383)

## 0.11.0

### Security

- On Linux, a background run's commands could read a denied file such as `~/.claude.json` if another program saved that file during the run, which every running Claude Code session does with that one. Runs that use a shell (Back a law) now hide your whole home folder and let back only the toolchains they need. (#1306, #1328)
- A Claude Code version that failed plotkeeper's sandbox gate now refuses background runs. On Linux, Back a law runs only on a version that passed the gate there, 2.1.353 so far; a newer one waits for the daily gate. (#1302, #1313, #1340)
- A background run's copy of your project holds no link that points outside it. (#1304)
- Writers that call an API with your key never follow a redirect. (#1234)

### Added

- **Build my map**: one click in a repository without a map ends on a live map, with this week's changes on it. No Finish, laws or setup the first time. The map is kept on your machine and hidden from Git; **Track with Git**, **Start over** and **Restore** are in its ⋯ menu, and **Stop** keeps the parts already written. (#1268, #1305)
- Windows: map text reviews, Build my map, Update map, Law draft and Explore this run in the background. Windows has no OS sandbox, so these runs get no shell, and Claude Code's own permission rules keep their file tools away from your credential folders and plotkeeper's data. Back a law needs a shell and is refused on Windows: run plotkeeper inside WSL2 for it. (#1297, #1298, #1314, #1317, #1321)
- Windows records Qwen Code, Cline, agy, OpenCode and Copilot CLI, and Copilot CLI can write summaries. (#1242, #1258)
- Windows keeps saved API keys in the Credential Manager. (#1230)
- Open in editor works on Windows. (#1228)
- **Draft laws** proposes laws for one part of a map you have already saved. (#1227)

### Changed

- agy no longer writes summaries on any platform: asked to, it wrote a file outside its folder. Pick another writer in Settings. (#1254, #1258)

### Fixed

- A part's catch-up shows while it is still being written. (#1231)
- Qwen Code's failed turns are matched to the right session. (#1309)
- agy's hook starts on Windows from a home folder whose path holds `%`. (#1310)

## 0.10.0

### Breaking

- `plotkeeper install`, and the first start's question before it wires your agents, now begin with three lines: what stays on your machine, what is sent by default, and the privacy policy's address. A script that reads this output needs to expect them. (#1211)

### Added

- One switch in Settings turns off automatic PR briefs and map text reviews. Opening a brief or pressing **Review map text** still runs one. They stay on by default, but a `settings.json` that plotkeeper can't parse now turns them off. (#1211)

### Changed

- Map text review and First map runs, Update map's included, use Claude's 5-minute prompt cache, which should make them cost less of your plan. (#1222)

## 0.9.1

### Breaking

- The event log moves from one `events.jsonl` into a file per day under `events/`. The first start converts the old log once. A script that reads `events.jsonl` needs to read the new files. (#1079)

### Added

- Windows preview, x64 and arm64: `npx plotkeeper` records Claude Code, Codex and Cursor, and Claude Code or Codex can write summaries. The programs are unsigned, so Smart App Control may block them, and the page says so when Windows blocks a hook. Not on Windows yet: the other agents, background runs, Draft the map, saved API keys, Jump and Open in editor. (#1127, #1165, #1176, #1178)
- A planning or triage session's questions can be answered from the page, one by one in a full-size view with each option's outcome and the agent's recommendation. Send them to the terminal, or copy them. (#987, #1007, #1066, #1080)
- Timeline mode replaces Replay: step through a session's turns and steps while the map follows. (#1091)
- The session panel shows what each part does now and what changed since you looked. At Your turn it leads with the Headline, what's next, what was done, and a box that sends a reply. (#1028, #1070)
- First map places loose files for you, with a reason for each, and ends in one Finish. Afterwards the map says when new files or drifted parts need a look, and Update map rewrites only what you keep. (#1109)
- Arrange the map: select, move and resize parts, fit it to the window, and undo. (#1124)
- Every background run shows about what it will take from your plan before you start it, and what it took after. (#1071, #1131)
- A part's sheet lists what past turns ruled out. This adds one call to your summaries' writer for each turn it summarises. `plotkeeper ruled-out <session>` does the same for a past session. (#1140)
- `plotkeeper map check`, PR briefs and Ratify point out a map change that made a failing check pass. The check's exit codes are unchanged. (#1146, #1148)

### Changed

- A calmer screen: full strength goes to what needs you, what failed and the next thing to do. Part, zone and session panels lead with one thing and fold the rest. (#1016, #1034, #1174)
- plotkeeper restarts faster, and the map draws at once from local data. (#1079, #1084)
- A Map draft rewrites a flagged part once by itself, then asks only about what is still flagged. (#997)
- The map shows where a session's background subagents are working now. (#1008)
- Esc closes one layer at a time, focus returns to where it was, and a press outside the left panel closes it. (#995, #1043)
- The Background runs area can be closed, and leaves with its last run. (#1090)
- A part catch-up is written only when you press **Catch up**, and takes about 30 seconds. (#1191)
- A map text review starts by itself only for a PR that changes map text. (#1191)
- A part whose text a check flagged stays marked as drifted until a check supports the text, and its sheet says why. Moving files in or out of a part marks it too. (#1191)
- The README links a privacy policy. (#1190)

### Fixed

- A Map draft with files in no part can be finished: it lists them, and you place them or leave them off. (#1030)
- A Cursor edit made right after reading the same file is no longer lost. (#1178)
- Pre-flight says when it couldn't read the open issues, and a long permission command wraps and scrolls. (#1051)
- A first scan's proposed parts look proposed, and switching project closes History and Settings. (#1010)
- Discard no longer fails when a run has just ended. (#1175)

## 0.8.0

### Added

- The "Ready for review" tray lists one row per PR, and every way into a brief opens the PR panel: the whole PR in one list, with its chapters playing on the map beside it. (#966)

### Changed

- The Map draft panel shown while a first map is drafted matches the PR panel: a status line with an estimate of the time left, a list of parts that each open their editor, and failed groups under "Needs you". (#991)
- A subagent's log header is a breadcrumb back to its session, with the full name on its own line instead of cut short. (#988)
- The README links to plotkeeper.dev. (#981)

### Fixed

- A turn summary's reported line says "Agent says:" once, not twice. (#980)
- The README no longer says the page's token is per run; it is kept across restarts. (#933)

## 0.7.0

### Added

- Claude Code's plans and questions can be answered from plotkeeper while the terminal dialog stays open, and the first answer wins. A waiting plan opens as a plan view, with its steps and the parts it plans to touch lit on the map. Approve it into auto or default mode, or send it back with a note. (#928)
- plotkeeper is a switchboard. "Open in <app>" and `J` jump to a session's terminal (Herdr). Open in editor opens a turn's files, a brief's files and a part's files in Zed, Cursor, VS Code or a JetBrains IDE. plotkeeper installs as an app window with a Dock badge counting who needs you. `plotkeeper statusline` puts a link to the session's page in Claude Code's status line. (#890)
- Zones: a map can group parts into a named zone, drawn closed as one plate or opened in place with its parts. `plotkeeper map check` checks zones, and briefs, Ratify and Map diff show them. (#848)
- First map: Split by subfolders on the scan screen makes a zone, and the draft writes each zone's caption and purpose. (#871)
- Codex, Antigravity, Qwen Code and Cline sessions show their context size, and Antigravity, Qwen Code, Copilot and Cline turns list the files they changed. Copilot CLI, Antigravity and Cline sessions show "needs you" when the agent asks you something. (#864)

### Changed

- A link to plotkeeper now stays valid across restarts, and its cookie lasts 400 days. A tab opened before this version needs to be reopened from plotkeeper's link once. (#890)
- A session with no agent process to watch, such as an OpenCode or Antigravity session, ends after 24 hours with no events instead of staying in the list forever. (#870)
- `plotkeeper install` goes on past an agent it can't wire, names it, and exits non-zero. (#920)
- A tab left open across a restart says "plotkeeper restarted — this tab is out of date", with Reload, and a lost connection says it is retrying. (#920)
- The npm page's pictures show today's plotkeeper, including a PR brief playing on the map, and its homepage is plotkeeper.dev. (#921, #927)

### Fixed

- On Linux, a turn's files no longer miss an edit that kept the file's size. (#926)
- Folders an older plotkeeper saved as projects of their own are folded into their repository at start. (#872)
- A cancelled or orphaned background run no longer leaves its harness running. (#920)
- A corrupt saved file is set aside, and plotkeeper starts without it instead of refusing to start. (#920)
- Turn records are written whole, so two hooks at once no longer break one. (#920)
- An OpenCode session survives a bad event and reconnects when its stream ends. (#920)
- `gh`, Keychain and `cargo metadata` lookups time out instead of hanging. (#920)
- First map: a zone whose text failed to write shows Retry instead of being accepted blank. (#920)

## 0.6.0

### Added

- First map: in a repository with no `system-map.json`, the map shows a free scan of its parts and drafts a map with your `claude` in about a minute, with a reviewer checking each group's text. Before drafting you can leave out the folders it recommends, or give the job to your own agent. You review the draft, then write `system-map.json` to your checkout or open a draft PR. Keep it current gives you a line for your agents and a CI step that keep the map true. Until the map is committed, the map and PR briefs read it from your checkout or the pending PR. (#776, #798, #830)
- `plotkeeper map check` checks a repository's map at the prompt or in CI (`--json`, `--root`, `--commit`), exiting 0 on pass, 1 on fail and 2 on error. (#776)
- Starting `plotkeeper` in a git repository shows that repository, with no agent run first. A second `plotkeeper` started while one runs opens the page on its repository. (#776)
- `plotkeeper install` records Cline sessions through a Cline plugin, and a headless `cline` run's reply is the answer it showed. (#747, #781)
- An OpenCode session shows its subagents, each named by its task with its calls and reply. A wake-up names the subagents whose results it took, and a subagent whose result failed ends failed. (#742, #791)
- An OpenCode turn lists the files it changed, and an OpenCode session shows its context size. (#746, #752, #787)
- The map can read C and C++ includes: add `c-includes` to your map's `extractors`. (#814)
- A background run on a Claude Code version the sandbox gate has not passed on still starts, and its row says so. (#796)

### Changed

- The map's "N not placed" list is one line that counts only the sessions off the map that need you, and pressing it opens the next one. (#745)
- While any hint is open, moving to another control anywhere on the page shows its hint at once. (#743)
- A background run's tools can no longer write into Claude Code's shared temp folder, where every session keeps its scratchpad. (#789)
- The session list holds new subagent rows still while the pointer is in it, but a row that needs you shows at once. (#836)
- Settings is a gear, and a bigger target. (#836)
- The npm page names all eight supported agents, the summary writers, the map languages and the platforms. (#851)

### Fixed

- Ask and a turn's files count edits by Qwen Code, Copilot, Antigravity and OpenCode, and a failed edit no longer claims its file. (#739)
- Copilot in VS Code turns get their reply and summary, and Copilot's terminal commands and patch edits count as commands and edits. (#749)
- A pasted prompt shows its text on its turn instead of a `<pasted_content>` tag. (#836)
- A part's purpose and a folded turn line show their Markdown formatted instead of raw `**` and backticks. (#836)
- Subagent chips no longer squeeze their status out or cut their kind mid-word, and the proof drawer no longer scrolls sideways. (#836)
- Dismiss right after a proof shows Proven is no longer refused as "still checking". (#846)
- A background run whose launcher died no longer leaves its temp folder behind. (#782)

## 0.5.0

### Added

- plotkeeper runs on Linux, x86_64 and arm64. `npx plotkeeper` runs the binary for your platform, data lives in the XDG folders, API keys are kept in the Secret Service, and shortcuts use Ctrl. Background runs need bubblewrap and socat. (#714)
- `plotkeeper install` records OpenCode sessions through a plugin in `~/.config/opencode/plugins/`, and leaves your OpenCode config untouched. (#716)
- A session's row shows a mark when its PR brief is waiting, and pressing the mark opens the brief on the map. (#688)
- Ratify's map text review also asks "Still true?" of unchanged map text on the parts a PR touched, with Accept and Overturn. (#715)
- A PR's brief plays on a map diff. It shows today's map with the PR's changes: parts it adds marked "New", parts it removes as struck-through "Gone", edited parts marked "Edited", and links it adds or removes. Ratify gets a map text review that flags map text the code doesn't back, and it shows whether the map check passes at the PR's head. A PR that only changes the map gets a short brief, even without `claude`. (#657)
- A part's sheet leads with a catch-up card: how many changes landed since you last caught up, with "Catch up" and "I know this". Catch-ups are written when a turn ends, so one is ready when you open the map. The purpose is cut to two lines and the sections fold, each showing a short value and staying open or closed as you left it. (#651)
- The map can read Java, Python, PHP, Dart and .NET imports: add `java-imports`, `python-imports`, `php-imports`, `dart-imports` or `dotnet-projects` to your map's `extractors`. (#614, #615, #660, #649, #632)

### Changed

- The session list holds still under the pointer. A session keeps the project it started in, so a `cd` no longer makes a new project. Temporary and deleted folders leave the list. A project header's chevron folds the group, and its name opens the map. (#692)
- The story panel holds still while it updates, and a side question's answer stays with its turn. A turn woken by a background task reads "Woken by" instead of looking like your prompt. (#686)
- The npm page names Antigravity CLI and is easier to find in search. (#693)
- Every hover shows one page-wide hint in place of the browser's tooltip. It opens on keyboard focus too, closes with Esc, and says why an unavailable button can't be used. (#591)
- The wheel zooms the map more gently. The map head has a Fit button, and the "N not placed" list, toasts, Pre-flight and the Ready-for-review tray no longer get in the way of the side area or the left panel. (#680)
- The left panel's header reads "Running · auto mode" and "est. up to 12m left", and says when a run is past its estimate. (#680)

### Fixed

- A queued prompt shows on its own turn instead of "No prompt". (#686)
- `python-imports` reads Python configs in paths the map ignores, so their source roots still count. (#685)
- A background run's check, setup or harness that times out or is cancelled no longer leaves processes running. (#616)

## 0.3.0

### Breaking

- When auto mode blocks a command, you now answer it in your agent as usual. The Allow/Decline card is gone, and `plotkeeper install` no longer wires the hook behind it. The session shows as needing you until it moves on. (#574)

### Added

- The page explains itself. A ? toggle adds a line to each heading of a part's sheet and each brief step, and a tip shows while an agent runs. Empty screens say what will appear, and after an upgrade a notice links to what's new. (#543)
- The map and a session's story link up. The parts a session touched in the last 7 days are marked, and hovering a turn lights its parts. A part's sheet lists "This session here". One badge per part, counting its sessions, replaces the per-session chips. (#564)
- For each import link a PR adds, its brief shows where those imports are, with a click to the code at the PR's head. (#566)
- The map can read Go imports: add `go-imports` to your map's `extractors`. (#583)

### Changed

- The TypeScript import reader skips comments, strings and test files, and follows workspace packages and re-export index files, so the map's links match your code more closely. (#547, #563)
- The panel closes with a × on its header's line. (#573)
- A crash now stops plotkeeper, and restarting it is safe. (#558)

### Fixed

- The map's lines and labels no longer show through the Background runs and Ready-for-review boxes. (#567, #573)
- A hand edit of `settings.json` or `keymap.json` reaches the open page, and your next save from the page succeeds. (#558)
- Server errors show on the page. (#558)
- git and gh calls never wait on a prompt and stop at a deadline, so Back a law and lookups can't hang. (#558)
- `plotkeeper install` writes `~/.zshrc` and the Codex and Cursor hook files atomically and keeps symlinks as symlinks. (#558)

## 0.2.0

### Added

- After a new push to a PR you've read, its brief shows only what changed since your read ("Since you read"), or keeps your read when the push touched nothing on your map, with the full brief one click away. (#518)
- A PR's brief says when its facts are partial (a cut diff, a failed claim check, a language with no import reader) and when `main` has moved since the PR's base, so you know what it couldn't see. (#518)
- Each brief step has "See the code" for that step's parts and a copy icon on "Could break" that writes a ready prompt, and a part's fog, stale or broken mark says why and from which PR. (#518)

### Changed

- The brief's "Also touched" step groups files by kind (no part, tests, config and build, docs, ignored, other), so the leftovers are easier to scan. (#518)
- A part's sheet leads with a short purpose, then what it holds with its key files, then who it talks to and why, and the map draws one line per pair of parts. (#500)

## 0.1.2

### Added

- The npm page shows plotkeeper's README and the package ships its LICENSE, so you can read what it does before installing. (#507)

### Changed

- The map's "not placed" list is one line, "N not placed", that opens on a click, so agents joining and leaving no longer move an open part sheet. (#505)

## 0.1.1

### Changed

- A plain wheel or two-finger scroll over the map zooms around the pointer, with no ⌘ needed. (#470)
- The list of agents not placed on the map leads the side column, so an open part sheet never pushes it down over a part. (#468)

### Fixed

- Status lines of background runs, ratify and micro-worlds are announced once by screen readers, not again at every redraw. (#468)

## 0.1.0

### Added

- First release on npm: `npx plotkeeper` lists the agents it found, asks once before wiring their hooks and opens the page. (#442)
- The page records Claude Code, Codex, agy and Cursor sessions, writes a Headline for each turn and a brief for each ready PR, on your own `claude -p` subscription. (#376)
- The page is keyboard-reachable, with named controls, readable contrast and confirmations before destructive actions. (#464)
