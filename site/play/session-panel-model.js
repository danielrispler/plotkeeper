import { plural, withoutAgentSays } from "./words.js";
const BACKGROUND = "a background command";
const RECENT = 5;
const MAX_PARTS = 3;
const plain = (words) => withoutAgentSays(words)
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(?<![\p{L}\p{M}\p{N}_])(_{1,2})([^\s_](?:[^_\n]*[^\s_])?)\1(?![\p{L}\p{M}\p{N}_])/gu, "$2")
    .replace(/[`*]+/g, "").replace(/^#+\s*/, "").replace(/\s+/g, " ").trim();
export function groupsOf(turns, indexes) {
    const out = [];
    for (const i of [...indexes].sort((a, b) => a - b)) {
        const last = out.at(-1);
        if (turns[i]?.wake_up && last)
            last.wakes.push(i);
        else
            out.push({ lead: i, wakes: [] });
    }
    return out;
}
export function wakeNames(agents, turn) {
    const [, many, list] = /^worker(s?) (.+) returned$/.exec(turn.prompt) ?? [];
    if (!list)
        return [BACKGROUND];
    const named = agents.filter((agent) => agent.name !== agent.id.slice(0, 5)).sort((a, b) => b.name.length - a.name.length);
    if (!many)
        return [named.some((agent) => agent.name === list) ? list : BACKGROUND];
    const out = [];
    let rest = list;
    while (rest) {
        const name = named.find((agent) => rest === agent.name || rest.startsWith(`${agent.name}, `) || rest.startsWith(`${agent.name} and `))?.name;
        const end = name?.length ?? [", ", " and "].map((sep) => rest.indexOf(sep)).filter((at) => at >= 0).reduce((a, b) => Math.min(a, b), rest.length);
        out.push(name ?? BACKGROUND);
        rest = rest.slice(end).replace(/^(, | and )/, "");
    }
    return out;
}
export function cameBack(agents, turns) {
    const named = new Map();
    let commands = 0;
    for (const turn of turns)
        for (const name of wakeNames(agents, turn)) {
            if (name === BACKGROUND)
                commands++;
            else
                named.set(name, (named.get(name) ?? 0) + 1);
        }
    return [...[...named].map(([n, k]) => (k > 1 ? `${n} ×${k}` : n)), ...(commands ? [plural(commands, "background command")] : [])];
}
export function snapshotOf(count, seenAtSelection) {
    const recent = seenAtSelection <= 0;
    const from = recent ? Math.max(0, count - RECENT) : Math.min(seenAtSelection, count);
    const range = (a, b) => Array.from({ length: b - a }, (_, i) => a + i);
    return { shown: range(from, count), earlier: range(0, from), recent };
}
export function partRows(turns, base, lit, lines) {
    const byPart = new Map();
    turns.forEach((turn, index) => {
        for (const file of turn.files?.files ?? [])
            for (const part of lit(litOf([turn], (path) => path === file.path)))
                byPart.set(part, [...(byPart.get(part) ?? []), { index, path: file.path }]);
    });
    const hasBase = base > 0;
    const changedSince = (part) => hasBase && (byPart.get(part) ?? []).some((f) => f.index >= base);
    const before = (part) => (byPart.get(part) ?? []).some((f) => f.index < base);
    const last = (part) => Math.max(...(byPart.get(part) ?? []).map((f) => f.index));
    const order = [...byPart.keys()].sort((a, b) => Number(changedSince(b)) - Number(changedSince(a)) || last(b) - last(a));
    const rows = order.map((part) => {
        const found = byPart.get(part) ?? [];
        const files = [...new Set(found.map((f) => f.path))];
        const written = lines.find((one) => one.part === part);
        const said = written ? plain(written.line) : "";
        const names = files.slice(0, 2).map((p) => p.split("/").at(-1) ?? p);
        const recent = changedSince(part);
        return {
            part,
            mark: recent && !before(part) ? "◆" : "●",
            recent,
            files,
            line: said || `${plural(files.length, "file")} changed: ${names.join(", ")}${files.length > 2 ? ", …" : ""}`,
            made: !said,
            stale: Boolean(said) && last(part) > (written?.turn ?? 0),
            from: Math.min(...found.map((f) => f.index)),
            to: last(part),
        };
    });
    return { rows: rows.slice(0, MAX_PARTS), more: Math.max(0, rows.length - MAX_PARTS) };
}
export const partAnchor = (row) => ({ kind: "part", part: row.part, from: row.from, to: row.to });
export function rowLine(given) {
    const { headline, prompt, wake, back, parts, files } = given;
    if (headline && plain(headline))
        return { words: plain(headline), made: false };
    if (wake)
        return { words: `${back.join(", ")} came back${parts.length ? ` · changed ${parts.join(", ")}` : ""}`, made: true };
    if (parts.length)
        return { words: `Changed ${parts.join(", ")} · ${plural(files, "file")}`, made: true };
    const asked = plain(prompt.split("\n")[0] ?? "");
    return { words: asked ? `You: “${asked}”` : "No changes", made: true };
}
export function litOf(turns, keep = () => true) {
    const files = new Map();
    for (const turn of turns)
        for (const file of turn.files?.files ?? [])
            if (keep(file.path))
                files.set(file.path, file);
    const last = turns.at(-1);
    return { files: { files: [...files.values()], merged: 0 }, started_at: last?.started_at ?? 0, ended_at: last?.ended_at ?? null };
}
export const groupLit = (turns, group) => litOf([group.lead, ...group.wakes].map((i) => turns[i]).filter((turn) => turn !== undefined));
export function turnCardOf(summary, said) {
    const stored = summary?.summary;
    const line = said.headline ? plain(said.headline) : "";
    const marked = said.headline !== null && withoutAgentSays(said.headline) !== said.headline;
    const did = stored?.did ?? null;
    const notDone = said.body.filter((line) => line.kind === "open").map((line) => plain(line.text)).filter(Boolean);
    const counts = [];
    if (did?.length)
        counts.push(`Agent did ${plural(did.length, "thing")}`);
    if (notDone.length)
        counts.push(`${notDone.length} not done`);
    return {
        headline: line ? `${marked ? "Agent says: " : ""}${line}` : null,
        next: stored?.next ?? null,
        did,
        notDone,
        workLine: counts.join(" · ") || null,
        prompts: stored?.prompts ?? null,
    };
}
