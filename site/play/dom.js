import { element, pressable, text } from "./elements.js";
import { showError } from "./notice.js";
export { element, pressable, text } from "./elements.js";
const seam = () => window.__TAURI__;
export const invoke = (command, ...args) => seam().core.invoke(command, args[0]);
export const listen = (event, handler) => seam().event.listen(event, (e) => handler(e.payload));
export const watchConnection = (handler) => seam().event.connection(handler);
export const stopEvents = () => seam().event.stop();
export function newest() {
    let latest = 0;
    return (request) => {
        const mine = ++latest;
        return request.then((value) => (mine === latest ? value : undefined));
    };
}
export const messageOf = (e) => (e instanceof Error ? e.message : String(e));
const kept = (line) => (line.replace(/\s*\n\s*/g, " ").split('"')[0] ?? "").replace(/[: ]+$/, "");
export function logLine(level, line, notice = true) {
    if (level === "error" && notice) {
        showError(line);
    }
    try {
        seam().log[level](kept(line)).catch(() => { });
    }
    catch { }
}
export const failure = (command, level = "warn") => (e) => logLine(level, `${command}: ${messageOf(e)}`);
export function logUncaught(target) {
    target.addEventListener("error", (event) => logLine("error", `uncaught: ${event.message}`));
    target.addEventListener("unhandledrejection", (event) => logLine("error", `unhandled rejection: ${messageOf(event.reason)}`));
}
export function confirmed(ask) {
    const dialog = element("confirm-dialog", HTMLDialogElement);
    element("confirm-heading").textContent = ask.heading;
    element("confirm-lost").textContent = ask.lost;
    element("confirm-yes").textContent = ask.verb;
    const form = dialog.querySelector("form");
    if (!form)
        throw new Error("#confirm-dialog has no form");
    return new Promise((resolve) => {
        form.onsubmit = (event) => resolve(event.submitter?.value === "confirm");
        dialog.oncancel = () => resolve(false);
        dialog.onclose = () => {
            if (!dialog.open)
                resolve(false);
        };
        dialog.showModal();
    });
}
export const pageStore = (key) => ({
    get() {
        try {
            return localStorage.getItem(key);
        }
        catch {
            return null;
        }
    },
    set(value) {
        try {
            localStorage.setItem(key, value);
        }
        catch { }
    },
    remove() {
        try {
            localStorage.removeItem(key);
        }
        catch { }
    },
});
export function storedDisclosure(key) {
    const store = pageStore(key);
    let remembered;
    return {
        get: () => remembered ?? (store.get() === "true"),
        set(open) {
            remembered = open;
            store.set(String(open));
        },
    };
}
export function keepOnly(cache, keep) {
    for (const key of [...cache.keys()])
        if (!keep(key))
            cache.delete(key);
}
export function svg(tag, attrs = {}) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [key, value] of Object.entries(attrs))
        node.setAttribute(key, value);
    return node;
}
export function glyphOnly(glyph, className = "") {
    const node = text("span", glyph, className);
    node.setAttribute("aria-hidden", "true");
    return node;
}
export const unseenWords = (words) => text("span", words, "visually-hidden");
export function onEnter(field, run, lines = false) {
    field.addEventListener("keydown", (event) => {
        if (event.key !== "Enter" || (lines && event.shiftKey))
            return;
        event.preventDefault();
        if (!event.isComposing && event.keyCode !== 229)
            run();
    });
}
export function promptBox(prompt, rows = 4) {
    const area = document.createElement("textarea");
    area.className = "ratify-prompt";
    area.value = prompt;
    area.readOnly = true;
    area.rows = rows;
    area.name = "prompt";
    area.autocomplete = "off";
    area.spellcheck = false;
    area.setAttribute("aria-label", "The prompt, to copy by hand");
    return area;
}
export function scrollingPre(words, className, name) {
    const pre = text("pre", words, className);
    pre.setAttribute("tabindex", "0");
    pre.setAttribute("aria-label", name);
    return pre;
}
export function statusRegion() {
    const live = text("p", "", "visually-hidden");
    live.setAttribute("role", "status");
    return live;
}
const regions = new WeakMap();
export function drawWithStatus(box, nodes, words) {
    const live = regions.get(box) ?? statusRegion();
    regions.set(box, live);
    const fresh = ![...box.childNodes].includes(live);
    for (const child of [...box.childNodes])
        if (child !== live)
            box.removeChild(child);
    if (fresh) {
        live.textContent = "";
        box.appendChild(live);
    }
    for (const node of nodes)
        box.insertBefore(node, live);
    live.dataset.words = words;
    const say = () => {
        if (live.textContent !== live.dataset.words)
            live.textContent = live.dataset.words ?? "";
    };
    if (fresh && words)
        setTimeout(say, 100);
    else
        say();
}
let actionRegion = null;
let actionTimer;
export function sayAction(words) {
    if (!actionRegion) {
        actionRegion = statusRegion();
        document.body.append(actionRegion);
    }
    const live = actionRegion;
    live.textContent = "";
    clearTimeout(actionTimer);
    actionTimer = setTimeout(() => (live.textContent = words), 100);
}
export function cut(node, words) {
    if (!/(^| )cut( |$)/.test(node.className))
        node.className = `${node.className} cut`.trim();
    if (words === "" || (words === undefined && !node.hasChildNodes())) {
        node.replaceChildren();
        return node;
    }
    const inner = document.createElement("span");
    if (words === undefined)
        inner.append(...node.childNodes);
    else
        inner.textContent = words;
    node.replaceChildren(inner);
    return node;
}
export function keyed(node, key) {
    node.setAttribute("data-key", key);
    return node;
}
const hints = new Map();
const owners = new Map();
let loose = 0;
let pruneQueued = false;
const hintId = (key) => `hint-${key.replace(/[^\w-]/g, (c) => `_${c.charCodeAt(0).toString(16)}`)}`;
const squeezed = (words) => (words ?? "").replace(/\s+/g, " ").trim();
const named = (trigger) => trigger.getAttribute("interestfor") ?? trigger.getAttribute("data-hint");
function pruneHints() {
    pruneQueued = false;
    if (!document.querySelectorAll)
        return;
    const triggers = [...document.querySelectorAll("[interestfor], [data-hint]")];
    const wired = new Set(triggers.map(named));
    let showing = false;
    for (const [id, node] of hints) {
        const open = node.matches(":popover-open");
        const opener = open && node === openHint ? openTrigger : null;
        if (opener ? triggers.includes(opener) : wired.has(id)) {
            showing ||= open;
            continue;
        }
        if (open) {
            node.hidePopover();
            showing = true;
            continue;
        }
        const owner = owners.get(id)?.deref();
        if (owner && named(owner) === id)
            continue;
        node.remove();
        owners.delete(id);
        hints.delete(id);
    }
    if (showing)
        queuePrune();
}
function queuePrune() {
    if (pruneQueued)
        return;
    pruneQueued = true;
    setTimeout(pruneHints, 300);
}
const listened = new Set(["SUMMARY", "INPUT", "SELECT", "TEXTAREA"]);
const interested = new Set(["BUTTON", "A", "AREA"]);
const interests = new WeakMap();
const HINT_END_DELAY = 150;
let openTrigger = null;
let openHint = null;
let anchorBox = null;
function anchorOver(shape) {
    if (!anchorBox) {
        anchorBox = document.createElement("div");
        anchorBox.className = "hint-anchor";
        element("hints").append(anchorBox);
    }
    const at = shape.getBoundingClientRect();
    Object.assign(anchorBox.style, { left: `${at.left}px`, top: `${at.top}px`, width: `${at.width}px`, height: `${at.height}px` });
    return anchorBox;
}
const isSvg = (node) => "namespaceURI" in node && node.namespaceURI === "http://www.w3.org/2000/svg";
function startDelay() {
    const read = typeof getComputedStyle === "function" ? Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--hint-delay")) : Number.NaN;
    return Number.isFinite(read) ? read * 1000 : 500;
}
const hintNamed = (trigger) => hints.get(trigger.getAttribute("data-hint") ?? "") ?? null;
function showFor(trigger, interest) {
    const node = hintNamed(trigger);
    if (!node || !(interest.pointer || interest.focus) || node.matches(":popover-open"))
        return;
    node.showPopover({ source: isSvg(trigger) ? anchorOver(trigger) : trigger });
    openTrigger = trigger;
    openHint = node;
    queuePrune();
}
function hideFor(trigger, interest) {
    if (interest.pointer || interest.focus || openTrigger !== trigger)
        return;
    if (openHint?.matches(":popover-open"))
        openHint.hidePopover();
    openTrigger = openHint = null;
}
function interestIn(trigger, interest) {
    clearTimeout(interest.timer);
    const own = hintNamed(trigger);
    const beside = [...hints.values()].some((node) => node !== own && node.matches(":popover-open"));
    interest.timer = setTimeout(() => showFor(trigger, interest), beside ? 0 : startDelay());
}
function loseInterest(trigger, interest) {
    clearTimeout(interest.timer);
    interest.timer = setTimeout(() => hideFor(trigger, interest), HINT_END_DELAY);
}
function listenOnHint(node) {
    const opener = () => (openHint === node && openTrigger ? openTrigger : null);
    node.addEventListener("pointerenter", () => {
        const trigger = opener();
        const interest = trigger && interests.get(trigger);
        if (!interest)
            return;
        interest.pointer = true;
        clearTimeout(interest.timer);
    });
    node.addEventListener("pointerleave", () => {
        const trigger = opener();
        const interest = trigger && interests.get(trigger);
        if (!interest)
            return;
        interest.pointer = false;
        loseInterest(trigger, interest);
    });
    node.addEventListener("toggle", (event) => {
        if (event.newState === "open")
            queuePrune();
        else if (openHint === node)
            openTrigger = openHint = null;
    });
}
function listenForHint(trigger, keyboard) {
    if (interests.has(trigger))
        return;
    const interest = { pointer: false, focus: false };
    interests.set(trigger, interest);
    trigger.addEventListener("pointerenter", () => {
        interest.pointer = true;
        interestIn(trigger, interest);
    });
    trigger.addEventListener("pointerleave", () => {
        interest.pointer = false;
        loseInterest(trigger, interest);
    });
    if (!keyboard)
        return;
    trigger.addEventListener("focus", () => {
        if (!trigger.matches(":focus-visible"))
            return;
        interest.focus = true;
        interestIn(trigger, interest);
    });
    trigger.addEventListener("blur", () => {
        interest.focus = false;
        loseInterest(trigger, interest);
    });
}
export function hint(trigger, words, place) {
    const id = named(trigger) ?? hintId(trigger.getAttribute("data-key") ?? trigger.getAttribute("id") ?? `n${++loose}`);
    let node = hints.get(id);
    if (!node) {
        node = document.createElement("div");
        node.setAttribute("id", id);
        node.setAttribute("popover", "hint");
        node.className = "hint";
        hints.set(id, node);
        listenOnHint(node);
        element("hints").append(node);
    }
    node.textContent = words;
    const at = place ?? (trigger.classList.contains("plate-open") ? "under" : undefined);
    if (at)
        node.setAttribute("data-place", at);
    else
        node.removeAttribute("data-place");
    owners.set(id, new WeakRef(trigger));
    const adds = squeezed(words) !== squeezed(trigger.getAttribute("aria-label") ?? trigger.textContent);
    if (adds)
        node.setAttribute("role", "tooltip");
    else
        node.removeAttribute("role");
    trigger.removeAttribute("title");
    if (interested.has(trigger.nodeName))
        trigger.setAttribute("interestfor", id);
    else {
        trigger.setAttribute("data-hint", id);
        listenForHint(trigger, listened.has(trigger.nodeName) || trigger.hasAttribute("tabindex"));
    }
    const described = trigger.getAttribute("aria-describedby");
    if (adds && (described === null || described === id))
        trigger.setAttribute("aria-describedby", id);
    else if (!adds && described === id)
        trigger.removeAttribute("aria-describedby");
    queuePrune();
    return trigger;
}
export function unhint(trigger) {
    const id = named(trigger);
    if (id === null)
        return trigger;
    trigger.removeAttribute("interestfor");
    trigger.removeAttribute("data-hint");
    if (trigger.getAttribute("aria-describedby") === id)
        trigger.removeAttribute("aria-describedby");
    queuePrune();
    return trigger;
}
export function mark(node, words, place) {
    node.setAttribute("role", "img");
    node.setAttribute("aria-label", words);
    return hint(node, words, place);
}
export function availability(button, words, why = null) {
    if (why === null)
        button.removeAttribute("aria-disabled");
    else
        button.setAttribute("aria-disabled", "true");
    hint(button, why ?? words);
}
export const isUnavailable = (button) => button.getAttribute("aria-disabled") === "true";
export const hintOf = (trigger) => hints.get(trigger.getAttribute("interestfor") ?? trigger.getAttribute("data-hint") ?? "") ?? null;
export const stepText = (step) => (step ? `${step.tool} ${step.detail ?? ""}` : "No step yet");
export function stamp(words) {
    let hash = 0x811c9dc5;
    for (let i = 0; i < words.length; i++)
        hash = Math.imul(hash ^ words.charCodeAt(i), 0x01000193);
    return (hash >>> 0).toString(36);
}
export function age(from, to = Date.now()) {
    const minutes = Math.floor((to - from) / 60_000);
    return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h`;
}
export function closeButton(words, close, className = "") {
    const button = pressable(text("button", "×", `btn quiet ${className}`.trim()), null, close ?? undefined);
    button.setAttribute("aria-label", "Close");
    return hint(button, `${words} (Esc)`);
}
export function statusLine(kind, words, again = null, tag = "p") {
    const line = text(tag, words, `empty status-${kind}`);
    if (kind !== "error")
        return line;
    line.setAttribute("role", "alert");
    if (again) {
        const retry = pressable(text("button", "Try again", "btn quiet small status-again"), null, () => again());
        line.append(" ", hint(retry, "Read it again"));
    }
    return line;
}
export function patch(parent, next) {
    const focused = (globalThis.document?.activeElement ?? null);
    patchInto(parent, next);
    standing.clear();
    const now = globalThis.document?.activeElement ?? null;
    if (focused && focused !== now && (now === null || now === globalThis.document?.body) && focused.isConnected && parent.contains(focused)) {
        focused.focus({ preventScroll: true });
    }
}
function patchInto(parent, given) {
    const next = given.map((node) => heldBy.get(node) ?? node);
    const old = [...parent.childNodes];
    const byKey = new Map();
    for (const node of old) {
        const k = key(node);
        if (k !== null && !byKey.has(k))
            byKey.set(k, node);
    }
    const claimed = new Set();
    const targets = next.map((node, i) => {
        if (heldNodes.has(node)) {
            if (node.parentNode === parent)
                claimed.add(node);
            return { node, was: null };
        }
        const k = key(node);
        const was = k === null ? old[i] : byKey.get(k);
        if (!was || claimed.has(was) || was.nodeName !== node.nodeName || key(was) !== k)
            return { node, was: null };
        claimed.add(was);
        return { node: was, was };
    });
    for (const node of old)
        if (!claimed.has(node))
            parent.removeChild(node);
    targets.forEach(({ node }, i) => {
        const at = parent.childNodes[i];
        if (at !== node)
            place(parent, node, at ?? null);
    });
    targets.forEach(({ node, was }, i) => {
        if (!was)
            return settle(node);
        const to = next[i];
        if (!to)
            return;
        if (was.nodeType !== 1) {
            if (was.nodeValue !== to.nodeValue)
                was.nodeValue = to.nodeValue;
            return;
        }
        const [from, goal] = [was, to];
        for (const { name, value } of [...goal.attributes])
            if (from.getAttribute(name) !== value)
                from.setAttribute(name, value);
        for (const { name } of [...from.attributes])
            if (!goal.hasAttribute(name))
                from.removeAttribute(name);
        patchInto(from, [...goal.childNodes]);
    });
}
const heldBy = new WeakMap();
const heldNodes = new WeakSet();
const standing = new Set();
export function held(node) {
    heldNodes.add(node);
    if (!node.isConnected)
        return node;
    const stand = node.cloneNode(false);
    heldBy.set(stand, node);
    standing.add(stand);
    return stand;
}
function settle(node) {
    if (node.nodeType !== 1)
        return;
    for (const stand of standing) {
        const real = heldBy.get(stand);
        if (real && stand.parentNode && node.contains(stand)) {
            place(stand.parentNode, real, stand);
            stand.parentNode?.removeChild(stand);
            standing.delete(stand);
        }
    }
}
export function place(parent, node, at) {
    const into = parent;
    if (into.moveBefore && node.isConnected && parent.isConnected)
        into.moveBefore(node, at);
    else
        parent.insertBefore(node, at);
}
const key = (node) => (node.nodeType === 1 ? node.getAttribute("data-key") : null);
export function code(text) {
    const node = document.createElement("code");
    node.dir = "ltr";
    node.textContent = text;
    return node;
}
export function prose(tag, text) {
    const node = document.createElement(tag);
    node.dir = "auto";
    node.append(...text.split("`").map((part, i) => (i % 2 ? code(part) : part)));
    return node;
}
export function revealsOnOpen(fold) {
    fold.addEventListener("toggle", () => {
        if (!fold.open)
            return;
        const moves = matchMedia("(prefers-reduced-motion: no-preference)").matches;
        fold.scrollIntoView({ block: "nearest", behavior: moves ? "smooth" : "auto" });
    });
}
