// The Switchboard section of the Settings panel (spec #873, ticket #884): which editor "Open in editor" uses, and the status-line
// snippet for Claude Code. plotkeeper never opens Claude Code's settings (law `install-never-opens-claude-settings`), so the
// snippet is shown with a Copy button and Daniel pastes it himself.

import { AGAIN, automaticLine, checksLine, loginLine, uncheckedLine } from "./brief-writer-model.js";
import { failure, hint, invoke, messageOf, pressable, text } from "./dom.js";
import type { BriefWriters, MapState, OpenFilesIn, SettingsFiles, WriterKind } from "./types.js";

/** The editors the select offers, in the order the server tries them under `auto`. */
const EDITORS: readonly { value: OpenFilesIn; label: string }[] = [
  { value: "auto", label: "Automatic" },
  { value: "zed", label: "Zed" },
  { value: "cursor", label: "Cursor" },
  { value: "vscode", label: "VS Code" },
  { value: "jetbrains", label: "JetBrains IDE" },
];
export const isOpenFilesIn = (value: unknown): value is OpenFilesIn => EDITORS.some((editor) => editor.value === value);
const quoted = EDITORS.map((editor) => `"${editor.value}"`);
/** The values `openFilesIn` takes, as a bad one's report lists them: `"auto", "zed", … or "jetbrains"`. */
export const OPEN_FILES_IN_VALUES = `${quoted.slice(0, -1).join(", ")} or ${quoted.at(-1)}`;

const STATUS_LINE = '"statusLine": { "type": "command", "command": "plotkeeper statusline" }';

export type SwitchboardHooks = {
  openFilesIn: () => OpenFilesIn;
  /** The project of the map shown, its answer to automatic PR explanations (#1486), null while the map is read, and whether its map text is checked by itself too; null: no project. */
  answer: () => { project: string; name: string; consent: MapState["pr_consent"] | null; reviews: boolean } | null;
  /** Runs `run` after each draw of the map. */
  onMap: (run: () => void) => void;
  /** Reads the shown map's state again. */
  reload: () => Promise<void>;
  texts: () => SettingsFiles;
  // A save's new `settings.json` text, applied as the writer section's saves are.
  saved: (settings: string) => void;
};

/** Who writes PR explanations (`brief-writer.ts`, which this module cannot import: the settings read it first), each change of it, everyone a yes names, and a new reading of them. */
export type Explainers = { who: () => BriefWriters | null; onWho: (run: () => void) => void; named: () => WriterKind[]; refresh: () => Promise<void> };

/** The section: the "Open files in" select, and the status-line snippet with Copy. */
export function switchboardSection(hooks: SwitchboardHooks & Explainers): HTMLElement {
  const section = text("div", "", "writers switchboard");
  section.id = "switchboard";
  section.append(
    text("h3", "Switchboard", "side-title"),
    openFilesInField(hooks),
    autoBriefsField(hooks),
    statusLineBlock(),
  );
  return section;
}

// The status line's part. The writer section hides each `switchboard-claude-only` while Claude Code is not found (`writers.ts`).
function statusLineBlock(): HTMLElement {
  const block = text("div", "", "switchboard-status-line switchboard-claude-only");
  block.append(
    text("h4", "Claude Code status line", "writer-label switchboard-title"),
    text("p", "Shows a plotkeeper link in Claude Code's status line that opens the page on its session.", "writer-hint"),
    snippetRow(),
    text("p", "Claude Code only. It replaces a status line you already have; to keep yours, call both from one script.", "writer-hint"),
  );
  return block;
}

// The "Open files in" select, which saves through `set_open_files_in` and follows the settings.
function openFilesInField(hooks: SwitchboardHooks): HTMLElement {
  const pick = document.createElement("select");
  pick.classList.add("field");
  pick.id = "open-files-in";
  pick.name = "open-files-in";
  hint(pick, "The editor Open in editor uses; Automatic takes the one that is running");
  for (const editor of EDITORS) {
    const option = document.createElement("option");
    option.value = editor.value;
    option.textContent = editor.label;
    pick.append(option);
  }
  pick.value = hooks.openFilesIn();
  pick.addEventListener("change", () => {
    const value = pick.value as OpenFilesIn;
    invoke("set_open_files_in", { value, expected: hooks.texts().settings })
      .then(hooks.saved)
      .catch((e: unknown) => {
        failure("set_open_files_in")(e);
        pick.value = hooks.openFilesIn();
      });
  });
  // A save from anywhere (another tab, the file) moves the select with it.
  window.addEventListener("settings", () => {
    pick.value = hooks.openFilesIn();
  });
  const field = text("label", "", "writer-field");
  field.append(text("span", "Open files in", "writer-label"), pick);
  return field;
}

// What automatic covers (spec #1485, "Settings"), and the privacy policy.
function autoBriefsHelp({ who, onWho }: Explainers): HTMLElement {
  const help = text(
    "p",
    "",
    "writer-hint",
  );
  const covers = text("span", "");
  // The words follow who writes the explanations.
  const say = () => {
    covers.textContent = automaticLine(who()) + loginLine(who()) + checksLine(who());
  };
  onWho(say);
  say();
  help.id = "pr-briefs-auto-help";
  help.append(
    covers,
    newTabLink("Privacy policy", "https://plotkeeper.dev/privacy.html", "What plotkeeper sends, and how to turn each off; opens in a new tab"),
  );
  return help;
}

