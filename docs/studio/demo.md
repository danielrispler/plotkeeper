# The demo: a recorded session, played and filmed

`scripts/demo/` records what plotkeeper's page receives during a real session, and gives it back to the same page: as the playable at `plotkeeper.dev/play/`, or as film, frame by frame (spec #1608). For the maintainer and for agents. Every command runs from the repository's root, after `npm ci`, on a machine with Chrome (`CHROME` names another binary).

A recording is a folder outside the repository. It holds a real session, so it is never committed: keep it in `local-evidence/`.

| In the folder | Written by | What it is |
|---|---|---|
| `tape.jsonl` | the recorder | each reply and event the page received, with its time |
| `page/` | the recorder | the page's own files as served, so a recording always plays on the page it was made with |
| `cut.json` | you or the build | what the playable plays |
| `strings.txt` | the build | every distinct string that would be published |
| `film.json`, or any other name | you | what a film plays |
| `LICENSE` | you, optional | the demo project's licence, when its folder is gone |

## Record

```sh
node scripts/demo/record.mjs --out <folder> "<address>" ["<address>"]
```

The address is the whole one that a running plotkeeper prints, **in quotes**, or the shell reads its `?` and `&`. Each address is saved in `<folder>/<its port>/`, and that is the recording folder the other tools take. It never writes over an earlier recording. It starts no plotkeeper and no agent. Ctrl+C ends it. When it loses the connection to a plotkeeper, it says so at once, and again when it is back: what came meanwhile is missing. A plotkeeper that was started anew ends its page, so nothing more is recorded. After either it stays until Ctrl+C and exits 1.

- **One tab hears everything.** The recorder prints its DevTools address, through which it can be pressed from outside.
- **A second tab walks.** It presses every part and reads the explanation of the change that is ready, again after each change that lands. So a press has an answer from its own time. It sends reads only.

**What is kept** (`scripts/demo/player/replies.mjs`): the replies behind the map, a part and the explanation, of the recorded project alone. A part's Catch up is kept too when you press it in the first tab, for a film: the walking tab never asks for one, since asking writes it, and the build leaves it out. Of any other command, a new one included, only the name is kept. In a session, the conversation, the commands it ran, its process id and its terminal are blank.

**What stays readable: each prompt you give an agent**, the names of the sessions, file paths, commit subjects, and the PR's title and explanation. So write every prompt of a recorded session as if it were public, and work in a folder under `/Users/Shared`: a home folder's path is private, and the build refuses it.

**What may never be in a recording that is published:** a home folder's path, an email, this machine's user or host name, a token, a key (`scripts/demo/private.mjs`). The recorder looks for them when it ends, in the tape and in the page's files. It names each with its place, exits 1 and keeps the files. The address's token is looked for in every file.

### The two recordings of one session

Record both at once, from two running plotkeepers that hear the same agents: one on the project with its `system-map.json`, one on a copy without it.

| | The explained map | The free map |
|---|---|---|
| Used for | the playable, a film, stills of "Could break" and of a part with an unread change | the README's moving picture, a still of a part |
| At the start of its cut | three or more agents at work on different parts | the same, one of them waiting for you |
| It also holds | the PR open and its explanation finished in the cut's first 10 seconds, with other agents going on after it; a change that landed on `main` after the map was first opened, its part left unread | the automatic layout; a part with an agent on it and a commit of the last seven days |

Start recording earlier than the cut, before the change is made. Let it run until the walking tab has read the explanation: the recorder's last lines say what it read.

## Cut

```
{ "from": <ms>, "to": <ms>, "pairs": [[<recorded ms>, <played ms>], …] }
```

Recorded times are epoch milliseconds, as in the tape; played times count from 0 at `from`. Between two pairs time runs evenly. **Only a wait may be shortened**: a stretch where no agent moves, changes its state or changes a file, from 2 s after the last one did. Nothing is ever reordered or slowed down.

Write `from` and `to` into `cut.json`, then let the build write the pairs (next section). With no `cut.json`, it takes the whole recording.

A film's cut is a file of its own, which the shot names. A few seconds in real time need two pairs: `[[from, 0], [to, to - from]]`. For a longer one with its waits shortened, let the build write `cut.json` and copy it. That works for a free map too: the build writes the pairs before it refuses the recording.

