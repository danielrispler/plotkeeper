import { availability, failure, hint, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import { counted, parseMap } from "./map-model.js";
import { placedEdits, placedRows } from "./map-scan.js";
let placing = null;
let last = null;
const newFilesWords = (count) => `${counted(count, "new file", "new files")} not on the map`;
const redraw = () => last && drawNewFiles(last.chip, last.panel, last.state, last.now, last.placed);
function rowsOf(state) {
    const chosen = placing?.project === state.project ? placing.choices : {};
    return placedRows(state.new_files ?? []).map((row) => ({ ...row, choice: chosen[row.folder] ?? row.place }));
}
export function drawNewFiles(chip, panel, state, now, placed) {
    last = { chip, panel, state, now, placed };
    const loaded = state?.status === "loaded" && now ? state : null;
    if (placing && placing.project !== loaded?.project && !placing.busy)
        placing = null;
    const rows = loaded ? rowsOf(loaded) : [];
    const count = rows.reduce((sum, row) => sum + row.files.length, 0);
    chip.hidden = count === 0;
    if (!loaded || count === 0) {
        chip.replaceChildren();
        panel.hidden = true;
        panel.replaceChildren();
        return;
    }
    const open = placing?.project === loaded.project && placing.open;
    const button = pressable(text("button", "", "btn small map-new-files-chip"), null, () => {
        const project = last?.state?.project;
        if (!project)
            return;
        const opening = !(placing?.project === project && placing.open);
        placing = placing?.project === project ? { ...placing, open: opening } : { project, open: opening, choices: {}, busy: false, note: null };
        redraw();
        if (opening)
            last?.panel.querySelector("select")?.focus();
    });
    button.dataset.key = "new files chip";
    button.setAttribute("aria-controls", panel.id);
    button.setAttribute("aria-expanded", String(open));
    const dot = text("span", " · ", "map-new-files-dot");
    dot.setAttribute("aria-hidden", "true");
    button.append(newFilesWords(count), dot, "Place");
    hint(button, "Files in your checkout that no part of the map owns. Place them by the scan's rule, which you can change for each folder");
    patch(chip, [button]);
    panel.hidden = !open;
    if (!open)
        return panel.replaceChildren();
    patch(panel, panelNodes(loaded, rows));
}
function rowNode(row, i, parts, busy) {
    const node = text("div", "", "map-scan-row");
    node.dataset.key = `place ${row.folder}`;
    const what = text("div", "", "map-scan-what");
    const label = row.folder ? row.folder.slice(0, -1) : "Root files";
    const name = text("code", label, "map-scan-name");
    name.setAttribute("translate", "no");
    what.append(name, text("span", counted(row.files.length, "file", "files"), "map-scan-count"), text("p", row.choice === row.place ? row.reason : "Your choice", "map-scan-sub"));
    const pick = text("select", "", "field map-scan-placed-pick");
    pick.id = `map-place-pick-${i}`;
    pick.name = "place";
    pick.dataset.folder = row.folder;
    pick.disabled = busy;
    const option = (words, value) => Object.assign(text("option", words), { value, defaultSelected: value === row.choice });
    pick.append(option("Off the map", "off"), option("Its own part", "new"), ...parts.map((part) => option(`Into ${part.name}`, part.id)));
    pick.addEventListener("change", () => {
        if (!placing)
            return;
        placing.choices = { ...placing.choices, [pick.dataset.folder ?? ""]: pick.value };
        redraw();
    });
    const named = text("label", `Where ${label} goes`, "visually-hidden");
    named.htmlFor = pick.id;
    node.append(what, named, pick);
    return node;
}
function panelNodes(state, rows) {
    const busy = placing?.busy ?? false;
    const doc = state.source ? parseMap(state.source) : null;
    const parts = doc?.ok ? doc.parts : [];
    const line = text("p", "Each folder goes where it most likely belongs. Change any, then place them.", "map-scan-sub map-place-line");
    line.dataset.key = "place line";
    const list = text("div", "", "map-place-rows");
    list.dataset.key = "place rows";
    list.append(...rows.map((row, i) => rowNode(row, i, parts, busy)));
    const go = pressable(text("button", busy ? "Placing…" : "Place them", "btn small primary"), null, () => {
        if (!isUnavailable(go))
            placeThem();
    });
    go.dataset.key = "place go";
    availability(go, "Put each folder where its row says: a map on the default branch keeps them as pending edits, a checkout map's file is rewritten", busy ? "The folders are being placed" : null);
    const later = pressable(text("button", "Not now", "btn small quiet"), null, () => {
        if (!placing || placing.busy)
            return;
        placing.open = false;
        redraw();
        last?.chip.querySelector("button")?.focus();
    });
    later.dataset.key = "place later";
    hint(later, "Close the rows; the chip stays until the files are on the map");
    const actions = text("div", "", "map-pending-actions");
    actions.dataset.key = "place actions";
    actions.append(go, later);
    const shown = [line, list, actions];
    if (placing?.note) {
        const note = text("p", `Not every folder was placed: ${placing.note}. Try it again.`, "map-scan-why");
        note.dataset.key = "place note";
        note.setAttribute("role", "status");
        shown.push(note);
    }
    return shown;
}
function placeThem() {
    const state = last?.state;
    if (!state || !placing || placing.project !== state.project || placing.busy)
        return;
    const press = placing;
    const edits = placedEdits(rowsOf(state));
    press.busy = true;
    press.note = null;
    redraw();
    const project = state.project;
    void (async () => {
        for (const edit of edits) {
            try {
                await invoke("map_edit", { project, edit });
            }
            catch (why) {
                failure("map_edit")(why);
                press.note = messageOf(why);
                break;
            }
        }
        press.busy = false;
        if (press.note === null) {
            if (last?.panel.contains(document.activeElement))
                document.getElementById("map")?.focus();
            if (placing === press)
                placing = null;
        }
        redraw();
        last?.placed(project);
    })();
}
