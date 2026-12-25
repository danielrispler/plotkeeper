import { availability, confirmed, failure, hint, invoke, isUnavailable, messageOf, patch, pressable, text } from "./dom.js";
import { counted } from "./map-model.js";
import { hideEditToast, showEditToast, unsaved } from "./toast.js";
export function editedWords(edit, parts) {
    const name = (id) => parts.find((part) => part.id === id)?.name ?? id;
    switch (edit.kind) {
        case "set-text":
            return `Updated the ${edit.name !== undefined ? "name" : edit.caption !== undefined ? "caption" : "purpose"} for ${name(edit.part)}`;
        case "rename":
            return `Renamed ${name(edit.part)} to ${edit.name}`;
        case "merge":
            return `Merged ${name(edit.part)} into ${name(edit.into)}`;
        case "split":
            return `Split ${name(edit.part)} by its subfolders`;
        case "leave-off":
            return `Took ${name(edit.part)} off the map`;
        default:
            return "Edited the map";
    }
}
export function pendingWords(edits) {
    const where = edits.committed ? "committed in your checkout, not on the default branch yet" : edits.written ? "written to your checkout, not committed" : "not in the repo";
    const words = `${counted(edits.count, "edit", "edits")} ${where}`;
    return edits.pr === null ? words : `${words}, proposed on PR #${edits.pr}`;
}
export const editable = (state) => state.status === "loaded" && (state.from === "checkout" || state.from === "default-branch");
function renameButton(part, apply) {
    const rename = pressable(text("button", "Rename", "btn quiet small"), null, () => {
        const field = text("input", "", "field small sheet-rename");
        field.value = part.name;
        field.name = "name";
        field.autocomplete = "off";
        field.setAttribute("aria-label", `New name for ${part.name}`);
        let over = false;
        const finish = (keep) => {
            if (over)
                return;
            over = true;
            const name = field.value.trim();
            field.replaceWith(rename);
            if (keep && name && name !== part.name)
                apply(name);
            else
                rename.focus();
        };
        field.addEventListener("keydown", (event) => {
            if (event.key === "Enter") {
                event.preventDefault();
                if (!event.isComposing && event.keyCode !== 229)
                    finish(true);
            }
            if (event.key === "Escape") {
                event.stopPropagation();
                finish(false);
            }
        });
        field.addEventListener("blur", () => finish(true));
        rename.replaceWith(field);
        field.focus();
        field.select();
    });
    return rename;
}
export async function applyMapEdit(project, edit, parts, done) {
    const result = await invoke("map_edit", { project, edit });
    const undo = async () => {
        try {
            await invoke("map_edits_undo", { project });
            hideEditToast();
        }
        catch (why) {
            unsaved("map_edits_undo", `Undo did not apply: ${messageOf(why)}`)(why);
        }
        await done().catch(failure("map"));
    };
    showEditToast(editedWords(edit, parts), () => void undo());
    await done().catch(failure("map"));
    return result;
}
export const setMapTier = (project, part, tier) => invoke("map_set_tier", { project, part, tier });
export function partEditActions(project, part, parts, done) {
    const row = text("div", "", "sheet-edits");
    row.setAttribute("role", "group");
    row.setAttribute("aria-label", `Edit ${part.name}`);
    row.dataset.key = `edits ${part.id}`;
    const run = (edit) => applyMapEdit(project, edit, parts, done).catch((why) => {
        unsaved("map_edit", `That edit did not apply: ${messageOf(why)}`)(why);
    });
    const rename = renameButton(part, (name) => void run({ kind: "rename", part: part.id, name }));
    hint(rename, "Change this part's name in the map");
    const merge = text("select", "", "field small sheet-merge");
    merge.name = "merge";
    merge.setAttribute("aria-label", `Merge ${part.name} into another part`);
    const option = (words, value) => Object.assign(text("option", words), { value });
    merge.append(option("Merge into…", ""), ...parts.filter((each) => each.id !== part.id).map((each) => option(each.name, each.id)));
    merge.addEventListener("change", () => {
        const into = merge.value;
        merge.value = "";
        if (into)
            void run({ kind: "merge", part: part.id, into });
    });
    const split = pressable(text("button", "Split by subfolders", "btn quiet small"), null, () => void run({ kind: "split", part: part.id }));
    hint(split, "Break this part into one part for each of its subfolders");
    const off = pressable(text("button", "Leave off the map", "btn quiet small"), null, () => void run({ kind: "leave-off", part: part.id }));
    hint(off, "Take this part off the map and ignore its paths");
    row.append(rename, merge, split, off);
    return row;
}
function notesOf(edits, why) {
    const notes = edits.notes.map((note, i) => {
        const dropped = text("p", `An edit was dropped: ${note}`, "map-scan-sub");
        dropped.dataset.key = `edits note ${i}`;
        return dropped;
    });
    if (!why)
        return notes;
    const refused = text("p", `That did not go through: ${why}`, "map-scan-why");
    refused.dataset.key = "edits why";
    refused.setAttribute("role", "status");
    return [...notes, refused];
}
function commitButton(busy, waiting, run) {
    const commit = pressable(text("button", busy ? "Committing…" : "Commit map", "btn small primary"), null, () => {
        if (!isUnavailable(commit))
            run();
    });
    commit.dataset.key = "edits commit";
    availability(commit, "Commit the system-map.json written in your checkout, and the setup files plotkeeper wrote, with your git identity. Nothing is pushed, and your other changes stay as they are.", waiting);
    return commit;
}
let press = null;
const shownBars = new WeakMap();
function redrawBar(box) {
    const shown = shownBars.get(box);
    if (shown)
        drawEdits(box, shown.state, shown.done);
}
function pressBar(box, shown, which, run) {
    if (press?.busy || !shown)
        return;
    const { project } = shown.state;
    const now = { project, busy: which, note: null };
    press = now;
    redrawBar(box);
    run(project)
        .catch((why) => {
        failure(which === "commit" ? "map_git_commit" : `map_edits_${which}`)(why);
        now.note = messageOf(why);
    })
        .finally(() => {
        now.busy = null;
        shown.done(project);
        if (press === now)
            redrawBar(box);
    });
}
export function drawEdits(box, state, done) {
    const edits = state?.status === "loaded" && state.from === "default-branch" ? state.edits : null;
    if (!state || !edits || (edits.count === 0 && edits.notes.length === 0)) {
        shownBars.delete(box);
        box.hidden = true;
        box.replaceChildren();
        return;
    }
    shownBars.set(box, { state, edits, done });
    const mine = press?.project === state.project ? press : null;
    const busy = mine?.busy ?? null;
    box.hidden = false;
    box.setAttribute("aria-busy", String(busy !== null));
    const waiting = busy ? "Wait until the press on its way is done" : null;
    const go = (which, run) => pressBar(box, shownBars.get(box), which, run);
    const uncommitted = Boolean(edits.written && !edits.committed);
    const pr = pressable(text("button", busy === "pr" ? "Opening the PR…" : "Open a PR", uncommitted ? "btn small" : "btn small primary"), null, () => {
        if (!isUnavailable(pr))
            go("pr", (project) => invoke("map_edits_pr", { project }));
    });
    pr.dataset.key = "edits pr";
    availability(pr, "Open a draft PR with the map these edits make, on a new branch, writing nothing to your checkout", waiting);
    const write = pressable(text("button", busy === "write" ? "Writing…" : "Write to checkout", "btn small"), null, () => {
        if (!isUnavailable(write))
            go("write", (project) => invoke("map_edits_write", { project }));
    });
    write.dataset.key = "edits write";
    availability(write, "Write system-map.json into your checkout, uncommitted; these edits stay shown here until the default branch holds them", waiting);
    const commit = commitButton(busy === "commit", waiting, () => go("commit", (project) => invoke("map_git_commit", { project })));
    const discard = pressable(text("button", "Discard", "btn small"), null, async () => {
        const pressed = shownBars.get(box);
        if (isUnavailable(discard) || !pressed)
            return;
        if (await confirmed(discardAsk(pressed.edits)))
            pressBar(box, pressed, "discard", (project) => invoke("map_edits_discard", { project }));
    });
    discard.dataset.key = "edits discard";
    availability(discard, edits.count ? "Delete these edits; the map goes back to the default branch's" : "Clear these notes", waiting);
    const line = text("p", edits.count ? pendingWords(edits) : "No pending edits left", "map-pending-line");
    line.dataset.key = "edits line";
    const actions = text("div", "", "map-pending-actions");
    actions.dataset.key = "edits actions";
    const ways = edits.count === 0 ? [] : uncommitted ? [commit, pr] : edits.written ? [pr] : [pr, write];
    actions.append(...ways, discard);
    const shown = [line, actions];
    shown.push(...notesOf(edits, mine?.note ?? null));
    patch(box, shown);
}
function discardAsk(edits) {
    if (edits.count === 0)
        return { heading: "Clear the notes?", lost: "The notes of the edits that were dropped are cleared. The map does not change.", verb: "Clear notes" };
    const kept = edits.written ? " The system-map.json written in your checkout stays as it is." : "";
    const lost = `The ${counted(edits.count, "edit", "edits")} plotkeeper keeps over the default branch's map are deleted. The map goes back to what the default branch holds.${kept}`;
    return { heading: "Discard the pending edits?", lost, verb: "Discard edits" };
}
