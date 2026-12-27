// The session list, on the window's right: one line per session, sorted by state, its status shown
// by shape (danielrispler/Falinks#572), each session's subagents nested under it. When the window is narrow, or `[` folds it,
// it collapses to a strip of glyphs and labels, which opens the full list on hover, on click or on `[`. Its pure parts are `list-model.ts`.

import { logStop } from "./stop-rules.js";
import { age, cut, element, failure, glyphOnly, hint, invoke, keepOnly, keepsFold, keyed, mark, newest, patch, pressable, prose, statusLine, stepText, text } from "./dom.js";
import { setBadge } from "./install-hint.js";
import { hideClearToast, showClearToast } from "./toast.js";
import { counts } from "./times.js";
import { logo, logoKey, noContextNote } from "./logos.js";
import { holdGroups, knownProjects, projectGroups, type ProjectGroup } from "./projects.js";
import { openMap, shownProject } from "./map.js";
import { pressHeader } from "./map-model.js";
import { closePanel, panelShown, redrawPanel, showHistory } from "./panel.js";
import { heldSession, heldSessions, isSelected, setListed, studio } from "./state.js";
import { titled } from "./keys.js";
import { stateLabels, type MarkWhy, type HistoryRow, type ProjectMark, type Session, type SessionState, type Subagent } from "./types.js";
import { shownState } from "./words.js";
import { hoverAgents, isFound, refreshAgents, rowNote } from "./map-agents.js";
import { showTitle } from "./alerts.js";
import { briefMarkFor, openBriefOnMap, waitingOf } from "./rail-brief.js";
import {
  agentLine,
  agentState,
  type Children,
  type Folded,
  childrenOf,
  chipText,
  clearing,
  contextTitle,
  doneCount,
  drawn,
  folds,
  heldAgents,
  landedToClear,
  rowMark,
  rowText,
  rowTime,
  secondLine,
  sessionName,
  sidebarSessions,
  status,
  stripLabels,
  withNote,
} from "./list-model.js";

/** What the list asks of the page above it, given by `main.ts`: a press on a row, a row's Hide, and a session's last Headline. */
type ListDeps = {
  pressSession(id: string, agent: string | null): unknown;
  askHide(session: { id: string; name: string }): Promise<void>;
  lastHeadline(session: Pick<Session, "turns">): string | null;
  // What the page keeps of sessions, pruned to those it holds whenever the list arrives.
  forget(sessions: Session[]): void;
  // The sessions shown were drawn, so `listOrder` may have changed: an arrival, Clear landed or its Undo.
  drawn(): void;
};
let deps: ListDeps = { pressSession: () => {}, askHide: async () => {}, lastHeadline: () => null, forget: () => {}, drawn: () => {} };

/** Wires the list to the page: what it asks of it, and its project dots read again when the window gains focus. */
export function startList(given: ListDeps) {
  deps = given;
  window.addEventListener("focus", () => {
    staleDots();
    drawSidebar();
  });
  // The rows' spinners step together, whenever each row came: a step is a drawing of the page, almost all it costs at rest, and theirs is one (#1565).
  document.addEventListener("animationstart", ({ animationName, target }) => {
    if (animationName === "spin") for (const turn of (target as Element).getAnimations()) turn.startTime = 0;
  });
}

