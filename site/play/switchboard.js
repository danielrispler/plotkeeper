import { failure, hint, invoke, messageOf, pressable, text } from "./dom.js";
const EDITORS = [
    { value: "auto", label: "Automatic" },
    { value: "zed", label: "Zed" },
    { value: "cursor", label: "Cursor" },
    { value: "vscode", label: "VS Code" },
    { value: "jetbrains", label: "JetBrains IDE" },
];
export const isOpenFilesIn = (value) => EDITORS.some((editor) => editor.value === value);
const quoted = EDITORS.map((editor) => `"${editor.value}"`);
export const OPEN_FILES_IN_VALUES = `${quoted.slice(0, -1).join(", ")} or ${quoted.at(-1)}`;
const STATUS_LINE = '"statusLine": { "type": "command", "command": "plotkeeper statusline" }';
export function switchboardSection(hooks) {
    const section = text("div", "", "writers switchboard");
    section.id = "switchboard";
    section.append(text("h3", "Switchboard", "side-title"), openFilesInField(hooks), autoBriefsField(hooks), text("h4", "Claude Code status line", "writer-label switchboard-title"), text("p", "Shows a plotkeeper link in Claude Code's status line that opens the page on its session.", "writer-hint"), snippetRow(), text("p", "Claude Code only. It replaces a status line you already have; to keep yours, call both from one script.", "writer-hint"));
    return section;
}
function openFilesInField(hooks) {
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
        const value = pick.value;
        invoke("set_open_files_in", { value, expected: hooks.texts().settings })
            .then(hooks.saved)
            .catch((e) => {
            failure("set_open_files_in")(e);
            pick.value = hooks.openFilesIn();
        });
    });
    window.addEventListener("settings", () => {
        pick.value = hooks.openFilesIn();
    });
    const field = text("label", "", "writer-field");
    field.append(text("span", "Open files in", "writer-label"), pick);
    return field;
}
function autoBriefsHelp() {
    const help = text("p", "When on, each new PR of this project, whoever wrote it, is explained without asking, and again after each push. Claude Code gets the PR's description, linked issue and check results, up to 64 KB of its diff, and your map, and sends them to its provider, normally Anthropic. It uses your Claude Code login: your plan's limits, or your API credit. When your own PR changes the map's text, Claude Code also gets a read-only copy of the project's files to check it. ", "writer-hint");
    help.id = "pr-briefs-auto-help";
    const link = document.createElement("a");
    link.href = "https://plotkeeper.dev/privacy.html";
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    link.textContent = "Privacy policy";
    hint(link, "What plotkeeper sends, and how to turn each off; opens in a new tab");
    help.append(link);
    return help;
}
const save = (hooks, project, on) => invoke("set_pr_briefs_auto", { project, on, expected: hooks.texts().settings }).then((settings) => {
    hooks.saved(settings);
    return hooks.reload().catch(failure("map"));
});
function switchInput(id) {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.setAttribute("switch", "");
    box.setAttribute("role", "switch");
    box.id = id;
    box.name = id;
    box.autocomplete = "off";
    return box;
}
function autoBriefsField(hooks) {
    const box = switchInput("pr-briefs-auto");
    const where = text("strong", "");
    const words = text("span", "", "writer-label");
    const said = text("p", "", "writer-outcome");
    said.id = "pr-briefs-auto-said";
    said.setAttribute("role", "status");
    const saving = new Map();
    let failed = null;
    const show = () => {
        const shown = hooks.answer();
        words.replaceChildren(shown ? "Explain PRs automatically in " : "Explain PRs automatically", ...(shown ? [where] : []));
        where.textContent = shown?.name ?? "";
        box.checked = shown !== null && (saving.get(shown.project) ?? shown.consent === "on");
        const why = !shown ? "Open a map first." : shown.consent === null ? "Reading the map…" : null;
        box.disabled = why !== null;
        if (failed && failed.over !== (shown?.project ?? null))
            failed = null;
        said.textContent = why ?? failed?.words ?? "";
        said.classList.toggle("failed", !why && failed !== null);
    };
    box.addEventListener("change", () => {
        const shown = hooks.answer();
        if (!shown || box.disabled || saving.has(shown.project))
            return show();
        const { project, name } = shown;
        const on = box.checked;
        saving.set(project, on);
        failed = null;
        show();
        save(hooks, project, on)
            .catch((e) => {
            failure("set_pr_briefs_auto")(e);
            failed = { over: hooks.answer()?.project ?? null, words: `Not saved for ${name}: ${messageOf(e)}` };
        })
            .finally(() => {
            saving.delete(project);
            show();
        });
    });
    hooks.onMap(show);
    const label = text("label", "", "writer-field");
    label.append(words, box);
    const help = autoBriefsHelp();
    box.setAttribute("aria-describedby", `${said.id} ${help.id}`);
    const field = text("div", "", "writer-auto");
    field.append(label, said, help);
    show();
    return field;
}
function snippetRow() {
    const snippet = text("code", STATUS_LINE, "field switchboard-snippet");
    const copy = pressable(text("button", "Copy", "btn small"), null);
    hint(copy, "Copy the status-line setting; paste it into Claude Code's settings.json");
    const said = text("span", "", "switchboard-said");
    said.setAttribute("role", "status");
    let clear;
    let last = "";
    const say = (words) => {
        clearTimeout(clear);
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
