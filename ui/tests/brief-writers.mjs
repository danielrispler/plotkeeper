// Who writes PR explanations (#1774) as `brief_writers` answers it, for the tests of the pages that say it.
const row = (kind, name, provider, model, effort, found) => ({ kind, name, provider, model, effort, found });
/** Every choice, with those in `found` installed. */
const choices = (found) => [
  row("claude", "Claude Code", "Anthropic", "opus", "low", found.includes("claude")),
  row("claude", "Claude Code", "Anthropic", "sonnet", "medium", found.includes("claude")),
  row("codex", "Codex", "OpenAI", "gpt-6.2-sol", "medium", found.includes("codex")),
];
const CHECKS = { claude: { kind: "claude", name: "Claude Code", provider: "Anthropic" }, codex: { kind: "codex", name: "Codex", provider: "OpenAI" } };
/** The answer with `kind` chosen; `reviewer`: who checks a map's text by itself, none unless given. @returns {any} */
export function writtenBy(kind, found = ["claude", "codex"], reviewer = null) {
  const all = choices(found);
  const by = all.find((each) => each.kind === kind) ?? null;
  return { by, needs: !by ? "another `prBriefs.writer` in settings.json, as this one does not write them." : by.found ? null : `${by.name}, which was not found. Install it, then restart plotkeeper.`, choices: all, reviewer: reviewer && CHECKS[reviewer] };
}
