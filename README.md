# plotkeeper

**A local control room for coding agents that explains what your prompts changed.**

Website: [plotkeeper.dev](https://plotkeeper.dev)

[![npm version](https://img.shields.io/npm/v/plotkeeper)](https://www.npmjs.com/package/plotkeeper)
[![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-black)](#platforms)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

```sh
npx plotkeeper
```

[![plotkeeper: the system map, with the session list](docs/studio/assets/readme/hero.png)](docs/studio/assets/launch/demo.mp4)

▶ [Watch the 33-second demo](docs/studio/assets/launch/demo.mp4)

plotkeeper sits beside the sessions you run in your terminals and editors. It hooks into your agents, tracks unseen changes as [Fog](docs/studio/behaviour/map.md) on your system map, and keeps your understanding in step turn by turn and PR by PR.

## What you get

- **Know what your prompt changed.** Each turn ends with a one-sentence Headline, and the [system map](docs/studio/behaviour/map.md) lights the parts it touched.

  ![A turn and the parts it touched](docs/studio/assets/readme/spotlit.png)

- **Read a PR on your map.** Ready PRs get a stepped [brief](docs/studio/behaviour/pr-briefs.md).

  ![A PR brief playing on the map](docs/studio/assets/readme/brief.gif)

- **Facts apart from model words.** Files, line counts and check results come from hooks and git; brief code is quoted, never retyped. On [the rail](docs/studio/behaviour/rail.md), an unverified fix is marked "Agent says:".
- **Pick up where you left off.** The [session panel](docs/studio/behaviour/rail.md) sums up an idle session: its last Headline, changes and next step.
- **See who needs you.** [Every session sits in one list](docs/studio/behaviour/sessions.md); only "needs you" is in colour, and you can answer Claude Code's questions, plans and permissions there.
- **A map that stays true.** `plotkeeper map check` fails CI on drift; [Back a law](docs/studio/behaviour/background-runs.md#back-a-law) has a sandboxed run write a test that fails when its rule breaks.

## Build your first map

Click **Build my map** in a repository without one: parts and links show at once, and each group's words land when its writer finishes. It stays local, out of Git.

![Scan, build and live map](docs/studio/assets/readme/first-map.png)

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

Cursor and Copilot in VS Code have no hook while they wait on you; both report a context size only at compaction. agy's command approvals and Cline's permission prompts stay in the agent. The last four are newer, with fewer real runs.

## Writers and models

Turn summaries come from the writer you pick in Settings: `claude -p` (the default, Haiku), `codex exec` (GPT models), agy (Gemini models), Copilot CLI, Cursor CLI, an Anthropic API key, or an OpenAI-compatible API such as local Ollama. agy runs with its file and shell tools refused; it can still search the web, and an image it makes stays in its own folder. PR briefs (Opus), First map and background runs use Claude Code.

## Map languages

The map proves its links from imports in Rust, TypeScript and JavaScript, Go, Python, Java, PHP, Dart, C and C++, and .NET projects (C#, F#, Visual Basic). Other recognised languages (Kotlin, say) get parts with unproven links, flagged beside Build my map.

## Quick start

Run `npx plotkeeper` with Node.js. First start lists detected agents and asks `Wire these? [Y/n]`. Yes wires them and opens the page (Codex: run `/hooks` once); No starts without recording. Answers are kept per agent; `Ctrl+C` stops plotkeeper.

No map yet? [Click **Build my map**](#build-your-first-map).

- **Daily use:** `npm i -g plotkeeper && plotkeeper`.
- **CLI:** `plotkeeper install [--yes]`, `plotkeeper uninstall` (keeps history; [details](docs/studio/plugin.md)), `plotkeeper map check` (for CI), `plotkeeper ruled-out <session> [--redo]`, `plotkeeper --version`.
- **From source** (with Rust): `git clone https://github.com/danielrispler/plotkeeper && cd plotkeeper && npm ci && npm start`.

## Platforms

- **macOS:** Apple silicon and Intel.
- **Linux:** x86_64 and arm64. Background runs need `bubblewrap` and `socat`; Back a law needs a gate-passed Claude Code version (#1306); API keys need `libsecret-tools` and a keyring (GNOME Keyring or KWallet). Tried only with Claude Code and Codex, without a keyring.
- **WSL2** (untried): should work as Linux, without API keys or Windows-side agents.
- **Windows** ([preview](docs/studio/research/windows.md#status)): x64 and arm64. Records all eight agents; no Cursor summaries. Unsigned: Smart App Control may block it. Background runs work except Back a law (WSL2). No Jump.
- **Remote box:** `ssh -L <port>:127.0.0.1:<port> <host>` reaches its page.

## Local-first & privacy

- **Local only:** serves on `127.0.0.1` with a private token; events stay local, and the writer uses your subscription with no tools.
- **Consent & credentials:** asks before wiring, never opens `~/.claude/settings.json`, `~/.codex/config.toml` or credential files; `plotkeeper uninstall` reverses everything.
- **Sandboxed background runs:** never starts sessions unasked. A [background run](docs/studio/behaviour/background-runs.md) runs `claude -p` on a project copy inside Claude Code's OS sandbox (loopback only, no push/`gh`, no credentials; Windows: file tools, no sandbox), on your click or for your PR's map text; draft PRs only on **Open draft PR**.

## Why

Coding agents write code faster than I can read their diffs, and I was losing track of how my own codebase worked. I built plotkeeper to follow along turn by turn, while the code is written. To run many agents side by side, use herdr or T3 Code; plotkeeper is for understanding what they changed.

## Status

Early preview. [Issues](https://github.com/danielrispler/plotkeeper/issues), feedback and pull requests are welcome; for a bigger change, open an issue first.

## Documentation

- [Sessions](docs/studio/behaviour/sessions.md), [the story rail](docs/studio/behaviour/rail.md), [blocked commands and wake-ups](docs/studio/behaviour/cards.md), [the Brief](docs/studio/behaviour/brief.md), [checks](docs/studio/behaviour/checks.md), [storage](docs/studio/behaviour/storage.md)
- [The system map](docs/studio/behaviour/map.md), [PR briefs](docs/studio/behaviour/pr-briefs.md), [background runs](docs/studio/behaviour/background-runs.md)
- [Privacy policy](docs/privacy.md), [Code signing policy](docs/code-signing.md)
- [Install and uninstall](docs/studio/plugin.md), [settings files](docs/studio/settings.md), [development](docs/studio/development.md)

## Licence

[MIT](LICENSE).
