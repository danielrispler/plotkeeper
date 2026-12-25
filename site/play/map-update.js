import { confirmed, failure, hint, invoke, isUnavailable, availability, messageOf, patch, pressable, text } from "./dom.js";
import { copyButton } from "./copy-button.js";
import { barOf, forgetBar, meterOf, paintMeter } from "./map-draft.js";
import { counted, flagLine, parseMap } from "./map-model.js";
import { progressRun, stepsRun } from "./map-progress.js";
import { updateUsage, withHover } from "./run-cost.js";
let update = null;
let last = null;
let tick = null;
const redraw = () => last && drawUpdate(last.chip, last.panel, last.state, last.now, last.reload);
const shownProject = () => (last?.now && last.state?.status === "loaded" ? last.state.project : null);
const onShown = (act) => () => {
    const project = shownProject();
    if (project)
        act(project);
};
const mine = (project) => {
    if (update?.project !== project)
        update = { project, open: false, scope: null, run: null, busy: null, note: null };
    return update;
};
const stopTick = () => {
    if (tick !== null)
        clearInterval(tick);
    tick = null;
};
function updateTime(scope) {
    const group = (parts, check) => ({ parts, zones: [], state: "waiting", redraft: false, undone: false, check });
    const files = Object.fromEntries(scope.parts.map((part) => [part.id, part.files]));
    const writes = (part) => part.new || part.not_verified;
    const groups = [group(scope.parts.filter(writes).map((part) => part.id), false), group(scope.parts.filter((part) => !writes(part)).map((part) => part.id), true)].filter((each) => each.parts.length);
    return progressRun(false)(groups, files, 0).said.replace(/ left$/, "");
}
function showRun(now, draft) {
    now.run = draft?.update ? draft : null;
    if (now.run) {
        now.open = false;
        now.scope = null;
    }
}
function readRun(project, refocus = false) {
    invoke("map_draft", { project }).then((draft) => {
        const now = mine(project);
        showRun(now, draft);
        redraw();
        if (refocus && shownProject() === project && (!document.activeElement || document.activeElement === document.body)) {
            const next = last?.panel.querySelector("button") ?? last?.chip.querySelector("button") ?? document.getElementById("fit-map-button");
            next?.focus();
        }
    }, failure("map_draft"));
}
export function updateLanded(project) {
    if (last?.state?.project === project && last.state.status === "loaded")
        readRun(project);
}
function namesOf(state) {
    const doc = state.source ? parseMap(state.source) : null;
    const parts = doc?.ok ? doc.parts : [];
    return (id) => parts.find((part) => part.id === id)?.name ?? id;
}
export function drawUpdate(chip, panel, state, now, reload) {
    last = { chip, panel, state, now, reload };
    const loaded = state?.status === "loaded" && now ? state : null;
    if (update && update.project !== loaded?.project && !update.busy)
        update = null;
    if (!loaded) {
        stopTick();
        chip.hidden = true;
        chip.replaceChildren();
        panel.hidden = true;
        panel.replaceChildren();
        return;
    }
    const own = mine(loaded.project);
    if (own.run === null && !asked.has(loaded.project)) {
        asked.add(loaded.project);
        readRun(loaded.project);
    }
    const drifted = loaded.drifted?.length ?? 0;
    const running = own.run !== null;
    const doc = !running && loaded.from === "checkout" && loaded.source ? parseMap(loaded.source) : null;
    const unwritten = doc?.ok ? doc.parts.filter((part) => part.purpose === "Not yet described.").length : 0;
    chip.hidden = running || (!drifted && !unwritten);
    if (chip.hidden)
        chip.replaceChildren();
    else {
        const button = pressable(text("button", "", "btn small map-drifted-chip"), null, onShown(press));
        button.dataset.key = "drifted chip";
        button.setAttribute("aria-controls", panel.id);
        button.setAttribute("aria-expanded", String(own.open));
        const dot = text("span", " · ", "map-new-files-dot");
        dot.setAttribute("aria-hidden", "true");
        if (unwritten) {
            button.append(`${counted(unwritten, "part", "parts")} not written yet`, dot, "Finish writing");
            hint(button, "See the estimate for parts that still need writing or updating");
        }
        else {
            button.append(`${counted(drifted, "part", "parts")} drifted`, dot, "Update map");
            hint(button, "Parts whose files changed since their text was written or checked. Update map writes the new parts and re-checks these, after an estimate");
        }
        patch(chip, [button]);
    }
    panel.hidden = !(own.open || running);
    if (panel.hidden) {
        stopTick();
        return panel.replaceChildren();
    }
    patch(panel, own.run ? runNodes(loaded, own, own.run) : estimateNodes(loaded, own));
    if (own.run && stepsRun(own.run.groups))
        tick ??= setInterval(moveBar, 500);
    else
        stopTick();
}
const asked = new Set();
function moveBar() {
    const meter = last?.panel.querySelector(".map-drafting-meter");
    const run = update?.run;
    if (!update || !run || !meter?.isConnected)
        return stopTick();
    paintMeter(meter, barOf(`update ${update.project}`, false)(run.groups, {}, Date.now()));
    if (!stepsRun(run.groups))
        stopTick();
}
function press(project) {
    const now = mine(project);
    if (now.busy)
        return;
    if (now.open) {
        now.open = false;
        return redraw();
    }
    openUpdateEstimate(project, false);
}
export function openUpdateEstimate(project, fromSheet = true) {
    if (shownProject() !== project)
        return;
    const now = mine(project);
    if (now.run || now.busy) {
        last?.panel.querySelector("button")?.focus();
        return;
    }
    now.open = true;
    now.scope = null;
    now.fromSheet = fromSheet;
    now.busy = "scope";
    now.note = null;
    redraw();
    invoke("map_update_scope", { project }).then((scope) => {
        now.scope = scope;
    }, (why) => {
        failure("map_update_scope")(why);
        now.note = messageOf(why);
    }).finally(() => {
        now.busy = null;
        redraw();
        last?.panel.querySelector("button, [tabindex]")?.focus();
    });
}
const closeAction = (label) => hint(pressable(text("button", label, "btn small quiet"), null, () => {
    if (!update || update.busy)
        return;
    update.open = false;
    redraw();
    const rewrite = update.fromSheet ? document.querySelector("#map-sheet .sheet-rewrite") : null;
    (rewrite ?? last?.chip.querySelector("button") ?? document.getElementById("fit-map-button"))?.focus();
}), "Close this; nothing runs");
function estimateNodes(state, now) {
    const name = namesOf(state);
    const head = text("h3", "Update map", "map-update-title");
    head.dataset.key = "update title";
    const shown = [head];
    const scope = now.scope;
    if (now.busy === "scope" || (!scope && !now.note)) {
        const wait = text("p", "Reading what would change…", "map-scan-sub");
        wait.dataset.key = "update wait";
        wait.setAttribute("role", "status");
        return [...shown, wait];
    }
    if (!scope) {
        const why = text("p", `That did not go through: ${now.note}. Try it again.`, "map-scan-why");
        why.dataset.key = "update why";
        why.setAttribute("role", "status");
        return [...shown, why, actionsOf(closeAction("Close"))];
    }
    if (scope.parts.length === 0) {
        const none = text("p", "Nothing to update: no part is new or drifted.", "map-scan-sub");
        none.dataset.key = "update none";
        return [...shown, none, actionsOf(closeAction("Close"))];
    }
    const list = text("ul", "", "map-update-parts");
    list.dataset.key = "update parts";
    list.append(...scope.parts.map((part) => text("li", `${name(part.id)} · ${part.new ? "new" : part.not_verified ? "Not verified" : "drifted"} · ${counted(part.files, "file", "files")}`)));
    const { words, hover, warning } = updateUsage(scope);
    const line = text("p", `${counted(scope.parts.length, "part", "parts")} · ${updateTime(scope)} · ${words}`, "map-scan-sub map-update-line");
    line.dataset.key = "update line";
    if (warning)
        line.append(text("span", " " + warning, "map-scan-share"));
    shown.push(list, withHover(line, hover));
    if (scope.run_unavailable !== null) {
        const why = text("p", `${scope.run_unavailable} Give this to your own agent, in the project:`, "map-scan-sub");
        why.dataset.key = "update unavailable";
        why.setAttribute("role", "status");
        const row = text("div", "", "map-draft-row");
        row.dataset.key = "update prompt";
        row.append(text("pre", scope.prompt, "map-draft"), copyButton("Copy the prompt", "Copy this prompt, to paste into a session in the project", () => scope.prompt));
        return [...shown, why, row, actionsOf(closeAction("Close"))];
    }
    const leftover = scope.leftover ? "A First map draft from before this map is still kept: discard it first" : null;
    const go = pressable(text("button", now.busy === "start" ? "Starting…" : "Start Update map", leftover ? "btn small" : "btn small primary"), null, () => {
        if (!isUnavailable(go))
            onShown(start)();
    });
    go.dataset.key = "update start";
    availability(go, "Run the writers and the still-true check now. Nothing is written to the map until you keep it", now.busy ? "The press on its way is not done" : leftover);
    shown.push(...(leftover ? leftoverNodes(now, go) : [actionsOf(go, closeAction("Not now"))]));
    if (now.note)
        shown.push(failedNote(now.note));
    return shown;
}
const actionsOf = (...buttons) => {
    const actions = text("div", "", "map-pending-actions");
    actions.dataset.key = "update actions";
    actions.append(...buttons);
    return actions;
};
function failedNote(note) {
    const why = text("p", `That did not go through: ${note}. Try it again.`, "map-scan-why");
    why.dataset.key = "update why";
    why.setAttribute("role", "status");
    return why;
}
function leftoverNodes(now, go) {
    const why = text("p", "A First map draft from before this map is still kept, so Update map cannot start. Discard it to go on; the map is not changed.", "map-scan-sub");
    why.id = "update-leftover-why";
    why.dataset.key = "update leftover";
    const discard = pressable(text("button", now.busy === "leftover" ? "Discarding…" : "Discard the old draft", "btn small primary"), null, () => {
        if (!isUnavailable(discard))
            onShown((project) => void discardLeftover(project))();
    });
    discard.dataset.key = "update leftover discard";
    discard.setAttribute("aria-describedby", why.id);
    availability(discard, "Delete the First map draft left from before this map", now.busy ? "The press on its way is not done" : null);
    return [why, actionsOf(discard, go, closeAction("Not now"))];
}
async function discardLeftover(project) {
    const now = mine(project);
    if (now.busy)
        return;
    const lost = "The First map draft kept from before this map is deleted, with what its writers wrote. The map is not changed.";
    if (!(await confirmed({ heading: "Discard the old First map draft?", lost, verb: "Discard draft" })))
        return;
    now.busy = "leftover";
    now.note = null;
    redraw();
    invoke("map_draft_discard", { project })
        .then(() => invoke("map_update_scope", { project }))
        .then((scope) => {
        now.scope = scope;
    }, (why) => {
        failure("map_draft_discard")(why);
        now.note = messageOf(why);
    })
        .finally(() => {
        now.busy = null;
        redraw();
        last?.panel.querySelector('[data-key="update start"]')?.focus();
    });
}
function start(project) {
    const now = mine(project);
    if (now.busy)
        return;
    now.busy = "start";
    now.note = null;
    redraw();
    invoke("map_update_start", { project }).then((run) => {
        showRun(now, run);
        forgetBar(`update ${project}`);
    }, (why) => {
        failure("map_update_start")(why);
        now.note = messageOf(why);
    }).finally(() => {
        now.busy = null;
        redraw();
    });
}
const fieldWords = (value) => value?.trim() || "(no text)";
function changes(rewrite) {
    const fields = [["name", "Name"], ["caption", "Caption"], ["purpose", "Purpose"]];
    const pick = (from, key) => from[key];
    return fields.flatMap(([key, label]) => {
        const after = pick(rewrite.text, key);
        if (after === undefined || (!rewrite.new && after === pick(rewrite.before, key)))
            return [];
        const row = text("div", "", "map-update-change");
        row.append(text("span", label, "map-update-field"));
        if (!rewrite.new && pick(rewrite.before, key))
            row.append(text("p", fieldWords(pick(rewrite.before, key)), "map-update-before"), text("p", fieldWords(after), "map-update-after"));
        else
            row.append(text("p", fieldWords(after), "map-update-after"));
        return [row];
    });
}
function rewriteNode(now, rewrite, name) {
    const card = text("li", "", "map-update-rewrite");
    card.dataset.key = `update rewrite ${rewrite.part}`;
    const head = text("div", "", "map-update-rewrite-head");
    const title = text("span", name(rewrite.part), "map-update-name");
    title.setAttribute("translate", "no");
    head.append(title, text("span", rewrite.new ? "New text" : "Rewrite", "map-drafting-tag"));
    card.append(head);
    const why = rewrite.summary ?? rewrite.why;
    if (why)
        card.append(text("p", why, "map-scan-sub map-update-why"));
    card.append(...changes(rewrite));
    const busy = now.busy === `part ${rewrite.part}`;
    const waiting = now.busy ? "The press on its way is not done" : null;
    const keep = pressable(text("button", busy ? "Keeping…" : "Keep", "btn small primary"), null, () => {
        if (!isUnavailable(keep))
            onShown((project) => settle(project, rewrite.part, "map_update_keep"))();
    });
    keep.dataset.key = `update keep ${rewrite.part}`;
    availability(keep, `Put this text on ${name(rewrite.part)} in the map, as an edit you can undo`, waiting);
    const undo = pressable(text("button", "Undo", "btn small"), null, () => {
        if (!isUnavailable(undo))
            onShown((project) => settle(project, rewrite.part, "map_update_undo"))();
    });
    undo.dataset.key = `update undo ${rewrite.part}`;
    availability(undo, "Throw this text away; the map keeps what it says now", waiting);
    const actions = text("div", "", "map-pending-actions");
    actions.append(keep, undo);
    card.append(actions);
    return card;
}
function settle(project, part, command) {
    const now = mine(project);
    if (now.busy)
        return;
    now.busy = `part ${part}`;
    now.note = null;
    redraw();
    invoke(command, { project, part }).then(() => undefined, (why) => {
        failure(command)(why);
        now.note = messageOf(why);
    }).finally(() => {
        now.busy = null;
        readRun(project, true);
        last?.reload(project);
    });
}
const over = (run) => !stepsRun(run.groups) && (run.proposals ?? []).length === 0;
async function leave(project) {
    const now = mine(project);
    if (now.busy || !now.run)
        return;
    const stop = !over(now.run);
    if (stop && !(await confirmed({ heading: "Stop Update map?", lost: "The run stops, and the text it has written is thrown away. The map is not changed.", verb: "Stop the run" })))
        return;
    now.busy = "stop";
    redraw();
    invoke("map_draft_discard", { project }).then(() => {
        now.run = null;
        now.open = false;
        stopTick();
        forgetBar(`update ${project}`);
    }, (why) => {
        failure("map_draft_discard")(why);
        now.note = messageOf(why);
    }).finally(() => {
        now.busy = null;
        redraw();
        last?.reload(project);
    });
}
function runNodes(state, now, run) {
    const name = namesOf(state);
    const head = text("h3", "Update map", "map-update-title");
    head.dataset.key = "update title";
    const bar = barOf(`update ${state.project}`, false)(run.groups, {}, Date.now());
    if (bar.phase === "Ready")
        forgetBar(`update ${state.project}`);
    const meter = meterOf(bar);
    meter.querySelector(".map-drafting-bar")?.setAttribute("aria-label", "Update map progress");
    const proposals = run.proposals ?? [];
    const flags = run.drift_flags ?? [];
    const running = stepsRun(run.groups);
    const outcome = flags.length ? "Some map text is still flagged" : "Everything checked is still true";
    const status = text("p", running ? `${bar.phase}…` : proposals.length ? `${counted(proposals.length, "text", "texts")} to keep or undo` : outcome, "map-scan-sub");
    status.dataset.key = "update status";
    status.setAttribute("role", "status");
    const shown = [head, status, meter];
    const failed = run.groups.filter((group) => !group.undone && (group.state === "writer-failed" || group.state === "reviewer-failed"));
    for (const [i, group] of failed.entries()) {
        const note = text("p", `${group.state === "writer-failed" ? "Writing" : "Checking"} ${group.parts.map(name).join(", ")} failed: ${group.why ?? "no reason was given"}`, "map-scan-why");
        note.dataset.key = `update failed ${i}`;
        shown.push(note);
    }
    if (proposals.length) {
        const list = text("ul", "", "map-update-list");
        list.dataset.key = "update rewrites";
        list.append(...proposals.map((rewrite) => rewriteNode(now, rewrite, name)));
        shown.push(list);
    }
    const otherFlags = new Map(flags.filter(({ item, part }) => item !== `part:${part}/purpose` && item !== `part:${part}/caption`)
        .map((flag) => [flag.item, flag]));
    if (otherFlags.size) {
        const list = text("ul", "", "map-drift-flags");
        list.dataset.key = "update flags";
        list.setAttribute("role", "list");
        list.append(...[...otherFlags.values()].map((flag) => text("li", flagLine(flag))));
        shown.push(list);
    }
    if (now.note)
        shown.push(failedNote(now.note));
    const done = over(run);
    const leaveButton = pressable(text("button", done ? "Done" : "Stop the run", done ? "btn small primary" : "btn small quiet"), null, onShown((project) => void leave(project)));
    leaveButton.dataset.key = "update leave";
    hint(leaveButton, done ? "Close the run" : "Stop the run and throw away the text it wrote; the map is not changed");
    shown.push(actionsOf(leaveButton));
    return shown;
}
