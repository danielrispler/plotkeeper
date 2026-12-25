import { element, pageStore } from "./dom.js";
import { explanationsOn, onExplanations } from "./explanations.js";
import { watchSeen } from "./seen.js";
export const mistIntroduction = "Mist marks changes you haven't caught up on yet. Select a misted part to see what changed.";
const words = {
    mist: mistIntroduction,
    turn: "Parts your agent works in light up as it works",
    story: "This PR's story is ready: play it to see what changed",
};
const pending = new Set();
const seen = new Set();
let stop = null;
export function introduce(feature) {
    if (!explanationsOn() || seen.has(feature) || pending.has(feature))
        return;
    pending.add(feature);
    showNext();
}
function showNext() {
    if (stop)
        return;
    for (const feature of pending) {
        const kept = pageStore(`introduced-${feature}`);
        if (kept.get()) {
            seen.add(feature);
            pending.delete(feature);
            continue;
        }
        const line = element("map-introduction");
        line.textContent = words[feature];
        let timer;
        const unwatch = watchSeen(line, {
            active: () => line.isConnected && explanationsOn(),
            onSeen: () => {
                seen.add(feature);
                kept.set("1");
                line.classList.add("seen");
                timer = setTimeout(() => {
                    stop?.();
                    showNext();
                }, 4500);
            },
        });
        stop = () => {
            unwatch();
            clearTimeout(timer);
            line.classList.remove("seen");
            line.textContent = "";
            pending.delete(feature);
            stop = null;
        };
        return;
    }
}
export function clearIntroductions() {
    pending.clear();
    stop?.();
}
onExplanations(() => {
    if (!explanationsOn())
        clearIntroductions();
});
