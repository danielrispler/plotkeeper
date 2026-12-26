// The writer section (spec #320, "Writer settings on the page", ticket #363): in the Settings panel over the map (spec #380, #387), the writers the login
// shell's `command -v` found, a model and an effort for the one picked, and Test, one tiny call whose typed outcome shows here.
// Nothing checks a login on its own. A pass saves the choice in `settings.json` and turns summaries on; until a writer
// passes, a user who arrived with none configured gets no summaries (the Test gate), which the writer's notice line says.
// PR briefs are written by `claude` whatever writer is picked, so without it the section, and the Map view's tray, say
// "briefs need Claude". The plan row and the Switchboard's status line show only when `claude` was found (#1673).
// An Anthropic API key (ticket #366) is pasted here and kept in the OS's key store, which the server names (`key_store`: the
// macOS Keychain, the Secret Service on Linux, #510, or the Windows Credential Manager, #1210); the server says only whether
// one is set, and the API-key writer is listed, first, once it is. Below it, the OpenAI-compatible API (ticket #367): a base URL, kept in `settings.json` as
// `summaries.base_url` (none: OpenAI's own), and an optional key, kept in the same store, as a local Ollama needs none.

import { confirmed, drawWithStatus, failure, hint, invoke, messageOf, pressable, statusLine, text } from "./dom.js";
import { newTabLink, type SwitchboardHooks, switchboardSection } from "./switchboard.js";
import type { Settings } from "./settings.js";
import type { Plan, Writers, WriterKind, WriterTest } from "./types.js";

export type Choice = { writer: WriterKind; model: string; effort: string };

/** The writer picker's options: every writer, one that was not found shown but not pickable. */
export const choiceOptions = (list: Writers): { kind: WriterKind; label: string; disabled: boolean }[] =>
  list.writers.map((w) => ({ kind: w.kind, label: w.found ? w.name : `${w.name} (${w.reason ?? (apiWriter(w.kind) ? "not set" : "not found")})`, disabled: !w.found }));

// The writers that call an API with a key pasted here, instead of running a program.
const apiWriter = (kind: WriterKind) => kind === "anthropic" || kind === "openai";

// OpenAI's own endpoint, which the OpenAI-compatible writer calls when no base URL is set.
const OPENAI_URL = "https://api.openai.com/v1";

/** Whether writer `kind`'s API key is set, as its key row says it; the key itself never reaches the page. */
export const keySet = (list: Writers, kind: WriterKind = "anthropic"): boolean => list.keys.includes(kind);
export function keyLine(list: Writers, kind: WriterKind = "anthropic"): string {
  const writer = list.writers.find((w) => w.kind === kind);
  if (kind === "anthropic") return keySet(list) ? `Anthropic API key: set, kept in ${list.key_store}.` : "Anthropic API key: not set.";
  if (!writer?.found) return "OpenAI-compatible API: not set.";
  const key = keySet(list, kind) ? `key: set, kept in ${list.key_store}` : "no key";
  return `OpenAI-compatible API at ${list.base_url ?? OPENAI_URL}, ${key}.`;
}

// Claude's aliases, which the summaries' model defaults to: no OpenAI-compatible endpoint serves them.
const claudeAliases = ["", "haiku", "sonnet", "opus", "fable"];

// A model as writer `kind` takes it: one any writer but Claude and the API keys does not list is its first, as the server
// reads it (`WriterKind::model`); Claude takes any id, the Anthropic API any full `claude-` id, and the OpenAI-compatible
// API any id but Claude's aliases.
function modelOf(list: Writers, kind: WriterKind, model: string): string {
  const models = list.writers.find((w) => w.kind === kind)?.models ?? [];
  const any = kind === "claude" || (kind === "anthropic" && model.startsWith("claude-")) || (kind === "openai" && !claudeAliases.includes(model));
  return !any && !models.includes(model) ? (models[0] ?? model) : model;
}

/**
 * The choice the section opens with: the writer that writes now when summaries are on, else the first found in the
 * spec's order (the server lists them so), at its first model and default effort.
 */
