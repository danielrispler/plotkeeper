import { confirmed, failure, hint, invoke, messageOf, pressable, promptBox, scrollingPre, text } from "./dom.js";
import { diffLines } from "./diff.js";
import { currentMap, onDraw, registerLayer, reloadMap, shownProject } from "./map.js";
import { prTarget } from "./map-brief-model.js";
import { copyOverturn, newLawOf, overturnReport } from "./ratify.js";
import { showNotice } from "./notice.js";
import { logStop } from "./stop-rules.js";
import { holdsFocus, overlayFocus } from "./overlay-focus.js";
import { estimateLine, spentLine } from "./run-cost.js";
const discardPatch = { heading: "Discard this patch?", lost: "The test patch this run wrote, and its proof, are deleted.", verb: "Discard patch" };
const discardButton = (id, act) => button("Discard", "Delete this patch", () => void act.confirm(discardPatch).then((yes) => yes && act.discard(id)));
export function lawAction(law, patches) {
    const newest = (patches ?? []).filter((patch) => patch.law === law).sort((a, b) => b.at - a.at)[0];
    if (!newest)
        return { law, kind: "start" };
    if (newest.state === "proving")
        return { law, kind: "proving" };
    if (newest.state === "rejected")
        return { law, kind: "rejected", id: newest.id, line: (newest.line ?? "").split("\n")[0] ?? "" };
    if (newest.state === "opened")
        return { law, kind: "opened", id: newest.id, pr: newest.pr ?? 0, url: newest.url ?? "" };
    if (newest.state === "out-of-date")
        return { law, kind: "out-of-date", id: newest.id };
    return { law, kind: "proven", id: newest.id };
}
export function openedLine(opened) {
    return opened.kind === "pr" ? `Draft PR #${opened.number} opened: ${opened.url}` : "Out of date, run again: the patch no longer applies to the default branch";
}
const button = (words, title, click, kind = "quiet") => {
    const node = pressable(text("button", words, `btn ${kind}`.trim()), null);
    hint(node, title);
    node.addEventListener("click", click);
    return node;
};
export function lawActionNodes(action, act, again = "Back a law", estimate) {
    const start = () => {
        if (again === null)
            return [];
        const costs = estimateLine(estimate, "law-patch-note", "span");
        return [button(again, "Start a background run that writes a test for this law, then prove it here", () => act.start(action.law)), ...(costs ? [costs] : [])];
    };
    switch (action.kind) {
        case "start":
            return start();
        case "proving":
            return [text("span", "Proving the patch…", "law-patch-note")];
        case "rejected":
            return [
                text("span", `Rejected: ${action.line}`, "law-patch-note"),
                button("Dismiss", "Forget this rejected run", () => act.discard(action.id)),
                ...start(),
            ];
        case "opened": {
            const link = text("a", `Draft PR #${action.pr} opened`, "law-patch-note");
            link.setAttribute("target", "_blank");
            link.setAttribute("rel", "noopener");
            if (action.url.startsWith("https://"))
                link.href = action.url;
            return [link];
        }
        case "out-of-date":
            return [text("span", "Out of date, run again", "law-patch-note"), discardButton(action.id, act), ...start()];
        case "proven":
            return [button("Review the patch", "See the test this run wrote and the proof plotkeeper ran", () => act.review(action.id), "primary")];
    }
}
export function reviewNodes(patch, law, act) {
    const proof = patch.proof;
    const diff = text("div", "", "patch-diff");
    diff.append(...diffLines(patch.diff ?? "").map((line) => text("pre", line.text, `diff-line ${line.kind}`)));
    const output = (heading, out) => [text("h3", heading, "patch-heading"), scrollingPre(out, "patch-output", heading)];
    const foot = text("div", "", "patch-foot");
    foot.append(button("Open draft PR", "Push a branch with this test patch from the default branch and open a draft PR with the proof", () => act.open(patch.id), "primary"), discardButton(patch.id, act), button("Close", "Close the review", act.close));
    return [
        text("h2", patch.text ? "A new law" : "Back a law", "patch-title"),
        text("p", law, "patch-law"),
        ...[spentLine(patch.cost, "patch-test")].filter((node) => node !== null),
        ...(proof ? [text("p", `The new test: ${proof.test} in ${proof.file}`, "patch-test")] : []),
        text("h3", "The test patch", "patch-heading"),
        diff,
        ...(proof ? [...output("With the test alone, the checks pass", proof.passed), ...output("With the plant, the new test fails", proof.failed)] : []),
        foot,
    ];
}
function refusedNodes(line, prompt, close) {
    const area = promptBox(prompt, 6);
    const foot = text("div", "", "patch-foot");
    foot.append(button("Close", "Close", close));
    return [text("h2", "The run did not start", "patch-title"), text("p", `${line}. ${overturnReport("manual", prompt).line}`, "patch-law"), area, foot];
}
async function afterStart(started, told) {
    if (started.kind === "run") {
        told();
        await reloadMap();
        return;
    }
    const copied = await copyOverturn(started.prompt, navigator.clipboard?.writeText?.bind(navigator.clipboard));
    if (copied === "copied")
        return showNotice(`The run did not start: ${started.line}. ${overturnReport(copied, started.prompt).line}`);
    [shown, refused] = [null, { line: started.line, prompt: started.prompt }];
    paint();
}
let shown = null;
let refused = null;
const overlay = () => document.getElementById("map-patch-review");
function paint() {
    const box = overlay();
    if (!box)
        return;
    if (refused) {
        box.hidden = false;
        box.replaceChildren(...refusedNodes(refused.line, refused.prompt, acts.close));
        overlayFocus("patch-review", box, "refused", firstButton(box));
        return;
    }
    const view = currentMap();
    const patch = view && !view.scrub ? view.state.law_patches?.find((each) => each.id === shown && each.state === "proven") : undefined;
    if (!view || !patch) {
        shown = null;
        box.hidden = true;
        box.replaceChildren();
        overlayFocus("patch-review", box, null);
        return;
    }
    const law = patch.text ?? view.doc.laws.find((each) => each.id === patch.law)?.text ?? patch.law;
    box.hidden = false;
    box.replaceChildren(...reviewNodes(patch, law, acts));
    overlayFocus("patch-review", box, patch.id, firstButton(box));
}
const firstButton = (box) => () => box.querySelector("button");
const acts = {
    start: (law) => {
        const project = shownProject();
        if (project === null)
            return;
        invoke("back_a_law", { project, law })
            .then((started) => afterStart(started, () => logStop("back-law-started", project)))
            .catch(failure("back_a_law", "error"));
    },
    review: (id) => {
        [shown, refused] = [id, null];
        paint();
    },
    open: (id) => {
        const project = shownProject();
        if (project === null)
            return;
        invoke("law_patch_open", { project, id })
            .then((opened) => {
            showNotice(openedLine(opened));
            if (shown === id)
                shown = null;
            return reloadMap();
        })
            .catch(failure("law_patch_open", "error"));
    },
    discard: (id) => {
        const project = shownProject();
        if (project === null)
            return;
        invoke("law_patch_discard", { project, id })
            .then(() => {
            if (shown === id)
                shown = null;
            return reloadMap();
        })
            .catch(failure("law_patch_discard", "error"));
    },
    close: () => {
        [shown, refused] = [null, null];
        paint();
    },
    confirm: confirmed,
};
export const patchActs = acts;
onDraw(paint);
registerLayer("patch-review", { open: () => shown !== null || refused !== null, close: acts.close, holdsFocus: () => holdsFocus(overlay()) });
export function guardOffer(guard, pr, laws, patches) {
    const added = new Map();
    for (const patch of patches ?? []) {
        if (!newLawOf(patch, pr))
            continue;
        const seen = added.get(patch.law);
        if (!seen || seen.at < patch.at)
            added.set(patch.law, patch);
    }
    return {
        back: laws.filter((law) => law.backing === "trust" && guard.parts.includes(law.on)).map((law) => ({ id: law.id, text: law.text })),
        added: [...added.values()],
    };
}
export function guardNodes(offer, patches, act, adding = null, estimate) {
    const row = text("div", "", "guard-row");
    row.append(text("p", "Guard with a law", "guard-title"), text("p", "Back a law on trust of a part it touched, or add a new one.", "brief-quiet"));
    const list = text("ul", "", "guard-laws");
    for (const law of offer.back) {
        const item = text("li", "", "guard-law");
        item.dataset.law = law.id;
        item.append(text("span", law.text, "guard-text"), ...lawActionNodes(lawAction(law.id, patches), { ...act, start: act.back }, "Back this law", estimate));
        list.append(item);
    }
    for (const patch of offer.added) {
        const item = text("li", "", "guard-law");
        item.dataset.law = patch.law;
        item.append(text("span", `New law: ${patch.text}`, "guard-text"), ...lawActionNodes(lawAction(patch.law, offer.added), { ...act, start: () => { } }, null));
        list.append(item);
    }
    if (list.children.length)
        row.append(list);
    if (adding)
        row.append(...adding);
    else
        row.append(button("Add a new law", "The writer drafts a law from this PR's facts; you confirm or edit it before a run adds it with its test", act.add));
    return row;
}
export function confirmNodes(draft, parts, line, act, estimate) {
    const cancel = button("Cancel", "Leave the new law", act.cancel);
    if (!draft)
        return [text("p", "Drafting the law…", "brief-quiet guard-drafting"), cancel];
    const box = text("div", "", "guard-confirm");
    if (line)
        box.append(text("p", `The writer could not draft one: ${line}. Write the law yourself.`, "brief-quiet"));
    const part = text("select", "", "field guard-part");
    for (const each of parts) {
        const option = text("option", each.name, "");
        option.value = each.id;
        part.append(option);
    }
    part.value = draft.on;
    part.name = "law-part";
    part.setAttribute("aria-label", "The part the law is on");
    const id = text("input", "", "field guard-id");
    id.value = draft.id;
    id.name = "law-id";
    id.autocomplete = "off";
    id.spellcheck = false;
    id.setAttribute("aria-label", "The law's id");
    const sentence = text("textarea", "", "field guard-sentence");
    sentence.value = draft.text;
    sentence.name = "law-sentence";
    sentence.autocomplete = "off";
    sentence.setAttribute("aria-label", "The law's sentence");
    sentence.setAttribute("rows", "2");
    part.addEventListener("change", () => (draft.on = part.value));
    id.addEventListener("input", () => (draft.id = id.value));
    sentence.addEventListener("input", () => (draft.text = sentence.value));
    const foot = text("div", "", "guard-foot");
    foot.append(button("Start the run", "Start a background run that adds this law, as written here, with its test", () => act.start({ id: id.value.trim(), on: part.value, text: sentence.value.trim() }), "primary"), ...[estimateLine(estimate, "brief-quiet")].filter((node) => node !== null), cancel);
    box.append(text("p", "Confirm or edit the law. Only what you confirm here reaches the run.", "brief-quiet"), part, id, sentence, foot);
    return [box];
}
let confirming = null;
export function guardRow(view, pr, guard, redraw, landed) {
    const project = view.project;
    logStop("guard-offered", project, pr);
    const mine = () => confirming?.project === project && confirming.pr === pr && confirming.landed === landed;
    const started = (started) => afterStart(started, () => logStop("guard-started", project, pr));
    const act = {
        review: acts.review,
        discard: acts.discard,
        confirm: acts.confirm,
        back: (law) => {
            invoke("back_a_law", { project, law, guards: pr }).then(started).catch(failure("back_a_law", "error"));
        },
        add: () => {
            const asked = { project, pr, landed, draft: null, line: null };
            confirming = asked;
            redraw();
            invoke("guard_draft", prTarget(project, pr, landed))
                .then((draft) => (asked.draft = draft))
                .catch((e) => Object.assign(asked, { draft: { id: "", on: guard.parts[0] ?? "", text: "" }, line: messageOf(e) }))
                .finally(() => confirming === asked && redraw());
        },
    };
    const parts = guard.parts.map((id) => ({ id, name: view.doc.parts.find((p) => p.id === id)?.name ?? id }));
    const asking = mine() ? confirming : null;
    const adding = asking
        ? confirmNodes(asking.draft, parts, asking.line, {
            start: (law) => {
                confirming = null;
                redraw();
                invoke("new_law", { project, law, guards: pr }).then(started).catch(failure("new_law", "error"));
            },
            cancel: () => {
                confirming = null;
                redraw();
            },
        }, view.state.law_estimate)
        : null;
    return guardNodes(guardOffer(guard, pr, view.doc.laws, view.state.law_patches), view.state.law_patches, act, adding, view.state.law_estimate);
}
