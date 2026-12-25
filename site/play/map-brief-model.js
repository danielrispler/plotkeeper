import { stopped } from "./ratify.js";
export function playlist(brief, chapter, overview) {
    const own = brief.chapters[chapter]?.steps ?? [];
    return overview ? [...brief.overview, ...own] : own;
}
export function storySteps(list) {
    return list.filter((step) => step.k !== "Ratify");
}
export function alsoAt(brief, chapter, step, length) {
    return chapter === brief.chapters.length - 1 && step === length - 1 ? { lines: brief.also, groups: alsoRows(brief.also_groups ?? []) } : { lines: [], groups: [] };
}
const alsoNames = { "no-part": "No part", tests: "Tests", config: "Config/build", docs: "Docs", ignored: "Ignored", other: "Other" };
const tagsIgnored = new Set(["tests", "config", "docs"]);
const many = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
export function alsoRows(groups) {
    return groups
        .filter((group) => group.files.length)
        .map((group) => ({
        kind: group.kind,
        name: alsoNames[group.kind] ?? group.kind,
        counts: `${many(group.files.length, "file")} · ${many(group.lines, "line")}`,
        files: group.files.map((file) => ({ path: file.path, ignored: tagsIgnored.has(group.kind) && file.ignored === true, laws: file.laws ?? [] })),
        paths: group.files.map((file) => file.path),
    }));
}
export function chapterGate(list, fire) {
    let last = false;
    let answered = !list.some((step) => step.check);
    let fired = false;
    const look = () => {
        if (last && answered && !fired) {
            fired = true;
            fire();
        }
    };
    return {
        sawLast: () => {
            last = true;
            look();
        },
        answered: () => {
            answered = true;
            look();
        },
        done: () => fired,
    };
}
export const RATIFY_ALONE = -1;
export function briefPlayer(deps) {
    const left = new Map();
    const carrier = new Map();
    const played = new Set();
    const briefKey = (p) => `${p.project}|${p.pr}|${p.story}|${p.version}`;
    const key = (p) => `${briefKey(p)}|${p.chapter}`;
    let now = null;
    return {
        current: () => now,
        open(project, pr, chapter, story = "", version = "") {
            if (deps.scrubbed())
                deps.backToNow();
            if (now)
                left.set(key(now), now.step);
            const at = { project, pr, chapter, step: 0, story, version };
            const brief = briefKey(at);
            if (chapter !== RATIFY_ALONE && !played.has(brief) && !carrier.has(brief))
                carrier.set(brief, chapter);
            now = { ...at, step: left.get(key(at)) ?? 0, overview: !played.has(brief) && carrier.get(brief) === chapter };
        },
        go(by, length) {
            if (!now)
                return "moved";
            const to = now.step + by;
            if (to >= length) {
                left.delete(key(now));
                if (now.overview) {
                    played.add(briefKey(now));
                    carrier.delete(briefKey(now));
                }
                now = null;
                return "done";
            }
            now = { ...now, step: Math.max(0, to) };
            return "moved";
        },
        close() {
            if (now)
                left.set(key(now), now.step);
            now = null;
        },
        forget(project, pr) {
            for (const each of left.keys())
                if (each.startsWith(`${project}|${pr}|`))
                    left.delete(each);
        },
        clamp(length) {
            if (now && length > 0 && now.step >= length)
                now = { ...now, step: length - 1 };
        },
    };
}
export function latestRequest() {
    let n = 0;
    return {
        begin: () => {
            const mine = ++n;
            return () => mine === n;
        },
        cancel: () => void n++,
    };
}
export function latestReplies() {
    const latest = latestRequest();
    return (request, apply) => {
        const wanted = latest.begin();
        return request.then((got) => {
            if (wanted())
                apply(got);
        });
    };
}
export function briefCamera(box, area, room, max) {
    const left = room.left ?? 0;
    const width = Math.max(1, area.w - left);
    const height = Math.max(1, area.h - room.top - room.bottom);
    const scale = Math.min(width / Math.max(1, box.x1 - box.x0), height / Math.max(1, box.y1 - box.y0), max);
    return { scale, x: left + width / 2 - ((box.x0 + box.x1) / 2) * scale, y: room.top + height / 2 - ((box.y0 + box.y1) / 2) * scale };
}
export const figureSize = { w: 292, h: 150 };
const shape = (kind, x, y, w, h, text = "", tone = "plain") => ({ kind, x, y, w, h, text, tone });
const toneOf = (item) => (item.bad || item.tone === "lost" ? "lost" : item.tone === "live" ? "live" : "plain");
export const figureMax = { states: 6, sequence: 5, compare: 4 };
export function figureShapes(fig) {
    const { w, h } = figureSize;
    if (fig.kind === "states") {
        const out = [shape("frame", 8, 8, w - 16, h - 16, fig.frame ?? "")];
        fig.items.slice(0, figureMax.states).forEach((item, i) => out.push(shape("chip", 18 + (i % 2) * 136, 40 + Math.floor(i / 2) * 34, 120, 26, item.label, toneOf(item))));
        return out;
    }
    if (fig.kind === "sequence") {
        const items = fig.items.slice(0, figureMax.sequence);
        const gap = Math.min(30, (h - 16) / Math.max(1, items.length));
        const chip = Math.min(24, gap - 4);
        const out = [];
        items.forEach((item, i) => {
            const x = 12 + (i * 120) / Math.max(1, items.length - 1);
            const y = 8 + i * gap;
            out.push(shape("chip", x, y, 150, chip, item.label, toneOf(item)));
            if (i < items.length - 1)
                out.push(shape("arrow", x + 10, y + chip, 2, gap - chip));
        });
        return out;
    }
    if (fig.kind === "compare") {
        const out = [shape("text", 10, 6, 118, 18, "before"), shape("text", 164, 6, 118, 18, "after"), shape("arrow", 134, 70, 24, 2)];
        fig.before.slice(0, figureMax.compare).forEach((label, i) => out.push(shape("chip", 10, 30 + i * 30, 118, 24, label)));
        fig.after.slice(0, figureMax.compare).forEach((label, i) => out.push(shape("chip", 164, 30 + i * 30, 118, 24, label, "live")));
        return out;
    }
    return [];
}
export const unconfirmed = (step) => step.flags.length > 0;
const UNCONFIRMED = "not confirmed from the facts";
export const unconfirmedReasons = (flags) => flags.filter((flag) => flag !== UNCONFIRMED);
const kib = (bytes) => (bytes < 1024 ? `${bytes}\u00a0B` : `${Math.round(bytes / 1024)}\u00a0KiB`);
export function commitOnlyLine(kind, pr) {
    const lead = "Written from the commit and diff only";
    if (kind === "no_pr")
        return `${lead}: GitHub has no PR #${pr} in this repository`;
    if (kind === "different_pr")
        return `${lead}: GitHub's #${pr} is another PR`;
    return `${lead}, without the PR's description or linked issue`;
}
export function partialFactsLines(facts, partial, pr = 0) {
    const lines = [];
    if (facts?.commit_only)
        lines.push({ line: commitOnlyLine(facts.commit_only, pr), files: [] });
    const cut = facts?.cut;
    if (cut)
        lines.push({ line: `The diff was cut: ${kib(cut.bytes_sent)} sent, ${kib(cut.bytes_cut)} not`, files: [...cut.files_cut, ...cut.files_partial.map((path) => `${path} (in part)`)] });
    else if (partial)
        lines.push({ line: "The diff was cut", files: [] });
    if (facts?.claim_error)
        lines.push({ line: `The claim check failed: ${facts.claim_error}`, files: [] });
    if (facts?.no_extractor?.length)
        lines.push({ line: `No extractor reads ${facts.no_extractor.join(", ")} files, so their imports are not on the map`, files: [] });
    return lines;
}
export const prTarget = (project, number, landed) => landed ? { project, number, landed } : { project, number };
export function diffArgs(project, view) {
    const ask = { ...prTarget(project, view.brief.pr, view.landed), head: view.brief.head, title: view.brief.brief.title };
    return view.since ? { ...ask, base: view.since } : ask;
}
export function stepCode(list, index, parts) {
    const last = list.some((each) => each.k === "Ratify") ? list[index]?.k === "Ratify" : index === list.length - 1;
    if (last)
        return "all";
    const lit = (list[index]?.on ?? []).filter((id) => parts.has(id));
    return lit.length ? lit : "none";
}
export function citeDrawer(step) {
    return {
        title: step.h,
        note: step.cites.length ? "What this step rests on, as quoted from the facts." : "This step quotes nothing.",
        blocks: step.cites.map((cite) => ({
            label: cite.from,
            code: cite.quote,
            jumps: [],
        })),
        jumps: [],
    };
}
export function pickRun(key) {
    let picked = null;
    let done = false;
    return {
        picked: () => picked,
        tap(i) {
            if (!done)
                picked = picked === i ? null : i;
        },
        ready: () => !done && picked !== null,
        grade() {
            if (picked === null)
                return null;
            done = true;
            return { right: picked === key, key };
        },
        answered: () => done,
    };
}
export function orderRun(key, links) {
    const picked = [];
    let done = false;
    return {
        picked: () => [...picked],
        tap(id) {
            if (done)
                return;
            const at = picked.indexOf(id);
            if (at >= 0)
                picked.splice(at, 1);
            else if (picked.length < key.length)
                picked.push(id);
        },
        ready: () => !done && picked.length === key.length,
        grade() {
            if (picked.length < key.length)
                return null;
            done = true;
            const wrong = picked.filter((id, i) => id !== key[i]);
            return { right: wrong.length === 0, wrong };
        },
        answered: () => done,
        replay() {
            const hops = [];
            key.slice(1).forEach((to, i) => {
                const from = key[i];
                const forward = links.find((l) => l.from === from && l.to === to);
                const back = links.find((l) => l.from === to && l.to === from);
                if (forward)
                    hops.push([forward.id, false]);
                else if (back)
                    hops.push([back.id, true]);
            });
            return hops;
        },
    };
}
export function awaitedWrite(pr, full = false, consent = "on") {
    const brief = pr?.brief;
    if (!pr || brief?.quiet || (brief?.failed && !brief.writing))
        return "stop";
    if (!full && brief?.since)
        return "open";
    if (brief && !brief.writing && !brief.stale && brief.chapters.length > 0)
        return "open";
    return consent === "on" || brief?.asked ? "wait" : "stop";
}
export const riskLine = (risk, part) => [`${part}:`, stopped(risk.trigger), `To see it: ${risk.check}`].filter(Boolean).join(" ");
export function agentPrompt(pr, branch, item) {
    const where = branch ? `In PR #${pr} (branch ${branch})` : `In PR #${pr}`;
    const list = (title, items) => (items.length ? [...(title ? [title] : []), ...items.map((each) => `- ${each}`)] : []);
    const reasons = (flags) => list("Why it is not confirmed:", unconfirmedReasons(flags));
    if (item.of === "no-part") {
        return [`${where}, these changed files belong to no part of the map (system-map.json). Assign these files to a part, or ignore them, and tell me what you changed.`, ...list(null, item.files)].join("\n");
    }
    if (item.of === "map-text") {
        return [`${where}, the map text review flagged the ${item.kind} ${item.id}'s text in system-map.json as not confirmed by the code. Check it against the code, correct the map or say why it holds, and tell me what you changed.`, ...reasons(item.flags)].join("\n");
    }
    if (item.of === "decision") {
        return [`${where}, this PR declares a decision the checks could not confirm from the facts. Check it against the code, correct it or say why it holds, and tell me what you changed.`, `Decided: ${item.text}`, ...reasons(item.flags)].join("\n");
    }
    const { step } = item;
    const lead = step.k === "Could break"
        ? `${where}, the brief warns this could break. Check whether it does, fix it if so, and tell me what you changed.`
        : `${where}, the brief says this, but its checks could not confirm it from the facts. Check it against the code, fix what is wrong, and tell me what you changed.`;
    const body = step.b.replace(/<b>([\s\S]*?)<\/b>/g, "$1");
    return [
        lead,
        `${step.k}: ${step.h}`,
        ...(body ? [body] : []),
        ...list(null, step.risks.map((risk) => riskLine(risk, risk.part))),
        ...reasons(step.flags),
        ...list("It rests on:", step.cites.map((cite) => `${cite.from}: "${cite.quote}"`)),
        ...list("Changed files of the parts it lights:", item.files),
    ].join("\n");
}
