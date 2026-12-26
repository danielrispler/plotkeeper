// The part sheet's Ruled out fold (spec #1134, ticket #1139): the part's ruled-out notes, one row each, newest first, as the server's
// `ruled_out` read gives them; a row opens to its quotes, Open turn and Dismiss. Absent when the part has no note, live or dismissed.
// Its glance is the live count; Copy for agent copies the live notes as plain text; "N dismissed" shows the dismissed ones with Restore.

import { copyButton } from "./copy-button.js";
import { failure, hint, invoke, pressable, text } from "./dom.js";
import type { RuledOutNote } from "./types.js";

/** Open turn and whether a session is still kept, from `selection.ts`: given at start, so this module imports neither it nor the session history. */
export type Turns = { kept: (session: string) => Promise<boolean>; open: (session: string, turn: string) => void };
let turns: Turns | null = null;
export function startRuledOut(given: Turns) {
  turns = given;
}

const day = 24 * 60 * 60 * 1000;

/** A note's age from its turn's end: days under a week, then weeks, then months. */
export function ruledAge(at: number, now = Date.now()): string {
  const days = Math.max(0, Math.floor((now - at) / day));
  if (days < 7) return `${days}d`;
  return days < 30 ? `${Math.floor(days / 7)}w` : `${Math.floor(days / 30)}mo`;
}

/** Daniel's side of a note as its row says it: `You said`, `You picked (b) · Q16`, `You agreed · Q10`, `You sent back`, or `Agent said`. */
function whoOf(note: RuledOutNote): string {
  const you = note.you;
  if (note.tag === "agent" || !you) return "Agent said";
  if ("picked" in you) return `You picked ${you.picked} · ${you.round}`;
  if ("agreed" in you) return `You agreed · ${you.agreed}`;
  return "sent_back" in you ? "You sent back" : "You said";
}

// The tag word of a copied line.
const copyTag = (note: RuledOutNote): string => {
  const you = note.you;
  if (note.tag === "agent" || !you) return "Agent said, unverified";
  return "said" in you ? "You said" : "picked" in you ? "You picked" : "agreed" in you ? "You agreed" : "You sent back";
};

/** What Copy for agent copies: the part's live notes, You said before Agent said, newest first within each, at most ten. */
export function ruledCopy(part: string, notes: RuledOutNote[]): string {
  const live = notes.filter((note) => note.dismissed_at === undefined).sort((a, b) => b.at - a.at);
  const lines = [...live.filter((note) => note.tag === "you"), ...live.filter((note) => note.tag === "agent")].slice(0, 10).map((note) => {
    const date = new Date(note.at).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
    return `- ${note.text} (${copyTag(note)}, ${date})`;
  });
  return [`Before changing ${part}: earlier sessions ruled these out. Don't retry them without a new reason.`, ...lines].join("\n");
}

// What each part's last read said, so a sheet drawn again shows its rows at once while the read comes back.
const seen = new Map<string, RuledOutNote[]>();
// Each part's rows opened, by note id, and whether its dismissed ones show: by project and part, as the map draws a new sheet each time.
const kept = new Map<string, { open: Set<string>; dismissed: boolean }>();
// Each part's sheet drawn last: a read that comes back after the map drew it again fills that one, not the sheet it replaced.
const drawers = new Map<string, (notes: RuledOutNote[]) => void>();

const quote = (who: string, words: string, className: string): HTMLElement => {
  const block = text("blockquote", "", `sheet-ruled-quote ${className}`);
  block.append(text("span", who, "sheet-ruled-q-who"), text("span", `“${words}”`, "sheet-ruled-q-text"));
  return block;
};

/**
 * Fills the Ruled out `fold` of `part` (its name `name`) in `project`: hidden until the part has a note, the glance its live count. `live` is
 * false on a past commit's sheet, which has none.
 */
