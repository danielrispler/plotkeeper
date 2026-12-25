import { parseMap } from "./map-model.js";
import { plural } from "./words.js";
export const statusWords = {
    ratified: "Ratified",
    accepted: "Accepted",
    overturned: "Overturned",
    "not-yet": "Not yet ratified",
};
export function sheetPending(pending, part, links) {
    const laws = new Map();
    const found = new Map();
    for (const item of pending) {
        if (item.kind === "law" && !laws.has(item.id))
            laws.set(item.id, item.pr);
        if (item.kind === "link" && !found.has(item.id))
            found.set(item.id, item.pr);
    }
    return { laws, links: links.flatMap((link) => {
            const pr = found.get(link.id);
            return (link.from === part || link.to === part) && pr !== undefined ? [{ ...link, pr }] : [];
        }) };
}
const list = (patterns) => (patterns.length ? patterns.join(", ") : null);
export function detailLines(detail) {
    if (!detail)
        return [];
    const lines = [];
    const words = (label, text, code = false) => {
        if ((text.before || null) !== (text.after || null))
            lines.push(code ? { label, ...text, code } : { label, ...text });
    };
    const paths = (label, added, removed) => {
        if (added.length || removed.length)
            lines.push({ label, before: list(removed), after: list(added), code: true });
    };
    if (detail.of === "link") {
        if (detail.direction)
            words("Direction", detail.direction);
        words("Kind", detail.kind, true);
        words("Reason", detail.reason);
        return lines;
    }
    words("Name", detail.name);
    words("Caption", detail.caption);
    words("Purpose", detail.purpose);
    if (detail.of === "zone")
        return lines;
    words("Zone", detail.zone);
    paths("Paths", detail.paths_added, detail.paths_removed);
    for (const held of detail.holds) {
        words(`Holds ${held.name}`, held.text);
        paths(`${held.name}: paths`, held.paths_added, held.paths_removed);
    }
    return lines;
}
function newText(detail) {
    if (!detail)
        return "";
    if (detail.of === "link") {
        if (detail.kind.after === null)
            return "";
        return `, kind ${detail.kind.after || "none"}${detail.reason.after ? `, reason “${detail.reason.after}”` : ""}`;
    }
    if (detail.purpose.after === null)
        return "";
    const held = detail.of === "part" ? detail.holds.filter((h) => h.text.after !== null).map((h) => h.name) : [];
    return `${detail.purpose.after ? `, purpose: “${detail.purpose.after}”` : ""}${held.length ? `, and it holds ${held.join(", ")}` : ""}`;
}
const siteLabel = (site) => (site.line ? `${site.file}:${site.line}` : site.file);
export function evidenceLine(evidence) {
    const [first, ...rest] = evidence?.sites ?? [];
    if (!first)
        return null;
    return { site: siteLabel(first), more: rest.length ? `(+${counted(rest)})` : null };
}
const counted = (sites) => `${plural(sites.length, "import")} across ${plural(new Set(sites.map((site) => site.file)).size, "file")}`;
const short = (head) => head.slice(0, 7);
export function siteDrawer(snippet, head) {
    const block = { label: snippet.file, code: snippet.lines.join("\n"), jumps: [], first: snippet.first };
    return {
        title: siteLabel(snippet),
        note: `As the PR's head ${short(head)} holds it`,
        blocks: [snippet.line ? { ...block, mark: snippet.line } : block],
        jumps: [],
    };
}
export function sitesDrawer(row, open) {
    const sites = row.evidence?.sites ?? [];
    return {
        title: `Imports behind ${row.text}`,
        note: `${counted(sites)}, as the PR's head ${short(row.evidence?.head ?? "")} holds them`,
        blocks: [],
        jumps: [],
        picks: sites.map((site) => ({ label: siteLabel(site), title: "Show this import's code", open: () => open(site) })),
    };
}
export const stopped = (words) => {
    const said = words.trimEnd();
    return !said || /[.!?…]["'”’)\]`]*$/.test(said) ? said : `${said}.`;
};
const kindWords = { part: "part", zone: "zone", actor: "outside actor", link: "link", law: "law", flow: "flow", decision: "decision" };
export function overturnPrompt(row, branch) {
    const where = branch ? `PR #${row.pr} (branch ${branch})` : `PR #${row.pr}`;
    if (row.kind === "still-true") {
        const item = row.item ?? row.id;
        const why = row.flags?.length ? ` The map text review flagged it: ${row.flags.join(" ")}` : "";
        return `In ${where}, I overturn the map text ${item}: “${row.text}”, which the PR left unchanged.${why} Correct the map text to what the code does, or the code when the text states the intent, and tell me what you changed.`;
    }
    const what = row.kind === "decision"
        ? `the decision ${row.id}: “${row.text}”`
        : `the ${kindWords[row.kind] ?? row.kind} ${row.id}${row.change ? ` (${row.change})` : ""}: “${row.text}”${newText(row.detail)}`;
    const sites = row.evidence?.sites ?? [];
    const imports = sites.length ? ` Its imports at the PR's head: ${sites.map(siteLabel).join(", ")}.` : "";
    const flagged = row.flags?.length ? ` The map text review flagged it: ${row.flags.join(" ")}` : "";
    return `In ${where}, I overturn ${stopped(what)}${imports}${flagged} Undo it and tell me what you changed.`;
}
export async function copyOverturn(prompt, writeText) {
    if (!writeText)
        return "manual";
    try {
        await writeText(prompt);
        return "copied";
    }
    catch {
        return "manual";
    }
}
export function overturnReport(outcome, prompt) {
    return outcome === "copied"
        ? { line: "Prompt copied, paste it into your agent", manual: null }
        : { line: "Copy this prompt and paste it into your agent", manual: prompt };
}
export async function decideWith(overturn, copy, record) {
    const copied = overturn ? copy() : null;
    await record();
    return copied === null ? null : await copied;
}
export function noteFor(last, project, holds) {
    return last && last.project === project && holds(last) ? last : null;
}
export const ratifyStep = (rows, on = [], guard = false, head = false) => {
    const step = { k: "Ratify", on, hops: [], law: null, covered_by: null, list: [], risks: [], fig: null, check: null, cites: [], flags: [] };
    if (rows.length)
        return { ...step, h: "Accept or overturn", b: "What this PR changed or decided, and map text the review doubts. Nothing waits on this." };
    if (guard)
        return { ...step, h: "Guard with a law", b: "This PR fixed a bug and left no law behind it." };
    return head ? { ...step, h: "The map at this head", b: "Nothing here to accept or overturn." } : null;
};
export const newLawOf = (patch, pr) => patch.guards === pr && !!patch.text;
export function shownGuard(stored, map) {
    if (!stored.guard || !map)
        return null;
    if (map.law_patches?.some((patch) => newLawOf(patch, stored.pr)))
        return stored.guard;
    const doc = map.source === null ? null : parseMap(map.source);
    return doc?.ok && doc.laws.length ? stored.guard : null;
}
export const briefRatify = (stored, rows, review, on, map) => rows === null ? null : ratifyStep(rows.filter((row) => row.status !== "ratified"), on, !!shownGuard(stored, map), headBrings(stored.map_problems, review) || !!mapLooseningLine(stored.loosenings));
export function sheetLinkItem(link, pr) {
    const detail = { of: "link", kind: { before: null, after: link.kind ?? "" }, reason: { before: null, after: link.reason ?? "" } };
    return { pr, kind: "link", id: link.id, text: `${link.from} to ${link.to}`, change: "", detail };
}
export const mapCheckLine = (problems) => problems?.length ? `The map check fails at this head: ${problems.length} ${problems.length === 1 ? "problem" : "problems"}` : null;
export function mapLooseningLine(loosenings) {
    const problems = loosenings?.filter((l) => !l.owners.length).map((l) => l.problem) ?? [];
    return problems.length ? `The map change made the check pass: ${problems.join(" · ")}` : null;
}
export function rowLoosenings(loosenings, row) {
    return loosenings?.filter((l) => l.owners.some((owner) => owner.kind === row.kind && owner.id === row.id)).map((l) => l.problem) ?? [];
}
const reviewPrefixes = { part: ["part"], zone: ["zone"], link: ["link"], law: ["law"] };
const fieldWords = { name: "Name", purpose: "Purpose", caption: "Caption", reason: "Reason", text: "Text" };
export function reviewFlags(review, row) {
    const prefixes = row.kind === "part" ? ["part", "held"] : (reviewPrefixes[row.kind] ?? []);
    const holds = row.detail?.of === "part" ? row.detail.holds : [];
    return (review?.items ?? []).flatMap((item) => {
        const at = item.id.indexOf(":");
        const slash = item.id.lastIndexOf("/");
        if (!item.flagged || at < 0 || slash < at)
            return [];
        const [kind, id, field] = [item.id.slice(0, at), item.id.slice(at + 1, slash), item.id.slice(slash + 1)];
        if (!prefixes.includes(kind) || id !== row.id)
            return [];
        const label = kind === "held" ? `Holds ${holds[Number(field) - 1]?.name ?? `item ${field}`}` : (fieldWords[field] ?? field);
        const cites = item.cites.length ? ` See ${item.cites.join(", ")}.` : "";
        return [`${label} (${item.verdict}): ${stopped(item.why)}${cites}`];
    });
}
export const stillTrueRows = (review, pr, here = new Map()) => (review?.still_true ?? [])
    .filter((flag) => !flag.decided || here.has(flag.ratify_id))
    .map((flag) => ({ pr, kind: "still-true", id: flag.ratify_id, text: flag.text, change: "", status: here.get(flag.ratify_id) ?? "not-yet", detail: null }));
export const stillTrueFlags = (flag) => [`Unchanged text (${flag.verdict}): ${stopped(flag.why)}${flag.cites.length ? ` See ${flag.cites.join(", ")}.` : ""}`];
export function reviewLine(review) {
    if (!review || (!review.changed && review.state !== "failed"))
        return null;
    const left = review.left_out ?? 0;
    if (review.state === "idle")
        return { line: left ? `${left} left out for an id the review does not take` : null, start: "Review map text" };
    if (review.state === "reviewing")
        return { line: "Reviewing map text…", start: null };
    if (review.state === "failed")
        return { line: review.line ? `Map text review failed: ${review.line}` : "Map text review failed", start: "Run again" };
    const out = left ? `, ${left} left out for an id it does not take` : "";
    return { line: `Map text review: ${review.checked} checked, ${review.flagged} flagged${out}`, start: null };
}
export const headBrings = (problems, review) => !!mapCheckLine(problems) || review?.state === "failed" || (!!review?.changed && ["reviewing", "idle"].includes(review.state)) || (review?.flagged ?? 0) > 0 || (review?.left_out ?? 0) > 0;