export function preset(list: Writers, now: Settings["summaries"]): Choice {
  if (list.summaries_on) {
    const efforts = list.writers.find((w) => w.kind === now.writer)?.efforts ?? [];
    return { writer: now.writer, model: modelOf(list, now.writer, now.model), effort: efforts.includes(now.effort) ? now.effort : "" };
  }
  const first = list.writers.find((w) => w.found) ?? list.writers[0];
  return { writer: first?.kind ?? "claude", model: first?.models[0] ?? "", effort: "" };
}

/** A Test's outcome as the section shows it. */
export const testLine = (test: WriterTest): { passed: boolean; text: string } =>
  test.outcome === "passed" ? { passed: true, text: test.line } : { passed: false, text: `Failed: ${test.line}` };

const planNames: Record<Plan["kind"], string> = { pro: "Pro", max: "Max", ultra: "Ultra", api: "API key", unknown: "not known" };
const planPicks: Plan["kind"][] = ["pro", "max", "ultra", "api", "unknown"];

/** The plan row's line: the plan, and whether detection named it or Daniel confirmed it (spec #1056, "The plan"). */
export const planLine = (plan: Plan): string => `Plan: ${planNames[plan.kind]}, ${plan.confirmed ? "confirmed" : `${plan.kind === "unknown" ? "" : "detected, "}not confirmed`}.`;

export const briefsLine = (list: Writers): string | null =>
  list.briefs ? null : `PR briefs need Claude: they are written by \`claude\`, which was not found, whatever writer is picked here. ${list.writers.find((w) => w.kind === "claude")?.reason ?? "Install Claude Code."} Restart plotkeeper.`;

// The writers with no switch that stops them saving what they are sent (spec #1521); Claude and Codex run with theirs.
const keepsCopies: WriterKind[] = ["agy", "copilot", "cursor"];

// What the section knows: the server's list, the choice, and the last Test's outcome.
let list: Writers | null = null;
let choice: Choice = { writer: "claude", model: "", effort: "" };
let outcome: WriterTest | null = null;
let testing = false;
// Whether the first read of the list failed: the section then says so, with Try again, in place of its rows.
let unread = false;
// The plan row's last words: what Detect again found, or why a press failed.
let planSaid = "";
let planFailed = false;
// The plan the row last drew, so a save from anywhere that changed it draws the section again.
let planShown: Plan | null = null;
// Each key row's last refusal, such as a pasted text that is no key.
const keyErrors: Partial<Record<WriterKind, string>> = {};

/** Whether PR briefs can be written: until the list is known, yes. */
export const briefsWritten = () => list?.briefs ?? true;

/** Whether Claude Code was found, which what is only about it follows (#1673): until the list is known, yes. */
export const claudeFound = () => list?.writers.some((w) => w.kind === "claude" && w.found) ?? true;

function select(id: string, title: string, options: { value: string; label: string; disabled?: boolean }[], value: string, change: (value: string) => void) {
  const node = text("select", "", "field");
  node.id = id;
  node.name = id;
  hint(node, title);
  for (const option of options) {
    const item = document.createElement("option");
    item.value = option.value;
    item.textContent = option.label;
    item.disabled = option.disabled ?? false;
    node.append(item);
  }
  node.value = value;
  node.addEventListener("change", () => change(node.value));
  return node;
}

function field(label: string, control: HTMLElement) {
  const row = text("label", "", "writer-field");
  row.append(text("span", label, "writer-label"), control);
  return row;
}

export type Hooks = SwitchboardHooks & {
  // The summaries' settings in effect, and the settings files' text a save is made from.
  summaries: () => Settings["summaries"];
  // The gate in the writer's notice line, shown or cleared; clearing it keeps a writer's failure notice.
  gate: (gated: boolean) => void;
  // The plan in `settings.json`, which run costs are figured on (spec #1056).
  plan: () => Plan;
  // The saved diffs' section of the project on screen.
  savedDiffs?: () => HTMLElement;
};

