import { failure, invoke } from "./dom.js";
import { platform } from "./settings.js";
import { studio } from "./state.js";
export const inHerdr = (session) => Boolean(session.terminal?.herdr);
export const jumpLabel = (terminal, on = platform) => on === "mac" && terminal?.app ? `Open in ${terminal.app}` : null;
export const jumpReason = (on = platform) => (on === "mac" ? "plotkeeper doesn't know this session's terminal" : "Jump works on macOS only");
export const jump = (session, failed = failure("jump", "error")) => void invoke("jump", { session }).catch(failed);
export function jumpToTerminal() {
    const session = studio.selection?.session;
    if (session && jumpLabel(session.terminal))
        jump(session.id);
}
