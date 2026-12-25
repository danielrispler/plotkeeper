import { availability, failure, held, hint, invoke, isUnavailable, keepOnly, messageOf, onEnter, pressable, text } from "./dom.js";
import { keyLabel, primary } from "./keys.js";
import { rendered } from "./markdown.js";
import { platform } from "./settings.js";
export const hunkText = (h, more = true) => h === null ? "The hunk could not be read." : h.binary ? "Binary file: no lines to show." : h.text + (more && h.left_out ? `… ${h.left_out} more lines` : "");
const questions = {
    file: ["Why did it touch this file?", "What else could this change break?", "Why was it changed this way?"],
    check: ["Why did this check fail?", "What would fix it?"],
    subagent: ["What did this worker do?", "Why was it started?", "Did it finish what it was asked?"],
    headline: ["What did this turn change?", "What is still open?", "What should I check first?"],
    part: ["Why did the session go into this part?", "What does this part do differently now?", "What could these changes break?"],
};
export const suggestions = (anchor) => questions[anchor.kind];
const clock = (at) => new Date(at).toLocaleTimeString([], { hour12: false });
const asks = new Map();
const askedIn = new Map();
export function forgetAsks(listed) {
    keepOnly(asks, (key) => listed.has(askedIn.get(key) ?? ""));
    keepOnly(whys, (key) => listed.has(askedIn.get(key) ?? ""));
    keepOnly(askedIn, (key) => asks.has(key) || whys.has(key));
}
const keyOf = (session, anchor, scope) => `${scope}${session}\n${JSON.stringify(anchor)}`;
export function askAnchor(session, anchor, what, scope = "") {
    const key = keyOf(session, anchor, scope);
    const box = asks.get(key) ?? askBox(session, anchor, what);
    box.setAttribute("data-key", `ask ${key}`);
    asks.set(key, box);
    askedIn.set(key, session);
    return held(box);
}
export function asked(session, anchor) {
    const box = asks.get(keyOf(session, anchor, ""));
    return !!box && (box.open || !!box.querySelector("div.ask-reply")?.hasChildNodes());
}
export function openAsk(session, anchor) {
    const node = asks.get(keyOf(session, anchor, ""));
    if (!node?.isConnected)
        return false;
    node.open = true;
    node.scrollIntoView?.({ block: "nearest" });
    node.querySelector("textarea")?.focus();
    return true;
}
const whys = new Map();
export function whyAnswer(session, anchor, what) {
    const key = keyOf(session, anchor, "why ");
    const node = whys.get(key) ?? whyNode(session, anchor, what);
    node.setAttribute("data-key", `ask ${key}`);
    whys.set(key, node);
    askedIn.set(key, session);
    return held(node);
}
function whyNode(session, anchor, what) {
    const node = text("div", "", "part-why-box");
    const question = suggestions(anchor)[0] ?? "";
    const answer = text("div", "", "why-answer");
    answer.setAttribute("aria-live", "polite");
    const ask = async () => {
        answer.setAttribute("aria-busy", "true");
        answer.replaceChildren(text("p", "Asking…", "asking"));
        try {
            answer.replaceChildren(rendered("div", await invoke("ask_anchor", { session, anchor, what, question }), ""));
        }
        catch (e) {
            const retry = hint(pressable(text("button", "Retry", "why-retry"), null, ask), "Ask why again");
            answer.replaceChildren(text("p", `No answer: ${messageOf(e)}.`, "ask-error"), retry);
        }
        answer.removeAttribute("aria-busy");
    };
    node.append(text("p", `Why ${what}?`, "label"), answer);
    void ask();
    return node;
}
function askBox(session, anchor, what) {
    const node = document.createElement("details");
    node.className = "ask-about";
    const recorded = document.createElement("div");
    recorded.className = "ask-facts";
    const read = () => {
        if (!recorded.hasChildNodes())
            recorded.replaceChildren(text("p", "Reading what was recorded…", "asking"));
        invoke("ask_facts", { session, anchor })
            .then((facts) => {
            const sections = (facts?.sections ?? []).map((s) => {
                const list = document.createElement("ul");
                list.append(...s.facts.map((f) => text("li", `${f.at ? `${clock(f.at)} ` : ""}${f.text}`)));
                return [text("p", s.label, "label"), list];
            });
            recorded.replaceChildren(...(sections.length ? sections.flat() : [text("p", "Nothing was recorded about this.", "asking")]));
            if (anchor.kind === "file")
                showHunk(anchor);
        })
            .catch((e) => recorded.replaceChildren(text("p", `The facts could not be read: ${messageOf(e)}`, "ask-error")));
    };
    const hunk = text("pre", "", "evidence-hunk");
    const showHunk = (a) => {
        invoke("turn_file_hunk", { session, turn: a.turn, root: a.root, path: a.path, from: a.from ?? null })
            .then((h) => {
            hunk.textContent = hunkText(h);
            recorded.append(text("p", "The hunk", "label"), hunk);
        })
            .catch(failure("turn_file_hunk"));
    };
    const field = document.createElement("textarea");
    field.classList.add("field");
    field.rows = 2;
    field.name = "question";
    field.autocomplete = "off";
    field.placeholder = "Your question; the session never sees it…";
    field.setAttribute("aria-label", `Your question about ${what}`);
    const sendHover = `Ask about this, from what was recorded; the session never sees it (${keyLabel(platform === "mac" ? "cmd-enter" : "ctrl-enter")})`;
    const send = button("Ask");
    availability(send, sendHover);
    const reply = document.createElement("div");
    reply.className = "ask-reply";
    reply.setAttribute("aria-live", "polite");
    const ask = async () => {
        if (isUnavailable(send))
            return;
        const question = field.value.trim();
        if (!question)
            return field.focus();
        availability(send, sendHover, "Waiting for the answer to your question");
        reply.replaceChildren(text("p", "Asking…", "asking"));
        try {
            const answer = await invoke("ask_anchor", { session, anchor, what, question });
            reply.replaceChildren(text("p", "Interpretation", "label"), rendered("div", answer, ""));
        }
        catch (e) {
            const retry = hint(button("Retry"), "Ask the same question again");
            retry.addEventListener("click", ask);
            reply.replaceChildren(text("p", `No answer: ${messageOf(e)}.`, "ask-error"), retry);
        }
        availability(send, sendHover);
    };
    send.addEventListener("click", ask);
    field.addEventListener("keydown", (event) => primary(event) && event.key === "Enter" && ask());
    const why = "turn" in anchor ? whyNotBox(session, anchor.turn) : null;
    const picks = document.createElement("div");
    picks.className = "ask-suggestions";
    for (const question of suggestions(anchor)) {
        const pick = hint(button(question), "Ask this question about it");
        pick.addEventListener("click", () => {
            field.value = question;
            void ask();
        });
        picks.append(pick);
    }
    node.addEventListener("toggle", () => node.open && read());
    node.addEventListener("keydown", (event) => {
        if (event.key !== "Escape" || !node.open)
            return;
        event.stopPropagation();
        event.preventDefault();
        node.open = false;
        node.querySelector("summary")?.focus();
    });
    node.append(hint(text("summary", "Ask", "ask-summary"), `Ask a question about ${what}, from what was recorded`), recorded, picks, field, send, reply, ...(why ? [why] : []));
    return node;
}
export function whyNotElement(name, result) {
    const node = document.createElement("div");
    node.className = "ask-why-not";
    const sections = result.facts.sections;
    if (!sections.length)
        node.append(text("p", `Nothing was recorded: the turn never read, searched or mentioned ${name}.`));
    for (const section of sections) {
        const list = document.createElement("ul");
        list.append(...section.facts.map((f) => text("li", `${f.at ? `${clock(f.at)} ` : ""}${f.text}`)));
        node.append(text("p", section.label, "label"), list);
    }
    if (result.reasons) {
        const reasons = document.createElement("details");
        reasons.append(hint(text("summary", "possible reasons (not recorded)"), "Show or hide the writer's guesses, which nothing recorded"), rendered("div", result.reasons, ""));
        node.append(reasons);
    }
    return node;
}
function whyNotBox(session, turn) {
    const node = document.createElement("div");
    node.className = "ask-why";
    const field = document.createElement("input");
    field.classList.add("field");
    field.name = "not-touched";
    field.autocomplete = "off";
    field.spellcheck = false;
    field.placeholder = "A file or a name, e.g. main.ts…";
    field.setAttribute("aria-label", "A file or a name it did not touch");
    const goHover = "Find what was recorded about the name you typed, and why the turn did not touch it (↩)";
    const go = button("Why didn't it touch this?");
    availability(go, goHover);
    const out = document.createElement("div");
    out.setAttribute("aria-live", "polite");
    const run = async () => {
        if (isUnavailable(go))
            return;
        const name = field.value.trim();
        if (!name)
            return field.focus();
        availability(go, goHover, "Reading what was recorded");
        out.replaceChildren(text("p", "Reading what was recorded…", "asking"));
        try {
            const result = await invoke("ask_why_not", { session, turn, name });
            out.replaceChildren(whyNotElement(name, result));
        }
        catch (e) {
            failure("ask_why_not")(e);
            const retry = hint(button("Retry"), "Ask about the same name again");
            retry.addEventListener("click", run);
            out.replaceChildren(text("p", `No answer: ${messageOf(e)}.`, "ask-error"), retry);
        }
        availability(go, goHover);
    };
    go.addEventListener("click", run);
    onEnter(field, () => void run());
    node.append(field, go, out);
    return node;
}
function button(label) {
    return pressable(text("button", label, "btn"), null);
}
