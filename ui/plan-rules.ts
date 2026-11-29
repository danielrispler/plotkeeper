// The plan view's rules (spec #892, "The rules (no model)"): a plan's Markdown to steps, by rules only. Nothing draws
// it yet; the plan-view ticket (#899) does. Run its tests with `npm test`.

/** A fenced block in a language that is not a shell's, shown as a code block of its step. */
type PlanCode = { lang: string; text: string };

type PlanStep = {
  title: string;
  /** The step's first sentence; null for a checks step. */
  lead: string | null;
  points: string[];
  /** "Changes how it works": sentences with "instead" or "rather than". */
  changes: string[];
  runs: string[];
  checks: string[];
  /** File candidates, relative to the checkout; the server decides which are files. */
  files: string[];
  code: PlanCode[];
  /** The step's raw Markdown, for `namedInStep`. */
  text: string;
};

export type PlanRules = {
  steps: PlanStep[];
  /** "Files to modify" files that no step names. */
  alsoNamed: string[];
};

const PROGRAMS = /^(?:cargo|npm|npx|pnpm|yarn|bun|node|python|python3|make|go|git|gh|curl|open|plotkeeper)(?:\s|$)/;
const SHELLS = new Set(["", "bash", "sh", "zsh", "shell", "console"]);
const CHECK_TITLE = /^(?:verification|verify|testing|tests?|checks?)\b/i;
const CHANGES = /\binstead\b|\brather than\b/i;

type Section = { title: string; lines: string[] };
type Item = { text: string; prose: boolean };

/** Splits at `##` and `###` headings outside fenced blocks. `preamble` is the text before the first one. */
function sections(markdown: string): { preamble: string[]; sections: Section[] } {
  const preamble: string[] = [];
  const all: Section[] = [];
  let fence = false;
  for (const line of markdown.split("\n")) {
    if (/^\s*```/.test(line)) fence = !fence;
    const h = fence ? null : line.match(/^(#{1,3}) (.*)/);
    if (h?.[1] === "#") continue;
    if (h) {
      all.push({ title: (h[2] ?? "").trim(), lines: [] });
      continue;
    }
    (all.at(-1)?.lines ?? preamble).push(line);
  }
  return { preamble, sections: all };
}

/** Separates a section's text into its prose and bullets (in order) and its fenced blocks. */
function blocks(lines: string[]): { items: Item[]; fenced: { lang: string; lines: string[] }[]; outside: string } {
  const items: Item[] = [];
  const fenced: { lang: string; lines: string[] }[] = [];
  const outside: string[] = [];
  let open: { lang: string; lines: string[] } | null = null;
  let para: string[] = [];
  const endPara = () => {
    const text = para.join(" ").replace(/\s+/g, " ").trim();
    if (text) for (const s of text.split(/(?<=[.!?])\s+(?=[A-Z(`])/)) items.push({ text: s, prose: true });
    para = [];
  };
  for (const line of lines) {
    const f = line.match(/^\s*```\s*(\S*)/);
    if (f) {
      if (open) {
        fenced.push(open);
        open = null;
      } else {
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
    } else if (!line.trim()) endPara();
    else {
      const last = items.at(-1);
      if (/^\s/.test(line) && last && !last.prose && !para.length) last.text += ` ${line.trim()}`;
      else para.push(line);
    }
  }
  endPara();
  if (open) fenced.push(open);
  return { items, fenced, outside: outside.join("\n") };
}

/** A path candidate from inline code, relative to the checkout; null when it is not one or lies outside it. */
function fileOf(code: string, root: string, home: string): string | null {
  if (/\s/.test(code) || !code.includes("/") || code.includes("://")) return null;
  const path = code.replace(/:\d+(?:-\d+)?$/, "");
  if (!path.endsWith("/") && !/\.[A-Za-z0-9]+$/.test(path.slice(path.lastIndexOf("/") + 1))) return null;
  const abs = path.startsWith("~/") ? `${home.replace(/\/$/, "")}/${path.slice(2)}` : path;
  if (!abs.startsWith("/")) return abs;
  const base = `${root.replace(/\/$/, "")}/`;
  return abs.startsWith(base) ? abs.slice(base.length) : null;
}

const inlineCode = (text: string): string[] => [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1] ?? "");
const unique = (xs: string[]): string[] => [...new Set(xs)];

function stepOf(title: string, lines: string[], root: string, home: string): PlanStep {
  const { items, fenced, outside } = blocks(lines);
  const codes = inlineCode(outside);
  const runs = unique([
    ...codes.filter((c) => PROGRAMS.test(c)),
    ...fenced.filter((b) => SHELLS.has(b.lang)).flatMap((b) => b.lines.map((l) => l.trim()).filter(Boolean)),
  ]);
  const files = unique(codes.map((c) => fileOf(c, root, home)).filter((f): f is string => f !== null));
  const code = fenced.filter((b) => !SHELLS.has(b.lang)).map((b) => ({ lang: b.lang, text: b.lines.join("\n").trim() }));
  const text = lines.join("\n").trim();
  const base = { runs, files, code, text };
  if (CHECK_TITLE.test(title)) return { title, lead: null, points: [], changes: [], checks: items.map((i) => i.text), ...base };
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

/**
 * The plan's steps and its "Also named" files. `root` is the session's checkout and `home` the home folder; absolute
 * and `~/` paths become relative to `root`.
 */
export function planRules(markdown: string, where: { root: string; home: string }): PlanRules {
  const { root, home } = where;
  const found = sections(markdown);
  const hasText = (lines: string[]) => lines.some((l) => l.trim());
  const steps: PlanStep[] = [];
  if (hasText(found.preamble)) steps.push(stepOf("Overview", found.preamble, root, home));
  let listed: string[] = [];
  for (const s of found.sections) {
    if (/^files to modify$/i.test(s.title)) listed = stepOf(s.title, s.lines, root, home).files;
    else if (hasText(s.lines)) steps.push(stepOf(s.title.replace(/^\d+\.\s*/, ""), s.lines, root, home));
  }
  const named = new Set(steps.flatMap((s) => s.files));
  return { steps, alsoNamed: listed.filter((f) => !named.has(f)) };
}

const fourWords = (text: string): Set<string> => {
  const words = text.toLowerCase().replace(/[^a-z0-9 ]+/g, " ").split(/\s+/).filter(Boolean);
  const grams = new Set<string>();
  for (let i = 0; i + 4 <= words.length; i++) grams.add(words.slice(i, i + 4).join(" "));
  return grams;
};

/** A law is "named in the plan" when its text and the step's share four words in a row (lowercased, punctuation dropped). */
export function namedInStep(lawText: string, stepText: string): boolean {
  const step = fourWords(stepText);
  return [...fourWords(lawText)].some((g) => step.has(g));
}
