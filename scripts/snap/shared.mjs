// `npm run snap:all`: renders every fixture (scripts/snap/fixtures.ts) in one shared headless browser (browser.mjs)
// driven over the DevTools protocol, and lists every failure at its end. Run `npm run build` first.
// `npm run snap:all -- --shard=<i>/<n>` renders only the i-th of n shares (shard.mjs), as a Release PR's two macOS jobs do (#432).
// `npm run snap:some -- <fixture>… [--repeat <n>]` renders only those, each n times, and prints what their scripts logged.
//
// Each fixture has a browser context and a host name of its own, so no two share storage or a cache, and its page is told it has the focus.
// Two lanes run side by side, one for fixtures on virtual time and one for those on the real clock (`realTime`). A page must log the
// runner's own last line, after its script and every check, and the fixture's `snapDone` when it names one. It is judged once its virtual
// time is over, or a moment after that line on the real clock, so an error its script leaves behind still counts.
// Nothing is retried. Before the real fixtures each run renders the self-check (fixtures-selfcheck.ts).
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { browserPath } from "./browser.mjs";
import { fixtures } from "./fixtures.ts";
import { selfCheck } from "./fixtures-selfcheck.ts";
import { budgetOf, inputCalls, inputNames, pixels, sizeOf } from "./input.mjs";
import { failed, snapPage } from "./page.mjs";
import { shard } from "./shard.mjs";

// How long one fixture may take, and how long the browser may take to answer at its start or to open a page.
const fixtureLimit = 90_000;
const answerLimit = Number(process.env.SNAP_ANSWER_MS ?? 20_000);
// What a page's load may take of its virtual time, on top of the fixture's budget: about 50 ms here, 130 in a Chrome of its own (`snap`).
const loading = 500;
// Virtual time runs ahead of the browser's drawing, so a script that waits for a frame can get it only once its time is over. The page is
// given all of its time at once, as Chrome gives it to `snap`, and then this many drawn frames to reach its end. Given in steps with a
// frame between them instead, the page would draw a few times a second, and a script would find a panel still sliding in.
const lastFrames = 20;
// How long a page may still raise an error after its last line, when that came on the real clock or in one of those frames.
const settling = 100;
// How long a page may ask for nothing, with all its questions answered, before the runner looks whether its time has stopped (`virtualTime`).
const quiet = 300;
const endLine = "snap:page-ended";
// The fixtures only `snap:some` renders, each with its reason. What the others check is checked in a fixture or a test beside them (#1575).
const leftOut = {
  railIdleFail: "fails on purpose",
  railPlain: "railBriefOpened and listBriefMark are built on it",
  mapBusy: "mapPartKeys, mapPartRedraw and mapSheetFocus are built on it",
  mapBroken: "mapBrokenSheet, mapProof and mapBrokenLog are the same map, further on",
  railRunning: "snap:rail draws it",
  railIdle: "snap:rail draws it",
  railPlanTerminal: "snap:rail draws it",
  snapFrames: "the demo of frame mode, which a Node test runs",
};
const names = Object.keys(fixtures).filter((name) => !Object.hasOwn(leftOut, name));

const usage = (why) => {
  console.error(`snap: ${why}\nusage: npm run snap:all [-- --shard=<i>/<n>]\n       npm run snap:some -- <fixture>… [--repeat <n>]`);
  process.exit(2);
};
const asked = (() => {
  try {
    const { values, positionals } = parseArgs({ allowPositionals: true, options: { some: { type: "boolean" }, repeat: { type: "string" }, shard: { type: "string" } } });
    const unknown = positionals.filter((name) => !Object.hasOwn(fixtures, name));
    if (unknown.length) return usage(`no such fixture: ${unknown.join(", ")}`);
    if (values.some ? !positionals.length : positionals.length || values.repeat) return usage(values.some ? "snap:some needs a fixture's name" : "snap:all renders every fixture; snap:some takes names and --repeat");
    const repeat = Number(values.repeat ?? 1);
    if (!Number.isInteger(repeat) || repeat < 1) return usage(`--repeat takes a whole number above 0, not ${values.repeat}`);
    const queue = shard(values.some ? positionals : names, values.shard).flatMap((name) => Array.from({ length: repeat }, () => name));
    return { command: values.some ? "snap:some" : "snap:all", some: values.some, queue };
  } catch (why) {
    return usage(why.message);
  }
})();
// On GitHub's Ubuntu runner 2 on the real clock take as long as 4, since the other lane ends last, and at 4 more fixtures ran late (#1581).
// GitHub's Macs have 3 cores: with 5 pages at once `mapResize`, 26 s there alone, took 88 to 108 s of its 90 (#1583).
const usual = { virtual: 3, clock: process.env.CI ? 2 : 4 };
const lanes = asked.some ? { virtual: 1, clock: 1 } : process.env.CI && process.platform === "darwin" ? { virtual: 2, clock: 1 } : usual;
const say = (line) => console.log(`${asked.command}: ${line}`);

