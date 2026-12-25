let byKeyboard = false;
globalThis.document?.addEventListener?.("keydown", (event) => {
    if (event.isTrusted && event.key !== "Escape")
        byKeyboard = true;
}, true);
globalThis.document?.addEventListener?.("pointerdown", () => {
    byKeyboard = false;
}, true);
const shown = new Map();
function openerOf(node) {
    const ownerId = node.matches(".plate-open, button[data-on-plate]") ? (node.closest(".plate[data-id], .zone-frame[data-id]")?.dataset.id ?? null) : null;
    return { node, ownerId };
}
function stillThere({ node, ownerId }) {
    if (node.isConnected)
        return node;
    if (ownerId === null)
        return null;
    return document.querySelector(`.plate[data-id="${CSS.escape(ownerId)}"] .plate-open, .zone-frame[data-id="${CSS.escape(ownerId)}"] .plate-open`);
}
const closerIn = (box) => box.querySelector('button[aria-label="Close"]');
export function overlayFocus(name, box, subject, into = () => closerIn(box), take) {
    const was = shown.get(name);
    if ((was?.subject ?? null) === subject)
        return;
    const active = document.activeElement ?? null;
    const lost = active === null || active === document.body;
    if (subject === null) {
        shown.delete(name);
        if (take !== false && was?.opener && (lost || box.contains(active)))
            stillThere(was.opener)?.focus({ preventScroll: true });
        return;
    }
    const opener = !lost && !box.contains(active) ? openerOf(active) : (was?.opener ?? null);
    shown.set(name, { subject, opener });
    if (take ?? byKeyboard)
        into()?.focus({ preventScroll: true });
}
export const holdsFocus = (box) => byKeyboard && !!box && document.activeElement !== document.body && box.contains(document.activeElement);
const signOf = (node) => `${node.nodeName}|${node.getAttribute("data-key") ?? node.getAttribute("aria-label") ?? node.textContent ?? ""}|${node.className}`;
export function keepFocusIn(name, box, subject) {
    const active = document.activeElement;
    if (shown.get(name)?.subject !== subject || !active || active === document.body || !box.contains(active))
        return () => { };
    const sign = signOf(active);
    const kind = (within) => [...within.querySelectorAll(active.nodeName.toLowerCase())];
    const alike = (within) => kind(within).filter((node) => signOf(node) === sign);
    const [at, place] = [alike(box).indexOf(active), kind(box).indexOf(active)];
    return () => {
        if (active.isConnected && box.contains(active))
            return;
        (alike(box)[at] ?? kind(box)[place])?.focus({ preventScroll: true });
    };
}