export function fillRuled(fold: HTMLElement, project: string, part: string, name: string, live: boolean) {
  const box = fold.querySelector<HTMLElement>(".sheet-ruled");
  const value = fold.querySelector<HTMLElement>(".sheet-fold-value");
  if (!box || !value || !live) return;
  const key = `${project}\0${part}`;
  const state = kept.get(key) ?? { open: new Set<string>(), dismissed: false };
  kept.set(key, state);
  const draw = (notes: RuledOutNote[]) => {
    const now = notes.filter((note) => note.dismissed_at === undefined);
    const gone = notes.filter((note) => note.dismissed_at !== undefined);
    fold.hidden = notes.length === 0;
    value.textContent = String(now.length);
    const list = text("ul", "", "sheet-ruled-list");
    // Safari drops a list's semantics under `list-style: none`; the role brings them back.
    list.setAttribute("role", "list");
    for (const note of [...now, ...(state.dismissed ? gone : [])]) list.append(row(note, state, act));
    const foot = text("div", "", "sheet-ruled-foot");
    if (now.length) foot.append(copyButton("Copy for agent: what was ruled out here", "Copy a prompt for your agent: these notes, so it doesn't retry them", () => ruledCopy(name, notes)));
    if (gone.length) {
      const more = pressable(text("button", `${gone.length} dismissed`, "btn quiet sheet-ruled-more"), null, () => {
        state.dismissed = !state.dismissed;
        draw(notes);
      });
      more.setAttribute("aria-expanded", String(state.dismissed));
      hint(more, state.dismissed ? "Hide the notes you dismissed" : "Show the notes you dismissed, to restore them");
      foot.append(more);
    }
    box.replaceChildren(list, ...(foot.childNodes.length ? [foot] : []));
  };
  drawers.set(key, draw);
  const load = () =>
    invoke("ruled_out", { project, part })
      .then((found) => {
        const notes = Array.isArray(found) ? found : [];
        seen.set(key, notes);
        drawers.get(key)?.(notes);
      })
      .catch(failure("ruled_out"));
  // A dismissal or a restore is saved at once; the read after it is the truth, and what another part's sheet reads later.
  const act = (command: "ruled_out_dismiss" | "ruled_out_restore", id: string) => void invoke(command, { id }).then(load, failure(command));
  const earlier = seen.get(key);
  if (earlier) draw(earlier);
  void load();
}

function row(note: RuledOutNote, state: { open: Set<string> }, act: (command: "ruled_out_dismiss" | "ruled_out_restore", id: string) => void): HTMLElement {
  const gone = note.dismissed_at !== undefined;
  const item = text("li", "", gone ? "sheet-ruled-note dismissed" : "sheet-ruled-note");
  // A press opens or closes this row alone, so the row keeps its focus and the rest of the list stays as it is.
  const line = pressable(text("button", "", "sheet-ruled-line"), null, () => {
    if (!state.open.delete(note.id)) state.open.add(note.id);
    show();
  });
  const date = new Date(note.at).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
  hint(line, `Ruled out on ${date}\nShow or hide what was said, and its actions`);
  const meta = text("span", "", "sheet-ruled-meta");
  meta.append(text("span", whoOf(note), note.tag === "agent" ? "sheet-ruled-who agent" : "sheet-ruled-who"), ` · ${ruledAge(note.at)}`);
  line.append(text("span", note.text, "sheet-ruled-text"), meta);
  item.append(line);
  const show = () => {
    const opened = state.open.has(note.id);
    line.setAttribute("aria-expanded", String(opened));
    item.replaceChildren(line, ...(opened ? [detailOf(note, gone, act)] : []));
  };
  show();
  return item;
}

function detailOf(note: RuledOutNote, gone: boolean, act: (command: "ruled_out_dismiss" | "ruled_out_restore", id: string) => void): HTMLElement {
  const detail = text("div", "", "sheet-ruled-detail");
  const you = note.you;
  if (note.tag === "agent" || !you) detail.append(quote("Agent said · unverified", note.agent_quote ?? note.quote, "sheet-ruled-agent"));
  else {
    const block = text("p", "", "sheet-ruled-you");
    block.append(text("span", "You", "sheet-ruled-q-who"));
    if ("said" in you) block.append(text("span", `“${you.said}”`, "sheet-ruled-q-text"));
    else if ("sent_back" in you) block.append(text("span", `Sent back: “${you.sent_back}”`, "sheet-ruled-q-text"));
    else {
      const pick = text("span", "picked" in you ? `Picked ${you.picked}` : `Agreed (${you.agreed})`, "sheet-ruled-pick");
      if (you.raw) hint(pick, `Your reply: “${you.raw}”`);
      block.append(pick);
    }
    detail.append(block);
    if (note.agent_quote) detail.append(quote("Agent's reason", note.agent_quote, "sheet-ruled-agent"));
  }
  if (note.was) detail.append(text("p", `Replaced an earlier note: ${note.was}`, "sheet-ruled-was"));
  const actions = text("div", "", "sheet-ruled-actions");
  const open = pressable(text("button", "Open turn", "btn quiet sheet-ruled-open"), null, () => turns?.open(note.session, note.turn));
  actions.append(hint(open, "Open this turn in the session's Timeline"));
  // The server tells of a session in no list (#1531). One it can't tell of keeps the button, whose press says why.
  turns?.kept(note.session).then((kept) => kept || open.replaceWith(text("span", "(session no longer kept)", "sheet-ruled-gone")), failure("history_row"));
  const [word, command, words] = gone
    ? (["Restore", "ruled_out_restore", "Show this note again, on every part it is on"] as const)
    : (["Dismiss", "ruled_out_dismiss", "Hide this note on every part it is on"] as const);
  const button = pressable(text("button", word, "btn quiet sheet-ruled-dismiss"), null, () => act(command, note.id));
  hint(button, words);
  actions.append(button);
  detail.append(actions);
  return detail;
}