// The project header's quiet dot (#386): a broken law or a waiting PR brief, never mist (#1376), drawn as the map's mist. Its hover names which
// lit it. The marks are read when the saved list changes and when the window gains focus, never on a timer.
const marks = new Map<string, MarkWhy[]>();
let marksStale = true;
const whyText: Record<MarkWhy, string> = { broken: "A test that backs a law failed on main", brief: "A PR brief is waiting" };
const dotTitle = (why: MarkWhy[]): string => why.map((reason) => whyText[reason]).join("\n");
export const staleDots = () => {
  marksStale = true;
};
// One read at a time asked for: `marksStale` is cleared when it starts and set again when it fails, so the next draw of the list asks again;
// a read's answer that came after a newer one asked is dropped.
const latestDots = newest();
async function readDots() {
  marksStale = false;
  let now: ProjectMark[] | undefined;
  try {
    now = await latestDots(invoke("map_marks", { projects: knownProjects() }));
  } catch (e) {
    marksStale = true;
    throw e;
  }
  if (!now) return;
  const key = (entries: [string, MarkWhy[]][]) => JSON.stringify(entries);
  if (key(now.map((mark) => [mark.project, mark.why])) === key([...marks])) return;
  marks.clear();
  for (const mark of now) marks.set(mark.project, mark.why);
  drawSidebar();
}

// A press on a project's name (#386): its map shows, and a session's panel of another project closes.
function pressHead(path: string) {
  const projectOf = (id: string) => heldSession(id)?.project ?? null;
  const next = pressHeader({ project: shownProject(), panel: panelShown() }, path, projectOf);
  if (next.panel === null && panelShown() !== null) closePanel();
  openMap(next.project);
}

// The state groups folded in a project, idle only, and the idle groups Daniel opened, by project and state,
// which stay open when the list is drawn again.
const collapsed: SessionState[] = ["idle"];
const opened = new Set<string>();
// The projects whose group Daniel folded: its header stays, with its rollup.
const shut = new Set<string>();
const projectOpen = (key: string) => !shut.has(key);



// The name's hover, only for a session named from its first prompt, by a writer or by its words: its full name, then the identity's PR
// and worktree, which that name leaves out. Any other name is in the row's own hint.
function nameTitle(session: Session): string {
  const [name, identity] = [sessionName(session), session.identity.name];
  return session.name || !identity || name === identity ? "" : `${name} · ${identity}`;
}

// The name's node: cut text that scrolls in place, keyed before its hint, which only a prompt-named session has.
function nameNode(session: Session): HTMLElement {
  const node = keyed(cut(text("span", sessionName(session), "name")), `name-${session.id}`);
  const full = nameTitle(session);
  return full ? hint(node, full, "start") : node;
}

// The mark's node: a mark named by what it says in full, the context's tokens among them; an empty one, with no context, is none.
function markNode(session: Session): HTMLElement {
  const node = text("span", rowMark(session), "id");
  node.setAttribute("data-key", `mark-${session.id}`);
  // A span is no button: its hint opens once the helper's pointer path reaches it (#586).
  const context = contextTitle(session.transcript.context);
  return context ? mark(node, context, "start") : node;
}


// A status's glyph, named by its word, so the shape is never alone.
function glyph(where: string, state: string, unseen = false, landed = false, unwatched = false): HTMLElement {
  const [shape, word] = status(state, unseen, landed, unwatched);
  const node = text("span", "", "glyph");
  node.dataset.glyph = shape;
  node.setAttribute("role", "img");
  node.setAttribute("aria-label", word);
  if (shape === "check") {
    node.setAttribute("data-key", `glyph ${where}`);
    return mark(node, word, "start");
  }
  return node;
}

// A row's key, by session id then "session" or a subagent's id: its item's, a collapsed row's and a known subagent's.
const rowKey = (session: Pick<Session, "id">, id: string) => `${session.id} ${id}`;

// The rows collapsed, by their key, kept while the app runs.
const folded = new Set<string>();
const foldedIn = (session: Pick<Session, "id">): Folded => ({ has: (id) => folded.has(rowKey(session, id)) });


function done(all: Children, children: Subagent[] = []): HTMLElement[] {
  const faded = doneCount(all, children);
  return faded ? [text("span", `${faded} done`, "id")] : [];
}

