// Makes a repository with a long history: <source bare clone> plus a map, `versions` more versions of it and as many plain commits, over 60 days.
// usage: node long.mjs <bare repo> <branch> <map versions>
import { execFileSync, spawnSync } from "node:child_process";
const [repo, branch, versions] = process.argv.slice(2);
const git = (...a) => execFileSync("git", a, { cwd: repo, encoding: "utf8", maxBuffer: 1 << 28 }).trim();
const tip = git("rev-parse", branch);
const dirs = git("ls-tree", "-d", "--name-only", tip).split("\n").filter((d) => d && !d.startsWith("."));
const parts = dirs.slice(0, 24).map((d) => ({ id: d.toLowerCase().replace(/[^a-z0-9]+/g, "-"), dir: d, name: d, caption: `The ${d} folder`, purpose: `Holds ${d}. ${"A sentence about what this part does and why it is kept apart from the others. ".repeat(12).trim()}`, holds: [], tier: "core", paths: [`${d}/`] }));
const map = () => JSON.stringify({ version: 2, parts: parts.map(({ dir, ...p }) => p), actors: [], links: parts.slice(1).map((p, i) => ({ id: `${parts[i].id}-${p.id}`, from: parts[i].id, to: p.id, kind: "import", reason: `${parts[i].name} uses ${p.name}.` })), ignored: ["system-map.json"], laws: [] }, null, 2) + "\n";
const n = Number(versions), now = Math.floor(Date.now() / 1000) - 600 - 86400 * Number(process.env.DAYS_AGO ?? 0), step = Math.floor((60 * 86400) / (2 * n));
let out = "", at = now - 2 * n * step;
const blob = (text) => `data ${Buffer.byteLength(text)}\n${text}\n`;
const commit = (i, subject, path, text) => { at += step; out += `commit refs/heads/main\ncommitter Long <long@example.com> ${at} +0000\n${blob(subject)}${i === 0 ? `from ${tip}\n` : ""}M 100644 inline ${path}\n${blob(text)}\n`; };
commit(0, "Add the map (#50000)", "system-map.json", map());
for (let i = 1; i <= n; i++) {
  // Two parts keep their first text, so "when did each part's text last change" reads every version, as a part nobody edits does.
  const p = parts[2 + (i % (parts.length - 2))]; p.caption = `The ${p.dir} folder, wording ${i}`;
  commit(1, `Reword ${p.id} (#${50000 + 2 * i})`, "system-map.json", map());
  commit(1, `Change ${p.id} (#${50001 + 2 * i})`, `${p.dir}/long-${i % 40}.txt`, `line ${i}\n`.repeat(20));
}
const r = spawnSync("git", ["fast-import", "--quiet", "--force"], { cwd: repo, input: out + "done\n", maxBuffer: 1 << 28 });
if (r.status !== 0) throw Error(String(r.stderr));
git("symbolic-ref", "HEAD", "refs/heads/main");
console.log(`INFO long repository: ${git("rev-list", "--count", "main")} commits, ${git("rev-list", "--count", "--first-parent", "main")} on main's own line, ${git("rev-list", "--count", "main", "--", "system-map.json")} map versions, ${git("ls-tree", "-r", "--name-only", "main").split("\n").length} files`);