function draw(panel: HTMLElement, hooks: Hooks) {
  if (!list) {
    const again = () => {
      unread = false;
      draw(panel, hooks);
      void refresh(panel, hooks);
    };
    return drawWithStatus(panel, [unread ? statusLine("error", "The writers could not be read.", again) : statusLine("loading", "Looking for writers…")], "");
  }
  const known = list;
  const writer = known.writers.find((w) => w.kind === choice.writer);
  const models = writer?.models ?? [];
  const nodes: HTMLElement[] = [
    text("h3", "Summary writer", "side-title"),
    text("p", "The program that writes the turn summaries, the Goal and Design so far, and the sessions' names.", "writer-hint"),
    ...programRow(panel, hooks, known, writer),
    field("Model", choice.writer === "openai" ? modelInput(models) : select("writer-model", "The model the program writes with",
      [...(models.includes(choice.model) ? [] : [choice.model]), ...models].map((m) => ({ value: m, label: m })), choice.model, (value) => {
        choice = { ...choice, model: value };
        outcome = null;
      })),
  ];
  if (writer?.efforts.length)
    nodes.push(field("Effort", select("writer-effort", "How hard the model thinks; default leaves it to the model",
      writer.efforts.map((e) => ({ value: e, label: e || "default" })), choice.effort, (value) => {
        choice = { ...choice, effort: value };
        outcome = null;
      })));
  const test = pressable(text("button", testing ? "Testing…" : "Test", "btn small writer-test"), null);
  test.id = "writer-test";
  hint(test, "Make one tiny call with this writer, model and effort; a pass saves them and summaries are written with them");
  test.disabled = testing;
  test.addEventListener("click", () => run(panel, hooks));
  nodes.push(test);
  if (outcome) {
    const line = testLine(outcome);
    const shown = text("p", line.text, `writer-outcome ${line.passed ? "passed" : "failed"}`);
    shown.id = "writer-outcome";
    nodes.push(shown);
  } else if (!known.summaries_on) {
    nodes.push(text("p", "Summaries are off until a writer passes Test.", "writer-outcome"));
  }
  nodes.push(...keyRow(panel, hooks, known), ...openaiRow(panel, hooks, known), ...(claudeFound() ? planRow(panel, hooks) : []));
  followClaude();
  const briefs = briefsLine(known);
  if (briefs) {
    const shown = text("p", briefs, "writer-briefs");
    shown.id = "writer-briefs";
    nodes.push(shown);
  }
  // The Test's outcome and the keys' errors are said in the section's one status region (#456, #452's review).
  const said = [outcome ? testLine(outcome).text : "", keyErrors.anthropic ?? "", keyErrors.openai ?? "", planSaid].filter(Boolean).join(" ");
  drawWithStatus(panel, nodes, said);
}

// The picker, and under a writer that may keep what it is sent a note that says so, which also describes the picker, after its hint.
function programRow(panel: HTMLElement, hooks: Hooks, known: Writers, writer?: Writers["writers"][number]): HTMLElement[] {
  const pick = select("writer-pick", "Choose an available summary writer",
    choiceOptions(known).map((o) => ({ value: o.kind, label: o.label, disabled: o.disabled })), choice.writer, (value) => {
      const next = known.writers.find((w) => w.kind === value);
      choice = { writer: value as WriterKind, model: next?.models[0] ?? "", effort: "" };
      outcome = null;
      draw(panel, hooks);
    });
  const row = field("Program", pick);
  if (!writer || !keepsCopies.includes(writer.kind)) return [row];
  const note = text("p", `${writer.name} may keep its own copy of what plotkeeper sends it, such as your prompts.`, "writer-hint");
  // Read in https://antigravity.google/terms, section 5, on 2026-12-26: Google uses "Interactions" to improve its products unless a setting is turned off.
  if (writer.kind === "agy")
    note.append(
      " By ",
      newTabLink("Antigravity's terms", "https://antigravity.google/terms", "What Google may do with what Antigravity is sent; opens in a new tab"),
      ", on a personal plan Google may use it to improve its products and AI models, unless you turn that off in Antigravity's settings.",
    );
  note.id = "writer-copies";
  pick.setAttribute("aria-describedby", `${pick.getAttribute("aria-describedby") ?? ""} ${note.id}`.trim());
  return [row, note];
}

