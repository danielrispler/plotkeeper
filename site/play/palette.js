import { closeButton, cut, element, hint, pressable, text } from "./dom.js";
export function showPalette(entries, run, hasMap = true) {
    const picker = element("palette");
    if (picker.matches(":popover-open")) {
        picker.hidePopover();
        return;
    }
    const back = document.activeElement;
    const choose = (entry) => {
        picker.hidePopover();
        run(entry.binding);
    };
    const close = closeButton("Close the palette", () => picker.hidePopover(), "palette-close");
    const form = document.createElement("form");
    form.className = "new-task";
    const field = Object.assign(document.createElement("input"), { name: "action", autocomplete: "off", placeholder: "Run an action…", spellcheck: false });
    field.classList.add("field");
    field.setAttribute("aria-label", "Run an action");
    const rows = document.createElement("div");
    rows.id = "palette-rows";
    rows.setAttribute("role", "listbox");
    rows.setAttribute("aria-label", "Actions");
    Object.entries({ role: "combobox", "aria-controls": rows.id, "aria-expanded": "true", "aria-autocomplete": "list" }).forEach(([name, value]) => field.setAttribute(name, value));
    form.append(field, close);
    const shown = () => entries.filter(({ binding, title }) => {
        const action = typeof binding === "string" ? binding : binding[0];
        return (hasMap || action !== "studio::PreFlight") && title.toLowerCase().includes(field.value.trim().toLowerCase());
    });
    let highlighted = 0;
    const draw = () => {
        rows.replaceChildren(...shown().map((entry, index) => {
            const button = pressable(document.createElement("button"), null, () => choose(entry));
            button.classList.add("row");
            button.id = `palette-option-${index}`;
            button.tabIndex = -1;
            button.setAttribute("role", "option");
            button.setAttribute("aria-selected", String(index === highlighted));
            hint(button, "Run this action (↩)");
            const line = text("span", "", "l1");
            line.append(cut(text("span", entry.title, "name")), text("span", entry.keys.join("  "), "row-state"));
            button.append(line, ...(entry.note ? [cut(text("span", entry.note, "l2"))] : []));
            return button;
        }));
        const active = rows.children[highlighted];
        if (active)
            field.setAttribute("aria-activedescendant", active.id);
        else
            field.removeAttribute("aria-activedescendant");
    };
    field.addEventListener("input", () => {
        highlighted = 0;
        draw();
    });
    field.addEventListener("keydown", (event) => {
        const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
        if (!by || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey)
            return;
        event.preventDefault();
        highlighted = Math.max(0, Math.min(shown().length - 1, highlighted + by));
        draw();
        rows.children[highlighted]?.scrollIntoView({ block: "nearest" });
    });
    form.addEventListener("submit", (event) => {
        event.preventDefault();
        const entry = shown()[highlighted];
        if (entry)
            choose(entry);
    });
    draw();
    picker.replaceChildren(form, rows);
    picker.onkeydown = (event) => {
        if (event.key === "Escape")
            event.stopPropagation();
    };
    picker.onbeforetoggle = (event) => {
        if (event.newState !== "closed")
            return;
        const now = document.activeElement;
        if (!now || now === document.body || picker.contains(now))
            back?.focus();
    };
    picker.showPopover();
    field.focus();
    return (available) => {
        if (available === hasMap || !picker.matches(":popover-open"))
            return;
        const active = shown()[highlighted];
        hasMap = available;
        highlighted = active ? Math.max(0, shown().indexOf(active)) : 0;
        draw();
    };
}
