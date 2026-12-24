// The plan's light on the map (spec #892, "The planned marks on the map"; ticket #900), beside the brief's (`map-brief-light.ts`) and in
// its light, never a colour of its own (law `colour-for-needs-you-and-failure`). It reads the plan view's plan and step (`studio.plan`, sent as
// the window's `plan` event): the current step's parts lit with the brief's ring and the links between them, the plan's other parts
// dashed, every other plate's body dimmed; each planned part carries its steps' numbers and "+N new", rolled up onto a closed zone as a
// footprint is. The session's footprint brackets, the agents and the fog stay as they are on every plate. A hovered step number previews its
// parts; a press on a planned part goes to the next step that touches it, else the first. A playing PR brief or a past commit shows none.

import { text } from "./dom.js";
import { currentMap, onDraw, onLinks, onPlateClick, onZoneClick, showsNow, type MapView } from "./map.js";
import { standsFor } from "./map-agents.js";
import { studio } from "./state.js";

/** What the light is given by `main.ts`: whether a PR brief plays, and the plan view's way to a step. */
type PlanLightDeps = { briefOpen: () => boolean; goTo: (step: number) => void };
let deps: PlanLightDeps = { briefOpen: () => false, goTo: () => {} };

// The plan the map shown lights: the plan view's, when it is of this project, the map shows now (no past commit, no Timeline mode) and no
// brief plays.
const planOn = (view: MapView) => {
  const plan = studio.plan;
  return plan && plan.project === view.project && showsNow(view) && !deps.briefOpen() ? plan : null;
};
type Plan = NonNullable<ReturnType<typeof planOn>>;

// The steps, by index, that touch any of `held`.
const stepsOn = (plan: Plan, held: string[]) => plan.steps.flatMap((step, i) => (step.parts.some((part) => held.includes(part.id)) ? [i] : []));

// A planned plate's badges: its steps' numbers, the current one filled, and its new files ("+N new"), each counted once.
function badgesOf(plan: Plan, held: string[], on: number[]): HTMLElement {
  const fresh = new Set(plan.steps.flatMap((step) => step.parts.flatMap((part) => (held.includes(part.id) ? part.fresh : []))));
  const row = text("span", "", "plan-badges");
  row.dataset.shows = JSON.stringify([on, plan.step, fresh.size]);
  // Read out as one phrase: the bare numbers say nothing alone.
  row.setAttribute("role", "img");
  row.setAttribute("aria-label", `${on.length === 1 ? "Step" : "Steps"} ${on.map((i) => i + 1).join(", ")} of the plan${fresh.size ? `, ${fresh.size} new ${fresh.size === 1 ? "file" : "files"}` : ""}`);
  row.append(...on.map((i) => text("span", String(i + 1), `plan-num${i === plan.step ? " on" : ""}`)), ...(fresh.size ? [text("span", `+${fresh.size} new`, "plan-new")] : []));
  return row;
}

// Puts the plan's light on the map's plates, actors and links, or takes it off.
function paintPlan(view: MapView) {
  const plan = planOn(view);
  const preview = studio.planPreview;
  for (const plate of view.slots.canvas.querySelectorAll<HTMLElement>(".plate[data-id]")) {
    const held = standsFor(view, plate.dataset.id ?? "");
    const on = plan ? stepsOn(plan, held) : [];
    const lit = plan !== null && on.includes(plan.step);
    plate.classList.toggle("plan-lit", lit);
    plate.classList.toggle("plan-planned", on.length > 0 && !lit);
    plate.classList.toggle("plan-preview", !lit && preview !== null && on.includes(preview));
    plate.classList.toggle("plan-dim", plan !== null && !on.length);
    // The badges sit on the plate itself, outside the slot of the agents, which `map-crew.ts` fills.
    const badges = plan && on.length ? badgesOf(plan, held, on) : null;
    const was = plate.querySelector(".plan-badges");
    if (badges && was?.getAttribute("data-shows") === badges.dataset.shows) continue;
    was?.remove();
    if (badges) plate.append(badges);
  }
  for (const actor of view.slots.canvas.querySelectorAll<HTMLElement>(".actor")) actor.classList.toggle("plan-dim", plan !== null);
  const layer = view.slots.canvas.querySelector(".map-links");
  if (layer) paintLinks(layer, view);
}

// A line is lit when one of its links runs between two of the current step's parts.
function paintLinks(layer: Element, view: MapView) {
  const plan = planOn(view);
  const parts = new Set(plan?.steps[plan.step]?.parts.map((part) => part.id) ?? []);
  const lit = new Set(view.doc.links.filter((link) => parts.has(link.from) && parts.has(link.to)).map((link) => link.id));
  for (const line of layer.querySelectorAll(".link")) line.classList.toggle("plan-lit", (line.getAttribute("data-link") ?? "").split(" ").some((id) => lit.has(id)));
}

// A press on a planned plate goes to the next step that touches it, else the first.
function press(view: MapView, id: string) {
  const plan = planOn(view);
  if (!plan) return;
  const on = stepsOn(plan, standsFor(view, id));
  const next = on.find((i) => i > plan.step) ?? on[0];
  if (next !== undefined) deps.goTo(next);
}

/** Wires the light: each map draw and links' redraw, the plan view's changes, and the presses on plates. */
export function startPlanLight(given: PlanLightDeps) {
  deps = given;
  onDraw(paintPlan);
  onLinks(paintLinks);
  window.addEventListener("plan", () => {
    const view = currentMap();
    if (view) paintPlan(view);
  });
  onPlateClick(({ view, part }) => press(view, part.id));
  onZoneClick(({ view, zone, open }) => {
    if (!open) press(view, zone.id);
  });
}