## Build the playable

```sh
node scripts/demo/build.mjs <recording folder> --out <folder> --longest-wait 2
```

- `--longest-wait` writes the pairs into `cut.json`, with no wait over that many seconds. Leave it out to keep pairs edited by hand.
- Without `--out` it writes `site/play/`, which goes live with the next merge to `main`. Nothing is written there before there is a recording to publish.

A part with an unread change shows its catch-up card: the count, and "Read #N's brief" once the recording holds that explanation at the time now playing. A part's panel lists its changed files only while an agent is on it.

The folder plays from any static server. `?layout=<name>` picks an arrangement of `scripts/demo/layouts.json`; `auto` keeps the recording's own.

**It refuses, naming what and where, and then writes no playable:**

- a private string, in the recording or in the page's files;
- pairs that break the cut's rule;
- no change ready for review, one whose explanation was never read, or an explanation that doesn't end on "Could break";
- a first load over 500 KB compressed;
- no licence, neither in the recording nor in the recorded project's folder.

What a newer recorder would leave out of an older recording, the build leaves out too. `strings.txt` is for what no rule can find: a client's name, a remark, a branch name. Read all of it before publishing.

## The page around a frame

The website shows `/play/?embed` in a frame; `&strip=off` leaves the strip out, and then the page has to say itself that this is a recording, and offer Pause. From a page of the same origin, `frame.contentWindow.demo` has:

| Name | What it does |
|---|---|
| `camera({ x, y, scale })` | leads the map's camera: a part's left edge stands at `x + part[0] * scale` in the frame |
| `parts()` | `{ <id>: [x, y, w, h] }`, in the map's units |
| `agents()` | `[{ session, part, colour }]`, `colour` a CSS colour |
| `open(partId)`, `close()` | opens a part, and closes whatever else is open, the visitor's own too; closes what is open |
| `focusOpen()` | moves the focus to the first control of what is open, which otherwise stays out of the frame |
| `light("working" \| "changed" \| "risk" \| "unread" \| null)` | lights the parts of that kind and gives their ids, until `light(null)`: an agent on them, a changed file, named by "Could break", an unread change |
| `openChange("last")` | opens the explanation at its last step, or with no argument at its first; the recording jumps to where the change is ready. It closes what else is open, but does nothing while a visitor reads an explanation |
| `play()`, `pause()`, `replay()` | a visitor's own Pause wins over `play()` and `replay()`. With reduced motion, call these two only when a visitor presses for it |
| `covered(true \| false)` | the map is behind something, and waits as if out of view |
| `state()` | `{ clock: "playing" \| "waiting" \| "ended", paused, open: null \| "part" \| "change", by: null \| "visitor" \| "page" }`; `by` says who opened it |

Events on the frame's own element: `ready` once the first frame is drawn, `state` after each change of `state()`, and `arranged` when another width's arrangement is drawn.

With `?embed&strip=off`, "Ready for review" and the ring that points to it are left out too: the page offers the change itself, with `openChange()`.

Set on the frame's root element, these change how it looks and nothing else:

| Property | Default | What it does |
| --- | --- | --- |
| `--demo-place` | bottom left | the strip's `inset`, four values |
| `--demo-text`, `--demo-ground` | `--muted`, `--bg` | the strip's colours |
| `--demo-font`, `--demo-size` | `--font`, `--size-small` | its type |
| `--demo-ring` | `--ring-warm` | the ring's colour |
| `--demo-change-start` | `0px` | from 640 px up, moves the explanation in from its left, as far as it stays inside |
| `--demo-part-top` | `0px` | from 640 px up, moves a part's panel down, as far as it stays inside, and makes it as much shorter |
| `--demo-open-height` | as high as it fits | below 640 px, the most height that a part's panel or the explanation takes, from `160px` up; the rest scrolls inside |

## Render a film

```sh
sh scripts/check/muzzle.sh film node scripts/demo/film.mjs <recording folder> <shot.json> <out>
```

The queue stops a render after 15 minutes. For a longer one, start it with `muzzle run --rule film --slots 3 --timeout 600 --run-timeout 3600 -- node scripts/demo/film.mjs …`.

It renders any recording, the free map's included, at any moment. The same shot gives the same pictures each time, on the same machine and Chrome.

