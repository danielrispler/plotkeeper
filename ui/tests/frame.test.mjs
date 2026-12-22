// The quiet frame (danielrispler/Falinks#566): named tokens and one button component. Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

const ui = new URL("../", import.meta.url);
const read = (name) => fs.readFileSync(new URL(name, ui), "utf8");
const scripts = fs.readdirSync(ui).filter((name) => name.endsWith(".ts"));
// A raw size, spacing, duration or colour: pixels, milliseconds, a hex colour or a colour function.
const raw = /\d(\.\d+)?(px|ms)\b|#[0-9a-fA-F]{3,8}\b|\b(rgb|rgba|hsl|hsla)\(/;

test("the token file names sizes, spacing and colours", () => {
  const tokens = read("tokens.css");
  for (const name of ["--size", "--sp-4", "--radius", "--chrome", "--hover", "--focus"]) assert.match(tokens, new RegExp(`${name}:`));
});

test("no style outside the token file uses a raw size, spacing or colour", () => {
  const offending = [
    // Comments go first: they cite issues, such as danielrispler/Falinks#463, which read as colours.
    ...read("style.css").replace(/\/\*[\s\S]*?\*\//g, "").split("\n").map((line) => ["style.css", line]),
    ...read("index.html").split("\n").filter((line) => /style=/.test(line)).map((line) => ["index.html", line]),
    ...scripts.flatMap((name) => read(name).split("\n").map((line, i) => [`${name}:${i + 1}`, line]))
      .filter(([, line]) => /\.style\b|setProperty/.test(line)),
  ].filter(([, line]) => raw.test(line));
  assert.deepEqual(offending, []);
});

test("every button in the page is the button component", () => {
  const buttons = read("index.html").match(/<button[^>]*>/g);
  assert.ok(buttons.length > 10);
  assert.deepEqual(buttons.filter((tag) => !/class="[^"]*\bbtn\b/.test(tag)), []);
});

// shortcut: a line check, not a DOM; a button built over several lines needs `pressable` or "btn" on
// its creating line. Upgrade to a DOM test if a builder outgrows that.
test("every button the scripts build is the button component", () => {
  const built = scripts.flatMap((name) =>
    read(name).split("\n").map((line, i) => [`${name}:${i + 1}`, line])
      .filter(([, line]) => /createElement\("button"\)|(text|prose)\("button"/.test(line)),
  );
  assert.ok(built.length > 10);
  assert.deepEqual(built.filter(([, line]) => !/pressable\(|\bbtn\b/.test(line)), []);
  assert.match(read("elements.ts"), /classList\.add\("btn"\)/);
  // A `className =` after `pressable` would drop the component's class.
  const clobbered = scripts.flatMap((name) => {
    const source = read(name);
    const made = [...source.matchAll(/const (\w+) = pressable\(/g)].map((m) => m[1]);
    return made.filter((variable) => new RegExp(`\\b${variable}\\.className =`).test(source)).map((v) => `${name}: ${v}`);
  });
  assert.deepEqual(clobbered, []);
});

// Spec #1035, "Buttons": one white primary and its light modifier own every `primary` rule, and no rule re-colours a disabled button.
test("the stylesheet has one primary variant, its light modifier, and no disabled override", () => {
  const lines = stripped().split("\n").filter((line) => /\bprimary\b/.test(line));
  assert.ok(lines.length > 0);
  assert.deepEqual(lines.filter((line) => !/^\.btn\.primary(\.light)?(:hover|:active)?(:not\(:disabled, \[aria-disabled="true"\]\))? \{/.test(line)), []);
  const disabled = rules().filter(({ selector }) => /:disabled|\[aria-disabled="true"\]/.test(selector.replace(/:not\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)/g, "")));
  assert.ok(disabled.length > 1);
  assert.deepEqual(disabled.filter(({ selector, own }) => /background|color|opacity/.test(own) && selector !== '.btn:disabled, .btn[aria-disabled="true"]'), []);
});

test("the base button's hover is the selected fill and its press the pressed one", () => {
  const css = read("style.css");
  assert.match(css, /^\.btn:hover:not\([^)]*\) \{ background: var\(--selected\); \}$/m);
  assert.match(css, /^\.btn:active:not\([^)]*\) \{ background: var\(--pressed\); \}$/m);
});

// Spec #1035, "The design system": z-index only through the scale, no spacing token as a radius, one voice in the words.
const stripped = () => read("style.css").replace(/\/\*[\s\S]*?\*\//g, "");
// Every rule's selector and own declarations, over however many lines; a nested rule is one of its own, its selector as written.
const rules = () => {
  const found = [], open = [];
  for (const [, words, mark] of stripped().matchAll(/([^{};]*)([{};])/g)) {
    if (mark === "{") found.push(open[open.push({ selector: words.trim(), own: "" }) - 1]);
    else if (open.length) open.at(-1).own += words.trim() + ";";
    if (mark === "}") open.pop();
  }
  return found;
};

test("z-index is only ever a --z-* token", () => {
  const offending = stripped().split("\n").filter((line) => /z-index\s*:/.test(line))
    .flatMap((line) => [...line.matchAll(/z-index\s*:\s*([^;}]*)/g)].map((m) => m[1].trim()))
    .filter((value) => !/^var\(--z-[a-z0-9-]+\)$/.test(value));
  assert.deepEqual(offending, []);
  const tokens = read("tokens.css");
  for (const name of ["--z-panel", "--z-sheet", "--z-brief", "--z-drawer", "--z-overlay", "--z-micro-world"]) assert.match(tokens, new RegExp(`${name}:`));
});

test("a radius is a radius token, never a spacing one", () => {
  const offending = stripped().split("\n").filter((line) => /radius\s*:[^;}]*var\(--(sp-\d|mark|hair|halo)\)/.test(line));
  assert.deepEqual(offending, []);
});

// shortcut: a string-literal scan, not a parse; a visible string is one that opens with a capital and holds the word, so class names and
// selectors (lower-case or starting with ".") are left out.
test("visible strings say \"could not\", never \"couldn't\", and \"part\", never \"plate\"", () => {
  const found = scripts.flatMap((name) => read(name).replace(/\/\*[\s\S]*?\*\//g, "").split("\n").flatMap((line, i) =>
    line.trim().startsWith("//") ? [] : [...line.matchAll(/"((?:[^"\\]|\\.)*)"|`((?:[^`\\]|\\.)*)`/g)].map((m) => [`${name}:${i + 1}`, m[1] ?? m[2]])))
    .filter(([, literal]) => /couldn['’]t/i.test(literal) || /^[A-Z].*\bplates?\b/.test(literal));
  assert.deepEqual(found, []);
  assert.deepEqual(read("index.html").match(/(?:>|title="|aria-label=")[^<">]*(couldn['’]t|\bplates?\b)[^<"]*/gi) ?? [], []);
});

test("✕ is only the failed-check mark", () => {
  const using = scripts.filter((name) => /✕/.test(read(name).replace(/\/\*[\s\S]*?\*\//g, "").split("\n").filter((l) => !l.trim().startsWith("//")).join("\n")));
  // A failed check in the story, a law's failed test on main and a zone's broken laws; the close button is "×".
  assert.deepEqual(using.sort(), ["map-sheet.ts", "map-zone-sheet.ts", "story.ts"]);
});

test("failure red is the --failed token, and the old name is gone", () => {
  assert.match(read("tokens.css"), /--failed:/);
  assert.doesNotMatch(read("tokens.css") + read("style.css"), /--conflict/);
});