const wait = (ms, value) => new Promise((done) => setTimeout(() => done(value), ms));
/** A browser that cannot be used any more: it ends the run, whatever else was going on. */
class BrowserLost extends Error {}
let lose;
const lost = new Promise((_, no) => (lose = no));
lost.catch(() => {});

// The pages being rendered, by host name.
const open = new Map();
let hosts = 0;
// The fixtures whose stopped time was started again, and how often.
const woken = new Map();

const dist = resolve(import.meta.dirname, "../../dist");
const index = readFileSync(join(dist, "index.html"), "utf8");
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const files = new Map();
const server = createServer((req, res) => {
  const url = new URL(req.url, "http://x");
  const page = open.get(req.headers.host.split(".")[0]);
  const reply = (status, body, type) => {
    res.statusCode = status;
    if (type) res.setHeader("content-type", type);
    res.end(body);
  };
  if (url.pathname.startsWith("/__snap/")) {
    if (!page) return reply(410, "the fixture is over");
    page.owed++;
    res.on("close", () => {
      page.owed--;
      page.answered = Date.now();
    });
    // The first answer to a self-check page with `heldAnswer` counts as given, and reaches it only once its time is started again.
    if (page.hold) {
      Object.assign(page, { hold: false, owed: 0, answered: Date.now() });
      page.free = () => {
        page.owed++;
        page.answer(url, reply).catch((why) => reply(500, String(why)));
      };
      return;
    }
    page.answer(url, reply).catch((why) => reply(500, String(why)));
    return;
  }
  if (url.pathname === "/index.html") return reply(page ? 200 : 410, page?.html, "text/html");
  const file = join(dist, url.pathname);
  if (!files.has(file)) files.set(file, file.startsWith(dist) && extname(file) && existsSync(file) ? readFileSync(file) : null);
  const body = files.get(file);
  return body ? reply(200, body, types[extname(file)] ?? "application/octet-stream") : reply(404);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));

// The browsers started here, ended with the run however it ends. Each leads a process group of its own, so its helpers end with it.
const started = new Set();
process.on("exit", () => {
  for (const { child, profile } of started) {
    try {
      process.kill(-child.pid, "SIGKILL");
    } catch {
      // The group has already ended.
    }
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 50 });
  }
});
for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143], ["SIGHUP", 129]]) process.on(signal, () => process.exit(code));

