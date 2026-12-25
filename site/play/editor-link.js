import { code, failure, glyphOnly, hint, invoke, pressable, sayAction, text } from "./dom.js";
export const MAIN_CHECKOUT = "Opened the main checkout's copy: the PR's branch isn't checked out";
export function pathLink(project, path, { root, line, head, said, words } = {}) {
    const at = () => ({ ...(root === undefined ? {} : { root }), ...(line ? { line: line() } : {}), ...(head ? { head } : {}) });
    const open = () => invoke("open_in_editor", { project, path, ...at() }).then((reply) => {
        const shown = head && reply === "main" ? MAIN_CHECKOUT : null;
        if (shown)
            sayAction(shown);
        said?.(shown);
    }, failure("open_in_editor", "error"));
    const button = pressable(text("button", words ?? "", words === undefined ? "link editor-link path-link" : "link editor-link"), null, () => void open());
    if (words === undefined) {
        const label = code(path);
        label.translate = false;
        button.append(label);
    }
    button.append(glyphOnly("↗"));
    button.setAttribute("aria-label", `Open in editor: ${path}`);
    hint(button, `Open ${path} in your editor`);
    return button;
}
