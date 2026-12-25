import { failure, hint, invoke, keyed, listen, pressable, text } from "./dom.js";
import { openMap } from "./map.js";
import { openPrPanel } from "./pr-panel.js";
function waitingPr(session, waiting) {
    const pr = session.identity.pr;
    return pr === null || session.state === "ended" || !waiting?.numbers.includes(pr) ? null : pr;
}
export function briefRowFor(session, waiting, open) {
    const pr = waitingPr(session, waiting);
    if (pr === null || !waiting)
        return null;
    const row = keyed(pressable(text("button", "PR brief ready", "btn quiet brief-ready"), null), `brief-ready ${waiting.project} ${pr}`);
    hint(row, `Open the brief of #${pr} on the map`);
    row.addEventListener("click", () => open(waiting.project, pr));
    return row;
}
export function briefMarkFor(session, waiting, open) {
    const pr = waitingPr(session, waiting);
    if (pr === null || !waiting)
        return null;
    const button = keyed(pressable(text("button", "", "brief-mark"), null, () => open(waiting.project, pr)), `${session.id} brief ${pr}`);
    button.setAttribute("aria-label", `Open the brief of PR #${pr}`);
    const swatch = text("span", "", "mist-swatch");
    swatch.setAttribute("aria-hidden", "true");
    button.append(swatch);
    return hint(button, `PR #${pr} · brief waiting`, "start");
}
export function openBriefOnMap(project, pr) {
    openMap(project);
    openPrPanel(project, pr);
}
const known = new Map();
const asked = new Set();
const readers = new Set();
export function waitingOf(session, redraw) {
    readers.add(redraw);
    const pr = session.identity.pr;
    if (pr === null)
        return null;
    const { project } = session;
    const key = `${project}#${pr}`;
    if (!asked.has(key)) {
        asked.add(key);
        invoke("briefs_waiting", { project })
            .then((now) => {
            if (JSON.stringify(known.get(project) ?? null) !== JSON.stringify(now)) {
                known.set(project, now);
                for (const draw of readers)
                    draw();
            }
        })
            .catch(failure("briefs_waiting"));
    }
    return known.get(project) ?? null;
}
export function railBriefRow(session, redraw) {
    return briefRowFor(session, waitingOf(session, redraw), openBriefOnMap);
}
export function startRailBriefs() {
    listen("map-landed", () => {
        asked.clear();
        for (const draw of readers)
            draw();
    });
}
