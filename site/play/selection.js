import { rewatch } from "./answer.js";
import { forgetMode } from "./banner.js";
import { forgetPanel } from "./session-panel.js";
import { onPlay } from "./history.js";
import { unwantTimeline, wantTimeline } from "./timeline.js";
import { failure, invoke } from "./dom.js";
import { openMap, shownProject } from "./map.js";
import { pressRow, selectedView } from "./map-model.js";
import { closePanel, followSelection, panelShown, showPanel } from "./panel.js";
import { showSessions } from "./list.js";
import { showSession } from "./panes.js";
import { setListed, setMissed, setPending, setSelection, studio } from "./state.js";
import { wantRoundFull } from "./rounds.js";
import { showCards, showView } from "./story.js";
import { showToast } from "./toast.js";
export async function select(id, agent = null) {
    const session = studio.listed.find((s) => s.id === id);
    if (session) {
        const page = selectedView(id, session.project, agent);
        if (page.project !== shownProject())
            openMap(page.project);
        if (agent === null)
            showPanel(page.panel);
    }
    const pressed = { id, agent };
    setPending(pressed);
    showSessions(studio.listed);
    try {
        let selected = await invoke("select", { id });
        if (agent !== null) {
            selected = await invoke("open", { agentId: agent });
            setListed(await invoke("sessions"));
        }
        const cards = await invoke("cards");
        if (studio.pending === pressed) {
            setPending(null);
            document.body.classList.remove("list-open");
            forgetMode();
            forgetPanel();
            show(selected);
            showCards(cards);
            showSession(selected?.session ?? null, true, selected?.agent ?? null);
            if (agent !== null && selected?.agent === agent)
                showPanel(selectedView(id, selected.session.project, agent).panel);
        }
    }
    catch (e) {
        if (studio.pending === pressed) {
            setPending(null);
            showSessions(studio.listed);
        }
        failure("select", "error")(e);
    }
    await catchUp().catch(failure("catch up"));
}
export function pressSession(id, agent = null) {
    if (agent === null && pressRow(panelShown(), id) === null)
        return closePanel();
    if (agent === null)
        wantRoundFull(id);
    return select(id, agent);
}
onPlay((id) => {
    wantTimeline(id);
    void select(id).finally(() => unwantTimeline(id));
});
export function openTurn(id, turn) {
    if (!sessionKept(id))
        return;
    wantTimeline(id, turn);
    void select(id).finally(() => unwantTimeline(id));
}
export const sessionKept = (id) => studio.listed.some((session) => session.id === id);
export async function deselect() {
    setPending(null);
    try {
        const selected = await invoke("select", { id: null });
        const cards = await invoke("cards");
        if (studio.pending)
            return;
        document.body.classList.remove("list-open");
        show(selected);
        showCards(cards);
        showSession(null, true);
    }
    catch (e) {
        failure("select none", "error")(e);
    }
}
async function catchUp() {
    if (studio.pending || !studio.missed)
        return;
    const [selected, cards] = await Promise.all([invoke("selected"), invoke("cards")]);
    if (studio.pending)
        return;
    setMissed(false);
    show(selected);
    showCards(cards);
}
export function show(selected) {
    setSelection(selected);
    showSessions(studio.listed);
    showToast();
    showView(selected);
    showSession(selected?.session ?? null, false, selected?.agent ?? null);
    followSelection(selected?.session.id ?? null);
    rewatch().catch(failure("watch"));
}
