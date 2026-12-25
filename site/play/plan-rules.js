import { absolutePath, pathUnder } from "./paths.js";
const PROGRAMS = /^(?:cargo|npm|npx|pnpm|yarn|bun|node|python|python3|make|go|git|gh|curl|open|plotkeeper)(?:\s|$)/;
const SHELLS = new Set(["", "bash", "sh", "zsh", "shell", "console"]);
const CHECK_TITLE = /^(?:verification|verify|testing|tests?|checks?)\b/i;
const CHANGES = /\binstead\b|\brather than\b/i;
function sections(markdown) {
    const preamble = [];
    const all = [];
    let fence = false;
    for (const line of markdown.split("\n")) {
        if (/^\s*```/.test(line))
            fence = !fence;
        const h = fence ? null : line.match(/^(#{1,3}) (.*)/);
        if (h?.[1] === "#")
            continue;
        if (h) {
            all.push({ title: (h[2] ?? "").trim(), lines: [] });
            continue;
        }
        (all.at(-1)?.lines ?? preamble).push(line);
    }
    return { preamble, sections: all };
}
function blocks(lines) {
    const items = [];
    const fenced = [];
    const outside = [];
    let open = null;
    let para = [];
    const endPara = () => {
        const text = para.join(" ").replace(/\s+/g, " ").trim();
        if (text)
            for (const s of text.split(/(?<=[.!?])\s+(?=[A-Z(`])/))
                items.push({ text: s, prose: true });
        para = [];
    };
    for (const line of lines) {
        const f = line.match(/^\s*```\s*(\S*)/);
        if (f) {
            if (open) {
                fenced.push(open);
                open = null;
            }
            else {
                endPara();
                open = { lang: (f[1] ?? "").toLowerCase(), lines: [] };
            }
            continue;
        }
        if (open) {
            open.lines.push(line);
            continue;
        }
        outside.push(line);
        const b = line.match(/^[-*] (.*)/);
        if (b) {
            endPara();
            items.push({ text: (b[1] ?? "").trim(), prose: false });
        }
        else if (!line.trim())
            endPara();
        else {
            const last = items.at(-1);
            if (/^\s/.test(line) && last && !last.prose && !para.length)
                last.text += ` ${line.trim()}`;
            else
                para.push(line);
        }
    }
    endPara();
    if (open)
        fenced.push(open);
    return { items, fenced, outside: outside.join("\n") };
}
function fileOf(code, root) {
    if (/\s/.test(code) || !code.includes("/") || code.includes("://"))
        return null;
    const path = code.replace(/:\d+(?:-\d+)?$/, "");
    if (!path.endsWith("/") && !/\.[A-Za-z0-9]+$/.test(path.slice(path.lastIndexOf("/") + 1)))
        return null;
    return absolutePath(path) ? pathUnder(path, root) : path;
}
const inlineCode = (text) => [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1] ?? "");
const unique = (xs) => [...new Set(xs)];
function stepOf(title, lines, root) {
    const { items, fenced, outside } = blocks(lines);
    const codes = inlineCode(outside);
    const runs = unique([
        ...codes.filter((c) => PROGRAMS.test(c)),
        ...fenced.filter((b) => SHELLS.has(b.lang)).flatMap((b) => b.lines.map((l) => l.trim()).filter(Boolean)),
    ]);
    const files = unique(codes.map((c) => fileOf(c, root)).filter((f) => f !== null));
    const code = fenced.filter((b) => !SHELLS.has(b.lang)).map((b) => ({ lang: b.lang, text: b.lines.join("\n").trim() }));
    const text = lines.join("\n").trim();
    const base = { runs, files, code, text };
    if (CHECK_TITLE.test(title))
        return { title, lead: null, points: [], changes: [], checks: items.map((i) => i.text), ...base };
    const lead = items.find((i) => i.prose) ?? items[0];
    const rest = items.filter((i) => i !== lead).map((i) => i.text);
    return {
        title,
        lead: lead?.text ?? null,
        points: rest.filter((t) => !CHANGES.test(t)),
        changes: rest.filter((t) => CHANGES.test(t)),
        checks: [],
        ...base,
    };
}
export function planRules(markdown, where) {
    const { root } = where;
    const found = sections(markdown);
    const hasText = (lines) => lines.some((l) => l.trim());
    const steps = [];
    if (hasText(found.preamble))
        steps.push(stepOf("Overview", found.preamble, root));
    let listed = [];
    for (const s of found.sections) {
        if (/^files to modify$/i.test(s.title))
            listed = stepOf(s.title, s.lines, root).files;
        else if (hasText(s.lines))
            steps.push(stepOf(s.title.replace(/^\d+\.\s*/, ""), s.lines, root));
    }
    const named = new Set(steps.flatMap((s) => s.files));
    return { steps, alsoNamed: listed.filter((f) => !named.has(f)) };
}
const fourWords = (text) => {
    const words = text.toLowerCase().replace(/[^a-z0-9 ]+/g, " ").split(/\s+/).filter(Boolean);
    const grams = new Set();
    for (let i = 0; i + 4 <= words.length; i++)
        grams.add(words.slice(i, i + 4).join(" "));
    return grams;
};
export function namedInStep(lawText, stepText) {
    const step = fourWords(stepText);
    return [...fourWords(lawText)].some((g) => step.has(g));
}
