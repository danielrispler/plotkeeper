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

const STATUS_LINE = '"statusLine": { "type": "command", "command": "plotkeeper statusline" }';

export type SwitchboardHooks = {
  openFilesIn: () => OpenFilesIn;
  texts: () => SettingsFiles;
  // A save's new `settings.json` text, applied as the writer section's saves are.
  saved: (settings: string) => void;
};

/** The section: the "Open files in" select, and the status-line snippet with Copy. */
export function switchboardSection(hooks: SwitchboardHooks): HTMLElement {
  const section = text("div", "", "writers switchboard");
  section.id = "switchboard";

  const pick = document.createElement("select");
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

  const snippet = text("code", STATUS_LINE, "switchboard-snippet");
  const copy = pressable(text("button", "Copy", "btn small"), null);
  hint(copy, "Copy the status-line setting; paste it into Claude Code's settings.json");
  copy.addEventListener("click", () => {
    navigator.clipboard
      .writeText(STATUS_LINE)
      .then(() => {
        copy.textContent = "Copied";
        setTimeout(() => {
          copy.textContent = "Copy";
        }, 1500);
      })
      .catch(failure("copy the status line"));
  });
  const row = text("div", "", "writer-key");
  row.append(snippet, copy);

  section.append(
    text("h3", "Switchboard", "side-title"),
    field,
    text("h4", "Claude Code status line", "writer-label switchboard-title"),
    text("p", "Shows a plotkeeper link in Claude Code's status line that opens the page on its session.", "writer-hint"),
    row,
    text("p", "Claude Code only. It replaces a status line you already have; to keep yours, call both from one script.", "writer-hint"),
  );
  return section;
}
