import { logStop } from "./stop-rules.js";
import { failure, hint, hintOf, invoke, keyed, mark, statusLine, text } from "./dom.js";
import { mapShown, onPlate, reloadMap, showsNow } from "./map.js";
import { chapterGate } from "./map-brief-model.js";
import { own } from "./map-model.js";
import { watchSeen } from "./seen.js";
import { exploreRow } from "./micro-world.js";
import { refresherOf, staleWords } from "./refresher.js";
onPlate(({ view, part, plate }) => {
    const band = showsNow(view) ? own(view.state.stale, part.id) : undefined;
    if (!band)
        return;
    plate.classList.add("stale", `stale-${band}`);
    plate.append(staleMark(part.id, band));
    const open = plate.querySelector(".plate-open");
    if (open)
        hint(open, `${hintOf(open)?.textContent ?? ""}\n\n${staleWords(band)}`);
});
export const staleMark = (part, band) => mark(keyed(text("div", "", "plate-stale"), `stale-${part}`), staleWords(band));
export function staleWhy(view, part) {
    const band = view.scrub ? undefined : own(view.state.stale, part);
    return band ? { line: own(view.state.stale_why, part) ?? staleWords(band), band } : null;
}
let reading = null;
let unwatch = () => { };
function readingOf(project, part) {
    const read = {
        project,
        part,
        gate: chapterGate([], () => {
            void invoke("map_refresher", { project, part }).then(() => reloadMap().catch(failure("map_refresher")), (e) => {
                failure("map_refresher")(e);
                if (reading === read)
                    reading = readingOf(project, part);
            });
        }),
    };
    return read;
}
export function enterRefresher(view, part) {
    const { project } = view;
    logStop("refresher-entered", project);
    if (own(view.state.stale, part))
        logStop("stale-entered", project);
    reading = readingOf(project, part);
}
export function refresherNode(view, part, open) {
    const found = view.state.source ? refresherOf(view.state.source, part) : null;
    if (!found)
        return null;
    const node = text("section", "", "refresher");
    node.dataset.part = part;
    const flows = text("ul", "", "refresher-flows");
    const rows = [];
    for (const flow of found.flows) {
        const row = text("li", "", "refresher-flow");
        const hops = text("ol", "", "refresher-hops");
        hops.append(...flow.hops.map((hop) => text("li", hop, "refresher-hop")));
        row.append(text("span", flow.name, "refresher-flow-name"), hops);
        if (!view.scrub)
            row.append(exploreRow(view.project, view.state.micro_worlds, `flow:${flow.id}`, flow.name, { kind: "flow", id: flow.id }));
        rows.push(row);
    }
    flows.append(...rows);
    const last = rows.at(-1) ?? statusLine("empty", "No flow of the map crosses this part");
    node.append(text("h3", "Flows through it", "sheet-heading"), rows.length ? flows : last);
    unwatch();
    const gate = reading?.project === view.project && reading.part === part ? reading.gate : null;
    if (gate && !gate.done())
        unwatch = watchSeen(last, { active: () => mapShown() && last.isConnected && open(), onSeen: gate.sawLast });
    return node;
}