// A row's lines: its name and status glyph, then, if any, what it is doing, muted. Its hint pairs
// the name with the status's word, and a note on its footprint when it has one.
function rowLines(button: HTMLElement, state: string, name: HTMLElement[], below: HTMLElement[] | null, unseen = false, landed = false, unwatched = false, note: string | null = null) {
  const first = text("span", "", "l1");
  first.append(...name, glyph(button.getAttribute("data-key") ?? "", state, unseen, landed, unwatched));
  button.append(first);
  button.classList.toggle("unseen", unseen);
  if (below) {
    const second = text("span", "", "l2");
    second.append(...below);
    button.append(second);
  }
  hint(button, withNote(`${name[0]?.textContent ?? ""} · ${status(state, unseen, landed, unwatched)[1]}`, note), "start");
  return first;
}

// A row's button, keyed by what it selects (`patch` keeps it across updates). It selects on the press,
// so the row shows selected at once (danielrispler/Falinks#570); a click without a pointer, from the keyboard, selects too.
function selecting(id: string, agent: string | null, key = `${id} ${agent ?? ""}`): HTMLButtonElement {
  const button = pressable(document.createElement("button"), isSelected(id, agent), (event: MouseEvent) => {
    if (event.detail === 0) void deps.pressSession(id, agent);
  });
  button.dataset.key = key;
  button.addEventListener("pointerdown", (event) => event.button === 0 && deps.pressSession(id, agent));
  return button;
}

/**
 * One row: the session's name, its mark and its status glyph; while it runs or needs
 * Daniel, what it is doing and, on the row being looked at, the turn's clock.
 */
export function row(session: Session, children: Children, token: string | null = null): HTMLElement {
  const button = selecting(session.id, null);
  button.classList.add("row", "session-row");
  button.classList.toggle("found", isFound(session.id));
  const line = secondLine(session, deps.lastHeadline);
  const turn = line === null ? null : rowTime(session, isSelected(session.id));
  const clock = text("span", "", "clock");
  const first = rowLines(
    button,
    shownState(session),
    [nameNode(session), markNode(session), ...(token ? [cut(text("span", token, "id token"))] : [])],
    line === null
      ? null
      : [...done(children, children.get("session")), rowLine(line, session.id), ...(turn ? [hint(counts(clock, turn[1], `row ${session.id}`), turn[0], "start")] : [])],
    session.unseen,
    session.landed,
    !session.pid,
    rowNote(session.id),
  );
  finding(button, session.id);
  // The agent's logo leads the row, apart from its state glyph (#158).
  first.prepend(logo(logoKey(session), noContextNote(session) || undefined, `row-${session.id}`, "start"));
  return button;
}

// Hovering a session's row finds it on the map (#382, #1563) and shows its footprint (#559); a session that touched no part in the
// last 7 days says so in the row's hint, built when the row is drawn. The placement can arrive after the row: the sidebar is drawn again then.
function finding(button: HTMLElement, id: string) {
  button.addEventListener("pointerenter", () => hoverAgents(id, button));
  button.addEventListener("pointerleave", () => hoverAgents(null));
}

/**
 * The row of a session that is stored in a file of its own (#1531), which the list does not hold: its name as ended, and its agent. It is
 * keyed and pressed as `row`'s, since `patch` keeps one button as the session comes back to the list's.
 */
export function storedRow(stored: HistoryRow): HTMLElement {
  const button = selecting(stored.id, null);
  button.classList.add("row", "session-row");
  const first = rowLines(button, "ended", [keyed(cut(text("span", stored.name, "name")), `name-${stored.id}`)], null);
  finding(button, stored.id);
  first.prepend(logo(logoKey(stored), undefined, `row-${stored.id}`, "start"));
  return button;
}

// A row's line, such as a card summary stored in Hebrew, laid out by its own direction, its code spans
// cleaned as a card's are (danielrispler/Falinks#434, decision 40), its paths shortened with the full line on hover (danielrispler/Falinks#571).
function rowLine(line: string, key: string): HTMLElement {
  const [shown, full] = rowText(line);
  const node = prose("span", shown);
  node.className = "row-step";
  node.dir = "auto";
  cut(node);
  if (!full) return node;
  node.setAttribute("data-key", `step-${key}`);
  return hint(node, full, "start");
}


