export function element(id, type) {
    const found = document.getElementById(id);
    if (!found)
        throw new Error(`#${id} is not on the page`);
    const kind = found.constructor.name;
    if (type && !(found instanceof type))
        throw new Error(`#${id} is ${kind}, not ${type.name}`);
    return found;
}
export function text(tag, content, className = "") {
    const node = document.createElement(tag);
    node.className = className;
    node.textContent = content;
    return node;
}
export function pressable(button, pressed, click) {
    button.classList.add("btn");
    button.setAttribute("type", "button");
    if (pressed !== null)
        button.setAttribute("aria-pressed", String(pressed));
    if (click)
        button.addEventListener("click", click);
    return button;
}
