import { hint, pressable, text } from "./dom.js";
import { messageToast } from "./toast-stack.js";

const GATE = "Summaries are off: pick a writer in Settings and press Test.";

/**
 * A writer failure can explain the same condition more specifically than the gate, and shows anywhere. The gate shows only while a session is
 * listed and no first map's screen does (`place`); dismissed, it stays so until a writer passes its Test (`gate(false)`).
 */
export function writerNotices(openSettings: () => void) {
  let gated = false;
  let failure: string | null = null;
  let dismissed = false;
  let listed = false;
  let onFirstMap = true;
  let shown = "";
  const draw = () => {
    const words = failure ?? (gated && listed && !onFirstMap && !dismissed ? GATE : "");
    if (words === shown) return;
    shown = words;
    messageToast("writer-toast", words, {
      dismiss: () => {
        if (failure === null) dismissed = true;
      },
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
    // `firstMap` is null while the project's map is being read: the last answer stands, so a switch between two maps moves nothing.
    place: (anyListed: boolean, firstMap: boolean | null) => {
      listed = anyListed;
      onFirstMap = firstMap ?? onFirstMap;
      draw();
    },
    gate: (off: boolean) => {
      gated = off;
      if (!off) dismissed = false;
      draw();
    },
    report: (notice: string | null) => {
      failure = notice;
      draw();
    },
  };
}