// The key row: whether a key is set, a field to add one or replace it, and Remove once one is set.
function keyRow(panel: HTMLElement, hooks: Hooks, known: Writers): HTMLElement[] {
  const set = keySet(known);
  const state = text("p", keyLine(known), "writer-hint");
  state.id = "writer-key-state";
  const input = text("input", "", "field");
  input.id = "writer-key";
  input.name = "anthropic-api-key";
  input.type = "password";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.placeholder = set ? "Replace the API key…" : "Add an API key…";
  input.setAttribute("aria-label", "Anthropic API key");
  hint(input, `An Anthropic API key; it is kept in ${known.key_store} and never shown again`);
  const save = pressable(text("button", "Save key", "btn small"), null);
  save.id = "writer-key-save";
  hint(save, `Keep the pasted key in ${known.key_store}, in place of any key set; the page never shows it again`);
  save.addEventListener("click", () => {
    const key = input.value.trim();
    if (!key) return;
    input.value = "";
    invoke("set_api_key", { writer: "anthropic", key, baseUrl: null, expected: null })
      .then(() => {
        delete keyErrors.anthropic;
        const anthropic = known.writers.find((w) => w.kind === "anthropic");
        choice = { writer: "anthropic", model: anthropic?.models[0] ?? "", effort: "" };
        outcome = null;
      })
      .catch((e: unknown) => {
        keyErrors.anthropic = messageOf(e);
      })
      .finally(() => void refresh(panel, hooks));
  });
  const row = text("div", "", "writer-key");
  row.append(input, save);
  if (set) {
    const remove = pressable(text("button", "Remove key", "btn small"), null);
    remove.id = "writer-key-remove";
    hint(remove, `Remove the key from ${known.key_store}; the API-key writer then cannot write`);
    remove.addEventListener("click", async () => {
      const lost = `The Anthropic API key is deleted from ${known.key_store}; the API-key writer cannot write until a key is pasted again.`;
      if (!(await confirmed({ heading: "Remove the API key?", lost, verb: "Remove key" }))) return;
      removeKey("anthropic", null, panel, hooks);
    });
    row.append(remove);
  }
  const nodes: HTMLElement[] = [state, row];
  if (keyErrors.anthropic) {
    nodes.push(keyError(keyErrors.anthropic, "writer-key-error", [input]));
  }
  return nodes;
}

// The plan row (spec #1056, ticket #1064): the plan, marked detected until confirmed, with Confirm, Change and Detect again. A reply that
// changed the settings applies as a passed Test's save does.
function planRow(panel: HTMLElement, hooks: Hooks): HTMLElement[] {
  const plan = hooks.plan();
  planShown = plan;
  const done = (said: string, failed: boolean, settings: string | null) => {
    if (settings !== null) hooks.saved(settings);
    planSaid = said;
    planFailed = failed;
    draw(panel, hooks);
  };
  const set = (kind: Plan["kind"]) =>
    invoke("set_plan", { kind, expected: hooks.texts().settings })
      .then((settings) => done("", false, settings))
      .catch((e: unknown) => {
        done(`The plan could not be saved: ${messageOf(e)}`, true, null);
        failure("set_plan")(e);
      });
  const state = text("p", planLine(plan), "writer-hint");
  state.id = "writer-plan-state";
  const pick = select("writer-plan-pick", "Change the plan the run costs are figured on",
    planPicks.map((kind) => ({ value: kind, label: planNames[kind] })), plan.kind, (value) => void set(value as Plan["kind"]));
  pick.setAttribute("aria-label", "Change plan");
  const detect = pressable(text("button", "Detect again", "btn small"), null);
  detect.id = "writer-plan-detect";
  hint(detect, "Ask Claude Code for the plan it is on, and show what it says");
  detect.addEventListener("click", () => {
    invoke("detect_plan")
      .then((found) => done(found.line, false, found.settings))
      .catch((e: unknown) => {
        done(`The plan could not be detected: ${messageOf(e)}`, true, null);
        failure("detect_plan")(e);
      });
  });
  const row = text("div", "", "writer-key");
  if (!plan.confirmed) {
    const confirm = pressable(text("button", "Confirm", "btn small"), null);
    confirm.id = "writer-plan-confirm";
    hint(confirm, "Keep this plan; detection then no longer changes it");
    confirm.addEventListener("click", () => void set(plan.kind));
    row.append(confirm);
  }
  row.append(pick, detect);
  const nodes = [state, row];
  if (planSaid) {
    const shown = text("p", planSaid, `writer-outcome${planFailed ? " failed" : ""}`);
    shown.id = "writer-plan-said";
    nodes.push(shown);
  }
  return nodes;
}

