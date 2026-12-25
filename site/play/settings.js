import { messageOf } from "./dom.js";
import { isOpenFilesIn, OPEN_FILES_IN_VALUES } from "./switchboard.js";
const writerKinds = ["claude", "agy", "codex", "copilot", "cursor", "anthropic", "openai"];
const isWriterKind = (value) => writerKinds.some((kind) => kind === value);
function writerKind(value, report) {
    if (value === undefined)
        return undefined;
    if (isWriterKind(value))
        return value;
    report('summaries.writer: expected "claude", "agy", "codex", "copilot", "cursor", "anthropic" or "openai"');
    return undefined;
}
function openFilesIn(value, report) {
    if (value === undefined)
        return undefined;
    if (isOpenFilesIn(value))
        return value;
    report(`openFilesIn: expected ${OPEN_FILES_IN_VALUES}`);
    return undefined;
}
const planKinds = ["pro", "max", "ultra", "api", "unknown"];
function plan(value, report) {
    if (value === undefined)
        return undefined;
    if (isObject(value)) {
        const kind = planKinds.find((k) => k === value.kind);
        const confirmed = value.confirmed ?? false;
        if (kind && typeof confirmed === "boolean")
            return { kind, confirmed };
    }
    report('plan: expected { "kind": "pro", "max", "ultra", "api" or "unknown", "confirmed": a boolean }');
    return undefined;
}
const defaultSettings = {
    summaries: { model: "haiku", effort: "", on_open: false, writer: "claude" },
    checks: {},
    explanations: true,
    tips: true,
    openFilesIn: "auto",
    plan: { kind: "unknown", confirmed: false },
};
export const platformOf = (name) => (/^mac/i.test(name) ? "mac" : "linux");
const browser = globalThis.navigator;
export const platform = platformOf(browser?.userAgentData?.platform || browser?.platform || "mac");
const keymapOf = (contexts) => new Map(Object.entries(contexts).map(([context, bindings]) => [context, new Map(Object.entries(bindings))]));
const answers = {
    "1": ["studio::Answer", "1"],
    "2": ["studio::Answer", "2"],
    "3": ["studio::Answer", "3"],
    "4": ["studio::Answer", "4"],
};
const list = {
    down: "studio::SelectNext",
    up: "studio::SelectPrevious",
};
const macKeymap = keymapOf({
    Workspace: {
        "[": "studio::ToggleList",
        "]": "studio::ToggleRail",
        escape: "studio::Dismiss",
        "shift-cmd-enter": "studio::ToggleFocus",
        "cmd-]": "studio::NextSession",
        "cmd-[": "studio::PreviousSession",
        "cmd-j": "studio::NextNeedsYou",
        "shift-cmd-u": "studio::JumpToUnseen",
        j: "studio::JumpToTerminal",
        ...answers,
        "shift-cmd-h": "studio::ShowMap",
        "shift-cmd-m": "studio::ShowMap",
        "0": "studio::FitMap",
        "shift-cmd-p": "studio::Palette",
    },
    List: list,
});
const linuxKeymap = keymapOf({
    Workspace: {
        "[": "studio::ToggleList",
        "]": "studio::ToggleRail",
        escape: "studio::Dismiss",
        "ctrl-shift-f": "studio::ToggleFocus",
        "ctrl-]": "studio::NextSession",
        "ctrl-[": "studio::PreviousSession",
        "ctrl-\\": "studio::NextNeedsYou",
        "ctrl-shift-\\": "studio::JumpToUnseen",
        j: "studio::JumpToTerminal",
        ...answers,
        "ctrl-shift-l": "studio::ShowMap",
        "0": "studio::FitMap",
        "ctrl-shift-space": "studio::Palette",
    },
    List: list,
});
export const defaultsFor = (on) => ({ settings: defaultSettings, keymap: on === "mac" ? macKeymap : linuxKeymap, errors: [], broken: false });
export const initial = defaultsFor(platform);
function parseJsonc(text) {
    const plain = text.replace(/("(?:\\.|[^"\\])*")|\/\/[^\n]*|\/\*[\s\S]*?\*\//g, (_, str) => str ?? "");
    return JSON.parse(plain.replace(/("(?:\\.|[^"\\])*")|,(\s*[}\]])/g, (_, str, end) => str ?? end));
}
export const isObject = (v) => typeof v === "object" && v !== null && !Array.isArray(v);
function readSettings(json, report) {
    if (!isObject(json))
        throw new Error("expected an object");
    const pick = (name, value, fallback) => {
        if (value === undefined || typeof value === typeof fallback)
            return (value ?? fallback);
        report(`${name}: expected a ${typeof fallback}`);
        return fallback;
    };
    const summaries = isObject(json.summaries) ? json.summaries : {};
    const d = defaultSettings;
    return {
        summaries: {
            model: pick("summaries.model", summaries.model, d.summaries.model),
            effort: pick("summaries.effort", summaries.effort, d.summaries.effort),
            on_open: pick("summaries.on_open", summaries.on_open, d.summaries.on_open),
            writer: writerKind(summaries.writer, report) ?? d.summaries.writer,
        },
        checks: readChecks(json.checks, report),
        explanations: pick("explanations", json.explanations, d.explanations),
        tips: pick("tips", json.tips, d.tips),
        openFilesIn: openFilesIn(json.openFilesIn, report) ?? d.openFilesIn,
        plan: plan(json.plan, report) ?? d.plan,
    };
}
function readChecks(value, report) {
    if (value === undefined || value === null)
        return {};
    if (!isObject(value)) {
        report("checks: expected an object of project folders and their lists of commands");
        return {};
    }
    const lists = {};
    for (const [folder, list] of Object.entries(value)) {
        if (Array.isArray(list) && list.every((c) => typeof c === "string"))
            lists[folder] = list;
        else
            report(`checks.${folder}: expected an array of strings`);
    }
    return lists;
}
export const MODIFIERS = ["ctrl", "alt", "shift", "cmd"];
function normal(stroke) {
    const parsed = new RegExp(`^((?:(?:${MODIFIERS.join("|")})-)*)(.+)$`).exec(stroke.toLowerCase());
    if (!parsed)
        return null;
    const [, mods = "", key = ""] = parsed;
    return [...MODIFIERS.filter((m) => mods.includes(`${m}-`)), key].join("-");
}
const aliases = new Map([["studio::GoHome", "studio::ShowMap"]]);
const unaliased = (action) => typeof action === "string" ? (aliases.get(action) ?? action) : Array.isArray(action) && typeof action[0] === "string" && aliases.has(action[0]) ? [aliases.get(action[0]), ...action.slice(1)] : action;
const isBinding = (v) => typeof v === "string" || (Array.isArray(v) && v.length === 2 && v.every((s) => typeof s === "string"));
function readKeymap(json, report, defaultKeymap) {
    if (!Array.isArray(json))
        throw new Error("expected an array");
    const keymap = new Map([...defaultKeymap].map(([context, bindings]) => [context, new Map(bindings)]));
    for (const entry of json) {
        if (!isObject(entry) || !isObject(entry.bindings))
            continue;
        const context = typeof entry.context === "string" ? entry.context : "Workspace";
        const bindings = keymap.get(context) ?? new Map();
        keymap.set(context, bindings);
        const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
        const strokes = Object.entries(entry.bindings).flatMap(([stroke, action]) => {
            const key = normal(stroke);
            if (key === null)
                report(`${JSON.stringify(stroke)} is not a keystroke`);
            return key === null ? [] : [[key, unaliased(action)]];
        });
        for (const action of strokes.map(([, a]) => a).filter(isBinding)) {
            for (const [key, bound] of defaultKeymap.get(context) ?? []) {
                const now = bindings.get(key);
                if (same(bound, action) && now !== undefined && same(now, bound))
                    bindings.delete(key);
            }
        }
        for (const [key, action] of strokes) {
            if (action === null)
                bindings.delete(key);
            else if (isBinding(action))
                bindings.set(key, action);
        }
    }
    return keymap;
}
export function reload(previous, files, on = platform) {
    const errors = [];
    let broken = false;
    const read = (name, text, parse, fallback, last) => {
        if (text === null || !text.trim())
            return fallback;
        try {
            return parse(parseJsonc(text), (problem) => errors.push(`${name}: ${problem}`));
        }
        catch (e) {
            errors.push(`${name}: ${messageOf(e)}`);
            if (name === "settings.json")
                broken = true;
            return last;
        }
    };
    const settings = read("settings.json", files.settings, readSettings, defaultSettings, previous.settings);
    const defaultKeymap = defaultsFor(on).keymap;
    const keymap = read("keymap.json", files.keymap, (json, report) => readKeymap(json, report, defaultKeymap), defaultKeymap, previous.keymap);
    return { settings, keymap, errors, broken };
}