/**
 * A subagent's row, indented under the agent that spawned it. A worker shows its task, status and
 * last step; a helper its task, type, status, duration and result. A failed child stands out until
 * Daniel opens it.
 */
export function agentRow(session: Session, children: Children, agent: Subagent, depth: number): HTMLElement {
  const button = selecting(session.id, agent.id);
  button.classList.add("row", agent.kind);
  button.style.paddingInlineStart = `calc(var(--sp-4) + var(--indent) * ${depth + 1})`;
  const [, stateName] = agentState(session, agent);
  const details =
    agent.kind === "worker"
      ? [stepText(agent.last_step)]
      : [agent.agent_type, age(agent.started_at, agent.ended_at ?? Date.now()), agent.result];
  const line = agentLine(stateName, details);
  const first = rowLines(
    button,
    stateName,
    [text("span", agent.name, "name")],
    line === null ? null : [...done(children, children.get(agent.id)), rowLine(line, agent.id)],
  );
  first.classList.toggle("failed", agent.failed && !agent.opened);
  return button;
}

// A row control's icon: a 14px inline SVG on the current colour, in a 24x24 button (the tokens' --control and --icon).
const CHEVRON = '<path d="M5 3l4 4-4 4"/>';
const CROSS = '<path d="M3.5 3.5l7 7M10.5 3.5l-7 7"/>';
function icon(name: string, path: string, click: () => void): HTMLElement {
  const button = pressable(text("button", "", name), null, click);
  button.innerHTML = `<svg viewBox="0 0 14 14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">${path}</svg>`;
  return button;
}

/**
 * A row in the list: its toggle, when anything is drawn under it, then the row, then its PR brief's mark (#630) and its Hide. They
 * are the row's siblings, as a button holds no button, so pressing them does not select the row.
 */
export function item(
  key: string,
  depth: number,
  toggle: { open: boolean; hiding: number } | null,
  row: HTMLElement,
  remove: HTMLElement | null,
  brief: HTMLElement | null = null,
  erase: HTMLElement | null = null,
) {
  const node = document.createElement("div");
  node.className = "item";
  node.dataset.key = key;
  if (toggle) {
    const fold = icon("fold", CHEVRON, () => {
      if (!folded.delete(key)) folded.add(key);
      drawSidebar();
    });
    // Named for its row's session or worker (spec #658), a worker with no name as its log's title names it (`log.ts`), with a fixed
    // hint; whether it is open is said by `aria-expanded` alone (#456).
    fold.dataset.key = `${key} fold`;
    fold.setAttribute("aria-label", `Subagents of ${row.querySelector(".name")?.textContent || "Subagent"}`);
    fold.setAttribute("aria-expanded", String(toggle.open));
    hint(fold, "Show or hide its subagents", "start");
    // The count goes after the name, as the toggle's column has room only for its chevron.
    if (toggle.hiding) row.querySelector(".name")?.after(text("span", `${toggle.hiding} hidden`, "id"));
    fold.style.insetInlineStart = `calc(var(--indent) * ${depth})`;
    node.append(fold);
  }
  node.append(row, ...[erase, brief, remove].filter((control) => control !== null));
  return node;
}

/**
 * The Hide of session `id`'s row (decision of the session list's fold and delete, renamed by #1524): the rail's dialog, asked from the row.
 * `patch` keeps the first button and its listener, so the press asks `name` for the name as it is then.
 */
export function hiding(id: string, name: () => string): HTMLElement {
  const button = icon("hide", CROSS, () => void deps.askHide({ id, name: name() }).catch(failure("hide", "error")));
  button.dataset.key = `${id} hide`;
  button.setAttribute("aria-label", `Hide ${name()}…`);
  hint(button, "Hide this session from the list and History, into Hidden…", "start");
  return button;
}

