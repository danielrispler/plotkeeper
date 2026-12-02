// A file drawn as a link that opens it in Daniel's editor (spec #873, S1): by default the path in code type, underlined, with a ↗ that is
// not. Its press asks the server's switchboard (`open_in_editor`); a refusal's reason shows in the notice line. A part's file sends no root,
// so the main checkout's copy opens; a turn's file sends its checkout's root and its first changed line once known, with words of its own
// in place of the path; a PR brief's sends its head, and `said` hears the line to show when the reply says the PR's branch is not
// checked out.
import { code, failure, glyphOnly, hint, invoke, pressable, sayAction, text } from "./dom.js";

export const MAIN_CHECKOUT = "Opened the main checkout's copy: the PR's branch isn't checked out";

type Opened = {
  root?: string;
  line?: () => number | null;
  head?: { branch: string; commit: string };
  said?: (line: string | null) => void;
  // The visible text, in place of the path.
  words?: string;
};

export function pathLink(project: string, path: string, { root, line, head, said, words }: Opened = {}): HTMLButtonElement {
  // The line is read at the press: a turn's file knows it once its hunk is read.
  const at = () => ({ ...(root === undefined ? {} : { root }), ...(line ? { line: line() } : {}), ...(head ? { head } : {}) });
  const open = () =>
    invoke("open_in_editor", { project, path, ...at() }).then((reply) => {
      // Only a PR's file can miss its branch: a part's file opens the main checkout's copy by design.
      const shown = head && reply === "main" ? MAIN_CHECKOUT : null;
      // The line is drawn again with its brief, so it is not live: the press says it once, in the page's status region.
      if (shown) sayAction(shown);
      said?.(shown);
    }, failure("open_in_editor", "error"));
  const button = pressable(text("button", words ?? "", words === undefined ? "link editor-link path-link" : "link editor-link"), null, () => void open());
  if (words === undefined) {
    const label = code(path);
    label.translate = false;
    button.append(label);
  }
  button.append(glyphOnly("↗"));
  // The name starts with what the link shows, and says which file.
  button.setAttribute("aria-label", `Open in editor: ${path}`);
  hint(button, `Open ${path} in your editor`);
  return button;
}
