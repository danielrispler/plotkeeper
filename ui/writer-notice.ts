import { hint, pressable, text } from "./dom.js";
import { messageToast } from "./toast-stack.js";

const GATE = "Summaries are off: pick a writer in Settings and press Test.";

/** A writer failure can explain the same condition more specifically than the gate. */
export function writerNotices(openSettings: () => void) {
  let gated = false;
  let failure: string | null = null;
  let shown = "";
  const draw = () => {
    const words = failure ?? (gated ? GATE : "");
    if (words === shown) return;
    shown = words;
    messageToast("writer-toast", words, {
      content: (body) => {
        if (body.querySelector("button")) return;
        const settings = pressable(text("button", "Settings", "btn small"), null);
        hint(settings, "Choose or test the writer for summaries");
        settings.addEventListener("click", openSettings);
        body.append(settings);
      },
    });
  };
  return {
    gate: (off: boolean) => {
      gated = off;
      draw();
    },
    report: (notice: string | null) => {
      failure = notice;
      draw();
    },
  };
}