// Starts a browser and gives the address its DevTools listen at.
const launch = (program, flags) => {
  const profile = mkdtempSync(join(tmpdir(), "snap-shared-chrome-"));
  const child = spawn(program, ["--headless", "--disable-gpu", "--force-device-scale-factor=1", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", ...flags, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], detached: true });
  started.add({ child, profile });
  let stderr = "";
  return new Promise((done, no) => {
    child.on("error", (why) => no(new BrowserLost(`it did not start: ${why.message}`)));
    child.on("exit", (code, signal) => no(new BrowserLost(`it ended at its start (${signal ?? code}):\n${stderr.trimEnd().split("\n").slice(-10).join("\n")}`)));
    child.stderr.on("data", (chunk) => {
      stderr = (stderr + chunk).slice(-20_000);
      const address = /DevTools listening on (ws:\S+)/.exec(stderr)?.[1];
      if (address) done(address);
    });
  });
};

// One browser over one DevTools connection. `send` gives a call's reply, `ask` one the browser owes at once: a browser that does not answer
// it, or whose connection closes, is lost. `on` takes a page's events, by its session.
const connect = async (starting) => {
  const calls = new Map(), on = new Map();
  let id = 0, socket;
  const gone = (why) => {
    lose(why);
    for (const { no } of calls.values()) no(why);
    calls.clear();
  };
  const send = (method, params = {}, sessionId = undefined) =>
    new Promise((ok, no) => {
      if (socket.readyState !== WebSocket.OPEN) return no(new BrowserLost("its connection is closed"));
      calls.set(++id, { method, ok, no });
      socket.send(JSON.stringify({ id, method, params, sessionId }));
    });
  const owed = async (what, reply) => {
    const late = Symbol("late");
    let timer;
    const answer = await Promise.race([reply, new Promise((done) => (timer = setTimeout(() => done(late), answerLimit)))]).finally(() => clearTimeout(timer));
    if (answer !== late) return answer;
    const why = new BrowserLost(`it gave no answer within ${answerLimit / 1000} s ${what}`);
    gone(why);
    throw why;
  };
  const ask = (method, params) => owed(`to ${method}`, send(method, params));
  const first = async () => {
    socket = new WebSocket(await starting);
    socket.onmessage = ({ data }) => {
      const reply = JSON.parse(data);
      if (!reply.id) return on.get(reply.sessionId)?.(reply);
      const call = calls.get(reply.id);
      calls.delete(reply.id);
      return reply.error ? call?.no(new Error(`${call.method}: ${reply.error.message}`)) : call?.ok(reply.result);
    };
    await new Promise((done, no) => {
      socket.onopen = done;
      socket.onclose = () => {
        const why = new BrowserLost("its connection closed");
        gone(why);
        no(why);
      };
    });
    return send("Browser.getVersion");
  };
  const { product } = await owed("of its start", first());
  return { product, send, ask, on };
};

const program = process.env.SNAP_DEVTOOLS ? null : await browserPath().catch((why) => {
  console.error(why.message);
  process.exit(1);
});
// SNAP_DEVTOOLS=<address> uses a browser that already listens there, and SNAP_ANSWER_MS is `answerLimit`: both are for the tests, not a setting.
const start = (...flags) => connect(program === null ? process.env.SNAP_DEVTOOLS : launch(program, flags));
// What the page is told it is pointed at with is a setting given at start, so a fixture with `touch` runs in a second browser. Blink's own
// numbers: hover "none" is 1 and "hover" 2, a coarse pointer 2 and a fine one 4. A headless browser on Linux reports no mouse by itself.
const mouse = "--blink-settings=primaryHoverType=2,availableHoverTypes=2,primaryPointerType=4,availablePointerTypes=4";
let touching;
const touch = () => {
  touching ??= start("--blink-settings=primaryHoverType=1,availableHoverTypes=1,primaryPointerType=2,availablePointerTypes=2");
  return touching;
};

// What a page asks of the runner over `/__snap/` (page.mjs): real input, and the page's own picture for the contrast pass. A reply that is
// not there within 100 ms is answered 202, so a page on virtual time, which a waiting fetch holds, lets its time run and asks again.
const answers = (fixture, send) => {
  const inputs = new Map();
  let shot = null, id = 0;
  const poll = async (path, result, reply) => {
    try {
      if (!(await Promise.race([result.then(() => true), wait(100, false)]))) return reply(202, path);
      reply(200, "done");
    } catch (why) {
      reply(500, String(why));
    }
    inputs.delete(path);
  };
  const page = {
    last: "",
    // The answers it still waits for, and when it got the latest one.
    owed: 0,
    answered: 0,
    hold: Boolean(fixture.heldAnswer),
    async answer(url, reply) {
      const waiting = inputs.get(url.pathname);
      if (waiting) return poll(url.pathname, waiting, reply);
      const kind = url.pathname.slice("/__snap/".length);
      if (kind === "shot-start") {
        if (!fixture.contrast) throw new Error("the fixture has no contrast");
        shot = send("Page.captureScreenshot", { format: "png" }).then(({ data }) => pixels(Buffer.from(data, "base64")));
        shot.catch(() => {});
        return reply(200, "started");
      }
      if (kind === "shot") {
        if (!shot) throw new Error("no shot was started");
        const drawn = await Promise.race([shot, wait(100)]);
        return drawn ? reply(200, drawn, "application/octet-stream") : reply(202, "not yet");
      }
      if (!inputNames.has(kind)) return reply(404);
      const needs = kind === "key" ? "realKeys" : "realPointer";
      if (!fixture[needs]) throw new Error(`the fixture has no ${needs}`);
      page.last = `awaiting ${kind} ${url.search}`;
      const result = (async () => {
        for (const [method, params] of inputCalls(kind, url.searchParams)) await send(method, params);
        page.last = `took ${kind} ${url.search}`;
      })();
      const path = `/__snap/input/${++id}`;
      inputs.set(path, result);
      return poll(path, result, reply);
    },
  };
  return page;
};

// A page of its own in the browser: a context and a window, empty until it is sent somewhere.
const openTab = async (browser, width, height) => {
  const { browserContextId } = await browser.ask("Target.createBrowserContext");
  const { targetId } = await browser.ask("Target.createTarget", { url: "about:blank", browserContextId, width, height, newWindow: true });
  const { sessionId } = await browser.ask("Target.attachToTarget", { targetId, flatten: true });
  return {
    send: (method, params) => browser.send(method, params, sessionId),
    listen: (events) => browser.on.set(sessionId, ({ method, params }) => events[method]?.(params)),
    close: async () => {
      browser.on.delete(sessionId);
      await browser.ask("Target.disposeBrowserContext", { browserContextId });
    },
  };
};

// A page's virtual time: `hold` stops it before the load, `give` lets it run for so long, and `watch` starts it again when it has stopped for
// good. On GitHub's Macs an answer over `/__snap/` can reach the page only once its time moves, while its time waits for that
// answer: neither goes on (#1583). A page that stands still so, with no answer owed to it, gets 20 ms that wait for nothing, and then waits
// for its answers as before. Its checks are the same, and so is the time it has in all: what it was given at first still ends when it would
// have, and the second giving, which ends later, only makes it wait for answers again. `woke` takes the end of a stretch of time: true when
// it was those 20 ms, false when the page's own time is over.
const virtualTime = (send, name, page, budget) => {
  const policy = (policy, more) => send("Emulation.setVirtualTimePolicy", { policy, ...more });
  const give = (ms) => policy("pauseIfNetworkFetchesPending", { budget: ms, maxVirtualTimeTaskStarvationCount: 9999 });
  // Not a number while the page loads another document, which is no page that stands still.
  const clock = () => send("Runtime.evaluate", { expression: "performance.timeOrigin + performance.now()", returnByValue: true }).then(({ result }) => result.value, () => NaN);
  let ended = false, resume = null;
  const wake = async () => {
    woken.set(name, (woken.get(name) ?? 0) + 1);
    const moved = new Promise((done) => (resume = done));
    await policy("advance", { budget: 20 });
    page.free?.();
    page.free = null;
    await moved;
    resume = null;
    await give(budget);
  };
  return {
    give,
    hold: () => policy("pause"),
    woke: () => {
      if (resume) resume();
      else ended = true;
      return !ended;
    },
    watch: async (over) => {
      const still = () => !over() && !ended && page.answered && !page.owed && Date.now() - page.answered > quiet;
      while (!over() && !ended) {
        await wait(100);
        if (!still()) continue;
        const at = await clock();
        await wait(250);
        if (still() && (await clock()) === at) await wake();
      }
    },
  };
};

// Loads a fixture's page and lets it run until it has said its last line. Gives what the page logged (`said`), whether it reached its end
// (`ended`), and what cut it off, if anything did (`cut`).
const play = async ({ send, listen }, name, fixture, page, { host, width, height }) => {
  const budget = budgetOf(fixture) + loading;
  const time = virtualTime(send, name, page, budget);
  const run = { said: [], ended: false, over: false, cut: null };
  let stop;
  const stopped = new Promise((done) => {
    stop = (cut) => done(cut);
  });
  const timer = setTimeout(() => stop(`the fixture ran past its limit of ${fixtureLimit / 1000} s${page.last ? `; its last input: ${page.last}` : ""}`), fixtureLimit);
  const hear = (line) => {
    // The page goes on while its picture is taken, and what it logs then is no part of the verdict.
    if (run.over) return;
    if (line !== endLine) return run.said.push(line);
    run.ended = true;
    // A page that reloads itself logs the runner's line on each load, so while the fixture's own last line is missing that is not the end.
    if (fixture.realTime && (saidLast(fixture, run.said) || failed(run.said))) setTimeout(() => run.ended && stop(null), settling);
  };
  const frame = () => Promise.race([send("Runtime.evaluate", { expression: "new Promise((done) => requestAnimationFrame(() => done(null)))", awaitPromise: true }).catch(() => {}), wait(1000)]);
  const timeIsOver = async () => {
    if (time.woke()) return;
    let drawn = 0;
    const finished = () => run.ended && saidLast(fixture, run.said);
    while (!run.over && !finished() && drawn++ < lastFrames) await frame();
    // Its time is over again after this, and then no frame is needed.
    if (drawn && finished() && !run.over) return time.give(settling).catch(() => {});
    stop(run.ended ? null : `the page never reached its end in its ${budget} ms of virtual time`);
  };
  listen({
    "Runtime.consoleAPICalled": ({ args }) => hear(args.map((arg) => arg.value ?? arg.unserializableValue ?? arg.description).join(" ")),
    "Runtime.exceptionThrown": ({ exceptionDetails: { text, exception } }) => hear(`${text} ${exception?.description ?? exception?.value ?? ""}`),
    // A new load has its own script and checks to end.
    "Runtime.executionContextsCleared": () => (run.ended = false),
    "Emulation.virtualTimeBudgetExpired": timeIsOver,
    "Inspector.targetCrashed": () => stop("its page crashed"),
  });
  const load = async () => {
    await Promise.all([
      send("Page.enable"),
      send("Runtime.enable"),
      send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }),
      send("Emulation.setFocusEmulationEnabled", { enabled: true }),
      ...(fixture.motion ? [send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: fixture.motion === "reduce" ? "reduce" : "no-preference" }] })] : []),
    ]);
    if (!fixture.realTime) await time.hold();
    const { errorText } = await send("Page.navigate", { url: `http://${host}.localhost:${server.address().port}/index.html` });
    if (errorText) stop(`its page did not load: ${errorText}`);
    if (fixture.realTime) return;
    await time.give(budget);
    // A page that has ended takes no more questions.
    time.watch(() => run.over).catch(() => {});
  };
  load().catch((why) => stop(`the browser refused its page: ${why.message}`));
  run.cut = await stopped;
  run.over = true;
  clearTimeout(timer);
  return run;
};
const saidLast = (fixture, said) => fixture.snapDone === undefined || said.includes(fixture.snapDone);

