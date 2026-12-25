import { failure, hint, invoke, onEnter, pressable, text } from "./dom.js";
import { localDay } from "./stop-rules.js";
export const LINE_MAX = 300;
export const MARKS = [
    { mark: "got-it", label: "Got it" },
    { mark: "partly", label: "Partly" },
    { mark: "missed", label: "Missed" },
];
export function explainsBack(gist, parts, tierOf) {
    return !!gist?.trim() && parts.some((part) => tierOf(part) === "core");
}
const SKIP_KEY = "s";
export function barModel(send) {
    let closed = false;
    let said = null;
    let marked = null;
    return {
        skip() {
            closed = true;
        },
        explain(line) {
            const kept = line.trim();
            if (closed || said !== null || !kept || kept.length > LINE_MAX)
                return false;
            said = kept;
            send("explain-back-given", { line: kept });
            return true;
        },
        mark(mark) {
            const found = MARKS.find((m) => m.mark === mark);
            if (closed || said === null || !found)
                return false;
            marked = found.mark;
            send("explain-back-marked", { mark: found.mark });
            return true;
        },
        explained: () => said,
        marked: () => marked,
        closed: () => closed,
    };
}
export function barKey(key, typing) {
    if (typing || key.metaKey || key.ctrlKey || key.altKey)
        return null;
    return key.key.toLowerCase() === SKIP_KEY ? "skip" : null;
}
let current = null;
let bars = 0;
export function storyBar(about, gist) {
    const { project, ...story } = about;
    const model = barModel((kind, extra = {}) => {
        const given = { line: extra.line ?? null, mark: extra.mark ?? null };
        invoke("story_bar", { kind, project, day: localDay(), about: story, ...given }).catch(failure("story_bar"));
    });
    const node = text("div", "", "story-bar");
    node.setAttribute("role", "group");
    node.setAttribute("aria-label", "End of the story");
    const slot = text("div", "", "bar-slot");
    if (gist)
        slot.append(explainBack(model, gist));
    const skip = pressable(text("button", "Skip", "btn quiet small bar-skip"), null);
    hint(skip, `Skip this bar (key ${SKIP_KEY.toUpperCase()})`);
    skip.addEventListener("click", () => {
        model.skip();
        paint();
    });
    node.append(slot, skip);
    const paint = () => {
        node.hidden = model.closed();
    };
    paint();
    const bar = {
        node,
        slot,
        offer: () => {
            current = bar;
        },
        key: (found) => {
            if (!found || model.closed())
                return false;
            model.skip();
            paint();
            return true;
        },
    };
    return bar;
}
function explainBack(model, gist) {
    const box = text("div", "", "bar-explain");
    const field = document.createElement("input");
    field.className = "field bar-line";
    field.type = "text";
    field.maxLength = LINE_MAX;
    field.name = "explain-back";
    field.autocomplete = "off";
    field.placeholder = "Say it back in one line…";
    field.dataset.key = "explain-back";
    hint(field, "Optional: say the story back in your own words, then Enter compares it with its gist");
    field.setAttribute("aria-label", "Say this story back in one line");
    onEnter(field, () => {
        if (model.explain(field.value))
            box.replaceChildren(...compared(model, gist));
    });
    box.append(field);
    return box;
}
function compared(model, gist) {
    const said = text("p", model.explained() ?? "", "bar-said");
    const against = text("p", "", "bar-gist");
    against.append(text("span", "Gist", "bar-gist-label"), document.createTextNode(` ${gist}`));
    const marks = text("fieldset", "", "bar-marks");
    const name = `bar-mark-${++bars}`;
    marks.append(text("legend", "How close was your line?", "bar-marks-legend"));
    for (const { mark, label } of MARKS) {
        const choice = text("label", "", "bar-mark");
        const radio = document.createElement("input");
        radio.type = "radio";
        radio.name = name;
        radio.value = mark;
        radio.addEventListener("change", () => {
            if (radio.checked)
                model.mark(mark);
        });
        choice.append(radio, text("span", label, "bar-mark-word"));
        marks.append(choice);
    }
    return [said, against, marks];
}
export function barKeyDown(event, typing) {
    if (!current?.node.isConnected || current.node.hidden || current.node.offsetParent === null)
        return false;
    return current.key(barKey(event, typing));
}
