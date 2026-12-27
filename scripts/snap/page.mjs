// The page `npm run snap` renders: dist's index.html with the page's transport stubbed in front of the app's module script: `fetch`
// answers `POST /api/<command>` from the fixture's key of that name, else null, and `EventSource` takes the page's listeners, which
// `window.__snapEmit(name, payload)` and the fixture's `appErrors` raise as the server's stream would, and `window.__snapStream(state)` opens,
// fails or refuses; `window.__snapClick(node)`, `__snapDoubleClick(node)` and
// `__snapDrag(node, dx, dy)` and `__snapMove(node)` are real mouse input, which snap sends (`realPointer`), `__snapKey(key)` a real key press (`realKeys`), and the fixture's `storage` is put in localStorage first.
// It exists only in the page written to a temp directory, never in dist or the shipped page.

import { a11yAudit, nameSource } from "./a11y.mjs";
import { contrastAudit } from "./contrast.mjs";
import { hoverAudit } from "./hover.mjs";

export const stubSource = (fixture, { frames = false } = {}) => `(() => {
  const fixture = ${JSON.stringify(fixture)};
  // The page is on a Mac unless its fixture names another platform, so a fixture draws the same wherever it is rendered (#1581). Set before
  // the app's modules read the browser. Chrome itself keeps the host's native behavior.
  {
    const mac = (fixture.platform ?? "mac") === "mac";
    Object.defineProperty(navigator, "platform", { value: mac ? "MacIntel" : "Linux x86_64" });
    const userAgentData = navigator.userAgentData;
    if (userAgentData) {
      Object.defineProperty(userAgentData, "platform", { value: mac ? "macOS" : "Linux" });
      // Chromium creates a fresh object each time its getter runs.
      Object.defineProperty(navigator, "userAgentData", { value: userAgentData });
    }
  }
  // A fixture with \`realPointer\` clicks as a person does: \`await __snapClick(node)\` asks snap to send Chrome a real mouse press and
  // release at the node's middle (\`Input.dispatchMouseEvent\`), so pointer capture and the click's target are the browser's own.
  const serverFetch = window.fetch?.bind(window);
  const real = async (kind, query) => {
    let reply = await serverFetch("/__snap/" + kind + "?" + new URLSearchParams(query));
    while (reply.status === 202) {
      const status = await reply.text();
      // A pending fetch holds virtual time. Leave a frame for Chrome to deliver the input before asking again.
      await new Promise(done => setTimeout(done, 25));
      reply = await serverFetch(status);
    }
    if (!reply.ok) throw new Error("no real " + kind + ": " + (await reply.text()));
  };
  const middle = (node) => {
    const box = node.getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  };
  // Click and drag accept optional { ctrlKey, metaKey, shiftKey } flags for the whole gesture.
  window.__snapClick = (node, modifiers) => real("click", { ...middle(node), ...modifiers });
  window.__snapDoubleClick = (node) => real("dblclick", middle(node));
  // \`await __snapMove(node)\` moves the real pointer to the node's middle with no press, which is a hover: a hint opens after its delay.
  window.__snapMove = (node) => real("move", middle(node));
  // A fixture with \`realKeys\` presses keys as a person does: \`await __snapKey("Tab")\` asks snap to send Chrome a real key down and up
  // (\`Input.dispatchKeyEvent\`), so Tab moves focus and Esc closes a native popover. The keys: Tab, Shift+Tab, Enter, Space, Escape,
  // the four arrow keys, Cmd+A, Ctrl+A and "Composing Enter", Enter while an input method composes a word (snap.mjs).
  window.__snapKey = (key) => real("key", { key });
  // \`await __snapDrag(node, dx, dy)\` presses at the node's middle, moves by (dx, dy) with the button held and lets go there. With
  // \`midway\`, an async function, the button stays held halfway while it runs. Pass it after the modifiers, or by itself.
  window.__snapDrag = async (node, dx, dy, modifiers, midway) => {
    if (typeof modifiers === "function") {
      midway = modifiers;
      modifiers = undefined;
    }
    const { x, y } = middle(node);
    const query = { x, y, toX: x + dx, toY: y + dy, ...modifiers };
    if (!midway) return real("drag", query);
    await real("drag-start", query);
    await midway();
    return real("drag-end", query);
  };
  // \`await __snapShot()\` is the page as Chrome draws it now, its \`width\`, \`height\` and RGBA pixels (\`data\`), for a fixture with
  // \`contrast\` (contrast.mjs).
  window.__snapShot = async () => {
    await serverFetch("/__snap/shot-start");
    for (let ask = 0; ask < 40; ask++) {
      await new Promise((done) => setTimeout(done, 25));
      const reply = await serverFetch("/__snap/shot");
      if (!reply.ok) throw new Error("no screenshot: " + (await reply.text()));
      if (reply.status !== 200) continue;
      const bytes = new DataView(await reply.arrayBuffer());
      return { width: bytes.getUint32(0), height: bytes.getUint32(4), data: new Uint8ClampedArray(bytes.buffer, 8) };
    }
    throw new Error("no screenshot within a second of the page's time");
  };
  // \`await __snapFrame(holdMs)\` keeps the page as it is now as a frame of a moving picture, shown for \`holdMs\`: when snap has a frames folder
  // (SNAP_FRAMES) it takes Chrome's own screenshot, as __snapShot does, and resolves once the frame is written; without one it resolves at once
  // and captures nothing, so a fixture that calls it renders as any other (snap.mjs).
  window.__snapFrame = async (holdMs) => {
    if (!${JSON.stringify(frames)}) return;
    const started = await serverFetch("/__snap/frame-start?" + new URLSearchParams({ hold: holdMs }));
    if (!started.ok) throw new Error("no frame: " + (await started.text()));
    for (let ask = 0; ask < 200; ask++) {
      await new Promise((done) => setTimeout(done, 25));
      const reply = await serverFetch("/__snap/frame");
      if (!reply.ok) throw new Error("no frame: " + (await reply.text()));
      if (reply.status === 200) return;
    }
    throw new Error("no frame within 5 seconds of the page's time");
  };
  // A fixture's \`storage\` is what this browser had kept from an earlier visit, written before the app starts.
  for (const [key, value] of Object.entries(fixture.storage ?? {})) localStorage.setItem(key, value);
  const listeners = {};
  // A closed stream, as the page's Reload notice closes it (#909), delivers nothing more.
  let stream = null;
  const fire = (name, payload) => stream?.readyState !== 2 && (listeners[name] ?? []).forEach((h) => h({ data: JSON.stringify(payload) }));
  // The app's errors are the fixture's appErrors key (none by default), sent as \`server-error\` events, as the server sends an error it logged.
  window.EventSource = class {
    readyState = 0;
    constructor() {
      stream = this;
    }
    addEventListener(name, handler) {
      (listeners[name] ??= []).push(handler);
      if (name === "server-error") for (const error of fixture.appErrors ?? []) setTimeout(() => handler({ data: JSON.stringify(error) }));
    }
    removeEventListener(name, handler) {
      listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler);
    }
    close() {
      this.readyState = 2;
    }
  };
  // A \`history\` of { __kept: rows } answers as the server does (\`session_history\`), over the listed sessions that ended or were cleared and
  // these rows, the stored and the hidden ones. A \`sessions\` event, and \`__snapKeep(rows)\`, which gives other rows, tell the page that it changed.
  let listed = Array.isArray(fixture.sessions) ? fixture.sessions : [];
  const historyRows = () => [
    ...listed.filter((s) => s.state === "ended" || s.off_list).map((s) => ({
      id: s.id, name: s.name || s.prompt_name || s.identity.name || s.folder_name, project: s.project, folder: s.cwd, branch: s.transcript.branch ?? s.identity.branch ?? null,
      agent: s.capabilities.agent, last_event_at: s.last_event_at, turns: s.turns.length, hidden: false, in_history: true, ended: s.state === "ended", unreadable: false,
    })),
    ...fixture.history.__kept,
  ];
  const historyCounts = () => ({ history: historyRows().filter((r) => !r.hidden).length, hidden: historyRows().filter((r) => r.hidden).length });
  const historyPage = ({ query, view, before }) => {
    const place = (r) => [-r.last_event_at, r.id, Number(r.unreadable)];
    const order = (a, b) => {
      const at = place(a).findIndex((part, i) => part !== place(b)[i]);
      return at < 0 ? 0 : place(a)[at] > place(b)[at] ? 1 : -1;
    };
    const rows = historyRows()
      .filter((r) => r.hidden === (view === "hidden") && [r.name, r.project.split("/").pop(), r.branch ?? ""].some((field) => field.toLowerCase().includes(query.trim().toLowerCase())))
      .sort(order)
      .filter((r) => !before || order(r, before) > 0);
    return { rows: rows.slice(0, 100), more: rows.length > 100, ...historyCounts() };
  };
  const emit = (name, payload) => {
    if (name === "sessions") listed = payload;
    fire(name, payload);
    if (name === "sessions" && fixture.history?.__kept) fire("history", historyCounts());
  };
  window.__snapKeep = (rows) => {
    fixture.history = { __kept: rows };
    fire("history", historyCounts());
  };
  const invoke = async (command, args) => {
    const reply = fixture[command];
    if (command === "history" && reply?.__kept) return historyPage(args);
    // A reply that depends on one argument: { __by: "id", values: { <id>: reply } }.
    const found = reply?.__by ? (reply.values[args?.[reply.__by]] ?? null) : reply;
    // A reply of { __throw: "why" } is a command that fails with that reason.
    if (found?.__throw) throw found.__throw;
    // A reply of { __delay: ms, value } comes after ms: a command whose answer lands after the page has drawn. A value of
    // { __throw: "why" } fails then.
    if (found?.__delay) {
      await new Promise((done) => setTimeout(done, found.__delay));
      if (found.value?.__throw) throw found.value.__throw;
      return found.value ?? null;
    }
    return found ?? null;
  };
  // The page's own log lines (\`/api/log\`) are not echoed back; only an app error reaches the page, as \`server-error\`.
  window.fetch = async (url, init) => {
    const command = /\\/api\\/(\\w+)$/.exec(String(url))?.[1];
    if (!command) return { ok: false, status: 404, json: async () => "no such command" };
    try {
      const reply = command === "log" ? null : await invoke(command, init?.body ? JSON.parse(init.body) : undefined);
      return { ok: true, status: 200, json: async () => reply };
    } catch (why) {
      return { ok: false, status: 500, json: async () => String(why) };
    }
  };
  // A fixture's script raises a server event with __snapEmit, as the stream would.
  window.__snapEmit = emit;
  // \`__snapStream(state)\`: the stream opens ("open"), fails while the browser retries it ("error"), or is refused, so the browser closes it
  // for good ("refused"), as a real one does across a drop or a restart (#909).
  window.__snapStream = (state) => {
    if (stream.readyState === 2) return;
    if (state === "refused") stream.readyState = 2;
    (listeners[state === "open" ? "open" : "error"] ?? []).forEach((h) => h({}));
  };
  // \`__snapName(node)\`: a node's accessible name, as the accessibility pass reads it (a11y.mjs).
  ${nameSource}
  // A reload fixture can change the stub before the page makes its first requests.
  ${fixture.snapSetup ?? ""}
})();`;

