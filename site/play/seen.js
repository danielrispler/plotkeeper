const seenAfter = 500;
export const covers = ({ element, viewport }) => element >= 0.5 || viewport >= 0.5;
const watchers = new Set();
export const recheckSeen = () => watchers.forEach((check) => check());
const interactions = ["pointermove", "pointerdown", "keydown", "wheel", "touchstart", "focusin"];
export function watchSeen(node, { active, onSeen, interaction = false, after = seenAfter }) {
    let overlap = { element: 0, viewport: 0 };
    let timer = null;
    let done = false;
    let touched = !interaction;
    const holds = () => covers(overlap) && touched && document.visibilityState === "visible" && document.hasFocus() && active();
    const stop = () => {
        done = true;
        if (timer !== null)
            clearTimeout(timer);
        timer = null;
        watchers.delete(check);
        observer?.disconnect();
        if (interaction)
            for (const type of interactions)
                node.removeEventListener(type, touch);
    };
    const touch = () => {
        touched = true;
        check();
    };
    const check = () => {
        if (done)
            return;
        const ok = holds();
        if (ok && timer === null) {
            timer = setTimeout(() => {
                timer = null;
                if (!holds())
                    return check();
                stop();
                onSeen();
            }, after);
        }
        else if (!ok && timer !== null) {
            clearTimeout(timer);
            timer = null;
        }
    };
    const observer = typeof IntersectionObserver === "undefined"
        ? null
        : new IntersectionObserver((entries) => {
            const entry = entries.at(-1);
            if (!entry)
                return;
            const area = (r) => r.width * r.height;
            const root = entry.rootBounds ?? { width: window.innerWidth, height: window.innerHeight };
            overlap = { element: entry.intersectionRatio, viewport: area(root) ? area(entry.intersectionRect) / area(root) : 0 };
            check();
        }, { threshold: Array.from({ length: 21 }, (_, i) => i / 20) });
    if (interaction)
        for (const type of interactions)
            node.addEventListener(type, touch, { passive: true });
    observer?.observe(node);
    watchers.add(check);
    return stop;
}