const TRASH = '<path d="M2.5 4h9M5.5 4V2.5h3V4M3.5 4l.5 7.5h6l.5-7.5M6 6v3.5M8 6v3.5"/>';
/** The "Delete permanently" of session `id`'s row in History or Hidden (#1542). `patch` keeps the first button, so `run` reads what it needs at the press. */
export function deleting(id: string, name: string, run: () => void): HTMLElement {
  const button = icon("erase", TRASH, run);
  button.dataset.key = `${id} erase`;
  button.setAttribute("aria-label", `Delete ${name} permanently…`);
  hint(button, "Delete this session permanently: says what stays first…", "start");
  return button;
}

// A session's row, then its subagents under the agent that spawned them, at any depth, and those
// with no known spawn under "Unattached". A faded subagent is not drawn, and its parent's line counts
// it, unless anything below it is drawn: then it keeps its line, so its children stay under it. A
// collapsed row hides its subagents, but not one that needs Daniel or failed unopened. While the list is held, a subagent it did not
// know when the pointer came in waits, but one that stands out shows at once, as under a collapsed row (`heldAgents`); one drawn meanwhile
// stays known.
function tree(session: Session, token: string | null): HTMLElement[] {
  const agents = holding ? heldAgents(session, (agent) => knownAgents.has(rowKey(session, agent.id))) : session.agents;
  if (holding) for (const agent of agents) knownAgents.add(rowKey(session, agent.id));
  const children = childrenOf({ agents });
  const shut = foldedIn(session);
  const rows = (parent: string, depth: number, under: boolean) =>
    drawn(session, children, parent, depth, shut, under).map(({ agent, depth }) =>
      item(rowKey(session, agent.id), depth, folds(session, children, [agent.id], shut), agentRow(session, children, agent, depth), null),
    );
  const under = shut.has("session");
  const unattached = rows("unattached", 2, under);
  const label = text("p", "Unattached", "unattached");
  const brief = briefMarkFor(session, waitingOf(session, drawSidebar), openBriefOnMap);
  const top = item(rowKey(session, "session"), 0, folds(session, children, ["session", "unattached"], shut), row(session, children, token), hiding(session.id, () => sessionName(heldSession(session.id) ?? session)), brief);
  return [top, ...rows("session", 1, under), ...(unattached.length ? [label, ...unattached] : [])];
}


// The strip's count of the sessions collapsed.
function idle(count: number, toggle: () => void): HTMLElement {
  const button = pressable(text("button", `${count} idle`), null, toggle);
  button.dataset.key = "strip idle";
  return hint(button, titled(studio.files.keymap, "Open the session list, idle sessions among it", "studio::ToggleList"), "start");
}

/**
 * The strip: a button per session that is not idle or ended, by its glyph and strip label, then one
 * count for those collapsed, which opens the full list.
 */
export function strip(sessions: Session[], shown = sessions.filter((session) => !collapsed.includes(session.state))): HTMLElement[] {
  const toggle = () => document.body.classList.toggle("list-open");
  const open = pressable(document.createElement("button"), null, toggle);
  open.classList.add("open");
  open.setAttribute("aria-label", "Session list");
  open.append(glyphOnly("☰"));
  open.dataset.key = "strip open";
  hint(open, titled(studio.files.keymap, "Open the session list", "studio::ToggleList"), "start");
  const labels = stripLabels(shown);
  const rest = sessions.length - shown.length;
  return [
    open,
    ...shown.map((session, i) => {
      const button = selecting(session.id, null, `strip ${session.id}`);
      button.setAttribute("aria-pressed", String(isSelected(session.id)));
      button.append(glyph(`strip ${session.id}`, shownState(session), session.unseen, session.landed), labels[i] ?? "");
      return hint(button, `${sessionName(session)} · ${status(shownState(session), session.unseen, session.landed)[1]}`, "start");
    }),
    ...(rest ? [idle(rest, toggle)] : []),
  ];
}


