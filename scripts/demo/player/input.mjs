// What a visitor's keys, wheel and presses may do to the page (spec #1608, "The player" and "Inside another page"). Each listener stands on
// the window and is the first one there, so the page never hears what is kept from it.

const keys = new Set(["Tab", "Enter", " ", "Escape", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"]);
const keep = (event) => event.stopImmediatePropagation();
const onMap = (event) => event.target instanceof Element && event.target.closest(".map-canvas") !== null;

function onKey(event) {
  if (!keys.has(event.key) || event.ctrlKey || event.metaKey || event.altKey) return keep(event);
  // The page's Escape closes an open hint first, and nobody sees that one was open.
  if (event.key === "Escape") for (const hint of document.querySelectorAll('[popover="hint"]:popover-open')) hint.hidePopover();
}

// In a frame, the page around it keeps its scroll: a wheel never zooms, and a finger that goes up or down scrolls. The product sets
// `touch-action` on the parts too, so everything in the map says so. The bare map drags once it was pressed.
function leaveTheScroll() {
  const style = document.createElement("style");
  style.textContent = ".map-canvas, .map-canvas * { touch-action: pan-y !important }";
  document.head.append(style);
  addEventListener("wheel", keep, { capture: true, passive: true });
  let pressed = false;
  addEventListener("click", (event) => { pressed ||= onMap(event); }, true);
  addEventListener("pointermove", (event) => { if (!pressed && event.buttons && onMap(event)) keep(event); }, true);
}

// A phone's browser bar folds away as one scrolls, and the frame gets higher. The page would frame its map anew each time, so it hears of
// another height only together with another width.
function heedWidthOnly() {
  const height = Object.getOwnPropertyDescriptor(window, "innerHeight").get;
  let [w, h] = [innerWidth, height.call(window)];
  Object.defineProperty(window, "innerHeight", { configurable: true, get: () => h });
  addEventListener("resize", (event) => {
    if (innerWidth === w) return keep(event);
    [w, h] = [innerWidth, height.call(window)];
  }, true);
}

/** `openChange` opens the explanation of the change that is ready, for a visitor, and `openMissed` that of the unread one of the open part. */
export function startInput({ embed, openChange, openMissed }) {
  addEventListener("keydown", onKey, true);
  // The page reads its map again when its window gets the focus, and draws the part anew that the visitor is pressing just then.
  addEventListener("focus", (event) => { if (event.target === window) keep(event); }, true);
  if (embed) {
    leaveTheScroll();
    heedWidthOnly();
  }
  addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    if (event.target.closest(".tray-row[data-pr]")) {
      keep(event);
      return openChange();
    }
    if (event.target.closest(".sheet-catch-up")) {
      keep(event);
      // A key's click has no `detail`.
      return openMissed(!event.detail);
    }
    // Who an agent is, is told by its part: its session's story isn't here.
    const agent = event.target.closest("[data-on-plate]");
    if (!agent) return;
    keep(event);
    agent.closest(".plate, .zone-frame")?.querySelector(".plate-open")?.click();
  }, true);
}
