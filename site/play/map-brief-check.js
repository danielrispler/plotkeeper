import { hint, pressable, text } from "./dom.js";
import { currentMap } from "./map.js";
import { orderRun, pickRun } from "./map-brief-model.js";
import { logStop } from "./stop-rules.js";
import { gateOf, nextToCome, panel, player, prOf, steps } from "./map-brief-player.js";
import { clearOrder, plateOf, reduced, runLight, stopLight, world } from "./map-brief-light.js";
const runs = new WeakMap();
export function runOf(view, check) {
    let found = runs.get(check);
    if (!found && check.kind === "pick")
        found = { kind: "pick", run: pickRun(Number(check.key)) };
    if (!found && check.kind === "order")
        found = { kind: "order", run: orderRun(Array.isArray(check.key) ? check.key : [], view.doc.links) };
    if (found)
        runs.set(check, found);
    return found ?? null;
}
const nameOf = (view, id) => view.doc.parts.find((p) => p.id === id)?.name ?? id;
const keyOf = (check) => (check && Array.isArray(check.key) ? check.key : []);
const tappable = (view, step) => new Set([...step.on, ...keyOf(step.check)].filter((id) => view.doc.parts.some((p) => p.id === id)));
export function checkNode(view, step, check) {
    const box = text("div", "", "brief-check");
    const found = runOf(view, check);
    if (!found) {
        box.append(text("p", check.q, "brief-body"));
        return box;
    }
    const done = found.run.answered();
    const right = found.kind === "pick" ? found.run.picked() === Number(check.key) : keyOf(check).every((id, i) => id === found.run.picked()[i]);
    if (done || check.q !== step.h)
        box.append(text("p", done ? (right ? check.yes : check.no) : check.q, "brief-body"));
    if (found.kind === "pick") {
        const { run } = found;
        const row = text("div", "", "brief-opts");
        check.opts.forEach((opt, i) => {
            const button = pressable(text("button", opt, "btn brief-opt"), null);
            hint(button, "Pick this answer; press it again to take it back");
            button.setAttribute("aria-pressed", String(run.picked() === i));
            if (done)
                button.classList.add(i === Number(check.key) ? "right" : "miss");
            button.addEventListener("click", () => {
                run.tap(i);
                redrawCheck(view, step);
            });
            row.append(button);
        });
        box.append(row);
    }
    else {
        const shown = done ? keyOf(check) : found.run.picked();
        const row = text("div", "", "brief-slots");
        keyOf(check).forEach((_, i) => {
            const slot = text("span", "", `brief-slot${shown[i] ? " full" : ""}`);
            slot.append(text("b", String(i + 1)), text("span", shown[i] ? nameOf(view, shown[i]) : "tap a part"));
            row.append(slot);
        });
        box.append(row);
    }
    return box;
}
function redrawCheck(view, step) {
    if (step.check && runs.get(step.check)?.run.answered())
        gateOf()?.answered();
    const old = panel().querySelector(".brief-check");
    if (old && step.check)
        old.replaceWith(checkNode(view, step, step.check));
    paintOrder(view, step);
    syncNext(step);
}
export function paintOrder(view, step) {
    clearOrder(view);
    const found = step.check?.kind === "order" ? runOf(view, step.check) : null;
    if (found?.kind !== "order")
        return;
    const open = tappable(view, step);
    const answered = found.run.answered();
    const shown = answered ? keyOf(step.check) : found.run.picked();
    open.forEach((id) => plateOf(view, id)?.classList.toggle("pick", !answered));
    shown.forEach((id, i) => {
        const plate = plateOf(view, id);
        plate?.classList.add("picked");
        plate?.append(text("span", String(i + 1), "ord"));
    });
}
export function wireTaps(view) {
    const canvas = view.slots.canvas;
    if (canvas.dataset.briefTaps)
        return;
    canvas.dataset.briefTaps = "yes";
    canvas.addEventListener("click", (event) => {
        const now = player.current();
        const step = now ? steps()[now.step] : undefined;
        const current = currentMap();
        if (step?.check?.kind !== "order" || !current)
            return;
        const plate = event.target.closest(".plate");
        if (!plate)
            return;
        event.stopPropagation();
        const found = runOf(current, step.check);
        const id = plate.dataset.id;
        if (found?.kind !== "order" || found.run.answered() || id === undefined || !tappable(current, step).has(id))
            return;
        found.run.tap(id);
        redrawCheck(current, step);
    }, true);
}
const answeredCheck = () => {
    const now = player.current();
    if (now)
        logStop("check-answered", now.project, prOf(now.pr));
};
export function grade(view, step) {
    const found = step.check ? runOf(view, step.check) : null;
    if (!found?.run.ready())
        return;
    if (found.kind === "pick") {
        found.run.grade();
        answeredCheck();
        return redrawCheck(view, step);
    }
    const result = found.run.grade();
    if (!result)
        return;
    answeredCheck();
    const wrong = result.wrong;
    redrawCheck(view, step);
    if (wrong.length && !reduced()) {
        wrong.forEach((id) => plateOf(view, id)?.classList.add("wrong"));
        setTimeout(() => replay(view, found.run), 420);
    }
    else {
        replay(view, found.run);
    }
}
function replay(view, run) {
    if (!player.current())
        return;
    view.slots.canvas.querySelectorAll(".wrong").forEach((node) => node.classList.remove("wrong"));
    stopLight();
    world(view)?.querySelector(".map-light")?.remove();
    void runLight(view, run.replay());
}
export function syncNext(step) {
    const next = document.getElementById("brief-next");
    const list = steps();
    if (!next)
        return;
    const found = step.check ? runs.get(step.check) : undefined;
    const waiting = !!step.check && !found?.run.answered();
    const last = player.current()?.step === list.length - 1;
    const toCome = !waiting && nextToCome();
    next.textContent = waiting ? "Check" : last && !toCome ? "Done" : "Next";
    next.setAttribute("aria-disabled", String(toCome));
    next.dataset.check = waiting ? (step.check?.kind ?? "") : "";
    next.disabled = waiting && !found?.run.ready();
}
export function checkWaits(step) {
    const found = step.check ? runs.get(step.check) : undefined;
    return !!found && !found.run.answered();
}
