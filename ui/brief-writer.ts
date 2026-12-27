// Who writes PR explanations and Catch up on the page (#1774): what the server says of it, kept here for the PR panel, the part's sheet, the
// tray and Settings; the setting itself; and the offer of the installed program where the chosen one is missing. Only a press changes the
// writer, under words that name who gets the code.

import { availability, drawWithStatus, failure, hint, invoke, isUnavailable, keyed, messageOf, pressable, statusLine, text } from "./dom.js";
import { choiceId, insteadOf, needsLine, pickedLine, writerOptions } from "./brief-writer-model.js";
import { settingsSaved } from "./explanations.js";
import { studio } from "./state.js";
import type { BriefWriterRow, BriefWriters } from "./types.js";

let who: BriefWriters | null = null;
let unread = false;
let asked = 0;
const hear: (() => void)[] = [];

/** Who writes, null until the server said. */
export const briefWriters = (): BriefWriters | null => who;
/**
 * The writer the words of a press name, which goes with it: the server sends nothing when another one writes by then. `said`: who wrote when
 * the words were drawn, for a place that is not drawn again when it changes. Words drawn before the server said who writes named nobody, so
 * their press is refused here.
 */
export function namedWriter(said: BriefWriters | null = who): BriefWriterRow["kind"] | null {
  if (unread) void refresh();
  if (said) return said.by?.kind ?? null;
  throw new Error("who writes explanations is not read yet. Try again in a moment.");
}
/** Everyone the words of a yes to automatic explanations name, which go with it as a press's writer does: who writes, and who checks the map's text. */
export function namedProviders(): BriefWriterRow["kind"][] {
  const named = [namedWriter(), who?.reviewer?.kind ?? null].filter((kind) => kind !== null);
  return [...new Set(named)];
}
/** Runs `run` each time who writes changed. */
export const onBriefWriters = (run: () => void) => void hear.push(run);

/**
 * Reads again who gets the code. A refused yes calls it too: installing or removing a program changes who checks the map's text with no
 * change of the settings, and the next press must name who it is by then.
 */
export async function refresh() {
  const mine = ++asked;
  try {
    const now = await invoke("brief_writers");
    if (mine !== asked) return;
    const same = !unread && JSON.stringify(now) === JSON.stringify(who);
    who = now;
    unread = false;
    if (same) return;
  } catch (e) {
    failure("brief_writers")(e);
    if (mine !== asked) return;
    unread = true;
  }
  for (const run of hear) run();
}

/** Reads who writes, at the start and at each change of the settings. */
export function startBriefWriter() {
  window.addEventListener("settings", () => void refresh());
  void refresh();
}

// Saves `by`, the press's own act, and nothing is sent by it. Why it was not saved, or null.
async function save(by: BriefWriterRow): Promise<string | null> {
  try {
    settingsSaved(await invoke("set_brief_writer", { writer: by.kind, model: by.model, expected: studio.texts.settings }));
    await refresh();
    return null;
  } catch (e) {
    failure("set_brief_writer")(e);
    return `Not saved: ${messageOf(e)}`;
  }
}

// Why the last press on the offer was not saved, and where it was pressed: another panel, project or writer does not show it.
let offerError: { at: string; said: string } | null = null;
/**
 * Under a line that says the chosen program is missing: the button that picks the installed one, described by what that sends and to whom. The
 * press only picks it; the usual button then shows, with the new words. None when nothing else is installed. `id`: the panel's; `project`: its.
 */
export function insteadNodes(id: string, project: string): HTMLElement[] {
  const by = insteadOf(who);
  if (!by) return [];
  const at = [id, project, choiceId(by)].join(" ");
  const says = keyed(text("p", `${pickedLine(by, who?.by ?? null)} This press sends nothing.`, "pr-quiet brief-writer-says"), `instead-says-${choiceId(by)}`);
  says.id = `${id}-instead-says`;
  const button = keyed(
    pressable(text("button", `Use ${by.name} instead`, "btn brief-writer-instead"), null, () => {
      if (isUnavailable(button)) return;
      availability(button, "", "Saving…");
      void save(by).then((error) => {
        offerError = error === null ? null : { at, said: error };
        if (error) for (const run of hear) run();
      });
    }),
    `instead-${choiceId(by)}`,
  );
  hint(button, `Write PR explanations and catch-ups with ${by.name}, ${by.model}`);
  button.setAttribute("aria-describedby", says.id);
  return [button, says, ...(offerError?.at === at ? [keyed(statusLine("error", offerError.said), "instead-error")] : [])];
}

