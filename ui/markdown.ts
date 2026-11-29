// Responses render as Markdown (danielrispler/Falinks#525, decision 21): tables, lists, code and links. The text is
// untrusted and the page can call the server, so raw HTML stays text, only `http(s)` links
// become links, and an image shows its alt text. A line that is itself pressed (an earlier turn's folded line) renders inline, with
// every link its text. marked loads as a plain script from `vendor/`.

import { hint } from "./dom.js";

declare const marked: typeof import("marked");

const entities: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
const escapeHtml = (text: string) => text.replace(/[&<>"']/g, (c) => entities[c] ?? c);

// A link's hover names its target (#220): the page has no status bar to show it. `rendered` gives each link its hint.
const opens = (target: string) => `Open ${target} in a new tab`;

// Built at first use, so modules that import this one load where marked is not (the UI tests). `inline` is for a line that stays one line
// and is itself pressed: every link is its text and a hard break is a space (#827).
const create = (inline: boolean) =>
  new marked.Marked({
    gfm: true,
    renderer: {
      ...(inline ? { br: () => " " } : {}),
      html: ({ text, block }) => (block ? `<p>${escapeHtml(text)}</p>` : escapeHtml(text)),
      image: ({ text }) => escapeHtml(text),
      // An `http(s)` link opens in a new tab; any other link, a file's included, is its text: an agent's Markdown names no checkout, so there is nothing to open it in (editor links are the page's own, `editor-link.ts`).
      link({ href, tokens }) {
        const inner = this.parser.parseInline(tokens);
        return !inline && /^https?:\/\//i.test(href) ? `<a href="${escapeHtml(href)}" target="_blank" rel="noopener noreferrer">${inner}</a>` : inner;
      },
    },
  });
let renderer: ReturnType<typeof create> | undefined;
let inlineRenderer: ReturnType<typeof create> | undefined;

// `text` as safe HTML.
export const markdown = (text: string) => {
  renderer ??= create(false);
  return renderer.parse(text, { async: false });
};

// `text` as safe inline HTML (#820, item E): code, emphasis and the rest of one line's marks, under the same rules, with every link its
// text and no line break, for a line that is itself pressed, as an earlier turn's folded line is.
export const inlineMarkdown = (text: string) => {
  inlineRenderer ??= create(true);
  return inlineRenderer.parseInline(text, { async: false });
};

// An element of `className` showing `html`; its links, which open in a new tab, name their target on hover.
function drawn<K extends keyof HTMLElementTagNameMap>(tag: K, html: string, className: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  node.dir = "auto";
  node.innerHTML = html;
  for (const link of node.querySelectorAll("a[href]")) hint(link as HTMLElement, opens(link.getAttribute("href") ?? ""));
  return node;
}

// An element showing `text` rendered.
export const rendered = <K extends keyof HTMLElementTagNameMap>(tag: K, text: string, className = "") =>
  drawn(tag, markdown(text), `markdown ${className}`.trim());

// An element showing `text` rendered inline, with no links.
export const renderedInline = <K extends keyof HTMLElementTagNameMap>(tag: K, text: string, className = "") => drawn(tag, inlineMarkdown(text), className);
