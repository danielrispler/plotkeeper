export const UNREACHABLE = "plotkeeper is not reachable";
const CLOSED = 2;
export class CommandError extends Error {
    name = "CommandError";
}
async function post(command, args) {
    const response = await fetch(`/api/${command}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(args ?? {}) }).catch(() => {
        throw new CommandError(UNREACHABLE);
    });
    const body = await response.json().catch(() => null);
    if (!response.ok)
        throw new CommandError(typeof body === "string" ? body : `${command}: ${response.status}`);
    return body;
}
export function transport() {
    let source;
    const heard = [];
    let opens = 0;
    const tell = (state) => {
        for (const handler of heard)
            handler(state);
    };
    const reportFocus = () => post("page_focus", { focused: document.visibilityState === "visible" && document.hasFocus() }).catch(() => { });
    const stream = () => {
        if (!source) {
            source = new EventSource("/events");
            source.addEventListener("open", reportFocus);
            source.addEventListener("open", () => tell(opens++ > 0 ? "reopened" : "opened"));
            const opened = source;
            opened.addEventListener("error", () => tell(opened.readyState === CLOSED ? "closed" : "retrying"));
            addEventListener("focus", reportFocus);
            addEventListener("blur", reportFocus);
            document.addEventListener("visibilitychange", reportFocus);
        }
        return source;
    };
    const logger = (level) => async (line) => void (await post("log", { level, line }));
    return {
        core: { invoke: (command, args) => post(command, args) },
        event: {
            listen: (name, handler) => {
                const on = (message) => handler({ payload: JSON.parse(message.data) });
                stream().addEventListener(name, on);
                return Promise.resolve(() => source?.removeEventListener(name, on));
            },
            connection: (handler) => {
                heard.push(handler);
                stream();
            },
            stop: () => source?.close(),
        },
        log: { warn: logger("warn"), error: logger("error") },
    };
}
if (globalThis.window)
    window.__TAURI__ ??= transport();