// How long after its load a page on virtual time starts its script, in ms, which costs nothing there.
const startDelay = 2500;
// On the real clock the script starts when the page is ready instead (#1642): three drawn frames in a row with no timer waiting and no
// animation running. A reply the stub gives late (`__delay`) is such a timer; every other one has landed before the next frame. What takes longer
// than `startDelay` by itself, such as an introduction's 4.5 s or a spinner, is not waited for: it was never over when a script started. Nor is
// what the page does on an interval or frame by frame. A page that is not ready within `readyWithin` ms of its load fails with what it still
// waits for. The timers are counted from before the app starts.
const readySource = (readyWithin) => `
  const { setTimeout: startTimer, clearTimeout: endTimer } = window;
  const due = new Map();
  window.setTimeout = (run, ms = 0, ...rest) => {
    const id = startTimer((...given) => { due.delete(id); run(...given); }, ms, ...rest);
    if (ms <= ${startDelay}) due.set(id, ms);
    return id;
  };
  window.clearTimeout = (id) => { due.delete(id); endTimer(id); };
  const awaited = () => [
    ...[...due.values()].map((ms) => "a timer of " + ms + " ms"),
    ...document.getAnimations()
      .filter((each) => each.timeline === document.timeline && each.playState === "running" && each.effect.getComputedTiming().endTime <= ${startDelay})
      .map((each) => (each.transitionProperty ?? each.animationName ?? "a movement") + " on " + (each.effect.target?.id || each.effect.target?.getAttribute("class") || each.effect.target?.nodeName)),
  ];
  const ready = () => new Promise((done) => {
    let still = 0;
    const late = startTimer(() => done(awaited().join(", ") || "a drawn frame"), ${readyWithin});
    const look = () => {
      still = awaited().length ? 0 : still + 1;
      if (still < 3) return requestAnimationFrame(look);
      endTimer(late);
      done(null);
    };
    requestAnimationFrame(look);
  });`;