// Why a fixture failed, a line for each reason; none is a pass.
const reasonsOf = (fixture, { said, ended, cut }) => [
  ...(cut ? [cut] : []),
  ...said.filter((line) => failed([line])),
  ...(ended && !saidLast(fixture, said) ? [`the script never logged its last line, "${fixture.snapDone}"`] : []),
  ...(ended && fixture.contrast && !said.some((line) => line.startsWith("contrast: ")) ? ["the contrast pass never finished"] : []),
];

// The page as it is now, written as a PNG into this run's folder; gives the file's path, or null when the browser draws none within 5 s.
let pictures = null;
const picture = async ({ send }, fixture, name) => {
  // A page on virtual time draws only while that time runs.
  if (!fixture.realTime) send("Emulation.setVirtualTimePolicy", { policy: "advance" }).catch(() => {});
  const shot = await Promise.race([send("Page.captureScreenshot", { format: "png" }).catch(() => null), wait(5000)]);
  if (!shot) return null;
  pictures ??= mkdtempSync(join(tmpdir(), "snap-shared-"));
  const file = join(pictures, name);
  writeFileSync(file, Buffer.from(shot.data, "base64"));
  return file;
};

const render = async (browser, name, fixture) => {
  const host = `f${++hosts}`;
  const [width, height] = (sizeOf(name) ?? "1900x900").split("x").map(Number);
  const result = { name, said: [], reasons: [], picture: null };
  try {
    const tab = await openTab(browser, width, height);
    const page = Object.assign(answers(fixture, tab.send), { html: snapPage(index, fixture, { end: endLine }) });
    open.set(host, page);
    const run = await play(tab, name, fixture, page, { host, width, height });
    result.said = run.said;
    result.reasons = reasonsOf(fixture, run);
    if (result.reasons.length) result.picture = await picture(tab, fixture, `${host}-${name}.png`);
    await tab.close();
  } catch (why) {
    if (why instanceof BrowserLost) throw why;
    result.reasons.push(`the fixture could not be rendered: ${why.message}`);
  }
  open.delete(host);
  return result;
};

