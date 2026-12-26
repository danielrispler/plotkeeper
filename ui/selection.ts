// The selection: only Daniel's click, or a session he starts (`startClaude`), changes the selected
// session, and the subagent of it whose view shows, if any. The core decides; this draws the one
// selection it returns in the list, the rail and the terminal (danielrispler/Falinks#567).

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
import { heldSession, setListed, setMissed, setPending, setSelection, studio } from "./state.js";
import { wantRoundFull } from "./rounds.js";
import { showCards, showView } from "./story.js";
import { showToast } from "./toast.js";
import type { Selection, Session } from "./types.js";

/**
 * The press shows at once in the list; then the core selects, and the window draws the selection it
 * returns. Opening a subagent's line also fades a failed helper. A later press wins over this one's
 * reply.
 */
export async function select(id: string, agent: string | null = null) {
  // The map is the page's base (#386): the session's project's map shows, and its story opens in the left panel (#385) at once; a worker's
  // log opens there once the server has opened it.
  // Of a stored session the page knows no project before the server read its file, which can fail: nothing of the page moves until then (#1531).
  const session = heldSession(id);
  if (session) turnTo(session, agent);
  const pressed = { id, agent };
  setPending(pressed);
  showSessions(studio.listed);
  try {
    let selected = await invoke("select", { id });
    if (agent !== null) {
      selected = await invoke("open", { agentId: agent });
      setListed(await invoke("sessions"));
    }
    // The cards come first, so the rail draws the new session once, with its cards (danielrispler/Falinks#567).
    const cards = await invoke("cards");
    if (studio.pending === pressed) {
      setPending(null);
      document.body.classList.remove("list-open");
      // Selecting a session, the one shown too, decides the rail's mode afresh (ticket #977), and the session panel's snapshot (#1023).
      forgetMode();
      forgetPanel();
      if (!session && selected?.session.id === id) turnTo(selected.session, agent);
      show(selected);
      showCards(cards);
      showSession(selected?.session ?? null, true, selected?.agent ?? null);
      if (agent !== null && selected?.agent === agent) showPanel(selectedView(id, selected.session.project, agent).panel);
    }
  } catch (e) {
    if (studio.pending === pressed) {
      setPending(null);
      showSessions(studio.listed);
    }
    failure("select", "error")(e);
  }
  await catchUp().catch(failure("catch up"));
}

// Shows the map of `session`'s project, and its story in the left panel; a worker's log opens there later.
function turnTo(session: Session, agent: string | null) {
  const page = selectedView(session.id, session.project, agent);
  if (page.project !== shownProject()) openMap(page.project);
  if (agent === null) showPanel(page.panel);
}

/**
 * A press on a session's row in the list or in the map's list of a part's agents: a second press on the session the panel shows closes the panel (#385);
 * otherwise it selects, and the session's open round opens full size (spec #998).
 */
export function pressSession(id: string, agent: string | null = null) {
  if (agent === null && pressRow(panelShown(), id) === null) return closePanel();
  if (agent === null) wantRoundFull(id);
  return select(id, agent);
}

// History's ▶ (#1089): selects the session, and its panel's first draw enters Timeline mode.
onPlay((id) => {
  wantTimeline(id);
  void select(id).finally(() => unwantTimeline(id));
});

/**
 * A ruled-out note's Open turn (spec #1134): Timeline mode on session `id` at its turn whose id is `turn`, the session selected as History's
 * ▶ selects it, from the map with another session or none selected. Read points move only as Timeline mode moves them.
 */
export function openTurn(id: string, turn: string) {
  wantTimeline(id, turn);
  void select(id).finally(() => unwantTimeline(id));
}

/**
 * Whether plotkeeper still has session `id` (a row id), in the list or stored; a ruled-out note of one it has not, or of a hidden one, shows
 * "(session no longer kept)".
 */
export async function sessionKept(id: string): Promise<boolean> {
  if (heldSession(id)) return true;
  const row = await invoke("history_row", { id });
  return row !== null && !row.hidden;
}

/**
 * Selects no session, as closing the left panel's story does (#385): the core clears the selection and what is viewed, and the bare map stays.
 */
export async function deselect() {
  setPending(null);
  try {
    const selected = await invoke("select", { id: null });
    const cards = await invoke("cards");
    if (studio.pending) return; // a press since wins
    document.body.classList.remove("list-open");
    show(selected);
    showCards(cards);
    showSession(null, true);
  } catch (e) {
    failure("select none", "error")(e);
  }
}

// Draws the selection and cards that events sent while a press waited; fetched again, since an
// event held back may predate the press's reply. A read that fails leaves them missed, for the next press's catch-up.
async function catchUp() {
  if (studio.pending || !studio.missed) return;
  const [selected, cards] = await Promise.all([invoke("selected"), invoke("cards")]);
  if (studio.pending) return; // a newer press draws its own reply, and catches up after it
  setMissed(false);
  show(selected);
  showCards(cards);
}

export function show(selected: Selection | null) {
  setSelection(selected);
  showSessions(studio.listed);
  showToast();
  showView(selected);
  showSession(selected?.session ?? null, false, selected?.agent ?? null);
  followSelection(selected?.session.id ?? null);
  rewatch().catch(failure("watch"));
}