// What runs in the page's head, after the stub: the body's classes (set once the body exists), then the fixture's script once
// the UI has drawn (the page has loaded and its first replies have landed): with `readyWithin`, the limit in ms of a page on the real clock, when it
// is ready, and a page that never is fails with the reason and runs nothing. The script is the body of an async function that
// gets `log`; what it logs reaches snap's output, and a line that starts `snap:fail` makes snap exit non-zero. A script that
// throws logs a `snap:fail` line. The hover rule's check, then the accessibility pass, run after it in every page, also after a script
// that returned early or threw (hover.mjs, a11y.mjs). A fixture with `contrast` runs the contrast pass (contrast.mjs) before them.
// With `end`, the page logs that line last, once all of these have run, on every load: a runner that asks for it knows the page is done.
export const headSource = ({ bodyClasses = [], script = null, contrast = false, end = null, readyWithin = null } = {}) => {
  const passes = [["script", script ?? ""], ...(contrast ? [["contrast pass", contrastAudit]] : []), ["hover check", hoverAudit], ["accessibility pass", a11yAudit]];
  const run = ([what, source]) => `
    try {
      await (async (log) => {\n${source}\n})(log);
    } catch (error) {
      log("snap:fail the ${what} threw: " + error);
    }`;
  const last = end === null ? "" : `
    log(${JSON.stringify(end)});`;
  return `{${readyWithin === null ? "" : readySource(readyWithin)}
  // Chrome's own \`beforeinstallprompt\` (the snap site is installable) never reaches the page: the install line's fixture sends its own (#885).
  addEventListener("beforeinstallprompt", (event) => { if (event.isTrusted) event.stopImmediatePropagation(); }, true);
  addEventListener("DOMContentLoaded", () => document.body.classList.add(...${JSON.stringify(bodyClasses)}));
  const start = async () => {
    const log = (...parts) => console.log(parts.join(" "));${readyWithin === null ? "" : `
    const why = await ready();
    if (why !== null) {
      log("snap:fail the page was not ready ${readyWithin / 1000} s after its load: " + why);${last}
      return;
    }`}${passes.map(run).join("")}${last}
  };
  addEventListener("load", ${readyWithin === null ? `() => setTimeout(start, ${startDelay})` : "start"});
}`;
};

