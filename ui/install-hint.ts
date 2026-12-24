// The installed app window (#885, spec #873): one quiet top-bar line that offers Chrome's install, the Dock badge, a link Chrome sends to
// the open window, and a line when the page runs off the port an installed window opens. The manifest and icons are `manifest.webmanifest`
// and `icons/`, served without the cookie (#878).

import { cut, element, hint, pageStore, pressable, text } from "./dom.js";
import { localDay } from "./stop-rules.js";

/** The port an installed app window opens: the manifest's `start_url` has no port of its own. */
const DEFAULT_PORT = 47800;

// Chrome's install event; the types of the page's lib do not hold it.
type InstallPrompt = Event & { prompt(): Promise<unknown> };

// Pressing Install or × keeps the line away for good: a per-browser convenience, so a store that throws only brings it back.
const dismissed = pageStore("install-hint");
// The local day this browser first opened the page. A store that throws has none, so there it is always the first day.
const firstDay = pageStore("first-day");

// One top-bar notice at a time: the install line wins, and the port line shows once it is not showing.
let portDue = false;
const showNotices = (installShowing: boolean) => {
  element("install-hint").hidden = !installShowing;
  element("port-line").hidden = !portDue || installShowing;
};

/**
 * Wires the install line. It shows once Chrome has said it can install (`beforeinstallprompt`), from the day after the page's first
 * day in this browser, never in the installed window (`display-mode: standalone`) and never after Install or ×; `appinstalled` hides it
 * too. A page left open since the first day looks again when it comes back into view, as Chrome says it only once a load.
 */
export function startInstallHint() {
  const line = element("install-hint");
  let saved: InstallPrompt | null = null;
  const first = () => firstDay.get() ?? localDay();
  firstDay.set(first());
  const offer = () => showNotices(saved !== null && localDay() > first() && dismissed.get() === null && !matchMedia("(display-mode: standalone)").matches);
  const close = () => {
    saved = null;
    dismissed.set("1");
    showNotices(false);
  };
  const install = pressable(text("button", "Install", "small"), null, () => {
    const prompt = saved;
    close();
    void prompt?.prompt();
  });
  const dismiss = pressable(text("button", "×", "quiet small"), null, close);
  dismiss.setAttribute("aria-label", "Dismiss");
  line.replaceChildren(
    cut(text("span", "Install plotkeeper as an app: its own window and a Dock badge")),
    hint(install, "Install plotkeeper as an app in Chrome"),
    hint(dismiss, "Hide this line for good"),
  );
  window.addEventListener("beforeinstallprompt", (event) => {
    event.preventDefault();
    saved = event as InstallPrompt;
    offer();
  });
  document.addEventListener("visibilitychange", offer);
  window.addEventListener("appinstalled", () => {
    saved = null;
    showNotices(false);
  });
}

/** The Dock badge: the needs-you count, cleared at 0, where the browser has the Badging API. */
export function setBadge(count: number) {
  if (!("setAppBadge" in navigator)) return;
  void (count > 0 ? navigator.setAppBadge(count) : navigator.clearAppBadge()).catch(() => {});
}

/** A link Chrome sends to the open window (`launch_handler`): its address is applied as a link opened in the page, by `hashchange`. */
export function startLaunchQueue() {
  const queue = (window as { launchQueue?: { setConsumer(consumer: (params: { targetURL?: string }) => void): void } }).launchQueue;
  queue?.setConsumer(({ targetURL }) => {
    const hash = targetURL ? new URL(targetURL).hash : "";
    if (hash) location.hash = hash;
  });
}

/** One quiet line when the page is on a port other than 47800, where an installed window would open instead, while the install line is not showing. */
export function startPortLine() {
  const line = element("port-line");
  const port = location.port;
  portDue = port !== "" && port !== String(DEFAULT_PORT);
  line.hidden = !portDue || !element("install-hint").hidden;
  if (portDue) cut(line, `plotkeeper is on port ${port}: an installed app window opens ${DEFAULT_PORT}`);
}
