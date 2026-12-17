// Settings and keymap (danielrispler/Falinks#524, danielrispler/Falinks#517 decision 17): `settings.json` and `keymap.json` in the
// data folder, in Zed's format (JSON with comments and trailing commas). The server sends both files'
// text at start and each time one is saved; a file that does not parse is reported and the last good
// one stays in effect.

import { messageOf } from "./dom.js";
import { isOpenFilesIn, OPEN_FILES_IN_VALUES } from "./switchboard.js";
import type { OpenFilesIn, Plan, SettingsFiles, WriterKind } from "./types.js";

/** An action, or an action with its argument, as Zed writes `["terminal::SendText", "\u0001"]`. */
export type Binding = string | [string, string];
/**
 * Keystrokes, as Zed writes them ("cmd-1", "escape"), to actions, by context: "Workspace" for the
 * page, "List" for the session list while it has focus. Maps, since the contexts and keystrokes come from the file (#548): a context named
 * `__proto__` or `constructor` is a name like any other, and never reaches what every object inherits.
 */
export type Keymap = ReadonlyMap<string, ReadonlyMap<string, Binding>>;

/** The settings: `settings.json`'s choices. */
export interface Settings {
  // The summary writer's model and effort ("" for the model's default), whether opening a turn
  // writes its summary, and the program that writes cards: Claude Code, the Antigravity CLI (#327), Codex (#364),
  // Copilot or Cursor's `agent` (#365).
  summaries: { model: string; effort: string; on_open: boolean; writer: WriterKind };
  // The commands that are checks, per project folder (danielrispler/plotkeeper#112): each a command such as
  // "make verify", matched when a session's command runs it. A project not here uses the studio's list.
  checks: Record<string, string[]>;
  // Whether the dense panels show their explanations (spec #520, #522): on for a fresh install; the `?` beside a panel's × flips it.
  explanations: boolean;
  // Wait tips (#523): one line at the foot of a running session's Intention box; `"tips": false` turns them off.
  tips: boolean;
  // The editor Open in editor uses (spec #873): "auto" takes the one that is running.
  openFilesIn: OpenFilesIn;
  // Whether PR briefs, "Since you read" stories and map text reviews start by themselves (#1206): `prBriefs.auto`, on when absent.
  prBriefsAuto: boolean;
  // The plan run cost's figures are turned into (spec #1056), and whether Daniel confirmed or picked it; the server reads it too.
  plan: Plan;
}

/** Both settings files, parsed: the settings and keymap in effect. */
export interface Files {
  settings: Settings;
  keymap: Keymap;
  // One line per file that did not parse or key of the wrong type, such as
  // "settings.json: Unexpected end of JSON input".
  errors: string[];
  // `settings.json` does not parse (a key of the wrong type is not that): `settings` is the last good one.
  broken: boolean;
}

const writerKinds: readonly WriterKind[] = ["claude", "agy", "codex", "copilot", "cursor", "anthropic", "openai"];
const isWriterKind = (value: unknown): value is WriterKind => writerKinds.some((kind) => kind === value);
// The writer the file names, or undefined, reporting a name that is none of them.
function writerKind(value: unknown, report: (line: string) => void): WriterKind | undefined {
  if (value === undefined) return undefined;
  if (isWriterKind(value)) return value;
  report('summaries.writer: expected "claude", "agy", "codex", "copilot", "cursor", "anthropic" or "openai"');
  return undefined;
}

// The editor the file names, or undefined, reporting a name that is none of them.
function openFilesIn(value: unknown, report: (line: string) => void): OpenFilesIn | undefined {
  if (value === undefined) return undefined;
  if (isOpenFilesIn(value)) return value;
  report(`openFilesIn: expected ${OPEN_FILES_IN_VALUES}`);
  return undefined;
}

const planKinds: readonly Plan["kind"][] = ["pro", "max", "ultra", "api", "unknown"];
// The plan the file names, or undefined, reporting a value that is not one, as the server reads it as unknown (`settings::plan_in`).
function plan(value: unknown, report: (line: string) => void): Plan | undefined {
  if (value === undefined) return undefined;
  if (isObject(value)) {
    const kind = planKinds.find((k) => k === value.kind);
    const confirmed = value.confirmed ?? false;
    if (kind && typeof confirmed === "boolean") return { kind, confirmed };
  }
  report('plan: expected { "kind": "pro", "max", "ultra", "api" or "unknown", "confirmed": a boolean }');
  return undefined;
}

const defaultSettings: Settings = {
  // Haiku at its default effort (danielrispler/Falinks#517, decision 14).
  summaries: { model: "haiku", effort: "", on_open: false, writer: "claude" },
  checks: {},
  explanations: true,
  tips: true,
  openFilesIn: "auto",
  prBriefsAuto: true,
  plan: { kind: "unknown", confirmed: false },
};

