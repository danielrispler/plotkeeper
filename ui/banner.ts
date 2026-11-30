// "Where we were" (danielrispler/plotkeeper#124): the banner the rail opens on when Daniel returns to a session. Three lines
// built from facts: the last Headline with its age, what happened since he looked, and what is open. The Brief folds inside.

import { age, hint, keyed, prose, text } from "./dom.js";
import type { OpenItem, Session, Since } from "./types.js";

// A session whose last turn ended this long ago, with unseen turns, shows the banner.
const bannerAfter = 15 * 60_000;

// Whether the banner shows when Daniel selects the session: an idle or ended one with a turn, or one with unseen turns
// whose last turn ended `bannerAfter` ago or more.
export function showsBanner(session: Pick<Session, "state" | "unseen" | "turns">, now: number): boolean {
  const last = session.turns.at(-1);
  if (!last) return false;
  if (session.state === "idle" || session.state === "ended") return true;
  return session.unseen === true && last.ended_at !== null && now - last.ended_at >= bannerAfter;
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

// "2 turns · 4 files · checks passed"; a check that failed or only ran is counted by itself.
export function sinceText(since: Since): string {
  if (since.turns === 0) return "Nothing new since you looked";
  const checks = since.failed || since.ran ? [`${since.passed} passed`, `${since.failed} failed`, `${since.ran} ran`].filter((part) => !part.startsWith("0 ")).join(", ") : since.passed ? "passed" : "";
  return [plural(since.turns, "turn"), ...(since.files ? [plural(since.files, "file")] : []), ...(checks ? [`checks ${checks}`] : [])].join(" · ");
}

// The banner is kept for one reading of the session: until Daniel selects another, or a prompt starts a turn.
export type Banner = { session: string; turns: number; since: Since };
export const bannerFor = (session: Pick<Session, "id" | "state" | "unseen" | "turns" | "since_looked">, now: number): Banner | null =>
  showsBanner(session, now) ? { session: session.id, turns: session.turns.length, since: session.since_looked } : null;
export const bannerLives = (banner: Banner | null, session: Pick<Session, "id" | "state" | "turns">): boolean =>
  banner !== null && banner.session === session.id && session.turns.length === banner.turns && session.state !== "running" && session.state !== "needs_you";

// The sessions whose banner's Brief Daniel left open, so each draw of the rail draws it open again (spec #661).
const briefOpen = new Set<string>();

/** The banner of `session`, keyed by it, so the rail's `patch` keeps it, and its Brief's fold, across draws. */
export type BannerFacts = { session: string; headline: string | null; endedAt: number | null; since: Since; open: OpenItem[]; brief: Node[] };
export function bannerElement({ session, headline, endedAt, since, open, brief }: BannerFacts, now = Date.now()): HTMLElement {
  const node = keyed(document.createElement("section"), `banner ${session}`);
  node.id = "banner";
  node.className = "banner";
  const row = (label: string, ...content: (HTMLElement | string)[]) => {
    const line = document.createElement("p");
    line.append(text("span", label, "label"), " ", ...content);
    return line;
  };
  node.append(
    text("p", "Where we were", "banner-title"),
    row("Last", prose("span", headline ?? "No Headline"), ...(endedAt === null ? [] : [text("span", ` · ${age(endedAt, now)} ago`, "age")])),
    row("Since you looked", sinceText(since)),
    row("Open", open.length ? open.map((item) => item.text).join(" · ") : "Nothing open"),
  );
  if (brief.length) {
    const fold = keyed(document.createElement("details"), `banner-brief ${session}`);
    fold.className = "banner-brief";
    fold.open = briefOpen.has(session);
    fold.addEventListener("toggle", () => (fold.open ? briefOpen.add(session) : briefOpen.delete(session)));
    const body = document.createElement("section");
    body.append(...brief);
    fold.append(hint(text("summary", "Brief"), "Show or hide the Brief: where the session stands"), body);
    node.append(fold);
  }
  return node;
}

/**
 * The rail's two modes (spec #967, "The rail (page)"): Decision mode while the session needs Daniel (a question, a plan, a permission, a
 * blocked command or a round), Context mode otherwise.
 */
export type Mode = "decision" | "context";
export const modeOf = (state: Session["state"]): Mode => (state === "needs_you" ? "decision" : "context");

/**
 * The mode on screen and what it was decided from (ticket #977): the session, its turn count, and the "since you looked" line, which shows
 * only when the session is selected and "Where we were" would have shown. `released`: Daniel acted in the view.
 */
export type Hold = { session: string; turns: number; mode: Mode; since: Since | null; released: boolean };
type Held = Pick<Session, "id" | "state" | "unseen" | "turns" | "since_looked">;
const decided = (session: Held, since: Since | null): Hold => ({ session: session.id, turns: session.turns.length, mode: modeOf(session.state), since, released: false });

/**
 * The mode for `session`, given the one held: decided when the session is selected (no hold, or another session's), and kept while Daniel
 * reads, in both directions, so only the layout waits. A prompt (a turn added) or an act in the view (`released`) decides it again, with
 * no since line: he has looked.
 */
export function heldMode(hold: Hold | null, session: Held, now: number): Hold {
  if (hold === null || hold.session !== session.id) return decided(session, showsBanner(session, now) ? session.since_looked : null);
  if (hold.released || hold.turns !== session.turns.length) return decided(session, null);
  return hold;
}