```json
{ "size": [1440, 1080], "scale": 2, "fps": 30, "cut": "film.json", "layout": "auto", "strip": false, "sheet": "whole",
  "presses": [{ "at": 3000, "on": { "part": "excalidraw" } }, { "at": 4500, "on": "close" }] }
```

| Field | What it is |
|---|---|
| `size`, `scale` | the page's size, and how many pixels of the picture one of its pixels is; for a crop, render at a higher scale |
| `cut` | the cut's file, from the recording folder or as a whole path; the film is as long as it plays |
| `layout` | `wide`, `phone`, or `auto` for the recording's own |
| `strip` | `false` leaves the strip out |
| `sheet` | a part's panel: `short` as the playable shows it, `whole` as the product does |
| `presses` | what is pressed, `at` a played time: `{ "part": "<id>" }`, `change`, `next`, `back`, `leave` or `close` |

- **Nothing that is open holds a film's clock**, unlike the playable's. A panel stays until a `close`.
- **`next` on a step that asks something** gives the right answer. The `next` after it goes on.
- **For a still**, take a frame about half a second after the press, since a panel fades in.

`<out>` has to be empty or new. It gets `00000.png` and on, and `frames.jsonl`, one line for each frame:

```
{ frame, played, recorded, parts: { <id>: [x, y, w, h] }, agents: { <session>: [x, y, w, h] }, sheet, explanation }
```

The boxes are in page pixels: times `scale` in the picture. `parts` are those drawn, so none of a closed zone's. `agents` are those with an avatar, a subagent under a name of its own, and none of those in a "+2". `sheet` and `explanation` are null while closed.

It stops, naming what and when, at a press that has no recorded answer from its own time, at one that can't be made, at an error in the page and at a cut that breaks its rule. The frames up to there stay. The rule about "Could break" is the playable's alone.

A movie of the frames: `sh scripts/check/muzzle.sh film ffmpeg -framerate 30 -i <out>/%05d.png -pix_fmt yuv420p film.mp4`. The README's pictures come from recorded sessions too; `npm run snap:readme` draws the older ones, which the README no longer shows.

## Check

`npm run demo:check` runs every `scripts/demo/*.check.mjs`, one after the other, on a small scripted session with no agent and no model. Run it for a change to `scripts/demo/` or `ui/transport.ts`, with nothing else busy: `cost.check.mjs` measures the processor. It isn't in CI.

| File | What it holds |
|---|---|
| `record.check.mjs` | what is saved and what never is, two addresses at once, a kill, a private string, a connection that is lost and back |
| `play.check.mjs` | the playable, walked with a mouse, a finger and a keyboard, on its own page and in a frame, what the build writes, and what it refuses |
| `cost.check.mjs` | loading, and playing and waiting with parts lit, against the spec's limits |
| `view.check.mjs` | what a visitor can see, focus and press, an unread part, the parts the page lights, the strip, the ring, a phone |
| `film.check.mjs` | frames, presses, the order in which the film's clock lets things happen, and the whole session five times, the same each time however the machine is held up |

One alone: `npm run build && sh scripts/check/muzzle.sh build-server cargo build --locked -p studio-server -p studio-test-support`, then `sh scripts/check/muzzle.sh demo-film node --test scripts/demo/film.check.mjs`. The rules without a browser are in `*.test.mjs`, which `npm run check` runs.

## Before a recording is published

1. **Read `strings.txt`**, every line, by eye. A film shows the same strings.
2. **`npm run check` and `npm run demo:check`** pass with `site/play/` built.
3. **By hand on real phones**, on mobile data: an iPhone in Safari and an Android phone in Chrome. Time the first moving agent (the aim is 3 s), press everything, turn the phone.
4. **By hand on a computer** in Safari and in Firefox: every press, once by keyboard alone and once with VoiceOver. The checks run in Chrome only.
5. **The demo project's licence** stands in `site/play/LICENSE`, and nothing says that the project has a bug.
6. **`.github/workflows/site.yml`**, in the same PR as the first `site/play/`: its `deploy` job runs `node --test scripts/demo/published.test.mjs` between the checkout and the upload. A change to `site/` alone runs no other test after the merge. The test needs no `npm ci`. It can't look for the maintainer's user and host names, which only his machine knows, so step 2 does.
