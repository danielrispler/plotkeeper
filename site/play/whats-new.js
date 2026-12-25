import { pageStore } from "./dom.js";
const KEY = "shown-version";
export function whatsNew(stored, current, visible) {
    if (stored === null)
        return { toast: false, store: true };
    if (stored === current)
        return { toast: false, store: false };
    if (!newer(current, stored))
        return { toast: false, store: true };
    return { toast: true, store: visible };
}
function newer(a, b) {
    const parts = (version) => version.split(".").map((part) => Number.parseInt(part, 10) || 0);
    const [x, y] = [parts(a), parts(b)];
    for (let at = 0; at < Math.max(x.length, y.length); at++)
        if ((x[at] ?? 0) !== (y[at] ?? 0))
            return (x[at] ?? 0) > (y[at] ?? 0);
    return false;
}
const kept = pageStore(KEY);
export const releaseUrl = (version) => `https://github.com/danielrispler/plotkeeper/releases/tag/v${version}`;
export function startWhatsNew(version, show) {
    const visible = () => document.visibilityState === "visible";
    const store = () => kept.set(version);
    const decided = whatsNew(kept.get(), version, visible());
    if (decided.toast)
        show(version, releaseUrl(version));
    if (decided.store)
        return store();
    if (!decided.toast)
        return;
    const seen = () => {
        if (!visible())
            return;
        store();
        document.removeEventListener("visibilitychange", seen);
    };
    document.addEventListener("visibilitychange", seen);
}
