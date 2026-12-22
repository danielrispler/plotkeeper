/**
 * The page's element `id`, which `index.html` holds; with `type`, checked to be one, so a caller needs no cast. A missing or mistyped
 * element is a broken page, and fails here by its id.
 */
export function element(id: string): HTMLElement;
export function element<T extends HTMLElement>(id: string, type: abstract new () => T): T;
export function element(id: string, type?: abstract new () => HTMLElement): HTMLElement {
  const found = document.getElementById(id);
  if (!found) throw new Error(`#${id} is not on the page`);
  const kind = found.constructor.name;
  if (type && !(found instanceof type)) throw new Error(`#${id} is ${kind}, not ${type.name}`);
  return found;
}

export function text<K extends keyof HTMLElementTagNameMap>(tag: K, content: string, className = ""): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = content;
  return node;
}

/**
 * A button: the one button component (danielrispler/Falinks#566), its type, pressed state and click. Only a real toggle has a pressed
 * state; any other button, a disclosure among them (which says `aria-expanded`), passes null and has no `aria-pressed` (#456). A
 * button whose caller wires its own listeners passes no `click`.
 */
export function pressable<T extends HTMLElement>(button: T, pressed: boolean | null, click?: (event: MouseEvent) => void): T {
  button.classList.add("btn");
  button.setAttribute("type", "button");
  if (pressed !== null) button.setAttribute("aria-pressed", String(pressed));
  if (click) button.addEventListener("click", click);
  return button;
}
