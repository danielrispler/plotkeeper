// A Chrome of its own for the demo's tools, driven over one DevTools connection, so what two tabs send comes in one order.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";

const program = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

/** What `read` gives once it gives anything. */
export async function until(what, read, patience = 30_000) {
  for (const end = performance.now() + patience; performance.now() < end; await delay(50)) {
    const value = await read();
    if (value) return value;
  }
  throw Error(`timed out waiting for ${what}`);
}

/** A DevTools connection to `url`: `send(method, params, session)`, and `heard(method, params, session)` for each event. */
export async function connect(url, heard = () => {}) {
  const socket = new WebSocket(url);
  await Promise.race([once(socket, "open"), once(socket, "error").then(() => { throw Error(`nothing answers at ${url}`); })]);
  const waits = new Map();
  let last = 0;
  const closed = new Promise((done) => socket.addEventListener("close", done, { once: true })).then(() => {
    for (const { fail } of waits.values()) fail(Error("Chrome closed"));
    waits.clear();
  });
  socket.addEventListener("message", ({ data }) => {
    const { id, result, error, method, params, sessionId } = JSON.parse(data);
    if (!id) return heard(method, params, sessionId);
    const { done, fail } = waits.get(id);
    waits.delete(id);
    if (error) fail(Error(error.message));
    else done(result);
  });
  const send = (method, params = {}, sessionId = undefined) => new Promise((done, fail) => {
    if (socket.readyState !== WebSocket.OPEN) return fail(Error("Chrome closed"));
    waits.set(++last, { done, fail });
    socket.send(JSON.stringify({ id: last, method, params, sessionId }));
  });
  return { send, closed, close: () => socket.close() };
}

/** Runs `expression` in the page behind `send` and gives its value. */
export async function evaluate(send, expression) {
  const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
  return result.value;
}

/** Starts Chrome on `profile`, a folder of its own, with `flags` besides its own. `tab` opens a page; `closed` settles when Chrome is gone, however it went. */
export async function startChrome(profile, flags = []) {
  const child = spawn(program, [
    "--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
    // A profile that lives for one run needs no key of the system's.
    "--use-mock-keychain", "--password-store=basic",
    // Neither tab is in front of the other.
    "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows",
    ...flags, "about:blank",
    // Its own process group: a terminal's Ctrl+C is for the tool, which then closes it.
  ], { stdio: ["ignore", "ignore", "pipe"], detached: true });
  let said = "";
  child.stderr.on("data", (chunk) => { said += chunk; });
  const kill = () => child.kill("SIGKILL");
  process.once("exit", kill);
  child.once("exit", () => process.off("exit", kill));
  const address = await until("Chrome", () => {
    if (child.exitCode !== null) throw Error(`Chrome stopped: ${said.slice(-500)}`);
    return /DevTools listening on (ws:\/\/\S+)/.exec(said)?.[1];
  }).catch((error) => {
    kill();
    throw error;
  });
  const hearers = new Map();
  const { send, closed } = await connect(address, (method, params, session) => hearers.get(session)?.(method, params));

  /**
   * A page of its own, with no cookie or storage of another's: `script` runs in it before its own code, `heard` gets its events. `visitor` is
   * how someone sees it: with a finger ("touch") or a mouse, and with the focus where they press. Without, it is always seen and focused.
   */
  const tab = async ({ script = "", heard = () => {}, width = 1440, height = 900, visitor }) => {
    const { browserContextId } = await send("Target.createBrowserContext");
    const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId });
    const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
    hearers.set(sessionId, heard);
    const own = (method, params) => send(method, params, sessionId);
    await own("Page.enable");
    await own("Runtime.enable");
    await own("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: visitor === "touch" });
    if (visitor === "touch") await own("Emulation.setTouchEmulationEnabled", { enabled: true });
    // Seen and focused, whichever tab is in front.
    if (!visitor) await own("Emulation.setFocusEmulationEnabled", { enabled: true });
    await own("Page.addScriptToEvaluateOnNewDocument", { source: script });
    return { send: own, js: (expression) => evaluate(own, expression), address: `ws://127.0.0.1:${new URL(address).port}/devtools/page/${targetId}` };
  };
  const stop = async () => {
    const gone = child.exitCode === null && child.signalCode === null ? once(child, "exit") : null;
    await Promise.race([send("Browser.close").catch(() => {}), delay(2000)]);
    if (gone) await Promise.race([gone, delay(3000).then(() => { kill(); return gone; })]);
    // Its updater and its crash handler outlive it, and hold this open.
    child.stderr.destroy();
  };
  return { tab, closed, stop };
}