// The page's one Clear: the list's "Clear landed" (#244, #382), and the toast offers Undo. Its commit moves the
// sessions to History (#1524).
const stillLanded = (id: string) => landedToClear(studio.listed).find((s) => s.id === id);
const landedClear = clearing(
  { set: (run, ms) => setTimeout(run, ms), clear: (id) => clearTimeout(id as number) },
  {
    landed: stillLanded,
    commit: (session) =>
      invoke("clear_session", { id: session.id, lastEventAt: session.last_event_at }).catch((e) => {
        failure("clear_session", "error")(e);
        throw e;
      }),
    changed: (pending) => {
      if (pending.length) showClearToast(pending.length, () => landedClear.undo());
      else hideClearToast();
      drawShown();
    },
  },
);


// A project's "⋯" (#381): the one menu of the list's headers, opened under it for its project, flipped at the window's edges (#458), and
// closed by a second press, as the rail's "⋯" toggles its menu (#452's review); Remove project is in it. It is drawn only for a project with no live session: the server saves a project again for its sessions' next event, so
// removing one with live sessions would undo itself (#380's review).
function projectMore(group: ProjectGroup<Session>): HTMLElement {
  const openHere = () => element("project-actions").matches(":popover-open") && element("project-actions").dataset.project === group.key;
  // A pointer's press outside the menu light-dismisses it before the click, so whether it was open here is read at the press.
  let wasOpen = false;
  const more = pressable(text("button", "⋯", "project-more link"), null, () => {
    const menu = element("project-actions");
    const close = wasOpen || openHere();
    wasOpen = false;
    if (close) return menu.hidePopover();
    menu.dataset.project = group.key;
    // Its button is its implicit anchor (#458), which places it by CSS as the rail's "⋯" menu.
    menu.showPopover({ source: more });
  });
  more.addEventListener("pointerdown", () => (wasOpen = openHere()));
  more.dataset.key = `more ${group.key}`;
  more.setAttribute("aria-label", `More actions for ${group.name}`);
  return hint(more, "Project", "start");
}

/**
 * A project's header (#97): its name and, even while folded, its most urgent state: needs you over running. A saved project
 * with no live session is its header only, with its "⋯"; one whose folder is gone is struck through (#381).
 */
export function projectHead(group: ProjectGroup<Session>): HTMLElement {
  const head = document.createElement("div");
  head.className = ["project-head", ...(group.gone ? ["gone"] : []), ...(group.key === shownProject() ? ["current"] : [])].join(" ");
  head.dataset.key = `head ${group.key}`;
  head.dataset.project = group.key;
  const name = pressable(text("button", "", "project-toggle quiet"), null, () => pressHead(group.key));
  name.dataset.key = `toggle ${group.key}`;
  name.append(text("span", group.name, "name"));
  if (group.rollup) name.append(glyph(`head ${group.key}`, group.rollup));
  const why = marks.get(group.key);
  if (why?.length) {
    name.append(mark(keyed(text("span", "", "project-dot mist-swatch"), `dot ${group.key}`), dotTitle(why), "start"));
  }
  hint(name, `${group.gone ? `${group.key} is gone` : group.key || group.name}\nShow its map`, "start");
  // The chevron folds the group, only while it has live sessions to fold; named as the subagent chevrons are.
  const fold = group.live ? icon("fold", CHEVRON, () => {
    if (!shut.delete(group.key)) shut.add(group.key);
    drawSidebar();
  }) : null;
  if (fold) {
    fold.dataset.key = `fold ${group.key}`;
    fold.setAttribute("aria-label", `Sessions of ${group.name}`);
    fold.setAttribute("aria-expanded", String(projectOpen(group.key)));
    hint(fold, "Fold or unfold its sessions", "start");
  }
  head.append(...(fold ? [fold] : []), name, ...(group.live ? [] : [projectMore(group)]));
  return head;
}