// How long a page on the real clock may take to be ready, in ms.
const readyLimit = 20_000;

export const snapPage = (index, fixture, options = {}) =>
  index.replace(
    '<script type="module"',
    () => `${fixture.portLine ? "" : "<style>#port-line { display: none !important; }</style>\n  "}<script>${stubSource(fixture, options)}${headSource({ script: fixture.snapScript ?? null, contrast: !!fixture.contrast, readyWithin: fixture.realTime ? (fixture.readyWithin ?? readyLimit) : null, ...options })}</script>\n  <script type="module"`,
  );

// The page's console messages in Chrome's stderr, as the page logged them. Chrome writes a message with line breaks over several
// lines, so a message is read up to its `", source: `, not to the end of its line (#1570).
export const consoleLines = (stderr) =>
  [...stderr.matchAll(/CONSOLE[^\]\n]*\] "([\s\S]*?)", source: /g)].map(([, said]) => said.replace(/\\"/g, '"').replace(/\\n/g, "\n"));

// Whether the run failed: a log line that starts `snap:fail`, or an uncaught exception or unhandled rejection in the page,
// which Chrome logs as `Uncaught …` (#144).
// A fixture that names its last line (`snapDone`) fails too when that line never came: Chrome's virtual time budget can cut the script
// off before its assertions run, and nothing else would say so.
export const failed = (lines, done = undefined) =>
  lines.some((line) => line.startsWith("snap:fail") || line.startsWith("Uncaught")) || (done !== undefined && !lines.includes(done));

// What `snap` prints when Chrome exits non-zero: the status and the last lines of its stderr, which the console lines leave out.
// A zero status reports nothing.
export const chromeFailure = (status, stderr, tail = 10) =>
  status === 0 ? "" : `chrome: exit status ${status}\n${stderr.trimEnd().split("\n").slice(-tail).join("\n")}`;
