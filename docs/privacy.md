# Privacy policy

Last updated: 29 December 2026

plotkeeper runs on your computer. It has no account, no telemetry, no analytics, no crash reports and no update check, and the project runs no server that receives your data.

It does send some of your work to other companies: the AI provider that writes its texts, and GitHub. **PR briefs send code to the provider of the program you picked for them, Claude Code or Codex. Map text reviews send code to the provider behind Claude Code. Both are off until you press for one PR or turn them on for a project.** This page lists everything that is sent, and when.

## What stays on your computer

- **The record of your sessions.** Hooks in your coding agents write each event to files in plotkeeper's data folder: your prompts, the agents' replies, the tools they used, commands with the end of their output, and file paths and changes (not the contents of a [secret-named file](#what-is-never-kept-or-sent)). plotkeeper also reads the transcripts your agents keep on your disk, and passes over what one holds from before it knew the session: a session already running when you installed plotkeeper starts with no earlier reply, and one it first meets at a resume or a fork is read from your next prompt on. From the session file Codex keeps in `~/.codex/sessions` it takes when and how a turn ended and, if it failed, Codex's error on one line, with [secrets](#what-is-never-kept-or-sent) replaced, and which subagents it started and when and how they ended, besides a command's exit code and the size of the context. It also notes Codex's version and, once for each version, how many lines it did not know; both are kept in the data folder. It opens that file only to read it, and only for a session or a subagent its hooks told it of. It saves what it read of each session in the same folder. A session that ended, or that you hid, and has been silent for a week gets a file of its own there, with its prompts, replies, commands and file names.
- **What plotkeeper makes from it:** summaries, notes, PR briefs, map state and settings. They are plain files in the same folder.
- **Your map.** A map you build is for you alone until you press **Share with the team**. It is `plotkeeper/system-map.json` inside the repository's `.git` folder, outside your project's files, so no commit or push takes it along. plotkeeper keeps a backup copy in its data folder: if you delete the clone, the map goes with it and the backup stays. The last map you removed with **Start over** is kept there too, as `first-map/<project>.set-aside.json`, once the backup is of another map. A map an earlier version saved at the project's root moves into `.git` when you open the project. Sharing writes it into your checkout as `system-map.json`, or opens a draft PR with it. When **Write to checkout** replaces a `system-map.json` whose text is nowhere else, plotkeeper first keeps a copy of that file in its data folder, as `first-map/<project>.replaced-….json`.
- **The `.plotkeeper/` folder.** When you copy the prompt for your own agent to write or update your map, plotkeeper makes this folder at the root of the project's main checkout. For an update it puts a copy of your map there. Git ignores everything in it. Once the agent's map passes the check, plotkeeper saves it as your map and removes the folder. Until then the folder stays.
- **The page.** It is served on `127.0.0.1` only, behind a private token, and loads nothing from other sites. A link to GitHub opens only when you click it.
- **API keys** you paste are kept in the macOS Keychain, the Linux Secret Service or the Windows Credential Manager, and sent only to the API they belong to. On Windows, other programs you run under the same Windows user may be able to read a key kept this way.

## What is never kept or sent

From version 0.13.0, plotkeeper keeps and sends less. Secret-named files are told by their file name: `.env` and `.env.*` (not `.env.example`, `.env.sample`, `.env.template` or `.env.dist`), `.envrc`, `.npmrc`, `.netrc`, `.pypirc`, SSH private keys (`id_rsa` and the like), `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.jks`, `*.keystore`, `*.tfvars`, `*.kdbx`, `credentials` and `secrets` files, and service account keys.

- **Secret-named files.** plotkeeper keeps and sends no contents of them: not in the diffs it saves, not in a request to an AI provider, not in the copy a background run works in. Of an agent's tool call that names one, the event log and a permission request keep the paths and numbers, and not the text.
- **Secrets in other text.** The text plotkeeper puts in a request to an AI provider, and the files it copies for a run (but for Back a law's clone and binary files), pass a check that replaces secrets before they are sent. If the check can't finish, nothing is sent.

**The limits:**

- The check finds fixed formats only: private keys, AWS key IDs, GitHub, Anthropic, OpenAI, Google, Slack, Stripe live and npm keys and tokens, JSON web tokens, and passwords in URLs. It does not find an AWS secret access key (only the key ID), a PGP private key block, a URL password under 8 characters, or a piece of a private key without its first line. A secret written in an unusual way, such as wrapped over lines or with characters put in, can be missed.
- A command and its output are logged as before, and so is a search of a whole folder, or a prompt or a reply that quotes a secret-named file. A tool call counts as naming a file only through the path fields plotkeeper knows, so a call of an MCP tool that puts the path in another field is logged with its text.
- A copy of a secret-named file under an ordinary name is an ordinary file, so its lines can show. So can those of a secret-named file that was moved over another file and then edited in the same turn.
- `.npmrc`, `.envrc` and secret-named test data (in a folder such as `test`, `fixtures` or `examples`) show their changes on the page and in the saved diffs once Git has a committed version of them. That includes changes you have not committed yet. They are still not sent to an AI provider or copied for a run, except that Back a law's run can read committed test data.
- A file a run reads outside its copy is not checked. Text in UTF-16 counts as binary and is copied to a run unchecked.
- Back a law works in a clone with the secret-named files left out, except for committed test data, so installs and tests that need the others can fail there. It gets the newest commit and no history, so a check that reads Git's history can fail there too. That run can read a key committed in an ordinary file.
- A `setup` command you set for background runs runs with the project's committed `.npmrc` files, so npm keeps to settings such as `ignore-scripts` and your registry. plotkeeper takes the files away before the AI agent starts, and does not start it when it can't. What the setup itself writes elsewhere in the run's folder stays there for the agent to read.
- Saved diffs you deleted can come back from a second plotkeeper with a data folder of its own, or from an older version, which save them again.
- What an earlier version already recorded is not rewritten. Event log days are deleted after 30 days; the saved state of your sessions, the files of the old ones and the list of your answers, which may hold what you answered a permission request about, stay until you delete them.

## What is sent to an AI provider

For all of these but an API key, plotkeeper runs the provider's own command on your computer (`claude`, `codex` and so on), with your own login. The text goes wherever that command is set up to send it, except that plotkeeper ignores your Codex config file and uses only your Codex login. Before it sends Codex anything, it asks the installed Codex to confirm that its tools are off, and sends nothing if it can't.

### Off until you turn it on

PR briefs and map text reviews start on their own only in a project you turned on, while plotkeeper runs. They need a project with a system map. PR briefs, and the catch-ups, merged PRs' stories, pre-flights and law sentences you press for, use the program picked under "PR explanations and Catch up" in Settings: `claude` unless you pick `codex`. When that program is not installed, nothing is sent, and plotkeeper never switches to the other by itself. Map text reviews always use `claude`, and do not start without it. You answer for each project: the PR panel asks on an open PR, and Settings has the switch. The question names every company that then gets code without a press, and your yes covers only those. After you pick another program, nothing starts on its own in any project until you say yes there again, also when you go back to a program you used before.

- **PR briefs.** In a project you turned on, when a pull request is open and not a draft, whoever wrote it. Sent: its title and description, the issue it closes, its check results, the system map, and up to 64 KB of the diff. The PRs already open when you turn a project on are not sent until you open or press for one, or it gets a new push. Of the PRs already open when plotkeeper starts, it sends only those whose last commit is under 2 hours old, at most 3 in each project; the others wait until you open them. A new push to the PR can send it again.
- **Map text reviews.** After a brief of your own PR, in a project you turned on, when that PR changes map text. Claude Code gets a copy of the project's files at that PR, with tools that can only read and search files. One case starts without the switch: the review of a PR that you opened for drafted laws.

If your `settings.json` already has `prBriefs.auto` set to `true`, every project with no answer of its own counts as turned on for Claude Code alone, until you pick Claude Code anew after another program.

- **Turn summaries and the other session texts.** On a new install these stay off until you pick a writer in Settings and its Test passes. They are already on if you used a version from before that Test, or if `settings.json` names a writer. Once on, they are written at the end of each turn, when a session starts, and for a finished subagent when you open it. Sent: your prompts, the agent's replies and questions, your answers, a subagent's task and result, file names and line counts, check commands and their results, parts of the diff, the session's folder, and names from your map.

The writer you pick decides who gets them, and the one you pick for PR explanations decides who gets those:

| Writer | Sent to |
| --- | --- |
| `claude` (preselected unless you set an API key) | The provider your Claude Code uses, normally [Anthropic](https://www.anthropic.com/legal/privacy) |
| `codex` | The provider of your Codex login, [OpenAI](https://openai.com/policies/privacy-policy/) |
| Antigravity CLI (`agy`) | [Google](https://policies.google.com/privacy). By [Antigravity's terms](https://antigravity.google/terms), on a personal plan Google may use it to improve its products and AI models, unless you turn that off in Antigravity's settings. Its web search stays on, so it could also send a search |
| Copilot CLI | [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) |
| Cursor CLI | [Cursor](https://cursor.com/privacy) |
| Anthropic API key | Anthropic, at `api.anthropic.com` |
| OpenAI-compatible API | The base URL you set, or `api.openai.com` if you set none. A local Ollama keeps it on your computer |

**Copies on your computer.** The Antigravity, Copilot and Cursor CLIs may also keep their own copy of what plotkeeper sends them. plotkeeper runs `claude` and `codex` for these texts so that they save no session of the run. Earlier versions of plotkeeper did not do this for `claude`: those copies stay until Claude Code removes them, after 30 days by default.

### Only when you ask

- **Part catch-ups,** when you press Catch up: the commits' messages, the map, and up to 64 KB of the diff.
- **One PR's brief,** when you press Explain this PR, Explain PRs automatically, Explain it again or Try again on an open PR: the same as for a PR brief. Explain PRs automatically sends the PR on the screen and turns the project on. In a project you turned on, opening an open PR that has no current brief sends it too.
- **Review map text** or **Run again** on a PR: the same as for a map text review.
- **The story of a merged PR,** when you press Write this PR's story, Try again or Write it again with the PR's description: the same as for a PR brief. When `gh` can't give the PR's text, the commit's message goes in place of the title, description, issue and check results.
- **A question you ask on the page:** the question, the record it is about, and one line from each of the agent's replies in the session's latest turn.
- **Pre-flight:** the issue or the text you give it, and the map.
- **First map, Update map, Draft laws, Back a law and Explore this:** Claude Code gets a copy of the project's files, or the map's text, for the job you started. One press can start several runs, such as a writer and a reviewer. For Update map and Draft laws the copy can include files you have not committed, but not those Git ignores. Back a law and Explore this can also write files in that copy.
- **Guard with a law:** the stored PR brief and the map.
- **Test** in Settings: one tiny call to the writer you picked.

Around a background run, or when you press Detect again, plotkeeper may also run `claude -p /usage` to read how much of your plan is used.

A background run (a map text review, First map, Update map, Draft laws, Back a law or Explore this) works in a sandbox on a copy. The sandbox blocks plotkeeper's own data folder and credential folders such as `~/.ssh`, with the folders where Claude Code, Codex and Antigravity keep their logins (`~/.claude`, `~/.codex` and `~/.gemini`). It does not block reading the rest of your home folder. On Linux, a run that uses a shell (Back a law) also blocks the rest of your home folder, apart from the toolchains it needs. Windows has no such sandbox: there a run gets no shell, Claude Code's own permission rules keep its file tools out of those folders, and Back a law does not run.

## What is sent to GitHub and your git host

These use your own `gh` and `git`, with your own login.

- **On by default, `gh`:** plotkeeper asks GitHub about your branches' pull requests and issues, the project's open PRs, and its latest CI run. It asks at a start, when an agent's turn ends, and when you open or return to the page. GitHub sees the repository, your GitHub user, branch names and PR and issue numbers, not your code.
- **On by default, `git fetch`:** for a project whose map you have opened, when you open or return to the map and when a turn ends. It also runs for any project when the PR of an agent's worktree merges, and to get the commits of an open PR that your copy of the repository lacks, such as one from a fork, when plotkeeper looks at that PR or you open it. A fetch only downloads.
- **Only after you press a button that proposes a change** (Open draft PR, Open a draft PR, Open a draft PR with all, or Open a PR): the change is pushed to a new branch and a draft PR is opened.

## Other connections

- **npm:** `npx plotkeeper` and `npm install` download the package from the npm registry. plotkeeper itself never looks for a new version.
- **The commands it runs:** `claude`, `codex`, `gh` and the others may contact their makers on their own, for a login or an update for example. Their own policies and settings cover that.
- **Your own commands:** a `setup` command you put in `settings.json` runs before Back a law or Explore this, with the network.
- **The website,** plotkeeper.dev, sets no cookies and has no analytics. GitHub Pages hosts it and [logs visitors' IP addresses](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages) for security.

## How to turn each one off

| To stop | Do this |
| --- | --- |
| Everything plotkeeper starts | Stop plotkeeper with `Ctrl+C`. A background run already going finishes by itself, within 30 minutes; cancel it on the map first. |
| PR briefs and map text reviews | They are off until you turn a project on. To turn it off again, open its map and switch off "Explain PRs automatically in <project>" in Settings (its entry under `prBriefs.projects` in `settings.json`; `prBriefs.auto` covers the projects with no entry). None then starts by itself, and a review still waiting in the queue is dropped unless you asked for it; one already running finishes. The exception is the map text review of a PR you opened for drafted laws. Pressing Explain this PR or Review map text still runs one. |
| Session texts | Stop plotkeeper, remove `summaries.writer` from `settings.json`, and put `{"open": false}` in `writer-gate.json`. Both files are in the data folder. Or pick a local Ollama to keep the texts on your computer. |
| GitHub lookups | Log out of `gh`, or do not install it. Then no PR briefs or map text reviews start either. |
| `git fetch` | There is no setting for this. For a project whose map you never open, it runs only when the PR of an agent's worktree merges, or to get an open PR's commits that your copy of the repository lacks. |
| The record of your sessions | `plotkeeper uninstall` removes the hooks. You can also answer No when plotkeeper asks to wire your agents. |

## How to delete your data

Event files are deleted once they are more than 30 days old and plotkeeper has saved what it read from them, when plotkeeper starts or while it runs. It saves that only when it starts, so a plotkeeper left running for over 30 days deletes the old days at its next start. The saved state of your sessions, and the files of the old ones, stay until you delete them. So do the lists of files each turn changed, and the older copies of that state (`studio-state.format-….json`), which plotkeeper keeps when an update or a damaged file means it can't use one. Summaries, notes and briefs also stay until you delete them.

To delete one session: on the page, open History, or its Hidden view, and press "Delete permanently" (the trash button) on the session's row. Only an ended session has it. Removed from plotkeeper now, and from its event log once those days are over 30 days old and plotkeeper has restarted. What stays:

- Your commits and branches.
- Git's own copy of saved diffs, until git cleans up.
- The agent's transcripts.
- Text already sent to a provider or GitHub.
- For a session with retired cards, the files that hold them, `cards-v2.json` and `cards-v1.json`.
- Store files or set-aside states that plotkeeper can't read. The dialog names them when there are any.
- How long each check command took, such as a test run, with the command's text. It names no session.
- Messages about a failure that plotkeeper printed in its terminal, which can hold the session's id, and those in the log file of the retired desktop app, `~/Library/Logs/dev.falinks.studio/studio.log`.

If the agent quotes or summarizes the old conversation after you resume it, that is new activity and shows. When something can't be erased yet, the page says what is left, with Retry, and with Forget when only saved diffs are left, which then stay in the repository.

Saved diffs, event log days, summaries and all sessions together can each be deleted by themselves:

- **Saved diffs:** press **Delete saved diffs** in Settings, with the repository on screen. Git erases the data at its next clean-up; `git gc --prune=now` does it now.
- **A map:** press **Start over** in the map's menu, or delete `plotkeeper/system-map.json` in the repository's `.git` folder. Its backup copy stays in the data folder, and so do the last map Start over removed and the files Write to checkout replaced. To delete them, delete the project's `.backup.json`, `.set-aside.json` and `.replaced-….json` files in the data folder's `first-map/` folder.
- **Event log days:** stop plotkeeper and delete the files in the data folder's `events/` folder, named by date.
- **Summaries:** stop plotkeeper and delete `summaries.json` and `agent-summaries.json` in the data folder.
- **All sessions:** stop plotkeeper and delete `studio-state.json`, its older copies, `decisions.json` (your answers) and the `sessions/`, `asks/` and `deleting/` folders in the data folder. Summaries that an earlier version kept hold the diffs of their turns, so delete those as above too. The next start reads the sessions of the event log's days again, so delete those days too if they should go.

To delete everything:

1. In Settings, remove any API key you saved.
2. Stop plotkeeper and run `plotkeeper uninstall` in a terminal. It removes the hooks and keeps your recorded history. If it finds saved diffs, answer yes when it asks whether to delete them. Your Git commits and branches stay. Saved diffs are local Git refs that a normal `git push` skips and `git push --mirror` sends.
3. Delete the data folder:
   - macOS: `~/Library/Application Support/plotkeeper/`
   - Linux: `~/.local/share/plotkeeper/`, or `plotkeeper/` in your `$XDG_DATA_HOME`
   - Windows: `%USERPROFILE%\AppData\Local\plotkeeper\`
4. Delete the background runs' folder: `~/Library/Caches/plotkeeper/` on macOS, `~/.cache/plotkeeper/` or `plotkeeper/` in your `$XDG_CACHE_HOME` on Linux. On Windows they are inside the folder in step 3.
5. Clear your browser's data for `127.0.0.1`.
6. Delete the maps you no longer want. `plotkeeper uninstall` leaves them, and ends by saying where the ones it knows of are. In such a repository, delete the `.git/plotkeeper/` folder, and `.plotkeeper/` if it is there. A map an earlier version saved, in a project you have not opened since, is still `system-map.json` at its root. A map you shared is a file of the project.

What an AI provider or GitHub already received is under their policies; ask them to delete it.

## Questions and changes

Ask in a [GitHub issue](https://github.com/danielrispler/plotkeeper/issues). Issues are public, so leave out anything private. Changes to this policy are in [this file's history](https://github.com/danielrispler/plotkeeper/commits/main/docs/privacy.md).