const pickOf = (writers: BriefWriters, value: string) => {
  const pick = document.createElement("select");
  pick.classList.add("field");
  pick.id = pick.name = "brief-writer-pick";
  pick.autocomplete = "off";
  hint(pick, "The program and model that explain PRs and write catch-ups");
  for (const each of writerOptions(writers)) {
    const option = document.createElement("option");
    option.value = each.value;
    option.textContent = each.label;
    option.disabled = each.disabled;
    pick.append(option);
  }
  pick.value = value;
  return pick;
};

/** The setting: which installed program and model writes PR explanations and Catch up, saved by its own button once another is picked. */
export function briefWriterSection(): HTMLElement {
  const section = text("div", "", "writers brief-writers");
  section.id = "brief-writers";
  let picked: string | null = null;
  let said = "";
  let failed = false;
  // The select and, while another is picked, its button, as last drawn: a draw makes them anew, and the focus goes with them.
  let shown: { pick: HTMLElement | null; use: HTMLElement | null } = { pick: null, use: null };
  const use = (by: BriefWriterRow) => {
    const button = pressable(text("button", `Use ${by.name}`, "btn small writer-test"), null, () => {
      if (isUnavailable(button)) return;
      availability(button, "", "Saving…");
      void save(by).then((error) => {
        failed = error !== null;
        said = error ?? `Saved: ${by.name} writes the next one.`;
        if (!error) picked = null;
        draw();
        (shown.use ?? shown.pick)?.focus();
      });
    });
    button.id = "brief-writer-use";
    hint(button, "Save this choice; one being written now ends with the writer it started with");
    button.setAttribute("aria-describedby", "brief-writer-says");
    return button;
  };
  const rows = (writers: BriefWriters): HTMLElement[] => {
    const now = writers.by ? choiceId(writers.by) : "";
    const value = picked ?? now;
    const by = writers.choices.find((each) => choiceId(each) === value) ?? writers.by;
    const pick = pickOf(writers, value);
    pick.addEventListener("change", () => {
      picked = pick.value === now ? null : pick.value;
      said = "";
      draw();
      shown.pick?.focus();
    });
    shown = { pick, use: picked && by ? use(by) : null };
    const field = text("label", "", "writer-field");
    field.append(text("span", "Written by", "writer-label"), pick);
    const missing = picked ? null : needsLine(writers, "They");
    const nodes = [field, ...(missing ? [text("p", missing, "writer-briefs")] : [])];
    if (by) {
      const says = text("p", pickedLine(by, writers.by), "writer-hint");
      says.id = "brief-writer-says";
      pick.setAttribute("aria-describedby", `${pick.getAttribute("aria-describedby") ?? ""} ${says.id}`.trim());
      nodes.push(says);
    }
    return shown.use ? [...nodes, shown.use] : nodes;
  };
  const draw = () => {
    const title = text("h3", "PR explanations and Catch up", "side-title");
    if (!who) return drawWithStatus(section, [title, unread ? statusLine("error", "Who writes them could not be read.", () => void refresh()) : statusLine("loading", "Reading who writes them…")], "");
    const about = text("p", "Also a merged PR's story, a pre-flight (its issue or your words) and the sentence of Guard with a law.", "writer-hint");
    drawWithStatus(section, [title, about, ...rows(who), ...(said ? [text("p", said, `writer-outcome ${failed ? "failed" : "passed"}`)] : [])], said);
  };
  onBriefWriters(draw);
  draw();
  return section;
}