// A project's group: its header, then, unless folded, its live sessions by state.
function projectNode(group: ProjectGroup<Session>): HTMLElement {
  const node = document.createElement("section");
  node.className = "project";
  node.dataset.key = group.key;
  node.append(projectHead(group));
  if (!projectOpen(group.key) || !group.states.length) return node;
  const body = document.createElement("div");
  body.className = "project-body";
  body.dataset.key = "body";
  // While the list is held, a state can have a second group at the project's end, for its new sessions (`holdGroups`): it is keyed apart.
  const seen = new Map<SessionState, number>();
  for (const { state, sessions } of group.states) {
    const rows = sessions.flatMap((session) => tree(session, null));
    const nth = seen.get(state) ?? 0;
    seen.set(state, nth + 1);
    const key = nth ? `${state} ${nth}` : state;
    if (!collapsed.includes(state)) {
      const states = document.createElement("div");
      states.dataset.key = key;
      states.append(...rows);
      body.append(states);
      continue;
    }
    const folded = document.createElement("details");
    folded.dataset.key = key;
    const id = `${group.key} ${state}`;
    const summary = text("summary", `${stateLabels[state]} · ${sessions.length}`);
    keepsFold(folded, summary, () => opened.has(id), (open) => (open ? opened.add(id) : opened.delete(id)));
    folded.append(hint(summary, `Show or hide the ${stateLabels[state].toLowerCase()} sessions`, "start"), ...rows);
    body.append(folded);
  }
  node.append(body);
  return node;
}

// The held order (spec #659): while the pointer is in the list (the full list, the list open over the map or the strip), the groups, the rows
// and the strip's buttons keep the places of the last draw before it came in (`holdGroups`), and their states and lines still update; when
// it leaves, the list and the strip are drawn once in the real order. `shownGroups` and `stripped` are the last draw's, held or not. The
// subagent rows hold too (spec #820, item F): `knownAgents`, by their row's key, are the subagents of the last draw before
// the pointer came in, and those drawn since.
let holding = false;
let shownGroups: ProjectGroup<Session>[] = [];
let stripped: string[] = [];
let knownAgents = new Set<string>();

/** The pointer came into the list or left it, from `main.ts`. */
export function holdList(held: boolean) {
  if (holding === held) return;
  holding = held;
  if (!held) drawShown();
}

/** The listed sessions in the order the list shows them, held or not, for the keys that step through them. */
export const listOrder = (): Session[] => shownGroups.flatMap((group) => group.states.flatMap(({ sessions }) => sessions));

// The sessions as the list has them: not read yet, read (by the first read or the stream), or a first read that failed, with the Try again
// that reads them again. Only a list that was read can say it has none.
let listRead: "waiting" | "read" | (() => void) = "waiting";
/** Whether the sessions were read. */
export const sessionsRead = () => listRead === "read";

/**
 * The sessions arrived (null), by a read or the stream, or their read failed (`again` reads them again): the list says so, unless it has
 * its sessions already (spec #1035, story 33). An arrival is drawn by the `showSessions` that follows it.
 */
export function listUnread(again: (() => void) | null) {
  if (again === null) listRead = "read";
  else if (listRead !== "read") {
    listRead = again;
    drawSidebar();
  }
}

/**
 * The project groups (#97): one per repository, in the order its sessions are listed, then the saved projects with none (#381).
 * Patched, not rebuilt, so focus and text selection survive the update (danielrispler/Falinks#570).
 */
export function drawSidebar() {
  if (marksStale && studio.projects.length) readDots().catch(failure("map_marks"));
  const groups = projectGroups(studio.listed, studio.projects, landedClear.hidden);
  shownGroups = holding ? holdGroups(shownGroups, groups) : groups;
  if (!holding) knownAgents = new Set(studio.listed.flatMap((session) => session.agents.map((agent) => rowKey(session, agent.id))));
  // A first read that failed says so, with Try again, above what is there; no session and no saved project, once read, says so in one line
  // (spec #1035).
  const line = typeof listRead === "function" ? statusLine("error", "The sessions could not be read.", listRead) : listRead === "read" && !shownGroups.length ? statusLine("empty", "No sessions") : null;
  patch(element("groups"), [...(line ? [keyed(line, "status")] : []), ...shownGroups.map(projectNode)]);
  patch(element("history-link"), [...historyLink(), ...clearLanded(landedToClear(studio.listed, landedClear.hidden))]);
}

