import { hint } from "./dom.js";
const entities = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
const escapeHtml = (text) => text.replace(/[&<>"']/g, (c) => entities[c] ?? c);
const opens = (target) => `Open ${target} in a new tab`;
const create = (inline) => new marked.Marked({
    gfm: true,
    renderer: {
        ...(inline ? { br: () => " " } : {}),
        html: ({ text, block }) => (block ? `<p>${escapeHtml(text)}</p>` : escapeHtml(text)),
        image: ({ text }) => escapeHtml(text),
        link({ href, tokens }) {
            const inner = this.parser.parseInline(tokens);
            return !inline && /^https?:\/\//i.test(href) ? `<a href="${escapeHtml(href)}" target="_blank" rel="noopener noreferrer">${inner}</a>` : inner;
        },
    },
});
let renderer;
let inlineRenderer;
export const markdown = (text) => {
    renderer ??= create(false);
    return renderer.parse(text, { async: false });
};
export const inlineMarkdown = (text) => {
    inlineRenderer ??= create(true);
    return inlineRenderer.parseInline(text, { async: false });
};
function drawn(tag, html, className) {
    const node = document.createElement(tag);
    node.className = className;
    node.dir = "auto";
    node.innerHTML = html;
    for (const link of node.querySelectorAll("a[href]"))
        hint(link, opens(link.getAttribute("href") ?? ""));
    return node;
}
export const rendered = (tag, text, className = "") => drawn(tag, markdown(text), `markdown ${className}`.trim());
export const renderedInline = (tag, text, className = "") => drawn(tag, inlineMarkdown(text), className);
