import { element, hint, place, pressable, text, unhint } from "./dom.js";
import { inAgentColours, logoKey, logoMark } from "./logos.js";
import { lastChange, lastChangers, pixelsOn, SEAT_GAP, seated, seatRoom } from "./map-live.js";
import { clearTrips, isLaidOut, keepTrips, travel, underWay } from "./map-trips.js";
import { lookWords } from "./words.js";
let deps;
export const startCrew = (given) => {
    deps = given;
    document.addEventListener("focusin", (event) => {
        if (event.target !== focused?.node)
            focused = null;
    });
    document.addEventListener("pointerdown", () => (focused = null), true);
    document.addEventListener("pointerover", (event) => {
        if (entered && !entered.contains(event.target))
            leaves();
    });
    document.addEventListener("visibilitychange", () => {
        if (!document.hidden)
            return;
        settle();
        settled = false;
    });
    motionOff().addEventListener?.("change", settle);
};
let entered = null;
const leaves = () => {
    entered = null;
    deps.find(null);
};
const SIZE = { share: 0.232, least: 24, most: 33 };
const ZONE_BUTTON = 36;
const PIXEL_STEP = 10;
const PIXEL_ENDS = 20;
const avatars = new Map();
const plates = new Map();
let stood = new Map();
const shownChange = new Map();
let changers = new Map();
const going = new Map();
let drawn = null;
let laidOut = "";
let widths = new Map();
let focused = null;
const platesOf = (surface) => [...surface.canvas.querySelectorAll(".plate[data-id]")];
const idOf = (plate) => plate.dataset.id ?? "";
export const countOn = (plate) => plates.get(plate)?.count ?? null;
const wrote = new WeakMap();
function differs(node, name, value) {
    const known = wrote.get(node) ?? new Map();
    wrote.set(node, known);
    if (known.get(name) === value)
        return false;
    known.set(name, value);
    return true;
}
const prop = (node, name, value) => differs(node, name, value) && node.style.setProperty(name, value);
const attribute = (node, name, value) => differs(node, name, value) && node.setAttribute(name, value);
const flag = (node, name, on) => {
    const changes = node.classList.contains(name) !== on;
    if (changes)
        node.classList.toggle(name, on);
    return changes;
};
const colour = (node, session) => {
    const key = logoKey(session);
    if (differs(node, "colours", key))
        inAgentColours(node, key);
};
const TIMES = { avatar: [240, 220], light: [460, 760], reduced: 333, slide: 420, after: 160 };
const SLIDE = "cubic-bezier(.5, 0, .2, 1)";
const CHANGE = {
    part: [{}, { opacity: 0.6, offset: 0.2 }, { opacity: 0 }],
    agent: [{}, { opacity: 1, offset: 0.25 }, { opacity: 0 }],
    pixel: [{ opacity: 0, transform: "scale(2.3)" }, { opacity: 1, transform: "scale(1.8)", offset: 0.14 }, { opacity: 0, transform: "none" }],
    ms: 900,
};
let moving = false;
let settled = false;
const animates = (node) => moving && !document.hidden && node.isConnected && typeof node.animate === "function";
const motionOff = () => matchMedia("(prefers-reduced-motion: reduce)");
const reduced = () => motionOff().matches;
function comes(node, [ms] = TIMES.avatar, after = 0) {
    if (!animates(node))
        return;
    const half = TIMES.reduced / 2;
    node.animate([{ opacity: 0 }, {}], { ...(reduced() ? { duration: half, delay: half } : { duration: ms, delay: after }), easing: "ease-out", fill: "backwards" });
}
function goes(node, [, ms] = TIMES.avatar) {
    if (!animates(node))
        return node.remove();
    node.inert = true;
    node.classList.add("leaving");
    const fade = node.animate([{}, { opacity: 0 }], { duration: reduced() ? TIMES.reduced / 2 : ms, easing: "ease-out", fill: "forwards" });
    void fade.finished.finally(() => node.remove());
}
function arrange(slot, nodes) {
    const wanted = new Set(nodes);
    const from = (at) => {
        let next = at;
        while (next && !wanted.has(next))
            next = next.nextElementSibling;
        return next;
    };
    let at = from(slot.firstElementChild);
    for (const node of nodes) {
        if (node === at)
            at = from(at.nextElementSibling);
        else
            place(slot, node, at);
    }
}
const whoIs = (one) => `${deps.name(one.session)}${one.subagent ? `, subagent ${one.subagent.name}` : ""}`;
const faceOf = (one) => {
    const face = text("span", "", "avatar-face");
    face.append(logoMark(logoKey(one.session)));
    return face;
};
function dress(node, one) {
    attribute(node, "data-look", one.look);
    attribute(node, "data-agent", one.key);
    colour(node, one.session);
    flag(node, "sub", one.subagent !== null);
}
function avatarOf(one, plate) {
    const node = pressable(text("button", "", "avatar"), null, (event) => {
        event.stopPropagation();
        deps.open(avatar.one);
    });
    const avatar = { node, one, plate, seat: -1 };
    node.dataset.onPlate = "";
    node.append(faceOf(one));
    node.addEventListener("pointerenter", () => {
        entered = node;
        deps.find(avatar.one.session.id, node);
    });
    node.addEventListener("pointerleave", leaves);
    node.addEventListener("focus", () => {
        focused = { node, plate: avatar.plate };
        if (node.matches(":focus-visible"))
            deps.find(avatar.one.session.id, node);
    });
    node.addEventListener("blur", () => queueMicrotask(() => {
        if (document.activeElement === node)
            return;
        if (node.isConnected && focused?.node === node)
            focused = null;
        if (drawn?.crew.at === node)
            deps.find(null);
    }));
    avatars.set(one.key, avatar);
    return avatar;
}
function seat(one, plate, at, found) {
    const known = avatars.get(one.key);
    const moved = known !== undefined && known.plate !== plate && known.one.part !== one.part;
    if (known && moved && animates(known.node)) {
        const picture = known.node.cloneNode(true);
        picture.removeAttribute("data-on-plate");
        known.node.after(picture);
        leavesFrom(one.key, picture);
    }
    const avatar = known ?? avatarOf(one, plate);
    const from = known && known.plate === plate ? avatar.seat : at;
    const trip = going.get(one.key);
    const sits = trip?.trip ? trip.seat : at;
    Object.assign(avatar, { one, plate, seat: sits });
    const { node } = avatar;
    if (focused?.node === node)
        focused.plate = plate;
    dress(node, one);
    attribute(node, "aria-label", `${whoIs(one)}: ${lookWords[one.look].toLowerCase()}`);
    prop(node, "--seat", String(sits));
    flag(node, "travels", trip !== undefined);
    flag(node, "found", one.session.id === found);
    return { avatar, came: known === undefined || moved, from };
}
function leavesFrom(key, picture) {
    const trip = going.get(key);
    if (!trip || trip.trip)
        return goes(picture);
    picture.inert = true;
    picture.classList.add("leaving");
    trip.leaves = picture;
}
const asking = (looks) => looks.filter((one) => one.look === "needs-you").length;
function count(on, plate, waiting, given) {
    if (!waiting.length) {
        if (on.count)
            goes(unhint(on.count));
        return null;
    }
    const node = on.count ?? pressable(text("button", "", "crew-count"), null, (event) => {
        event.stopPropagation();
        deps.list(plate, node, event);
    });
    if (!on.count) {
        node.dataset.onPlate = "";
        node.dataset.key = `crew-count ${plate}`;
        node.setAttribute("aria-expanded", "false");
        node.addEventListener("focus", () => (focused = { node, plate }));
    }
    const [more, asks] = [waiting.length, asking(waiting)];
    if (differs(node, "text", `+${more}`))
        node.textContent = `+${more}`;
    attribute(node, "aria-label", `${more} more ${more === 1 ? "agent" : "agents"} ${given.zone ? "in this zone" : "on this part"}${asks ? `, ${asks} ${asks === 1 ? "needs" : "need"} you` : ""}`);
    const words = [...waiting.map((one) => `${whoIs(one)} · ${lookWords[one.look]}`), "Show everybody here"].join("\n");
    if (differs(node, "hint", words))
        hint(node, words);
    prop(node, "--seat", String(on.seats.seats.length));
    flag(node, "needs-you", asks > 0);
    flag(node, "found", waiting.some((one) => one.session.id === given.found));
    return node;
}
function lights(on, here, parts, found) {
    const seatOf = (one) => (on.seats.seats.includes(one.key) ? on.seats.seats.indexOf(one.key) : on.seats.seats.length);
    const lit = new Map();
    for (const one of here) {
        if (one.look === "finished" || one.look === "reading" || !one.files.some((file) => parts.includes(file.part)))
            continue;
        const key = logoKey(one.session);
        lit.set(key, [...(lit.get(key) ?? []), one]);
    }
    for (const [key, node] of on.lights) {
        if (lit.has(key))
            continue;
        goes(node, TIMES.light);
        on.lights.delete(key);
    }
    return [...lit].map(([key, by]) => {
        const node = on.lights.get(key) ?? text("span", "", "crew-light");
        on.lights.set(key, node);
        if (by[0])
            colour(node, by[0].session);
        prop(node, "--seat", String(Math.min(...by.map(seatOf))));
        prop(node, "--span", `${Math.round(150 / lit.size ** 0.6)}%`);
        prop(node, "--lit", `${Math.round(46 / lit.size ** 0.6)}%`);
        flag(node, "shared", lit.size > 1);
        flag(node, "found", by.some((one) => one.session.id === found));
        return node;
    });
}
function pixels(on, parts, width, { agents, found, quiet }) {
    const all = quiet ? [] : pixelsOn(agents, parts, [...on.pixels.keys()], changers);
    if (!all.length) {
        if (on.row)
            goes(on.row, TIMES.light);
        on.row = null;
        on.pixels.clear();
        return [];
    }
    const most = Math.max(3, Math.floor((width - PIXEL_ENDS) / PIXEL_STEP));
    const fits = all.length > most ? most - 2 : all.length;
    const row = on.row ?? text("span", "", "crew-pixels");
    on.row = row;
    attribute(row, "aria-hidden", "true");
    const kept = new Map();
    for (const { path, agent, done } of all) {
        const node = on.pixels.get(path) ?? text("i", "", "crew-pixel");
        colour(node, agent.session);
        flag(node, "done", done);
        flag(node, "found", agent.session.id === found);
        kept.set(path, node);
    }
    for (const [path, node] of on.pixels)
        if (!kept.has(path))
            node.remove();
    on.pixels = kept;
    const nodes = [...kept.values()];
    for (const node of nodes.slice(fits))
        node.remove();
    arrange(row, nodes.slice(0, fits));
    const more = all.length > fits ? `+${all.length - fits}` : "";
    if (more)
        attribute(row, "data-more", more);
    else if (differs(row, "data-more", ""))
        row.removeAttribute("data-more");
    return [row];
}
function drawPlate(plate, crew, on, width) {
    const slot = plate.querySelector(".plate-chips");
    if (!slot)
        return;
    const [id, zone] = [idOf(plate), plate.classList.contains("zone")];
    const parts = crew.parts(id);
    const here = crew.agents.filter((one) => parts.includes(one.part));
    const arrived = here.filter((one) => !going.has(one.key));
    const known = new Map(here.map((one) => [one.key, one]));
    const sit = (keys) => keys.flatMap((key) => known.get(key) ?? []);
    const left = [...slot.querySelectorAll(".avatar")].some((node) => node.matches(".leaving") || !on.seats.seats.includes(node.dataset.agent ?? ""));
    const after = left ? TIMES.after : 0;
    const row = sit(on.seats.seats).map((one, at) => seat(one, id, at, crew.found));
    const [lightsWere, countWas] = [new Set(on.lights.values()), on.count];
    const lit = lights(on, crew.quiet ? [] : arrived, parts, crew.found);
    on.count = count(on, id, sit(on.seats.waiting).filter((one) => !going.has(one.key)), { found: crew.found, zone });
    arrange(slot, [...lit, ...(on.count ? [on.count] : []), ...row.map(({ avatar }) => avatar.node).reverse(), ...pixels(on, parts, width, crew)]);
    flag(slot, "asks", !crew.quiet && asking(arrived) > 0);
    for (const node of lit)
        if (!lightsWere.has(node))
            comes(node, TIMES.light);
    if (on.count && on.count !== countWas)
        comes(on.count, TIMES.avatar, after);
    for (const { avatar, came, from } of row) {
        const trip = going.get(avatar.one.key);
        const unseen = flag(avatar.node, "unseen", !!trip?.trip && trip.arrives !== avatar.node);
        if (trip)
            continue;
        if (came || unseen || (from !== avatar.seat && reduced()))
            comes(avatar.node, TIMES.avatar, after);
        else if (from !== avatar.seat && animates(avatar.node)) {
            const step = sizeNow + SEAT_GAP;
            avatar.node.animate([{ transform: `translateX(${(avatar.seat - from) * step}px)` }, { transform: "none" }], { duration: TIMES.slide, delay: after, easing: SLIDE, fill: "backwards" });
        }
    }
}
function brighten(plate, one, path) {
    const slot = plate.querySelector(".plate-chips");
    if (!slot || drawn?.crew.quiet || !animates(slot) || reduced())
        return;
    colour(slot, one.session);
    prop(slot, "--seat", String(placeOn(plate, one.key).seat));
    const timing = { duration: CHANGE.ms, easing: "ease-out" };
    slot.animate(CHANGE.part, { ...timing, pseudoElement: "::before" });
    avatars.get(one.key)?.node.animate(CHANGE.agent, { ...timing, pseudoElement: "::before" });
    plates.get(idOf(plate))?.pixels.get(path)?.animate(CHANGE.pixel, { ...timing, pseudoElement: "::after" });
}
let sizeNow = SIZE.least;
function fit(surface, all) {
    const scale = Number(surface.canvas.style.getPropertyValue("--cam-scale")) || 1;
    widths = new Map(all.map((plate) => [plate, widths.get(plate) ?? plate.offsetWidth]));
    const median = [...widths.values()].sort((a, b) => a - b)[Math.floor(all.length / 2)] ?? 0;
    sizeNow = Math.min(SIZE.most, Math.max(SIZE.least, Math.round(median * scale * SIZE.share)));
    prop(surface.canvas, "--avatar", `${sizeNow}px`);
    prop(surface.canvas, "--seat-step", `${sizeNow + SEAT_GAP}px`);
    return scale;
}
const layout = (all) => all.map((plate) => [idOf(plate), plate.offsetLeft, plate.offsetTop, plate.offsetWidth, plate.offsetHeight].join()).join(";");
function endTrips() {
    const any = underWay();
    for (const { trip } of going.values())
        trip?.stop();
    going.clear();
    clearTrips();
    return any;
}
function settle() {
    if (drawn && endTrips())
        drawCrew(drawn.surface, drawn.crew, true);
}
function departing(surface, crew, plateOf) {
    if (crew.quiet || !animates(surface.canvas) || reduced())
        return [];
    const leave = crew.agents.filter((one) => {
        const [from, goal] = [stood.get(one.key), plateOf.get(one.part)];
        const left = from && plateOf.get(from.part);
        return !going.has(one.key) && goal && left && idOf(left) === from.plate && from.part !== one.part && goal !== left;
    });
    if (!leave.length || !isLaidOut(surface))
        return [];
    for (const one of leave)
        going.set(one.key, { part: one.part, seat: 0, trip: null, leaves: null, arrives: null });
    return leave;
}
function arriving(one) {
    const to = going.get(one.key);
    if (!to)
        return one;
    const had = stood.get(one.key)?.files;
    return { ...one, part: to.part, files: one.files.filter(({ path, part }) => had?.has(path) || (part !== to.part && part !== one.part)) };
}
function placeOn(plate, key) {
    const seats = plates.get(idOf(plate))?.seats.seats ?? [];
    return { id: idOf(plate), seat: seats.includes(key) ? seats.indexOf(key) : seats.length };
}
function send(surface, crew, one, plateOf) {
    const [to, from, goal] = [going.get(one.key), stood.get(one.key), plateOf.get(one.part)];
    const left = from && plateOf.get(from.part);
    if (!to || !left || !goal)
        return;
    const picture = text("span", "", "btn avatar");
    picture.append(faceOf(one));
    dress(picture, one);
    const { id, seat } = placeOn(goal, one.key);
    to.seat = seat;
    to.arrives = avatars.get(one.key)?.node ?? null;
    to.trip = travel({
        surface, picture, leaves: to.leaves, arrives: to.arrives, faint: one.look === "reading",
        from: { plate: left, parts: crew.parts(from.plate), seat: from.seat },
        to: { plate: goal, parts: crew.parts(id), seat },
        land() {
            if (going.get(one.key) !== to)
                return;
            going.delete(one.key);
            if (drawn)
                drawCrew(drawn.surface, drawn.crew);
        },
    });
    colour(to.trip.box, one.session);
    attribute(to.trip.box, "data-agent", one.key);
}
function remember(crew, plateOf) {
    const next = new Map();
    for (const one of crew.agents) {
        const plate = plateOf.get(one.part);
        if (!plate)
            continue;
        const { id, seat } = placeOn(plate, one.key);
        const change = lastChange(one);
        const at = change && !going.has(one.key) ? one.files.find((file) => file.path === change.path) : undefined;
        if (change && at && change.id !== shownChange.get(one.key)) {
            shownChange.set(one.key, change.id);
            if (plateOf.get(at.part) === plate)
                brighten(plate, one, at.path);
        }
        next.set(one.key, { plate: id, part: one.part, seat, files: new Set(one.files.map((file) => file.path)) });
    }
    stood = next;
}
function unseat(at) {
    const sits = new Set([...plates.values()].flatMap((on) => on.seats.seats));
    for (const [key, { node }] of avatars) {
        if (sits.has(key))
            continue;
        avatars.delete(key);
        leavesFrom(key, node);
        const waits = [...plates].find(([, on]) => on.seats.waiting.includes(key));
        if (focused?.node === node && waits)
            focused.plate = waits[0];
        if (node === at)
            queueMicrotask(() => deps.find(null));
    }
}
export function drawCrew(surface, crew, still = false) {
    const before = drawn?.surface;
    const same = !!surface && before?.kind === surface.kind && before.project === surface.project && before.now === surface.now;
    const all = surface ? platesOf(surface) : [];
    const cut = underWay() && (!same || crew.quiet || layout(all) !== laidOut) && endTrips();
    moving = same && settled && !still && !cut;
    settled = !document.hidden && ((same && settled) || crew.placed);
    if (before?.project !== surface?.project) {
        focused = null;
        shownChange.clear();
        for (const id of [...plates.keys()])
            dropPlate(id);
    }
    drawn = surface ? { surface, crew } : null;
    if (surface)
        drawOn(surface, crew, all);
    else {
        for (const id of [...plates.keys()])
            dropPlate(id);
        unseat(crew.at);
        stood.clear();
    }
    keepFocus();
    tag(crew);
}
function drawOn(surface, given, all) {
    const scale = fit(surface, all);
    const shown = new Set(all.map(idOf));
    for (const id of [...plates.keys()])
        if (!shown.has(id))
            dropPlate(id);
    const plateOf = new Map(all.flatMap((plate) => given.parts(idOf(plate)).map((part) => [part, plate])));
    for (const [key, { trip }] of going) {
        if (given.agents.some((one) => one.key === key))
            continue;
        going.delete(key);
        if (trip)
            goes(trip.box);
    }
    if (underWay())
        keepTrips(surface);
    const leave = departing(surface, given, plateOf);
    const crew = { ...given, agents: given.agents.map(arriving) };
    changers = lastChangers(crew.agents, changers);
    const wide = (plate) => (widths.get(plate) ?? 0) * scale;
    for (const plate of all) {
        const id = idOf(plate);
        const on = plates.get(id) ?? { seats: { seats: [], waiting: [] }, lights: new Map(), pixels: new Map(), row: null, count: null };
        plates.set(id, on);
        const parts = crew.parts(id);
        const here = crew.agents.filter((one) => parts.includes(one.part));
        const room = seatRoom(wide(plate) - (plate.classList.contains("zone") ? ZONE_BUTTON * scale : 0), sizeNow);
        on.seats = seated(on.seats, here, room);
    }
    unseat(crew.at);
    for (const plate of all) {
        const on = plates.get(idOf(plate));
        if (on)
            drawPlate(plate, crew, on, wide(plate));
    }
    for (const one of leave)
        send(surface, crew, one, plateOf);
    if (leave.length)
        laidOut = layout(all);
    remember(crew, plateOf);
    for (const [key, { trip }] of going)
        if (trip)
            flag(trip.box, "found", crew.agents.some((one) => one.key === key && one.session.id === crew.found));
    flag(surface.canvas, "finding", crew.found !== null && crew.agents.some((one) => one.session.id === crew.found));
}
function dropPlate(id) {
    const on = plates.get(id);
    plates.delete(id);
    for (const node of [...(on?.lights.values() ?? []), on?.row, on?.count])
        node?.remove();
}
export function fitCrew(change) {
    if (!drawn)
        return;
    if (change === "moved")
        widths.clear();
    drawCrew(drawn.surface, drawn.crew, endTrips());
}
function keepFocus() {
    if (!focused)
        return;
    const { node, plate } = focused;
    const active = document.activeElement;
    const here = node.isConnected && !node.inert;
    if (here ? active === node : false)
        return;
    if (active && active !== document.body && active !== node)
        return;
    const to = here ? node : (countOn(plate) ?? platesOnMap(plate)?.querySelector(".plate-open"));
    to?.focus({ preventScroll: true });
}
const platesOnMap = (id) => (drawn ? platesOf(drawn.surface).find((plate) => idOf(plate) === id) : undefined);
let tagged = null;
function tag({ found, at }) {
    const box = element("map-crew-tag");
    const all = found === null ? [] : [...avatars.values()].filter(({ one }) => one.session.id === found && !going.has(one.key));
    const on = all.find(({ node }) => node === at) ?? all.find(({ one }) => !one.subagent) ?? all[0];
    if (tagged !== (on?.node ?? null)) {
        if (tagged)
            flag(tagged, "tagged", false);
        if (on)
            flag(on.node, "tagged", true);
        tagged = on?.node ?? null;
    }
    if (!on) {
        if (box.matches(":popover-open"))
            box.hidePopover();
        return;
    }
    const words = [whoIs(on.one), lookWords[on.one.look]];
    if (differs(box, "text", words.join("\n")))
        box.replaceChildren(text("b", words[0] ?? ""), text("span", words[1] ?? ""));
    attribute(box, "data-look", on.one.look);
    if (!box.matches(":popover-open"))
        box.showPopover();
}
