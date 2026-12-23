// The Switchboard section of the Settings panel (spec #873, ticket #884): which editor "Open in editor" uses, and the status-line
// snippet for Claude Code. plotkeeper never opens Claude Code's settings (law `install-never-opens-claude-settings`), so the
// snippet is shown with a Copy button and Daniel pastes it himself.

import { failure, hint, invoke, pressable, text } from "./dom.js";
import type { OpenFilesIn, SettingsFiles } from "./types.js";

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
  prBriefsAuto: () => boolean;
  /** The project of the map shown, whose answer to automatic briefs the switch saves (#1486); none: no map shows. */
  project: () => string | null;
  texts: () => SettingsFiles;
  // A save's new `settings.json` text, applied as the writer section's saves are.
  saved: (settings: string) => void;
};

/** The section: the "Open files in" select, and the status-line snippet with Copy. */
export function switchboardSection(hooks: SwitchboardHooks): HTMLElement {
  const section = text("div", "", "writers switchboard");
  section.id = "switchboard";
  section.append(
    text("h3", "Switchboard", "side-title"),
    openFilesInField(hooks),
    autoBriefsField(hooks),
    text("h4", "Claude Code status line", "writer-label switchboard-title"),
    text("p", "Shows a plotkeeper link in Claude Code's status line that opens the page on its session.", "writer-hint"),
    snippetRow(),
    text("p", "Claude Code only. It replaces a status line you already have; to keep yours, call both from one script.", "writer-hint"),
  );
  return section;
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

// The switch for automatic PR briefs and map text reviews (#1206): saves through `set_pr_briefs_auto` and follows the settings.
function autoBriefsField(hooks: SwitchboardHooks): HTMLElement {
  const box = document.createElement("input");
  box.type = "checkbox";
  // The native switch where the browser has one; elsewhere a checkbox, which a screen reader reads as the role below says.
  box.setAttribute("switch", "");
  box.setAttribute("role", "switch");
  box.id = "pr-briefs-auto";
  box.name = "pr-briefs-auto";
  box.autocomplete = "off";
  box.checked = hooks.prBriefsAuto();
  box.addEventListener("change", () => {
    const project = hooks.project();
    if (!project) {
      box.checked = hooks.prBriefsAuto();
      return;
    }
    invoke("set_pr_briefs_auto", { project, on: box.checked, expected: hooks.texts().settings })
      .then(hooks.saved)
      .catch((e: unknown) => {
        failure("set_pr_briefs_auto")(e);
        box.checked = hooks.prBriefsAuto();
      });
  });
  window.addEventListener("settings", () => {
    box.checked = hooks.prBriefsAuto();
  });
  const label = text("label", "", "writer-field");
  label.append(text("span", "Write PR briefs and review map text automatically", "writer-label"), box);
  const help = text("p", "Sends the PR's code to the provider behind Claude Code when it starts by itself. ", "writer-hint");
  help.id = "pr-briefs-auto-help";
  const link = document.createElement("a");
  link.href = "https://plotkeeper.dev/privacy.html";
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  link.textContent = "Privacy policy";
  hint(link, "What plotkeeper sends, and how to turn each off; opens in a new tab");
  help.append(link);
  box.setAttribute("aria-describedby", help.id);
  const field = text("div", "", "writer-auto");
  field.append(label, help);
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
