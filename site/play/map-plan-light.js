import { text } from "./dom.js";
import { currentMap, onDraw, onLinks, onPlateClick, onZoneClick, showsNow } from "./map.js";
import { standsFor } from "./map-agents.js";
import { studio } from "./state.js";
let deps = { briefOpen: () => false, goTo: () => { } };
const planOn = (view) => {
    const plan = studio.plan;
    return plan && plan.project === view.project && showsNow(view) && !deps.briefOpen() ? plan : null;
};
const stepsOn = (plan, held) => plan.steps.flatMap((step, i) => (step.parts.some((part) => held.includes(part.id)) ? [i] : []));
function badgesOf(plan, held, on) {
    const fresh = new Set(plan.steps.flatMap((step) => step.parts.flatMap((part) => (held.includes(part.id) ? part.fresh : []))));
    const row = text("span", "", "plan-badges");
    row.dataset.shows = JSON.stringify([on, plan.step, fresh.size]);
    row.setAttribute("role", "img");
    row.setAttribute("aria-label", `${on.length === 1 ? "Step" : "Steps"} ${on.map((i) => i + 1).join(", ")} of the plan${fresh.size ? `, ${fresh.size} new ${fresh.size === 1 ? "file" : "files"}` : ""}`);
    row.append(...on.map((i) => text("span", String(i + 1), `plan-num${i === plan.step ? " on" : ""}`)), ...(fresh.size ? [text("span", `+${fresh.size} new`, "plan-new")] : []));
    return row;
}
function paintPlan(view) {
    const plan = planOn(view);
    const preview = studio.planPreview;
    for (const plate of view.slots.canvas.querySelectorAll(".plate[data-id]")) {
        const held = standsFor(view, plate.dataset.id ?? "");
        const on = plan ? stepsOn(plan, held) : [];
        const lit = plan !== null && on.includes(plan.step);
        plate.classList.toggle("plan-lit", lit);
        plate.classList.toggle("plan-planned", on.length > 0 && !lit);
        plate.classList.toggle("plan-preview", !lit && preview !== null && on.includes(preview));
        plate.classList.toggle("plan-dim", plan !== null && !on.length);
        const badges = plan && on.length ? badgesOf(plan, held, on) : null;
        const was = plate.querySelector(".plan-badges");
        if (badges && was?.getAttribute("data-shows") === badges.dataset.shows)
            continue;
        was?.remove();
        if (badges)
            plate.append(badges);
    }
    for (const actor of view.slots.canvas.querySelectorAll(".actor"))
        actor.classList.toggle("plan-dim", plan !== null);
    const layer = view.slots.canvas.querySelector(".map-links");
    if (layer)
        paintLinks(layer, view);
}
function paintLinks(layer, view) {
    const plan = planOn(view);
    const parts = new Set(plan?.steps[plan.step]?.parts.map((part) => part.id) ?? []);
    const lit = new Set(view.doc.links.filter((link) => parts.has(link.from) && parts.has(link.to)).map((link) => link.id));
    for (const line of layer.querySelectorAll(".link"))
        line.classList.toggle("plan-lit", (line.getAttribute("data-link") ?? "").split(" ").some((id) => lit.has(id)));
}
function press(view, id) {
    const plan = planOn(view);
    if (!plan)
        return;
    const on = stepsOn(plan, standsFor(view, id));
    const next = on.find((i) => i > plan.step) ?? on[0];
    if (next !== undefined)
        deps.goTo(next);
}
export function startPlanLight(given) {
    deps = given;
    onDraw(paintPlan);
    onLinks(paintLinks);
    window.addEventListener("plan", () => {
        const view = currentMap();
        if (view)
            paintPlan(view);
    });
    onPlateClick(({ view, part }) => press(view, part.id));
    onZoneClick(({ view, zone, open }) => {
        if (!open)
            press(view, zone.id);
    });
}
