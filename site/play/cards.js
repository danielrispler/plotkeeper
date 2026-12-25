import { glyphOnly, hint, keyed, pressable, prose, text } from "./dom.js";
export function briefSlots(cards) {
    const slots = [];
    if (cards.open.length)
        slots.push({ title: "Open", lines: cards.open.map((item) => item.text) });
    if (cards.design.length)
        slots.push({ title: "Design so far", lines: cards.design.map((line) => line.text), cites: cards.design.map((line) => line.cite) });
    return slots;
}
function citation(id, open) {
    const button = keyed(pressable(text("button", "", "cite"), null, () => open(id)), `cite ${id}`);
    button.setAttribute("aria-label", "Open the turn it came from");
    hint(button, "Open the turn it came from");
    button.append(glyphOnly("↗"));
    return button;
}
function slotTitle(title) {
    const node = prose("p", title);
    node.className = "slot-title";
    return node;
}
export const briefNodes = (cards, open) => briefSlots(cards).flatMap(({ title, lines, cites }) => [
    slotTitle(title),
    ...lines.map((line, i) => {
        const node = prose("p", line);
        const cite = cites?.[i];
        if (cite)
            node.append(" ", citation(cite, open));
        return node;
    }),
]);
