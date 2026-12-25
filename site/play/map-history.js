import { logStop } from "./stop-rules.js";
import { failure, hint, invoke, messageOf, pressable, statusLine, text, unhint } from "./dom.js";
import { currentMap, currentScrub, onDraw, onUnread, registerLayer, setScrub, shownProject } from "./map.js";
import { closeDrawer, openDrawer } from "./map-drawer.js";
import { onWeekPr } from "./map-week.js";
import { prOffer, commitDrawer, own, scrubBanner, scrubTickets, stripOf } from "./map-model.js";
const tickets = scrubTickets();
let deps = { openPrPanel: () => { } };
export async function scrubTo(commit) {
    if (commit === null) {
        tickets.cancel();
        closeDrawer();
        return setScrub(null);
    }
    const view = currentMap();
    if (!view)
        return;
    const ticket = tickets.start();
    const at = await invoke("map_at", { project: view.project, commit });
    if (!tickets.live(ticket) || currentMap()?.project !== view.project)
        return;
    logStop("scrub", view.project);
    setScrub(at);
}
const sameVersion = (a, b) => a?.head === b?.head && a?.map_hash === b?.map_hash;
const known = new Map();
const month = new Intl.DateTimeFormat("en", { month: "long", year: "numeric" });
function commitRow(view, row) {
    const item = text("li", "", `hist-row${row.fogged ? " fogged" : ""}${row.current ? " current" : ""}`);
    item.dataset.commit = row.commit;
    const scrub = pressable(text("button", row.label, "btn quiet hist-commit"), null);
    scrub.setAttribute("aria-label", row.current ? `Back to now from ${row.label}` : `Show ${row.label} on the map at ${row.short}`);
    hint(scrub, row.title);
    scrub.setAttribute("aria-pressed", String(row.current));
    scrub.addEventListener("click", () => scrubTo(row.current ? null : row.commit).catch(failure("map_at")));
    const files = pressable(text("button", "Files", "btn quiet hist-files"), null);
    files.setAttribute("aria-label", `Files changed in ${row.short}`);
    hint(files, `Show the files and diff of ${row.short}`);
    files.addEventListener("click", () => {
        invoke("map_commit", { project: view.project, commit: row.commit })
            .then((found) => openDrawer(commitDrawer(found)))
            .catch(failure("map_commit"));
    });
    const dot = text("span", "", "hist-dot");
    dot.setAttribute("aria-hidden", "true");
    item.append(dot, scrub, Object.assign(text("span", row.short, "hist-sha"), { translate: false }));
    const actions = text("span", "", "hist-actions");
    const offer = prOffer(row);
    if (offer) {
        const pr = pressable(text("button", offer.label, "btn quiet hist-pr"), null);
        pr.setAttribute("aria-label", offer.title);
        hint(pr, offer.title);
        pr.addEventListener("click", () => deps.openPrPanel(view.project, offer.number, undefined, row.commit));
        actions.append(pr);
    }
    actions.append(files);
    item.append(actions);
    return item;
}
async function readPage(strip, project, part) {
    strip.failed = false;
    const cursor = strip.page?.cursor;
    try {
        const page = await invoke("map_history", cursor == null ? { project, part } : { project, part, cursor });
        if (strip.page && !sameVersion(strip.version, page.history)) {
            delete strip.page;
            return;
        }
        strip.version = page.history;
        strip.page = strip.page ? { ...page, entries: strip.page.entries.concat(page.entries) } : page;
    }
    catch (e) {
        if (strip.page && messageOf(e) === "history cursor expired") {
            delete strip.page;
            return;
        }
        failure("map_history")(e);
        strip.failed = true;
    }
    finally {
        strip.pending = null;
    }
}
function stripEnd({ failed, page }, read) {
    const end = text("li", "", "hist-end");
    if (failed)
        end.append(statusLine("error", "The history could not be read.", read));
    else if (!page)
        end.append(statusLine("loading", "Reading the history…"));
    else {
        if (!page.entries.length)
            end.append(statusLine("empty", "No commits for this part on this page"));
        if (page.cursor !== null) {
            const limit = page.stop === "limit";
            if (limit && page.reached !== null)
                end.append(text("span", `Looked back to ${month.format(page.reached * 1000)}`, "hist-placement"));
            const more = pressable(text("button", limit ? "Look further" : "Show older", "quiet hist-more"), null, read);
            end.append(hint(more, "Read older commits for this part"));
        }
    }
    return end;
}
export function drawStrip(view, part, slot, scrollTop = 0) {
    const key = JSON.stringify([view.project, part]);
    const version = view.state.history;
    const found = known.get(key);
    const strip = found && sameVersion(found.version, version) ? found : { version, pending: null };
    known.set(key, strip);
    const unread = view.state.unread && new Set(own(view.state.unread, part)?.commits.map((c) => c.commit));
    const list = text("ol", "", "hist");
    list.setAttribute("role", "list");
    slot.replaceChildren(list);
    let placed = view.state.personal;
    if (placed)
        list.append(text("li", "Placed by today's parts", "hist-placement"));
    let count = 0;
    let footer;
    function paint() {
        const active = footer?.contains(document.activeElement);
        const top = count ? list.scrollTop : scrollTop;
        footer?.remove();
        const page = strip.page;
        let first = null;
        for (const row of stripOf(page?.entries.slice(count) ?? [], view.scrub?.commit ?? null, unread)) {
            if (!placed && row.placement === "today") {
                list.append(text("li", "Placed by today's parts", "hist-placement hist-divider"));
                placed = true;
            }
            const item = commitRow(view, row);
            first ??= item.querySelector(".hist-commit");
            list.append(item);
            count++;
        }
        footer = stripEnd(strip, read);
        if (footer.childElementCount)
            list.append(footer);
        list.scrollTop = top;
        if (active)
            (first ?? footer.querySelector("button") ?? list.lastElementChild?.querySelector("button"))?.focus({ preventScroll: true });
    }
    function read() {
        if (strip.pending !== null)
            return;
        strip.pending = readPage(strip, view.project, part);
        follow(strip.pending);
    }
    function follow(pending) {
        void pending.then(() => {
            if (!list.isConnected || known.get(key) !== strip)
                return;
            if (!strip.page && !strip.failed)
                return drawStrip(view, part, slot);
            paint();
        });
    }
    paint();
    if (strip.pending !== null)
        follow(strip.pending);
    else if (!strip.page && !strip.failed)
        read();
}
const bannerScrubs = new WeakMap();
export function showBanner(banner, scrub) {
    const status = banner.querySelector(".banner-text");
    const actions = banner.querySelector(".banner-actions");
    if (!status || !actions || (bannerScrubs.get(banner) ?? null) === scrub)
        return;
    if (!scrub) {
        bannerScrubs.delete(banner);
        status.textContent = "";
        actions.replaceChildren();
        unhint(banner);
        return;
    }
    bannerScrubs.set(banner, scrub);
    const words = scrubBanner(scrub);
    const back = pressable(text("button", words.back, "btn quiet banner-back"), null);
    hint(back, "Show the map as it is now");
    back.addEventListener("click", () => scrubTo(null).catch(failure("map_at")));
    const offer = prOffer(scrub);
    const project = shownProject();
    actions.replaceChildren(" · ");
    if (offer) {
        const pr = pressable(text("button", offer.label, "btn quiet"), null);
        pr.setAttribute("aria-label", offer.title);
        hint(pr, offer.title);
        pr.addEventListener("click", () => {
            if (project !== null)
                deps.openPrPanel(project, offer.number, undefined, scrub.commit);
        });
        actions.append(pr, " · ");
    }
    actions.append(back);
    hint(banner, scrub.label);
    status.textContent = words.text;
}
registerLayer("scrubbed", { open: () => currentScrub() !== null, close: () => void scrubTo(null) });
export function startMapHistory(given) {
    deps = given;
    onWeekPr((project, number, landed) => given.openPrPanel(project, number, undefined, landed));
    onDraw((view) => showBanner(view.slots.banner, view.scrub));
    onUnread((banner, scrub) => showBanner(banner, scrub));
}
