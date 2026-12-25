import { hint, pressable, text } from "./dom.js";
import { messageToast } from "./toast-stack.js";
const GATE = "Summaries are off: pick a writer in Settings and press Test.";
export function writerNotices(openSettings) {
    let gated = false;
    let failure = null;
    let dismissed = false;
    let listed = false;
    let onFirstMap = true;
    let shown = "";
    const draw = () => {
        const words = failure ?? (gated && listed && !onFirstMap && !dismissed ? GATE : "");
        if (words === shown)
            return;
        shown = words;
        messageToast("writer-toast", words, {
            dismiss: () => {
                if (failure === null)
                    dismissed = true;
            },
            content: (body) => {
                if (body.querySelector("button"))
                    return;
                const settings = pressable(text("button", "Settings", "btn small"), null);
                hint(settings, "Choose or test the writer for summaries");
                settings.addEventListener("click", openSettings);
                body.append(settings);
            },
        });
    };
    return {
        place: (anyListed, firstMap) => {
            listed = anyListed;
            onFirstMap = firstMap ?? onFirstMap;
            draw();
        },
        gate: (off) => {
            gated = off;
            if (!off)
                dismissed = false;
            draw();
        },
        report: (notice) => {
            failure = notice;
            draw();
        },
    };
}