// Renders the fixtures over the two lanes and puts each result in `results`. One that cannot even be made fails like any other; only a lost
// browser ends the rest.
const rendering = new Set();
const renderAll = async (wanted, results, heard = () => {}) => {
  const virtual = [], clock = [];
  for (const next of wanted) {
    try {
      (next.make().realTime ? clock : virtual).push(next);
    } catch (why) {
      results.push({ name: next.name, said: [], reasons: [`the fixture could not be made: ${why}`], picture: null });
    }
  }
  const lane = (queue, width) =>
    Array.from({ length: width }, async () => {
      for (let next = queue.shift(); next; next = queue.shift()) {
        rendering.add(next);
        // Made again here: a fixture's times are relative to the moment it renders (fixtures.ts).
        const fixture = next.make();
        const result = await render(fixture.touch ? await touch() : await browser, next.name, fixture);
        rendering.delete(next);
        results.push(result);
        heard(result.said);
      }
    });
  await Promise.race([lost, Promise.all([...lane(virtual, lanes.virtual), ...lane(clock, lanes.clock)])]);
};

// A failed fixture as the list at the end shows it: why it failed, what else its page logged, and its picture.
const listed = ({ name, said, reasons, picture }) =>
  [name, ...[...reasons, ...said.filter((line) => !reasons.includes(line)).map((line) => `logged: ${line}`), `picture: ${picture ?? "none could be taken"}`].map((line) => `  ${line.replaceAll("\n", "\n  ")}`)].join("\n");