/** A link in a section's help text that opens in a new tab, which its hint `says`. */
export function newTabLink(words: string, href: string, says: string): HTMLElement {
  const link = document.createElement("a");
  link.href = href;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  link.textContent = words;
  return hint(link, says);
}

// Saves `project`'s answer and settles once the map's state has it, so the switch holds the press until then.
async function save(hooks: SwitchboardHooks & Explainers, project: string, on: boolean) {
  const settings = await invoke("set_pr_briefs_auto", { project, on, ...(on && { named: hooks.named() }), expected: hooks.texts().settings });
  hooks.saved(settings);
  await hooks.reload().catch(failure("map"));
}

// The native switch where the browser has one; elsewhere a checkbox, which a screen reader reads as the role below says.
function switchInput(id: string): HTMLInputElement {
  const box = document.createElement("input");
  box.type = "checkbox";
  box.setAttribute("switch", "");
  box.setAttribute("role", "switch");
  box.id = id;
  box.name = id;
  box.autocomplete = "off";
  return box;
}

// The switch for automatic PR explanations in the shown map's project (#1488): on only for "on", saves that project's own answer
// through `set_pr_briefs_auto`, and follows the map's draws.
function autoBriefsField(hooks: SwitchboardHooks & Explainers): HTMLElement {
  const box = switchInput("pr-briefs-auto");
  const where = text("strong", "");
  const words = text("span", "", "writer-label");
  // Why the switch is unavailable, why a save failed, or what the project's yes does not cover.
  const said = text("p", "", "writer-outcome");
  said.id = "pr-briefs-auto-said";
  said.setAttribute("role", "status");
  // The presses being saved, by project, so a draw of the old state does not take one back.
  const saving = new Map<string, boolean>();
  // The last failed save, said while the map shown when it failed still shows.
  let failed: { over: string | null; words: string } | null = null;
  const show = () => {
    const shown = hooks.answer();
    words.replaceChildren(shown ? "Explain PRs automatically in " : "Explain PRs automatically", ...(shown ? [where] : []));
    where.textContent = shown?.name ?? "";
    box.checked = shown !== null && (saving.get(shown.project) ?? shown.consent === "on");
    const why = !shown ? "Open a map first." : shown.consent === null ? "Reading the map…" : null;
    box.disabled = why !== null;
    if (failed && failed.over !== (shown?.project ?? null)) failed = null;
    const settled = shown !== null && !saving.has(shown.project);
    const left = !settled ? "" : shown.consent === "again" ? AGAIN : shown.consent === "on" && !shown.reviews ? uncheckedLine(hooks.who()) : "";
    said.textContent = why ?? failed?.words ?? left;
    said.classList.toggle("failed", !why && failed !== null);
  };
  box.addEventListener("change", () => {
    const shown = hooks.answer();
    // A second press waits for the first: it is put back. Disabling meanwhile would drop the keyboard focus.
    if (!shown || box.disabled || saving.has(shown.project)) return show();
    const { project, name } = shown;
    const on = box.checked;
    saving.set(project, on);
    failed = null;
    show();
    save(hooks, project, on)
      .catch((e: unknown) => {
        failure("set_pr_briefs_auto")(e);
        failed = { over: hooks.answer()?.project ?? null, words: `Not saved for ${name}: ${messageOf(e)}` };
        void hooks.refresh();
      })
      .finally(() => {
        saving.delete(project);
        show();
      });
  });
  hooks.onMap(show);
  hooks.onWho(show);
  const label = text("label", "", "writer-field");
  label.append(words, box);
  const help = autoBriefsHelp(hooks);
  box.setAttribute("aria-describedby", `${said.id} ${help.id}`);
  const field = text("div", "", "writer-auto");
  field.append(label, said, help);
  show();
  return field;
}

// The status-line snippet, its Copy button and the status region that says how the copy went.
function snippetRow(): HTMLElement {
  const snippet = text("code", STATUS_LINE, "field switchboard-snippet");
  const copy = pressable(text("button", "Copy", "btn small"), null);
  hint(copy, "Copy the status-line setting; paste it into Claude Code's settings.json");
  // The confirmation is a status region beside the button, empty until a copy (a button's children are presentational, so a live
  // region inside it is not reliably announced).
  const said = text("span", "", "switchboard-said");
  said.setAttribute("role", "status");
  let clear: ReturnType<typeof setTimeout> | undefined;
  let last = "";
  const say = (words: string) => {
    clearTimeout(clear);
    // VoiceOver skips a message equal to the last one from the same region: a no-break space makes a repeat differ. The last is what
    // was announced, so a third press drops the space again.
    const message = words === last ? `${words}\u00A0` : words;
    last = message;
    said.textContent = message;
    clear = setTimeout(() => {
      said.textContent = "";
    }, 2000);
  };
  copy.addEventListener("click", () => {
    navigator.clipboard
      .writeText(STATUS_LINE)
      .then(() => say("Copied"))
      .catch(() => say("Copy failed"));
  });
  const row = text("div", "", "writer-key");
  row.append(snippet, copy, said);
  return row;
}
