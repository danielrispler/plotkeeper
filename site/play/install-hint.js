import { cut, element, hint, pageStore, pressable, text } from "./dom.js";
import { localDay } from "./stop-rules.js";
const DEFAULT_PORT = 47800;
const dismissed = pageStore("install-hint");
const firstDay = pageStore("first-day");
let portDue = false;
const showNotices = (installShowing) => {
    element("install-hint").hidden = !installShowing;
    element("port-line").hidden = !portDue || installShowing;
};
export function startInstallHint() {
    const line = element("install-hint");
    let saved = null;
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
    line.replaceChildren(cut(text("span", "Install plotkeeper as an app: its own window and a Dock badge")), hint(install, "Install plotkeeper as an app in Chrome"), hint(dismiss, "Hide this line for good"));
    window.addEventListener("beforeinstallprompt", (event) => {
        event.preventDefault();
        saved = event;
        offer();
    });
    document.addEventListener("visibilitychange", offer);
    window.addEventListener("appinstalled", () => {
        saved = null;
        showNotices(false);
    });
}
export function setBadge(count) {
    if (!("setAppBadge" in navigator))
        return;
    void (count > 0 ? navigator.setAppBadge(count) : navigator.clearAppBadge()).catch(() => { });
}
export function startLaunchQueue() {
    const queue = window.launchQueue;
    queue?.setConsumer(({ targetURL }) => {
        const hash = targetURL ? new URL(targetURL).hash : "";
        if (hash)
            location.hash = hash;
    });
}
export function startPortLine() {
    const line = element("port-line");
    const port = location.port;
    portDue = port !== "" && port !== String(DEFAULT_PORT);
    line.hidden = !portDue || !element("install-hint").hidden;
    if (portDue)
        cut(line, `plotkeeper is on port ${port}: an installed app window opens ${DEFAULT_PORT}`);
}
