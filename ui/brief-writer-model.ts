// Who writes PR explanations and Catch up (#1774), as pure words: the program and the company each line names, by the server's answer
// (`brief_writers`, `BriefWriters` in `server/src/pr_briefs/queue.rs`). Nothing here knows a program but Claude Code, whose provider is the user's
// own to set.

import type { BriefWriterRow, BriefWriters } from "./types.js";

/** Whether explanations can be written; until the server said, yes. */
export const canWrite = (who: BriefWriters | null): boolean => !who || who.needs === null;

const goTo = (by: Pick<BriefWriterRow, "kind" | "provider">) => (by.kind === "claude" ? "the provider your Claude Code uses, normally Anthropic" : by.provider);

/** That a press sends `what`, and to whom. */
export function sentLine(who: BriefWriters | null, what: string): string {
  const by = who?.by;
  return `Sends ${by?.name ?? "the program picked in Settings"} ${what}.${by ? ` They go to ${goTo(by)}.` : ""}`;
}

/** What a press sends, and to whom: `what` of the change, its diff and the map. */
export const sendsLine = (who: BriefWriters | null, what: string): string => sentLine(who, `${what}, up to 64 KB of its diff, and your map`);

/** Why `what`, such as "Stories", cannot be written, null when they can. */
export const needsLine = (who: BriefWriters | null, what: string): string | null => (who?.needs ? `${what} need ${who.needs}` : null);

/** The same in a few words, for a row of the tray. */
export const needsShort = (who: BriefWriters | null): string => `briefs need ${who?.by && !who.by.found ? who.by.name : "another writer"}`;

const modelWords = (by: BriefWriterRow) => `${by.model}${by.effort ? `, ${by.effort} effort` : ""}`;
const cheaper = (by: BriefWriterRow) => by.kind === "claude" && by.model === "sonnet";

/** The name a choice is picked by: with its effort, so one set by hand is not taken for the listed one. */
export const choiceId = (by: Pick<BriefWriterRow, "kind" | "model" | "effort">): string => `${by.kind}/${by.model}/${by.effort}`;

/** The options of the setting: each program and model that can write, the ones not found shown but not pickable, and one the file names that is not listed, by its model or its effort. */
export function writerOptions(who: BriefWriters): { value: string; label: string; disabled: boolean }[] {
  const label = (by: BriefWriterRow) =>
    `${by.name} · ${modelWords(by)}${cheaper(by) ? " · costs less" : ""}${by.found ? "" : " (not found)"}`;
  const own = who.by && !who.choices.some((each) => choiceId(each) === choiceId(who.by as BriefWriterRow)) ? [who.by] : [];
  return [
    ...(who.by ? [] : [{ value: "", label: "Pick one…", disabled: true }]),
    ...[...own, ...who.choices].map((each) => ({ value: choiceId(each), label: label(each), disabled: !each.found })),
  ];
}

/** What picking `by` in place of `now` means, said before it is saved: who gets the text, and that another program is not covered by any project's yes. */
export const pickedLine = (by: BriefWriterRow, now: BriefWriterRow | null): string =>
  `${by.name} gets the PR's or the commits' text, up to 64 KB of the diff, and your map, and they go to ${goTo(by)}.${by.kind === now?.kind ? "" : " Projects that explain PRs automatically stop until you say yes again."}`;

/** Why a project that said yes is asked again (`MapState.pr_consent`, "again"). */
export const AGAIN = "You changed who writes explanations. Nothing runs by itself here until you say yes.";

/** Where the explanations a yes starts go. */
export const goesLine = (who: BriefWriters | null): string => (who?.by ? `They go to ${goTo(who.by)}. ` : "");

/** Who else a yes sends code to: the program that checks the map's text, with its company unless the explanations' line named it. */
export const checksLine = (who: BriefWriters | null): string => {
  const by = who?.reviewer;
  if (!by) return "";
  const company = by.kind === who.by?.kind ? "" : `, and it goes to ${goTo(by)}`;
  return `When your own PR changes the map's text, ${by.name} also gets a read-only copy of the project's files to check it${company}. `;
};

/** What a project's yes left out: who checks the map's text, not named in it. */
export const uncheckedLine = (who: BriefWriters | null): string =>
  who?.reviewer ? `${who.reviewer.name} does not check the map's text by itself here: your yes did not name it. To ask it too, turn this off and on.` : "";

/** The writer to offer in place of the one that is missing: the first that is installed. Never taken by itself. */
export const insteadOf = (who: BriefWriters | null): BriefWriterRow | null => (canWrite(who) ? null : (who?.choices.find((each) => each.found) ?? null));

/** What the Settings switch for automatic explanations covers. */
export const automaticLine = (who: BriefWriters | null): string =>
  `When on, each new PR of this project, whoever wrote it, is explained without asking, and again after each push. ${sendsLine(who, "the PR's description, linked issue and check results")} `;

/** Whose limits an explanation uses. */
export const loginLine = (who: BriefWriters | null): string => {
  const name = who?.by?.name;
  if (!name) return "";
  return name === "Claude Code" ? "It uses your Claude Code login: your plan's limits, or your API credit. " : `It uses your ${name} login and its limits. `;
};
