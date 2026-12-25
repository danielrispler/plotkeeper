import { diffRequest, drawDiff } from "./diff.js";
import { drawHistory } from "./history.js";
import { sessionName } from "./list-model.js";
import { followLog, showLog, showMissing } from "./log.js";
import { followPanelLog, panelShown, showPanel } from "./panel.js";
import { studio } from "./state.js";
let ready = false;
let select = () => { };
export function startPanes(selectSession) {
    select = selectSession;
    ready = true;
}
let selected = null;
export function showSession(session, clicked = false, agent = null) {
    const key = session ? `${session.id} ${agent ?? ""}` : null;
    const again = key === selected && !clicked;
    selected = key;
    const panel = panelShown();
    if (ready && again && session && agent && panel?.kind === "log" && panel.session === session.id && panel.agent === agent)
        followPanelLog();
}
diffRequest.open = (id, turn) => {
    const session = studio.listed.find((s) => s.id === id);
    if (!session?.capabilities.turn_trees || !session.turns[turn]?.files)
        return;
    showPanel({ kind: "diff", session: id, turn });
};
export const historyIn = (place) => drawHistory(place, studio.listed);
export function diffIn(place, id, turn) {
    const session = studio.listed.find((s) => s.id === id);
    if (session)
        drawDiff(place, session, turn, () => void select(id));
}
export async function logIn(place, id, agent, follow) {
    const session = studio.listed.find((s) => s.id === id) ?? (studio.selection?.session.id === id ? studio.selection.session : undefined);
    const subagent = session?.agents.find((a) => a.id === agent);
    const parent = { name: session ? sessionName(session) : "Parent session", open: () => void select(id) };
    if (!subagent)
        return showMissing(place, parent);
    await (follow ? followLog(place, id, subagent, parent) : showLog(place, id, subagent, parent));
}
