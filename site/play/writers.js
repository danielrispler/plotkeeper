import { confirmed, drawWithStatus, failure, hint, invoke, messageOf, pressable, statusLine, text } from "./dom.js";
import { switchboardSection } from "./switchboard.js";
export const choiceOptions = (list) => list.writers.map((w) => ({ kind: w.kind, label: w.found ? w.name : `${w.name} (${w.reason ?? (apiWriter(w.kind) ? "not set" : "not found")})`, disabled: !w.found }));
const apiWriter = (kind) => kind === "anthropic" || kind === "openai";
const OPENAI_URL = "https://api.openai.com/v1";
export const keySet = (list, kind = "anthropic") => list.keys.includes(kind);
export function keyLine(list, kind = "anthropic") {
    const writer = list.writers.find((w) => w.kind === kind);
    if (kind === "anthropic")
        return keySet(list) ? `Anthropic API key: set, kept in ${list.key_store}.` : "Anthropic API key: not set.";
    if (!writer?.found)
        return "OpenAI-compatible API: not set.";
    const key = keySet(list, kind) ? `key: set, kept in ${list.key_store}` : "no key";
    return `OpenAI-compatible API at ${list.base_url ?? OPENAI_URL}, ${key}.`;
}
const claudeAliases = ["", "haiku", "sonnet", "opus", "fable"];
function modelOf(list, kind, model) {
    const models = list.writers.find((w) => w.kind === kind)?.models ?? [];
    const any = kind === "claude" || (kind === "anthropic" && model.startsWith("claude-")) || (kind === "openai" && !claudeAliases.includes(model));
    return !any && !models.includes(model) ? (models[0] ?? model) : model;
}
export function preset(list, now) {
    if (list.summaries_on) {
        const efforts = list.writers.find((w) => w.kind === now.writer)?.efforts ?? [];
        return { writer: now.writer, model: modelOf(list, now.writer, now.model), effort: efforts.includes(now.effort) ? now.effort : "" };
    }
    const first = list.writers.find((w) => w.found) ?? list.writers[0];
    return { writer: first?.kind ?? "claude", model: first?.models[0] ?? "", effort: "" };
}
export const testLine = (test) => test.outcome === "passed" ? { passed: true, text: test.line } : { passed: false, text: `Failed: ${test.line}` };
const planNames = { pro: "Pro", max: "Max", ultra: "Ultra", api: "API key", unknown: "not known" };
const planPicks = ["pro", "max", "ultra", "api", "unknown"];
export const planLine = (plan) => `Plan: ${planNames[plan.kind]}, ${plan.confirmed ? "confirmed" : `${plan.kind === "unknown" ? "" : "detected, "}not confirmed`}.`;
export const briefsLine = (list) => list.briefs ? null : `PR briefs need Claude: they are written by \`claude\`, which was not found, whatever writer is picked here. ${list.writers.find((w) => w.kind === "claude")?.reason ?? "Install Claude Code."} Restart plotkeeper.`;
const keepsCopies = ["agy", "copilot", "cursor"];
let list = null;
let choice = { writer: "claude", model: "", effort: "" };
let outcome = null;
let testing = false;
let unread = false;
let planSaid = "";
let planFailed = false;
let planShown = null;
const keyErrors = {};
export const briefsWritten = () => list?.briefs ?? true;
function select(id, title, options, value, change) {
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
function field(label, control) {
    const row = text("label", "", "writer-field");
    row.append(text("span", label, "writer-label"), control);
    return row;
}
function draw(panel, hooks) {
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
    const nodes = [
        text("h3", "Summary writer", "side-title"),
        text("p", "The program that writes the turn summaries, the Goal and Design so far, and the sessions' names.", "writer-hint"),
        ...programRow(panel, hooks, known, writer),
        field("Model", choice.writer === "openai" ? modelInput(models) : select("writer-model", "The model the program writes with", [...(models.includes(choice.model) ? [] : [choice.model]), ...models].map((m) => ({ value: m, label: m })), choice.model, (value) => {
            choice = { ...choice, model: value };
            outcome = null;
        })),
    ];
    if (writer?.efforts.length)
        nodes.push(field("Effort", select("writer-effort", "How hard the model thinks; default leaves it to the model", writer.efforts.map((e) => ({ value: e, label: e || "default" })), choice.effort, (value) => {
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
    }
    else if (!known.summaries_on) {
        nodes.push(text("p", "Summaries are off until a writer passes Test.", "writer-outcome"));
    }
    nodes.push(...keyRow(panel, hooks, known), ...openaiRow(panel, hooks, known), ...planRow(panel, hooks));
    const briefs = briefsLine(known);
    if (briefs) {
        const shown = text("p", briefs, "writer-briefs");
        shown.id = "writer-briefs";
        nodes.push(shown);
    }
    const said = [outcome ? testLine(outcome).text : "", keyErrors.anthropic ?? "", keyErrors.openai ?? "", planSaid].filter(Boolean).join(" ");
    drawWithStatus(panel, nodes, said);
}
function programRow(panel, hooks, known, writer) {
    const pick = select("writer-pick", "Choose an available summary writer", choiceOptions(known).map((o) => ({ value: o.kind, label: o.label, disabled: o.disabled })), choice.writer, (value) => {
        const next = known.writers.find((w) => w.kind === value);
        choice = { writer: value, model: next?.models[0] ?? "", effort: "" };
        outcome = null;
        draw(panel, hooks);
    });
    const row = field("Program", pick);
    if (!writer || !keepsCopies.includes(writer.kind))
        return [row];
    const note = text("p", `${writer.name} may keep its own copy of what plotkeeper sends it, such as your prompts.`, "writer-hint");
    note.id = "writer-copies";
    pick.setAttribute("aria-describedby", `${pick.getAttribute("aria-describedby") ?? ""} ${note.id}`.trim());
    return [row, note];
}
function keyRow(panel, hooks, known) {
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
        if (!key)
            return;
        input.value = "";
        invoke("set_api_key", { writer: "anthropic", key, baseUrl: null, expected: null })
            .then(() => {
            delete keyErrors.anthropic;
            const anthropic = known.writers.find((w) => w.kind === "anthropic");
            choice = { writer: "anthropic", model: anthropic?.models[0] ?? "", effort: "" };
            outcome = null;
        })
            .catch((e) => {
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
            if (!(await confirmed({ heading: "Remove the API key?", lost, verb: "Remove key" })))
                return;
            removeKey("anthropic", null, panel, hooks);
        });
        row.append(remove);
    }
    const nodes = [state, row];
    if (keyErrors.anthropic) {
        nodes.push(keyError(keyErrors.anthropic, "writer-key-error", [input]));
    }
    return nodes;
}
function planRow(panel, hooks) {
    const plan = hooks.plan();
    planShown = plan;
    const done = (said, failed, settings) => {
        if (settings !== null)
            hooks.saved(settings);
        planSaid = said;
        planFailed = failed;
        draw(panel, hooks);
    };
    const set = (kind) => invoke("set_plan", { kind, expected: hooks.texts().settings })
        .then((settings) => done("", false, settings))
        .catch((e) => {
        done(`The plan could not be saved: ${messageOf(e)}`, true, null);
        failure("set_plan")(e);
    });
    const state = text("p", planLine(plan), "writer-hint");
    state.id = "writer-plan-state";
    const pick = select("writer-plan-pick", "Change the plan the run costs are figured on", planPicks.map((kind) => ({ value: kind, label: planNames[kind] })), plan.kind, (value) => void set(value));
    pick.setAttribute("aria-label", "Change plan");
    const detect = pressable(text("button", "Detect again", "btn small"), null);
    detect.id = "writer-plan-detect";
    hint(detect, "Ask Claude Code for the plan it is on, and show what it says");
    detect.addEventListener("click", () => {
        invoke("detect_plan")
            .then((found) => done(found.line, false, found.settings))
            .catch((e) => {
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
function keyError(words, id, fields) {
    const shown = text("p", words, "writer-outcome failed");
    shown.id = id;
    for (const field of fields) {
        field.setAttribute("aria-invalid", "true");
        field.setAttribute("aria-describedby", id);
    }
    return shown;
}
function modelInput(models) {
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
function openaiRow(panel, hooks, known) {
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
            if (settings !== null)
                hooks.saved(settings);
            choice = { writer: "openai", model: openai?.models[0] ?? "", effort: "" };
            outcome = null;
        })
            .catch((e) => {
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
            if (!(await confirmed({ heading: "Remove the OpenAI-compatible API?", lost, verb: "Remove" })))
                return;
            removeKey("openai", hooks.texts().settings, panel, hooks);
        });
        keyRow.append(remove);
    }
    const nodes = [state, row, keyRow];
    if (keyErrors.openai) {
        nodes.push(keyError(keyErrors.openai, "writer-openai-error", [base, input]));
    }
    return nodes;
}
function removeKey(writer, expected, panel, hooks) {
    invoke("remove_api_key", { writer, expected })
        .then((settings) => {
        delete keyErrors[writer];
        if (settings !== null)
            hooks.saved(settings);
        outcome = null;
    })
        .catch((e) => {
        keyErrors[writer] = `The key could not be removed: ${messageOf(e)}`;
        failure("remove_api_key")(e);
    })
        .finally(() => {
        draw(panel, hooks);
        void refresh(panel, hooks, true);
    });
}
function refresh(panel, hooks, again = false) {
    return invoke("writers")
        .then((writers) => {
        const first = list === null;
        list = writers;
        if (first || again)
            choice = preset(writers, hooks.summaries());
        hooks.gate(!writers.summaries_on);
        draw(panel, hooks);
        window.dispatchEvent(new Event("writers"));
    })
        .catch((e) => {
        failure("writers")(e);
        if (list === null) {
            unread = true;
            draw(panel, hooks);
        }
    });
}
function run(panel, hooks) {
    testing = true;
    outcome = null;
    draw(panel, hooks);
    invoke("test_writer", { ...choice, expected: hooks.texts().settings })
        .then((test) => {
        outcome = test;
        if (test.settings !== null)
            hooks.saved(test.settings);
    })
        .catch((e) => {
        outcome = { outcome: "other", line: `The Test could not run: ${messageOf(e)}`, settings: null };
        failure("test_writer")(e);
    })
        .finally(() => {
        testing = false;
        draw(panel, hooks);
        void refresh(panel, hooks);
    });
}
let section = null;
let given;
const sectionNode = () => {
    if (!section) {
        section = text("div", "", "writers");
        section.id = "writers";
    }
    return section;
};
export function startWriters(hooks) {
    given = hooks;
    draw(sectionNode(), hooks);
    void refresh(sectionNode(), hooks);
    window.addEventListener("settings", () => {
        const plan = given.plan();
        if (planShown && (plan.kind !== planShown.kind || plan.confirmed !== planShown.confirmed))
            draw(sectionNode(), given);
    });
}
export function writersIn(box) {
    const panel = sectionNode();
    if (list && !testing) {
        choice = preset(list, given.summaries());
        outcome = null;
        draw(panel, given);
    }
    box.replaceChildren(panel, switchboard(given));
}
let switchboardNode = null;
const switchboard = (hooks) => (switchboardNode ??= switchboardSection(hooks));
