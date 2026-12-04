// The Keep it current card (#753, "Keep it current"; ticket #766): from a quiet button in the map's head while a map is drawn, and after a
// closed draft PR's way forward, two snippets to copy so the person's agents and CI keep the map true: a line for AGENTS.md or CLAUDE.md, and
// a GitHub Actions job, offered with a GitHub `origin`. Their texts are the server's, the same Previews Finish's setup box shows (`map_setup`,
// `map-finish.ts`, #1101), which writes them on the person's opt-in; the card stays for copying them by hand. `map.ts` hands the head's box
// and button here on each draw.

import { copyButton } from "./copy-button.js";
import { hint, pressable, text } from "./dom.js";
import { setupFound } from "./map-finish.js";

// The project whose card is open: Accept's (`askKeep`) or the head button's. One project's at a time; a card is shut by its project's change.
let open: string | null = null;

/** Opens `project`'s card at its next draw: a closed PR's way forward has just put the map in place. */
export function askKeep(project: string) {
  open = project;
}

/** Wires the head's button: a press opens the shown project's card, or shuts it, and draws again. */
export function startKeep(button: HTMLElement, current: () => string | null, redraw: () => void) {
  button.addEventListener("click", () => {
    const project = current();
    if (project === null) return;
    open = open === project ? null : project;
    redraw();
  });
}

const note = "To keep the map out of git, list system-map.json in .git/info/exclude (it is local to your checkout); the check then runs on your machine only.";

function snippet(heading: string, words: string, code: string, label: string): HTMLElement {
  const section = text("section", "", "map-keep-snippet");
  const head = text("div", "", "map-keep-head");
  head.append(text("h3", heading, "map-keep-title"), copyButton(`Copy ${label}`, `Copy ${label} to paste it yourself`, () => code));
  section.append(head, text("p", words, "map-keep-words"), Object.assign(text("pre", code, "map-keep-code"), { translate: false }));
  return section;
}

/** Draws the card into `box` and shows `button` while `drawn` (a map is on the page); the card is open only for the project asked. */
export function drawKeep(box: HTMLElement, button: HTMLElement, project: string | null, drawn: boolean) {
  const shown = drawn && project !== null && open === project;
  button.hidden = !drawn;
  button.setAttribute("aria-expanded", String(shown));
  box.hidden = !shown;
  if (!shown) {
    delete box.dataset.key;
    return;
  }
  // The server's texts, asked once per project: the card draws again when they come.
  const { found, why } = setupFound(project, () => {
    delete box.dataset.key;
    drawKeep(box, button, project, drawn);
  });
  // A draw with the card as it is leaves it alone, so a selection in a snippet survives.
  const key = `${project} ${found === "asking" ? "asking" : found === null ? "failed" : "found"}`;
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  const close = pressable(text("button", "Close", "btn quiet small"), null, () => {
    open = null;
    drawKeep(box, button, project, drawn);
  });
  hint(close, "Close this card; the Keep it current button in the map's head opens it again");
  const head = text("div", "", "map-keep-head");
  head.append(text("h2", "Keep it current", "map-keep-heading"), close);
  const snippets =
    found === "asking"
      ? [text("p", "Reading what to add…", "map-keep-words")]
      : found === null
        ? [text("p", `The snippets could not be read: ${why ?? "no reason was given"}.`, "map-scan-why")]
        : [
            snippet("For your agents", "Add this line to AGENTS.md or CLAUDE.md:", found.agent.preview, "the agent line"),
            ...(found.ci ? [snippet("For CI", "Save this as a workflow under .github/workflows/, for GitHub Actions:", found.ci.preview, "the Actions workflow")] : []),
          ];
  box.replaceChildren(head, ...snippets, text("p", note, "map-keep-note"));
}