// A key's error, tied to the `fields` it is about (#456); the section's status region says it.
function keyError(words: string, id: string, fields: HTMLElement[]): HTMLElement {
  const shown = text("p", words, "writer-outcome failed");
  shown.id = id;
  for (const field of fields) {
    field.setAttribute("aria-invalid", "true");
    field.setAttribute("aria-describedby", id);
  }
  return shown;
}

// The OpenAI-compatible writer's model: any id its endpoint serves, typed, with the listed ones offered.
function modelInput(models: string[]): HTMLElement {
  const input = text("input", "", "field");
  input.id = "writer-model";
  input.name = "writer-model";
  hint(input, "The model the endpoint serves, such as gpt-6-luna on OpenAI or llama3.2 on a local Ollama");
  input.autocomplete = "off";
  input.spellcheck = false;
  input.value = choice.model;
  input.setAttribute("list", "writer-models");
  input.addEventListener("input", () => {
    choice = { ...choice, model: input.value.trim() };
    outcome = null;
  });
  const options = document.createElement("datalist");
  options.id = "writer-models";
  for (const model of models) {
    const option = document.createElement("option");
    option.value = model;
    options.append(option);
  }
  const both = text("span", "", "writer-model-input");
  both.append(input, options);
  return both;
}

// The OpenAI-compatible API's row: its base URL (empty: OpenAI's own) and an optional key, saved together, and Remove,
// which clears both, once either is set.
// biome-ignore lint/complexity/noExcessiveLinesPerFunction: ratcheted at #554; split it rather than grow it
function openaiRow(panel: HTMLElement, hooks: Hooks, known: Writers): HTMLElement[] {
  const openai = known.writers.find((w) => w.kind === "openai");
  const state = text("p", keyLine(known, "openai"), "writer-hint");
  state.id = "writer-openai-state";
  const base = text("input", "", "field");
  base.id = "writer-base-url";
  base.name = "openai-base-url";
  base.type = "url";
  base.autocomplete = "off";
  base.spellcheck = false;
  base.value = known.base_url ?? "";
  base.placeholder = `e.g. ${OPENAI_URL}…`;
  base.setAttribute("aria-label", "Base URL");
  hint(base, "The API's base URL, such as https://openrouter.ai/api/v1 or http://localhost:11434/v1 for Ollama; empty: OpenAI's own");
  const input = text("input", "", "field");
  input.id = "writer-openai-key";
  input.name = "openai-api-key";
  input.type = "password";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.placeholder = keySet(known, "openai") ? "Replace the key (optional)…" : "Its API key (optional)…";
  input.setAttribute("aria-label", "API key of the OpenAI-compatible API");
  hint(input, `The endpoint's API key, if it needs one; it is kept in ${known.key_store} and never shown again`);
  const save = pressable(text("button", "Save", "btn small"), null);
  save.id = "writer-openai-save";
  hint(save, `Keep the base URL in settings.json and any pasted key in ${known.key_store}; the page never shows the key again`);
  save.addEventListener("click", () => {
    const key = input.value.trim();
    input.value = "";
    invoke("set_api_key", { writer: "openai", key: key || null, baseUrl: base.value.trim(), expected: hooks.texts().settings })
      .then((settings) => {
        delete keyErrors.openai;
        if (settings !== null) hooks.saved(settings);
        choice = { writer: "openai", model: openai?.models[0] ?? "", effort: "" };
        outcome = null;
      })
      .catch((e: unknown) => {
        keyErrors.openai = messageOf(e);
      })
      .finally(() => void refresh(panel, hooks));
  });
  const row = text("div", "", "writer-key");
  row.append(base);
  const keyRow = text("div", "", "writer-key");
  keyRow.append(input, save);
  if (known.base_url !== null || keySet(known, "openai")) {
    const remove = pressable(text("button", "Remove", "btn small"), null);
    remove.id = "writer-openai-remove";
    hint(remove, `Remove the base URL from settings.json and the key from ${known.key_store}`);
    remove.addEventListener("click", async () => {
      const url = known.base_url ? `The base URL ${known.base_url}` : "The base URL";
      const lost = `${url} is removed from settings.json, and the endpoint's key, if one is set, from ${known.key_store}.`;
      if (!(await confirmed({ heading: "Remove the OpenAI-compatible API?", lost, verb: "Remove" }))) return;
      removeKey("openai", hooks.texts().settings, panel, hooks);
    });
    keyRow.append(remove);
  }
  const nodes: HTMLElement[] = [state, row, keyRow];
  if (keyErrors.openai) {
    nodes.push(keyError(keyErrors.openai, "writer-openai-error", [base, input]));
  }
  return nodes;
}

