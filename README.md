# plotkeeper

**A local control room for coding agents that explains what your prompts changed.**

Website: [plotkeeper.dev](https://plotkeeper.dev)

[![npm version](https://img.shields.io/npm/v/plotkeeper)](https://www.npmjs.com/package/plotkeeper)
[![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux-black)](#platforms)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

```sh
npx plotkeeper
```

[![plotkeeper: the system map, with the session list](docs/studio/assets/readme/hero.png)](docs/studio/assets/launch/demo.mp4)

▶ [Watch the 33-second demo](docs/studio/assets/launch/demo.mp4)

plotkeeper sits beside the sessions you run in your own terminals and editors. It hooks into your coding agents, tracks unseen changes as [Fog](docs/studio/behaviour/map.md) on your system map, and keeps your understanding in step turn by turn and PR by PR.

## What you get

- **Know what your prompt changed.** Every turn ends with a one-sentence Headline, and the [system map](docs/studio/behaviour/map.md) lights the parts it touched.

  ![A turn and the parts it touched](docs/studio/assets/readme/spotlit.png)

- **Read a PR on your map.** Ready PRs get a stepped [brief](docs/studio/behaviour/pr-briefs.md) told on the map.

  ![A PR brief playing on the map](docs/studio/assets/readme/brief.gif)

- **Facts apart from model words.** Files, line counts and check results come from hooks and git; brief code is quoted from the diff, never retyped. On [the rail](docs/studio/behaviour/rail.md), an unverified fix is marked "Agent says:".
- **Pick up where you left off.** "Where we were" and [the Brief](docs/studio/behaviour/brief.md) sum up an idle session: the last Headline, what changed and what is open.
- **See who needs you.** [Every session sits in one list](docs/studio/behaviour/sessions.md); only "needs you" is in colour, and you can answer Claude Code's questions, plans and permissions from the page.
- **A map that stays true.** **First map** drafts it, and `plotkeeper map check` fails CI when code and map disagree. [Back a law](docs/studio/behaviour/background-runs.md#back-a-law) has a sandboxed run write a test for a rule, proven to fail when the rule breaks.

  ![First map's draft](docs/studio/assets/readme/first-map.png)

## Supported agents

All record sessions and turns live; the rest varies:

| Agent | Files per turn | Needs you | Context size |
| --- | :---: | :---: | :---: |
| **Claude Code** | ✓ | ✓ | ✓ |
| **Codex** | ✓ | ✓ | ✓ |
| **Cursor** (IDE and CLI) | ✓ | | |
| **Antigravity CLI** (agy) | ✓ | | ✓ |
| **OpenCode** (2.x) | ✓ | ✓ | ✓ |
| **Qwen Code** | ✓ | ✓ | ✓ |
| **GitHub Copilot** (CLI and VS Code) | ✓ | | |
| **Cline** (CLI) | ✓ | | ✓ |

Cursor and Copilot in VS Code have no hook while they wait on you; Cursor and Copilot report a context size only at compaction. agy's command approvals and Cline's permission prompts stay in the agent.

The last four are newer, with fewer real runs.

## Writers and models

Turn summaries come from the writer you pick in Settings: `claude -p` (the default, Haiku), `codex exec` (GPT models), Antigravity CLI (Gemini models), Copilot CLI, Cursor CLI, an Anthropic API key, or an OpenAI-compatible API such as local Ollama. PR briefs (Opus), First map and background runs use Claude Code.

## Map languages

The map proves its links from imports in Rust, TypeScript and JavaScript, Go, Python, Java, PHP, Dart, C and C++, and .NET projects (C#, F#, Visual Basic). Other languages get parts with unproven links.

## Quick start

Run `npx plotkeeper` with Node.js. First start lists detected agents and asks `Wire these? [Y/n]`. Yes wires them and opens the page (in Codex, run `/hooks` once to trust its hooks); No starts without recording. Answers are kept per agent; `Ctrl+C` stops plotkeeper.

A git repository with no map opens on **First map**: a free scan, then **Draft the map** with Claude Code, then **Accept** writes `system-map.json` or opens a draft PR ([how it works](docs/studio/behaviour/map.md#the-map-draft-on-the-map)).

- **Daily use:** `npm i -g plotkeeper && plotkeeper` (avoids ~70 s offline `npx` wait; or `npx --prefer-offline plotkeeper`).
- **CLI:** `plotkeeper install` (`--yes` for scripts), `plotkeeper uninstall` (undoes wiring, keeps history; [details](docs/studio/plugin.md)), `plotkeeper map check` (for CI), `plotkeeper --version`.
- **From source** (with Rust): `git clone https://github.com/danielrispler/plotkeeper && cd plotkeeper && npm ci && npm start`.

## Platforms

- **macOS:** Apple silicon and Intel.
- **Linux:** x86_64 and arm64, a desktop as the target. Background runs need `bubblewrap` and `socat`; API keys need `libsecret-tools` and a keyring (GNOME Keyring or KWallet). A Docker trial confirmed Claude Code, Codex and the sandbox; other agents and a real keyring are untried.
- **WSL2** (untried): agents inside WSL2 should work as on Linux; API keys and Windows-side agents do not.
- **Windows** (preview): native Windows, x64 and arm64, records Claude Code sessions with their files and project. Build it from source, or take `plotkeeper-windows-<arch>` from a Windows CI run on `main`; there is no npm package yet. Codex, Cursor and the other agents, background runs, API keys, Jump and Open in editor come later ([native port](https://github.com/danielrispler/plotkeeper/issues/847)).
- **Remote box:** `ssh -L <port>:127.0.0.1:<port> <host>` reaches its page.

## Local-first & privacy

- **Local only:** serves on `127.0.0.1` with a private token; events stay local, and the writer uses your subscription with no tools.
- **Consent & credentials:** asks before wiring, never opens `~/.claude/settings.json`, `~/.codex/config.toml` or credential files; `plotkeeper uninstall` reverses everything.
- **Sandboxed background runs:** never starts sessions unasked. Only on your click does a [background run](docs/studio/behaviour/background-runs.md) run `claude -p` on a project copy inside Claude Code's OS sandbox (loopback only, no push/`gh`, no credentials); draft PRs open only on **Open draft PR**.

## Why

Coding agents write code faster than I can read their diffs. I was losing track of how my own codebase worked, and every session ended in a long, painful review. I built plotkeeper to follow along turn by turn, while the code is being written. If you want to run many agents side by side, herdr and T3 Code are good at that. plotkeeper is for understanding what they changed.

## Status

Early preview. [Issues](https://github.com/danielrispler/plotkeeper/issues) are welcome; pull requests are not reviewed yet.

## Documentation

- [Sessions](docs/studio/behaviour/sessions.md), [the story rail](docs/studio/behaviour/rail.md), [blocked commands and wake-ups](docs/studio/behaviour/cards.md), [the Brief](docs/studio/behaviour/brief.md), [checks](docs/studio/behaviour/checks.md), [storage](docs/studio/behaviour/storage.md)
- [The system map](docs/studio/behaviour/map.md), [PR briefs](docs/studio/behaviour/pr-briefs.md), [background runs](docs/studio/behaviour/background-runs.md)
- [Install and uninstall](docs/studio/plugin.md), [settings files](docs/studio/settings.md), [development](docs/studio/development.md)

## Licence

[MIT](LICENSE).