/** The page's platform: "mac" takes Cmd shortcuts, shown as macOS glyphs; "linux", any other, takes Ctrl (spec #510, #705). */
export type Platform = "mac" | "linux";
/** The platform `name` names, as `navigator.platform` ("MacIntel", "Linux x86_64") or `navigator.userAgentData.platform` ("macOS") writes it. */
export const platformOf = (name: string): Platform => (/^mac/i.test(name) ? "mac" : "linux");
const browser = (globalThis as { navigator?: { platform?: string; userAgentData?: { platform?: string } } }).navigator;
/** The platform this page runs on. */
export const platform: Platform = platformOf(browser?.userAgentData?.platform || browser?.platform || "mac");

// Today's shortcuts. "List" holds the keys of the session list while it has focus, over the page's (danielrispler/Falinks#575).
const keymapOf = (contexts: Record<string, Record<string, Binding>>): Keymap =>
  new Map(Object.entries(contexts).map(([context, bindings]) => [context, new Map(Object.entries(bindings))]));
const answers: Record<string, Binding> = {
  "1": ["studio::Answer", "1"],
  "2": ["studio::Answer", "2"],
  "3": ["studio::Answer", "3"],
  "4": ["studio::Answer", "4"],
};
const list: Record<string, Binding> = {
  down: "studio::SelectNext",
  up: "studio::SelectPrevious",
};
const macKeymap: Keymap = keymapOf({
  Workspace: {
    // Single keys, off Chrome's ⌘1, ⌘2 and ⌘0 (spec #658); like every binding without Cmd, they leave the key to a text field.
    "[": "studio::ToggleList",
    "]": "studio::ToggleRail",
    escape: "studio::Dismiss",
    // Focus mode (danielrispler/Falinks#573), in `MODIFIERS` order, as the lookup reads it.
    "shift-cmd-enter": "studio::ToggleFocus",
    // The keyboard spine (danielrispler/Falinks#565, decision 7).
    "cmd-]": "studio::NextSession",
    "cmd-[": "studio::PreviousSession",
    "cmd-j": "studio::NextNeedsYou",
    "shift-cmd-u": "studio::JumpToUnseen",
    // Jump (spec #873): the selected session's terminal. A single key, so a text field keeps it.
    j: "studio::JumpToTerminal",
    ...answers,
    // Back to the map (#386): closes the left panel. The old Home key and the old Map key are both this one action.
    "shift-cmd-h": "studio::ShowMap",
    "shift-cmd-m": "studio::ShowMap",
    // The map's camera (#383): the whole map in view.
    "0": "studio::FitMap",
    // Modifiers in `MODIFIERS` order, as a keystroke reads.
    "shift-cmd-p": "studio::Palette",
  },
  List: list,
});
// Linux's: the macOS keys on Ctrl, Super being the desktop's, and new keys where Ctrl's would be the browser's or the desktop's
// (#705; `ui/tests/keys.test.mjs` lists those keys).
const linuxKeymap: Keymap = keymapOf({
  Workspace: {
    "[": "studio::ToggleList",
    "]": "studio::ToggleRail",
    escape: "studio::Dismiss",
    // Chrome's Ctrl+Shift+Enter opens the address bar's site in a new window.
    "ctrl-shift-f": "studio::ToggleFocus",
    "ctrl-]": "studio::NextSession",
    "ctrl-[": "studio::PreviousSession",
    // Chrome's Ctrl+J opens Downloads; IBus's Ctrl+Shift+U types a Unicode character. The key beside ].
    "ctrl-\\": "studio::NextNeedsYou",
    "ctrl-shift-\\": "studio::JumpToUnseen",
    j: "studio::JumpToTerminal",
    ...answers,
    // Chrome's Ctrl+Shift+M switches profiles; Firefox's Ctrl+Shift+H opens its history.
    "ctrl-shift-l": "studio::ShowMap",
    "0": "studio::FitMap",
    // Firefox's Ctrl+Shift+P opens a private window.
    "ctrl-shift-space": "studio::Palette",
  },
  List: list,
});

/** The settings and keymap a fresh install has on `on`. */
export const defaultsFor = (on: Platform): Files => ({ settings: defaultSettings, keymap: on === "mac" ? macKeymap : linuxKeymap, errors: [], broken: false });
export const initial: Files = defaultsFor(platform);