// The session list's link: "History · N", with N ended or cleared sessions, or "History" with hidden ones alone, whose view is there (#1536),
// and when the counts did not read; none with none of them.
function historyLink(): HTMLElement[] {
  const counts = studio.history;
  if (!counts || (counts !== "unread" && !counts.history && !counts.hidden)) return [];
  const words = counts !== "unread" && counts.history ? `History · ${counts.history}` : "History";
  const link = pressable(text("button", words, "history-link"), null, showHistory);
  link.dataset.key = "history";
  return [hint(link, "Show the ended, cleared and hidden sessions", "start")];
}

// "Clear landed" at the list's end (#382), quiet, only while a landed session shows: Home's Clear (#244), with its Undo.
function clearLanded(landed: Session[]): HTMLElement[] {
  if (!landed.length) return [];
  const button = pressable(text("button", "Clear landed", "clear-landed quiet"), null, () => landedClear.clear(landedToClear(studio.listed, landedClear.hidden)));
  button.dataset.key = "clear";
  return [hint(button, "Clear every landed session; Undo for a few seconds", "start")];
}

/**
 * The sessions are grouped by project, then by state: needs you, running, your turn, idle; the idle ones
 * fold. Ended and cleared ones are in History. The rows carry their state by shape, so the groups have no heading
 * (danielrispler/Falinks#572).
 */
export function showSessions(sessions: Session[]) {
  setListed(sessions);
  // The page's caches keep only the sessions it holds (spec #548, Group 4), a stored one while it is open.
  keepOnly(folded, (key) => sessions.some((session) => key.startsWith(`${session.id} `)));
  deps.forget(heldSessions());
  if (sessions.length) logStop("session");
  void refreshAgents();
  landedClear.sync();
  // History, in the left panel, is drawn again when the list changed under it.
  redrawPanel();
  drawShown();
  drawChip(sidebarSessions(sessions));
}

/** The sessions changed in a tab nobody sees: only what shows outside the page follows, its title and the Dock badge. */
export function listedAway(sessions: Session[]) {
  setListed(sessions);
  if (sessions.length) logStop("session");
  countUnseen();
  drawChip(sidebarSessions(sessions));
}

// The tab's title counts the unseen sessions the list shows.
const countUnseen = (live = sidebarSessions(studio.listed, landedClear.hidden)) => showTitle(live.filter((session) => session.unseen).length);

/** The top bar's Needs you chip: how many sessions need Daniel, hidden when none, with its hint. */
export function drawChip(sessions: Pick<Session, "state">[]) {
  const chip = element("needs-you");
  chip.textContent = chipText(sessions);
  chip.hidden = chip.textContent === "";
  setBadge(sessions.filter((session) => session.state === "needs_you").length);
  hint(chip, "Go to the first session that needs you");
}

// What shows the listed sessions but those Clear landed hid: the list, the strip and the tab's title.
function drawShown() {
  const live = sidebarSessions(studio.listed, landedClear.hidden);
  drawSidebar();
  // The strip is the sidebar's flat list, in its order (`listOrder`). Held, its buttons keep their places, one whose session went idle among
  // them, and a new one joins the end.
  const now = listOrder().filter((session) => !collapsed.includes(session.state));
  const kept = holding ? stripped.flatMap((id) => live.find((session) => session.id === id) ?? []) : [];
  const shown = [...kept, ...now.filter((session) => !kept.includes(session))];
  stripped = shown.map(({ id }) => id);
  patch(element("strip"), strip(live, shown));
  countUnseen(live);
  deps.drawn();
}
