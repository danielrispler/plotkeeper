// What `snap.mjs` and `all.mjs` share with any other runner of the fixtures: the DevTools calls a page's input request stands for, a PNG
// read into pixels, and the size and the time a fixture is given.
import { inflateSync } from "node:zlib";
import { readmeSize } from "./fixtures-readme.ts";

// Chrome's DevTools Protocol modifier bits.
const ctrl = 2, meta = 4, shift = 8;
// The keys a fixture may press: each a key down and up, with `text` for the keys that type (Enter, Space) so Chrome presses a focused
// button with them as it does in use. Shift+Tab holds Shift (modifier 8) over the Tab.
const keys = {
  Tab: { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 },
  "Shift+Tab": { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, modifiers: shift },
  Enter: { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" },
  Space: { key: " ", code: "Space", windowsVirtualKeyCode: 32, text: " " },
  Escape: { key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 },
  ArrowLeft: { key: "ArrowLeft", code: "ArrowLeft", windowsVirtualKeyCode: 37 },
  ArrowRight: { key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 },
  "Cmd+A": { key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: meta },
  "Ctrl+A": { key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: ctrl },
  ArrowUp: { key: "ArrowUp", code: "ArrowUp", windowsVirtualKeyCode: 38 },
  ArrowDown: { key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 },
};
const pressKey = (name) => {
  // "Composing Enter" is Enter pressed to confirm an input method's word (#461): a composition of "か" is begun in the focused field
  // (`Input.imeSetComposition`), so Chrome reports the key down with `isComposing`, as with a Japanese input method, and the word is
  // committed after it (`Input.insertText`), as the Enter does in use.
  const composing = name === "Composing Enter";
  const key = keys[composing ? "Enter" : name];
  if (!key) throw new Error(`no such key: ${name}; snap presses ${Object.keys(keys).join(", ")} and Composing Enter`);
  const { text, ...rest } = key;
  const pressed = [["Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", ...key }], ["Input.dispatchKeyEvent", { type: "keyUp", ...rest }]];
  if (!composing) return pressed;
  return [["Input.imeSetComposition", { text: "か", selectionStart: 1, selectionEnd: 1 }], ...pressed, ["Input.insertText", { text: "か" }]];
};
const press = (x, y, clickCount = 1) => [
  { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount },
  { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount },
];
// A press at (x, y), a move to (toX, toY) in eight steps with the button held, and the release there; `drag-start` is the press and
// the first four steps, `drag-end` the last four and the release, so the page can act with the button held halfway.
const steps = (x, y, toX, toY, from, to) =>
  Array.from({ length: to - from }, (_, i) => ({ type: "mouseMoved", x: x + ((toX - x) * (from + i + 1)) / 8, y: y + ((toY - y) * (from + i + 1)) / 8, button: "left", buttons: 1 }));
const dragStart = (x, y, toX, toY) => [
  { type: "mouseMoved", x, y },
  { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1 },
  ...steps(x, y, toX, toY, 0, 4),
];
const dragEnd = (x, y, toX, toY) => [...steps(x, y, toX, toY, 4, 8), { type: "mouseReleased", x: toX, y: toY, button: "left", buttons: 0, clickCount: 1 }];
// The pointer's inputs. `move` is the pointer moved to (x, y) with no press, as a hover: a hint then waits its delay, as in use.
const mouse = {
  click: ({ x, y }) => [{ type: "mouseMoved", x, y }, ...press(x, y)],
  dblclick: ({ x, y }) => [{ type: "mouseMoved", x, y }, ...press(x, y, 1), ...press(x, y, 2)],
  move: ({ x, y }) => [{ type: "mouseMoved", x, y }],
  drag: ({ x, y, toX, toY }) => [...dragStart(x, y, toX, toY), ...dragEnd(x, y, toX, toY)],
  "drag-start": ({ x, y, toX, toY }) => dragStart(x, y, toX, toY),
  "drag-end": ({ x, y, toX, toY }) => dragEnd(x, y, toX, toY),
};
/** The input requests a page makes: what follows `/__snap/` in each. */
export const inputNames = new Set(["key", ...Object.keys(mouse)]);
/**
 * The DevTools calls, in order, that a page's input request stands for: `name` is one of `inputNames` and `params` its query. An unknown key throws.
 * @param {string} name
 * @param {URLSearchParams} params
 * @returns {[string, object][]}
 */
export const inputCalls = (name, params) => {
  if (name === "key") return /** @type {[string, object][]} */ (pressKey(params.get("key")));
  const at = Object.fromEntries(["x", "y", "toX", "toY"].map((key) => [key, Number(params.get(key))]));
  const modifiers = (params.get("ctrlKey") === "true" ? ctrl : 0) | (params.get("metaKey") === "true" ? meta : 0) | (params.get("shiftKey") === "true" ? shift : 0);
  return mouse[name](at).map((event) => ["Input.dispatchMouseEvent", { ...event, modifiers }]);
};

