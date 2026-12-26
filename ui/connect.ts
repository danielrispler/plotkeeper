// The line under the map's head after connecting an agent (spec #1548, "On the page"): that it worked, and what makes the first agent show.
import { element, glyphOnly, hint, keyed, pageStore, patch, pressable, prose, text } from "./dom.js";
import type { Session, Wired } from "./types.js";

type Agent = Wired["agents"][number];
type Seen = Pick<Session, "capabilities" | "started_at" | "turn_span" | "last_event_at" | "state">;
type Row = { key: string; name: string; lines: string[] };
/** `words` hold their commands in backticks; `fresh` until any agent has appeared. */
type Line = { lead: "Connected." | "One step left."; words: string; fresh: boolean; rows: Row[] };

// What only the page says of an agent, under the words the server sends (`Harness::next_step`).
const more: Record<string, string> = {
  claude: "Nothing after a prompt? Run /reload-plugins in that session.",
  codex: "Codex counts new hooks: with exactly 8, all of them are plotkeeper's; with more, some are not.",
};
// When its avatar comes (spec #1556), whether it can show at once or needs a step first.
const SHOWS = "It shows on the map when it first reads a file.";
// The step of an agent that waits alone, short.
const alone: Record<string, string> = {
  codex: "Trust plotkeeper's hooks in Codex: `/fork`, then `/hooks`",
  qwen: "Open Qwen Code sessions need `/reload-plugins`",
  copilot: "Open Copilot sessions need `/new`",
  cline: "Open Cline sessions need `/new`",
};

const needStep = (names: string[]) =>
  names.length === 1 ? `${names[0]} needs one step` : `${names.slice(0, -1).join(", ")} and ${names.at(-1)} each need a step`;

function closed(waiting: Agent[]): Pick<Line, "lead" | "words"> {
  const ready = waiting.filter((agent) => !agent.step).map((agent) => agent.name);
  const steps = waiting.filter((agent) => agent.step);
  const left = steps.length ? needStep(steps.map((agent) => agent.name)) : "";
  if (!ready.length) return { lead: "One step left.", words: (steps.length === 1 && alone[steps[0]?.id ?? ""]) || left };
  const where = ready.length > 2 ? "one of your agents" : ready.join(" or ");
  return { lead: "Connected.", words: `Send your next prompt in ${where} to see it in the session list${left && `. ${left}`}` };
}

/** When `session` started or last got a prompt. Its end is neither: plotkeeper writes one itself, and it can be all that is recorded of it. */
function lastBegun(session: Seen): number {
  const onlyEnded = session.state === "ended" && session.last_event_at === session.started_at;
  return Math.max(onlyEnded ? 0 : session.started_at, session.turn_span?.start ?? 0);
}

/**
 * The line for the connected `agents`, null with none waiting, and the keys to keep as "appeared". An agent waits until a session of it
 * starts or gets a prompt, or its row is dismissed; one that needs no step also leaves once another connected agent's session does so
 * after it was connected. `kept` reads what became of a key, an agent's id and when it was connected, so one connected anew waits again.
 */
export function connectLine(agents: Agent[], sessions: Seen[], kept: (key: string) => string | null): { appeared: string[]; line: Line | null } {
  const all = agents.map((agent) => {
    const key = `${agent.id}@${agent.connected_at}`;
    const was = kept(key);
    // A ready agent leaves with any connected agent's session since it was connected itself: one from before says nothing of it.
    const counts = (session: Seen) => (agent.step ? [agent] : agents).some(({ id }) => id === session.capabilities.agent);
    const appeared = was === "appeared" || sessions.some((session) => counts(session) && lastBegun(session) >= agent.connected_at);
    return { agent, key, was, appeared };
  });
  const gone = all.filter((one) => one.appeared);
  const waiting = all.filter((one) => one.was === null && !one.appeared);
  return {
    appeared: gone.filter(({ was }) => was !== "appeared").map(({ key }) => key),
    line: waiting.length
      ? {
          ...closed(waiting.map(({ agent }) => agent)),
          fresh: !gone.length,
          rows: waiting.map(({ agent, key }) => ({ key, name: agent.name, lines: agent.next.split("\n").concat(SHOWS, more[agent.id] ?? []) })),
        }
      : null,
  };
}

// What became of each key, kept for the page's life too, as a browser may refuse storage.
const settled = new Map<string, string>();
const settledAs = (key: string) => settled.get(key) ?? pageStore(`connect:${key}`).get();
function settle(key: string, as: "appeared" | "dismissed") {
  settled.set(key, as);
  pageStore(`connect:${key}`).set(as);
}

let agents: Agent[] = [];
let sessions: Seen[] | null = null;
let drawn = "null";
/**
 * An agent the user has besides Claude Code, by its sessions' `capabilities.agent`: the first connected, else the first listed session's; null
 * with neither. Claude Code can still be in both after its program is gone.
 */
export const otherAgent = (): string | null =>
  [...agents.map(({ id }) => id), ...(sessions ?? []).map(({ capabilities }) => capabilities.agent)].find((id) => id !== "claude") ?? null;
/** Draws the line for what the page last heard of the connected agents and the sessions; nothing before the sessions are first read. */
export function drawConnect(news: { agents?: Agent[]; sessions?: Seen[] }) {
  agents = news.agents ?? agents;
  sessions = news.sessions ?? sessions;
  if (!sessions) return;
  const { appeared, line } = connectLine(agents, sessions, settledAs);
  for (const key of appeared) settle(key, "appeared");
  const now = JSON.stringify(line);
  if (now === drawn) return;
  drawn = now;
  const box = element("map-connect") as HTMLDetailsElement;
  const summary = element("map-connect-line");
  const focused = box.contains(document.activeElement);
  // The visible line is no live region: its words are said here, once for each change of them.
  element("map-connect-status").textContent = line ? `${line.lead} ${line.words.replaceAll("`", "")}` : "";
  box.hidden = !line;
  patch(element("map-connect-rows"), (line?.rows ?? []).map(rowNode));
  if (!line) {
    box.open = false;
    if (focused) element("map").focus();
    return;
  }
  box.classList.toggle("fresh", line.fresh);
  patch(summary, [
    ...(line.lead === "Connected." ? [glyphOnly("✓", "map-connect-tick")] : []),
    text("strong", `${line.lead} `),
    prose("span", line.words),
  ]);
  // The row in focus went. The next row's Dismiss would take a press meant for this one, so the focus goes to the line itself.
  if (focused && !box.contains(document.activeElement)) summary.focus();
}

function rowNode({ key, name, lines }: Row): HTMLElement {
  const row = keyed(text("li", "", "map-connect-row"), key);
  const words = text("div", "");
  words.append(text("strong", name), ...lines.map((line) => text("p", line)));
  const dismiss = keyed(pressable(text("button", "Dismiss", "quiet small"), null, () => {
    settle(key, "dismissed");
    drawConnect({});
  }), `connect-dismiss-${key}`);
  dismiss.setAttribute("aria-label", `Dismiss ${name}`);
  row.append(words, hint(dismiss, `Stop waiting for ${name}; it stays connected`));
  return row;
}