// Removes `writer`'s key (and, for the OpenAI-compatible API, its base URL from the settings `expected`, which then apply); a failure is said
// on the key's line, as a save's is (spec #1035, story 31). The section is drawn at once, then the list is read again: a read that fails
// too, plotkeeper being down, keeps the list it has and draws nothing.
function removeKey(writer: WriterKind, expected: string | null, panel: HTMLElement, hooks: Hooks) {
  invoke("remove_api_key", { writer, expected })
    .then((settings) => {
      delete keyErrors[writer];
      if (settings !== null) hooks.saved(settings);
      outcome = null;
    })
    .catch((e: unknown) => {
      keyErrors[writer] = `The key could not be removed: ${messageOf(e)}`;
      failure("remove_api_key")(e);
    })
    .finally(() => {
      draw(panel, hooks);
      void refresh(panel, hooks, true);
    });
}

// Asks for the list; the first time, or with `again`, presets the choice from it.
function refresh(panel: HTMLElement, hooks: Hooks, again = false) {
  return invoke("writers")
    .then((writers) => {
      const first = list === null;
      list = writers;
      if (first || again) choice = preset(writers, hooks.summaries());
      hooks.gate(!writers.summaries_on);
      draw(panel, hooks);
      window.dispatchEvent(new Event("writers"));
    })
    .catch((e: unknown) => {
      failure("writers")(e);
      if (list === null) {
        unread = true;
        draw(panel, hooks);
      }
    });
}

function run(panel: HTMLElement, hooks: Hooks) {
  testing = true;
  outcome = null;
  draw(panel, hooks);
  invoke("test_writer", { ...choice, expected: hooks.texts().settings })
    .then((test) => {
      outcome = test;
      if (test.settings !== null) hooks.saved(test.settings);
    })
    .catch((e: unknown) => {
      outcome = { outcome: "other", line: `The Test could not run: ${messageOf(e)}`, settings: null };
      failure("test_writer")(e);
    })
    .finally(() => {
      testing = false;
      draw(panel, hooks);
      void refresh(panel, hooks);
    });
}

// The section itself: one node, drawn while the Settings panel is closed too, so the list and a Test running carry over.
let section: HTMLElement | null = null;
let given: Hooks;
const sectionNode = () => {
  if (!section) {
    section = text("div", "", "writers");
    section.id = "writers";
  }
  return section;
};

/** Draws the section and asks for the list once. */
export function startWriters(hooks: Hooks) {
  given = hooks;
  draw(sectionNode(), hooks);
  void refresh(sectionNode(), hooks);
  // A save from anywhere that changed the plan, detection's in the background among them (`plan.rs`), draws the row again, so Confirm
  // confirms what it shows; the read loop sends a changed `settings.json` to the page (`settings-files`).
  window.addEventListener("settings", () => {
    const plan = given.plan();
    if (planShown && (plan.kind !== planShown.kind || plan.confirmed !== planShown.confirmed)) draw(sectionNode(), given);
  });
}

/**
 * The Settings panel opened: the section goes into `box`, its choice preset again from the settings, as each opening of its popover did (#363).
 */
export function writersIn(box: HTMLElement) {
  const panel = sectionNode();
  if (list && !testing) {
    choice = preset(list, given.summaries());
    outcome = null;
    draw(panel, given);
  }
  box.replaceChildren(panel, switchboard(given), ...(given.savedDiffs ? [given.savedDiffs()] : []));
}

// The Switchboard section, built once like the writer's, so its select keeps following the settings.
let switchboardNode: HTMLElement | null = null;
function switchboard(hooks: Hooks): HTMLElement {
  switchboardNode ??= switchboardSection(hooks);
  followClaude();
  return switchboardNode;
}
function followClaude() {
  for (const part of switchboardNode?.querySelectorAll<HTMLElement>(".switchboard-claude-only") ?? []) part.hidden = !claudeFound();
}
