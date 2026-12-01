// The page's one seam to plotkeeper (danielrispler/plotkeeper#325, spec #319 "The page and its transport"): a command is
// `POST /api/<command>` with its arguments as JSON, an event comes on the one `EventSource` at `/events`, and a log line is posted to
// `/api/log`. It installs the seam `dom.ts` reads, so nothing else in the page knows the transport.

import type { Command } from "./types.js";

/** What a command rejects with when plotkeeper cannot be reached (#1046): the one message for it, which the notice line reads. */
export const UNREACHABLE = "plotkeeper is not reachable";

// The seam: commands, events and log lines. Its global keeps the name the Tauri shell gave it (#332 archived the shell), since the node
// tests stand in for it under that name; only this file and `dom.ts`'s one reader name it.
type Seam = {
  core: { invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
  log: { warn(message: string): Promise<void>; error(message: string): Promise<void> };
  event: {
    listen<T>(event: string, handler: (event: { payload: T }) => void): Promise<() => void>;
    /** Hears the stream open, reopen after its first open, fail while the browser retries it, and close for good (#909). */
    connection(handler: (state: Connection) => void): void;
    /** Closes the stream for good: no event of it reaches a listener after. */
    stop(): void;
  };
};
/**
 * The stream's state for a tab across a restart or a drop (#909): `opened` on its first open, the load's, `reopened` on each open after it,
 * `retrying` on an error the browser retries (plotkeeper stopped, or the network dropped), `closed` when the browser gave up on it, as it does
 * when a refusal answers.
 */
export type Connection = "opened" | "reopened" | "retrying" | "closed";
// `EventSource.CLOSED`, by its value, so a stand-in `EventSource` need not define it.
const CLOSED = 2;
declare global {
  interface Window {
    __TAURI__: Seam;
  }
}

/** A command the server refused: its message is the refusal's reason, the body the server sent, else the command and its status. */
export class CommandError extends Error {
  override name = "CommandError";
}

// The reply as JSON; a refusal rejects with a `CommandError` whose message is its reason, as a command's `Err` was.
async function post(command: Command | "log" | "page_focus", args: unknown): Promise<unknown> {
  // `fetch` rejects only when no reply came (plotkeeper is down); an HTTP refusal is a reply and keeps its reason.
  const response = await fetch(`/api/${command}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(args ?? {}) }).catch(() => {
    throw new CommandError(UNREACHABLE);
  });
  const body: unknown = await response.json().catch(() => null);
  if (!response.ok) throw new CommandError(typeof body === "string" ? body : `${command}: ${response.status}`);
  return body;
}

/** The seam over `fetch` and `EventSource`, which are read when used, so a page or test may stub them. */
export function transport(): Seam {
  let source: EventSource | undefined;
  const heard: ((state: Connection) => void)[] = [];
  let opens = 0;
  const tell = (state: Connection) => {
    for (const handler of heard) handler(state);
  };
  // Whether this tab is one Daniel is looking at: visible and focused. The server reads it as the window's focus.
  const reportFocus = () => post("page_focus", { focused: document.visibilityState === "visible" && document.hasFocus() }).catch(() => {});
  const stream = () => {
    if (!source) {
      source = new EventSource("/events");
      source.addEventListener("open", reportFocus);
      source.addEventListener("open", () => tell(opens++ > 0 ? "reopened" : "opened"));
      const opened = source;
      opened.addEventListener("error", () => tell(opened.readyState === CLOSED ? "closed" : "retrying"));
      addEventListener("focus", reportFocus);
      addEventListener("blur", reportFocus);
      document.addEventListener("visibilitychange", reportFocus);
    }
    return source;
  };
  const logger = (level: "warn" | "error") => async (line: string) => void (await post("log", { level, line }));
  // The trust boundary: a reply and an event's payload are typed as `Commands` and the listener say, not checked. The wire check
  // (`server/tests/wire.rs`) holds the server's replies and argument names to those types, so the casts here are the only ones.
  return {
    core: { invoke: <T>(command: string, args?: Record<string, unknown>) => post(command as Command, args) as Promise<T> },
    event: {
      listen: <T>(name: string, handler: (event: { payload: T }) => void) => {
        const on = (message: Event) => handler({ payload: JSON.parse((message as MessageEvent<string>).data) });
        stream().addEventListener(name, on);
        return Promise.resolve(() => source?.removeEventListener(name, on));
      },
      connection: (handler) => {
        heard.push(handler);
        stream();
      },
      stop: () => source?.close(),
    },
    log: { warn: logger("warn"), error: logger("error") },
  };
}

// A test's page that imports the notice line may have no window.
if (globalThis.window) window.__TAURI__ ??= transport();
