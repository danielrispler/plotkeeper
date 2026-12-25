import { defaultsFor, MODIFIERS, platform } from "./settings.js";
const names = {
    ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down", Equal: "=", Minus: "-",
    Comma: ",", Period: ".", Slash: "/", Semicolon: ";", Quote: "'", BracketLeft: "[", BracketRight: "]",
    Backslash: "\\", Backquote: "`",
};
export function keystroke({ code, metaKey, ctrlKey, altKey, shiftKey }) {
    const name = /^(?:Key|Digit)(.)$/.exec(code)?.[1]?.toLowerCase() ?? names[code] ?? code.toLowerCase();
    const held = { ctrl: ctrlKey, alt: altKey, shift: shiftKey, cmd: metaKey };
    return [...MODIFIERS.filter((m) => held[m]), name].join("-");
}
export const bound = (keymap, context, key) => keymap.get(context)?.get(keystroke(key));
export const primary = (key, on = platform) => (on === "mac" ? key.metaKey : key.ctrlKey);
const editing = new Set(["a", "c", "v", "x", "z", "y", "left", "right", "up", "down", "home", "end", "backspace", "delete"]);
const edits = (key) => key.ctrlKey && !key.altKey && !key.metaKey && editing.has(keystroke(key).replace(/^ctrl-(shift-)?/, ""));
export function windowBinding(keymap, key, typing, inList = false, answerable = false, on = platform) {
    const held = primary(key, on);
    if (key.repeat && !held && !key.code.startsWith("Arrow"))
        return undefined;
    const action = (inList ? bound(keymap, "List", key) : undefined) ?? bound(keymap, "Workspace", key);
    if (Array.isArray(action) && action[0] === "studio::Answer" && !answerable)
        return undefined;
    if (typing && on !== "mac" && edits(key))
        return undefined;
    return typing && !held && action !== "studio::Dismiss" ? undefined : action;
}
export function run(actions, binding) {
    const [name, arg] = typeof binding === "string" ? [binding] : (binding ?? [""]);
    const action = actions.get(name);
    action?.(arg);
    return action !== undefined;
}
export function stepLine(lines, by) {
    const steps = lines.flatMap((line, at) => (["session-row", "worker", "helper"].some((c) => line.classes.includes(c)) ? [at] : []));
    const here = steps.findIndex((at) => lines[at]?.current);
    return steps[here === -1 ? (by === 1 ? 0 : steps.length - 1) : here + by] ?? null;
}
export function stepSession(sessions, selected, by) {
    if (!sessions.length)
        return null;
    const at = sessions.findIndex((session) => session.id === selected);
    const from = at === -1 ? (by === 1 ? -1 : 0) : at;
    return sessions[(from + by + sessions.length) % sessions.length]?.id ?? null;
}
export function nextNeedsYou(sessions, selected) {
    const at = sessions.findIndex((session) => session.id === selected);
    const order = [...sessions.slice(at + 1), ...sessions.slice(0, at + 1)];
    return (order.find((session) => session.state === "needs_you") ?? order.find((session) => session.unseen))?.id ?? null;
}
export function newestUnseen(sessions) {
    return sessions.filter((session) => session.unseen).reduce((best, s) => (!best || s.last_event_at > best.last_event_at ? s : best), null)?.id ?? null;
}
const symbols = { ctrl: "⌃", alt: "⌥", shift: "⇧", cmd: "⌘", up: "↑", down: "↓", left: "←", right: "→", escape: "Esc", enter: "↩", backspace: "⌫", tab: "⇥", space: "Space" };
const linuxNames = { ctrl: "Ctrl", alt: "Alt", shift: "Shift", cmd: "Super", up: "↑", down: "↓", left: "←", right: "→", escape: "Esc", enter: "Enter", backspace: "Backspace", tab: "Tab", space: "Space" };
export function keyLabel(stroke, on = platform) {
    const [, mods = "", name = stroke] = new RegExp(`^((?:(?:${MODIFIERS.join("|")})-)*)(.+)$`).exec(stroke) ?? [];
    const words = on === "mac" ? symbols : linuxNames;
    return [...MODIFIERS.filter((m) => mods.includes(`${m}-`)), name].map((part) => words[part] ?? part.toUpperCase()).join(on === "mac" ? "" : "+");
}
export const keysOf = (keymap, name, on = platform) => [
    ...new Set([...keymap.values()].flatMap((bindings) => [...bindings].filter(([, binding]) => (typeof binding === "string" ? binding : binding[0]) === name).map(([stroke]) => keyLabel(stroke, on)))),
];
export function titled(keymap, label, name, on = platform) {
    const keys = keysOf(keymap, name, on);
    return keys.length ? `${label} (${keys.join(", ")})` : label;
}
const title = (binding) => {
    const [name, arg] = typeof binding === "string" ? [binding] : binding;
    const words = name.replace(/^.*::/, "").replace(/(?<=[a-z])(?=[A-Z])/g, " ").toLowerCase();
    return [words.charAt(0).toUpperCase() + words.slice(1), arg].filter(Boolean).join(" ");
};
export function paletteEntries(keymap, actions, on = platform) {
    const entries = new Map();
    const add = (binding) => {
        const id = JSON.stringify(binding);
        const name = typeof binding === "string" ? binding : binding[0];
        if (actions.includes(name) && !entries.has(id))
            entries.set(id, { binding, title: title(binding), keys: [] });
        return entries.get(id);
    };
    for (const map of [defaultsFor(on).keymap, keymap])
        for (const bindings of map.values())
            for (const binding of bindings.values())
                add(binding);
    for (const bindings of keymap.values())
        for (const [stroke, binding] of bindings)
            add(binding)?.keys.push(keyLabel(stroke, on));
    const named = new Set([...entries.values()].map((entry) => (typeof entry.binding === "string" ? entry.binding : entry.binding[0])));
    for (const name of actions)
        if (!named.has(name))
            add(name);
    return [...entries.values()];
}
export function dismiss(root, peel) {
    const open = [...root.querySelectorAll("[popover]")].filter((node) => node.matches(":popover-open"));
    const top = open.find((node) => node.getAttribute("popover") === "hint") ?? open.filter((node) => ["", "auto"].includes(node.getAttribute("popover") ?? "")).at(-1);
    if (top) {
        top.hidePopover();
        return "popover";
    }
    peel();
    return "layers";
}