// Drops comments and trailing commas outside strings, so `JSON.parse` reads Zed's format.
function parseJsonc(text: string): unknown {
  const plain = text.replace(/("(?:\\.|[^"\\])*")|\/\/[^\n]*|\/\*[\s\S]*?\*\//g, (_, str) => str ?? "");
  return JSON.parse(plain.replace(/("(?:\\.|[^"\\])*")|,(\s*[}\]])/g, (_, str, end) => str ?? end));
}

export const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
type Report = (problem: string) => void;

function readSettings(json: unknown, report: Report): Settings {
  if (!isObject(json)) throw new Error("expected an object");
  // `value` when it has the type of `fallback`; else `fallback`, and a key of the wrong type is reported.
  const pick = <T>(name: string, value: unknown, fallback: T): T => {
    if (value === undefined || typeof value === typeof fallback) return (value ?? fallback) as T;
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
    // Like the server: absent is on, any value that is not a boolean is off, so a typo never sends code.
    prBriefsAuto: prBriefsAuto(json.prBriefs, report),
    plan: plan(json.plan, report) ?? d.plan,
  };
}

function prBriefsAuto(prBriefs: unknown, report: Report): boolean {
  if (prBriefs === undefined) return true;
  if (!isObject(prBriefs)) {
    report("prBriefs: expected an object; automatic briefs are off until it is");
    return false;
  }
  const auto = prBriefs.auto;
  if (auto === undefined) return true;
  if (typeof auto !== "boolean") report("prBriefs.auto: expected a boolean; off until it is");
  return auto === true;
}

function readChecks(value: unknown, report: Report): Record<string, string[]> {
  if (value === undefined || value === null) return {};
  if (!isObject(value)) {
    report("checks: expected an object of project folders and their lists of commands");
    return {};
  }
  const lists: Record<string, string[]> = {};
  for (const [folder, list] of Object.entries(value)) {
    if (Array.isArray(list) && list.every((c) => typeof c === "string")) lists[folder] = list;
    else report(`checks.${folder}: expected an array of strings`);
  }
  return lists;
}

/** The order modifiers take in a keystroke, here and in `keys.ts`. */
export const MODIFIERS = ["ctrl", "alt", "shift", "cmd"] as const;

// A keystroke with its modifiers in `MODIFIERS` order; null: not a keystroke.
function normal(stroke: string): string | null {
  const parsed = new RegExp(`^((?:(?:${MODIFIERS.join("|")})-)*)(.+)$`).exec(stroke.toLowerCase());
  if (!parsed) return null;
  const [, mods = "", key = ""] = parsed;
  return [...MODIFIERS.filter((m) => mods.includes(`${m}-`)), key].join("-");
}

// Old action names a keymap.json may still hold, read as the action that replaced them: `studio::GoHome` merged into `studio::ShowMap` (#386).
const aliases = new Map([["studio::GoHome", "studio::ShowMap"]]);
const unaliased = (action: unknown): unknown =>
  typeof action === "string" ? (aliases.get(action) ?? action) : Array.isArray(action) && typeof action[0] === "string" && aliases.has(action[0]) ? [aliases.get(action[0]), ...action.slice(1)] : action;

const isBinding = (v: unknown): v is Binding =>
  typeof v === "string" || (Array.isArray(v) && v.length === 2 && v.every((s) => typeof s === "string"));

// Zed's keymap: an array of `{ "context", "bindings" }`, over the defaults. Unlike Zed, binding an
// action to a new key unbinds its default keys, so a rebound shortcut moves; `null` unbinds a key.
function readKeymap(json: unknown, report: Report, defaultKeymap: Keymap): Keymap {
  if (!Array.isArray(json)) throw new Error("expected an array");
  const keymap = new Map([...defaultKeymap].map(([context, bindings]) => [context, new Map(bindings)]));
  for (const entry of json) {
    if (!isObject(entry) || !isObject(entry.bindings)) continue;
    const context = typeof entry.context === "string" ? entry.context : "Workspace";
    const bindings = keymap.get(context) ?? new Map<string, Binding>();
    keymap.set(context, bindings);
    const same = (a: Binding, b: Binding) => JSON.stringify(a) === JSON.stringify(b);
    // A key that is not a keystroke is reported and skipped, so it unbinds nothing either.
    const strokes = Object.entries(entry.bindings).flatMap(([stroke, action]) => {
      const key = normal(stroke);
      if (key === null) report(`${JSON.stringify(stroke)} is not a keystroke`);
      return key === null ? [] : [[key, unaliased(action)] as const];
    });
    for (const action of strokes.map(([, a]) => a).filter(isBinding)) {
      // Only keys still on their default: an earlier entry's binding stays.
      for (const [key, bound] of defaultKeymap.get(context) ?? []) {
        const now = bindings.get(key);
        if (same(bound, action) && now !== undefined && same(now, bound)) bindings.delete(key);
      }
    }
    for (const [key, action] of strokes) {
      if (action === null) bindings.delete(key);
      else if (isBinding(action)) bindings.set(key, action);
    }
  }
  return keymap;
}


/** The settings files from their text, over `on`'s defaults, each falling back to `previous` when it does not parse. */
export function reload(previous: Files, files: SettingsFiles, on: Platform = platform): Files {
  const errors: string[] = [];
  let broken = false;
  const read = <T>(name: string, text: string | null, parse: (json: unknown, report: Report) => T, fallback: T, last: T): T => {
    if (text === null || !text.trim()) return fallback;
    try {
      return parse(parseJsonc(text), (problem) => errors.push(`${name}: ${problem}`));
    } catch (e) {
      errors.push(`${name}: ${messageOf(e)}`);
      if (name === "settings.json") broken = true;
      return last;
    }
  };
  const settings = read("settings.json", files.settings, readSettings, defaultSettings, previous.settings);
  const defaultKeymap = defaultsFor(on).keymap;
  const keymap = read("keymap.json", files.keymap, (json, report) => readKeymap(json, report, defaultKeymap), defaultKeymap, previous.keymap);
  return { settings, keymap, errors, broken };
}