// A PNG of 8-bit RGB or RGBA, as Chrome writes them, made into its width and height (4 bytes each) and its RGBA pixels. The page gets the
// pixels, not the PNG: decoding it there runs off the page's thread, and its virtual time races to the end of the budget meanwhile.
export function pixels(png) {
  let at = 8;
  let width, height, kind;
  const packed = [];
  while (at < png.length) {
    const length = png.readUInt32BE(at);
    const type = png.toString("latin1", at + 4, at + 8);
    const data = png.subarray(at + 8, at + 8 + length);
    if (type === "IHDR") [width, height, kind] = [data.readUInt32BE(0), data.readUInt32BE(4), data[9]];
    if (type === "IDAT") packed.push(data);
    at += 12 + length;
  }
  if (png[24] !== 8 || (kind !== 2 && kind !== 6)) throw new Error(`a PNG of depth ${png[24]} and colour type ${kind}`);
  const step = kind === 6 ? 4 : 3;
  const raw = inflateSync(Buffer.concat(packed));
  const row = width * step;
  const out = Buffer.alloc(8 + width * height * 4);
  out.writeUInt32BE(width, 0);
  out.writeUInt32BE(height, 4);
  let previous = new Uint8Array(row);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    const line = Uint8Array.from(raw.subarray(y * (row + 1) + 1, (y + 1) * (row + 1)));
    // The row's filter undone byte by byte; a filter of 0 left the row as it is.
    if (filter !== 0) {
      for (let x = 0; x < row; x++) {
        const left = x >= step ? line[x - step] : 0;
        const up = previous[x];
        line[x] = (line[x] + predict(filter, left, up, x >= step ? previous[x - step] : 0)) & 255;
      }
    }
    for (let x = 0; x < width; x++) {
      const into = 8 + (y * width + x) * 4;
      out[into] = line[x * step];
      out[into + 1] = line[x * step + 1];
      out[into + 2] = line[x * step + 2];
      out[into + 3] = step === 4 ? line[x * step + 3] : 255;
    }
    previous = line;
  }
  return out;
}

// PNG's predictor of a byte from the bytes to its left, above, and above-left, by the row's filter.
function predict(filter, left, up, corner) {
  if (filter === 1) return left;
  if (filter === 2) return up;
  if (filter === 3) return (left + up) >> 1;
  const guess = left + up - corner;
  const toLeft = Math.abs(guess - left);
  const toUp = Math.abs(guess - up);
  const toCorner = Math.abs(guess - corner);
  return toLeft <= toUp && toLeft <= toCorner ? left : toUp <= toCorner ? up : corner;
}

// The README and launch fixtures are drawn at the pictures' size, `readmeSize`. A fixture named `mapSemanticZoom…` is drawn at 1480x820,
// or at 1024x768 when it ends `Narrow`, the sizes the semantic zoom's acceptance names. The other map fixtures and the writer section are drawn at 1900x1180, the rest at snap's default size.
// A fixture named `…Narrow` is drawn at 1000x800, below the 1007 px where the map keeps one overlay open (#385); the map's and the
// writer section's, in the Settings panel over the map (#387), at 1900x1180. A fixture named `…Phone` is drawn at 390x800 and `…Small` at 640x800 (#1047). A fixture named `…Short` is drawn at 1300x700, a short window.
const sizeByName = (name) => (name.startsWith("mapSemanticZoom") ? (name.endsWith("Narrow") ? "1024x768" : "1480x820") : name.startsWith("readme") || name.startsWith("launch") ? readmeSize : name.endsWith("Phone") ? "390x800" : name.endsWith("Small") ? "640x800" : name.endsWith("Narrow") ? "1000x800" : name.endsWith("Short") ? "1300x700" : name.startsWith("map") || name.startsWith("writers") ? "1900x1180" : undefined);
/** The window's size `snap:all` draws a fixture at, `<width>x<height>`; undefined is snap's own default. */
export const sizeOf = (name) => {
  const editWidth = /^mapPermissionEdit(?:Short|Long)(1280|1440)$/.exec(name)?.[1];
  const trayWidth = /^mapTray(?:Closed|Open)(1280|1440)$/.exec(name)?.[1];
  const messageWidth = /^(?:failedSave(?:Closed|Details)|summariesOff(?:Scan)?)(1280|1440)$/.exec(name)?.[1];
  const pageWidth = trayWidth ?? messageWidth ?? /^(?:mapScanCost|mapDraftingNotice)(1280|1440)$/.exec(name)?.[1];
  return pageWidth ? (pageWidth === "1280" ? "1280x720" : "1440x900") : editWidth ? `${editWidth}x900` : sizeByName(name);
};

/**
 * The page's time a fixture may take, in ms: 5 s, and a second more for one with `contrast`, whose pass runs after a script written against
 * the 5 s. A fixture with a long script names its own `budget`. One that sends real input gets a minute at least: each time the page asks
 * whether Chrome has taken an input yet it lets its own time run, so a slow machine spends more of the budget on the same script, and
 * a budget that runs out mid-input leaves Chrome unable to take its screenshot until snap kills it. Unused virtual time costs nothing.
 */
export const budgetOf = (fixture) => Math.max(fixture.budget ?? (fixture.contrast ? 6000 : 5000), fixture.realPointer || fixture.realKeys ? 60000 : 0);