const failures = (results) => results.filter(({ reasons }) => reasons.length);

// The self-check's pages, each held against what it must give. True when all of them came out right.
const selfChecked = async () => {
  const results = [];
  await renderAll(Object.entries(selfCheck).map(([name, { fixture }]) => ({ name, make: fixture })), results);
  const wrong = results.filter(({ name, reasons }) => (selfCheck[name].reason ? !reasons.some((line) => selfCheck[name].reason.test(line)) : reasons.length));
  for (const result of wrong) console.error(`the self-check went wrong: ${selfCheck[result.name].reason ? `${result.name} was not reported as failed with ${selfCheck[result.name].reason}` : `${result.name} must pass`}\n${listed(result)}`);
  if (wrong.length) say("nothing else was rendered: a runner that misses a failure proves nothing");
  else if (pictures) {
    rmSync(pictures, { recursive: true });
    pictures = null;
  }
  woken.clear();
  return !wrong.length;
};

const began = Date.now();
const browser = start(mouse);
const results = [];
let passed = false;
try {
  say(`${asked.queue.length} fixtures in ${(await Promise.race([lost, browser])).product}`);
  if (await selfChecked()) {
    await renderAll(asked.queue.map((name) => ({ name, make: fixtures[name] })), results, (said) => asked.some && said.length && console.log(said.join("\n")));
    const failed = failures(results);
    for (const failure of failed) console.error(listed(failure));
    if (woken.size) say(`time had stopped in the middle of an answer and was started again: ${[...woken].map(([name, times]) => `${name} ${times} times`).join(", ")}`);
    say(`${failed.length ? `${failed.length} of ${results.length} fixtures failed,` : `${results.length} fixtures rendered`} in ${Math.round((Date.now() - began) / 1000)} s`);
    passed = !failed.length;
  }
} catch (why) {
  if (!(why instanceof BrowserLost)) throw why;
  for (const failure of failures(results)) console.error(listed(failure));
  const names = [...rendering].map(({ name }) => name);
  console.error(`${asked.command}: the browser was lost: ${why.message}${names.length ? `\nopen then: ${names.join(", ")}` : ""}`);
}
// What was printed is written out first: a pipe can still hold some of it.
process.stdout.write("", () => process.stderr.write("", () => process.exit(passed ? 0 : 1)));
