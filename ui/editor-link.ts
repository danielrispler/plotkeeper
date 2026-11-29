// A file path drawn as a link that opens it in Daniel's editor (spec #873, S1): the path in code type, underlined, with a ↗ that is not.
// Its press asks the server's switchboard (`open_in_editor`); a refusal's reason shows in the notice line. A part's file sends no root, so
// the main checkout's copy opens; a PR brief's sends its head, and `said` hears the line to show when the reply says the PR's branch is
// not checked out.
import { code, failure, glyphOnly, hint, invoke, pressable, sayAction, text } from "./dom.js";

export const MAIN_CHECKOUT = "Opened the main checkout's copy: the PR's branch isn't checked out";

type Opened = { head?: { branch: string; commit: string }; said?: (line: string | null) => void };

export function pathLink(project: string, path: string, { head, said }: Opened = {}): HTMLButtonElement {
  const open = () =>
    invoke("open_in_editor", { project, path, ...(head ? { head } : {}) }).then((reply) => {
      const line = reply === "main" ? MAIN_CHECKOUT : null;
      // The line is drawn again with its brief, so it is not live; the press says it once, in the page's status region.
      if (line) sayAction(line);
      said?.(line);
    }, failure("open_in_editor", "error"));
  const button = pressable(text("button", "", "editor-link path-link"), null, () => void open());
  const label = code(path);
  label.translate = false;
  button.append(label, glyphOnly("↗"));
  // The visible text is the path, so the name starts with it.
  button.setAttribute("aria-label", `Open in editor: ${path}`);
  hint(button, `Open ${path} in your editor`);
  return button;
}
