# plotkeeper

### See what your coding agents are changing, live on a map of your codebase.

![Four coding agents on a map of a codebase, one marked because it needs an answer. A press on a part shows the agent there and the file it is changing](docs/studio/assets/readme/loop.gif)

```sh
npx plotkeeper
```

Runs locally. Free to explore. You choose when to use an AI model. [See what is sent, and when](docs/privacy.md).

On a repository that isn't yours? The map you explain is saved for you alone, outside your project's files: it lives in the repository's `.git` folder, so no commit or push takes it along. **Share with the team** is a press of its own.

Works with Claude Code, Codex, Antigravity CLI, Cursor, OpenCode, Qwen Code, GitHub Copilot and Cline, on macOS, Linux and Windows (preview). PR explanations need Claude Code.

[Play with it in your browser](https://plotkeeper.dev/play/) · [Watch the film](https://plotkeeper.dev/film/) · [Read the docs](#documentation)

## See who's working where

**Free.** Every agent stands on the part of your code it's working on. Most also show when they need you.

plotkeeper doesn't start or control your agents. Keep using your terminal or editor.

<sub>The recording above is a real session, with the waits shortened and the pointer drawn in. The project is a copy of [Excalidraw](https://github.com/excalidraw/excalidraw) with test changes of our own. In the last two pictures, we shortened part names and arranged the parts by hand. We aren't affiliated with Excalidraw.</sub>

## See what they changed

**Free.** Press a part for the files your agents are changing and this week's commits. They come from git and the agents themselves, without a model.

![One part's panel on the free map: the agent working there now, the file it is changing and this week's commits](docs/studio/assets/readme/changed.png)

## See what could break

**With Claude Code.** Press "Explain my map" once, then "Explain this PR". You get what the code did before, what it does now and what could break, each with what it rests on.

![A Could break card on the map: someone away for more than 5 minutes may miss a deletion, with steps to check it](docs/studio/assets/readme/could-break.png)

## See what you missed

**Once your map is explained.** Parts with new commits on your main branch glow until you've caught up. Come back the next day and start with the brightest.

![Two parts of the map glow. The open panel of one says: 1 change since you caught up](docs/studio/assets/readme/missed.png)

## What's free, and what uses a model

| What you get | What it needs | Cost |
| --- | --- | --- |
| Your agents on a map of your code, the files they change, this week's commits | Nothing more | Free |
| **Explain my map:** every part in plain words, and what you missed | Claude Code, or a prompt for your own agent | $0.37 to $4.62 |
| **Explain this PR:** before, now and what could break | Claude Code, GitHub's `gh` and an explained map | $0.12 to $0.67 |

Those are API prices from our trials. On a Claude subscription it uses your plan instead. Explaining your map gives Claude Code a copy of the project's files. Explaining a PR sends its description and up to 64 KB of its diff.

## Why I built it

I work on several projects, try different coding agents and like to ship fast. I wanted to see what the agents were doing without switching between terminals or reading every diff.

Built independently by [Daniel Rispler](https://github.com/danielrispler). Feedback, ideas and contributions are [welcome](https://github.com/danielrispler/plotkeeper/issues).

## Details

<details>
<summary><b>What each agent shows</b></summary>

All eight show on the map while they work, with the files each turn changed.

| Agent | Says when it needs you | Context size | Sessions already open when you connect |
| --- | :---: | :---: | --- |
| Claude Code | ✓ | ✓ | show at their next prompt |
| Codex | ✓ | ✓ | trust plotkeeper's hooks: `/fork`, then `/hooks` |
| Antigravity CLI | except command approvals | ✓ | show at their next prompt |
| Cursor (IDE and CLI) | | | not tried yet |
| OpenCode 2 | ✓ | ✓ | show at their next prompt |
| Qwen Code | ✓ | ✓ | run `/reload-plugins` |
| GitHub Copilot (CLI and VS Code) | in the CLI | | run `/new` |
| Cline (CLI) | questions only | ✓ | run `/new` |

A new Codex session asks you to review plotkeeper's hooks once. The last four have had fewer real runs.

</details>

<details>
<summary><b>Install, update and remove</b></summary>

`npx plotkeeper` needs Node.js. It lists the agents it finds and asks which to connect: press Enter for all, or type numbers or names. Agents you leave out stay off.

```sh
npm i -g plotkeeper          # install it, or update it
plotkeeper                   # start it; Ctrl+C stops it
plotkeeper install codex     # connect one more agent
plotkeeper uninstall codex   # disconnect one
plotkeeper uninstall         # disconnect them all
plotkeeper map check         # fail CI when the map no longer fits the code
```

[Everything install changes](docs/studio/plugin.md)

</details>

<details>
<summary><b>Languages on the map</b></summary>

Links between parts are read from imports in Rust, TypeScript, JavaScript, Go, Python, Java, Kotlin, PHP, Elixir, Dart, C, C++ and .NET. Other languages still get parts, with links marked as unproven.

</details>

<details>
<summary><b>macOS, Linux and Windows</b></summary>

- **macOS:** Apple silicon and Intel.
- **Linux:** x86_64 and arm64. Explaining your map needs `bubblewrap` and `socat`.
- **Windows (preview):** x64 and arm64. It is unsigned, so Smart App Control may block it. [What works today](docs/studio/research/windows.md#status)
- **WSL2:** should work as Linux, not tried yet.
- **A remote machine:** `ssh -L <port>:127.0.0.1:<port> <host>` reaches its page.

</details>

## Documentation

[The map](docs/studio/behaviour/map.md) · [PR explanations](docs/studio/behaviour/pr-briefs.md) · [Sessions](docs/studio/behaviour/sessions.md) · [Privacy](docs/privacy.md) · [Install](docs/studio/plugin.md) · [Settings](docs/studio/settings.md) · [Development](docs/studio/development.md) · [Code signing](docs/code-signing.md)

[MIT licence](LICENSE)
