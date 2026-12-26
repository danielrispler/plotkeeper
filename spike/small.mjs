// Makes a small repository: 5 folders, 20 files, 30 commits. usage: node small.mjs <new bare repo>; then long.mjs gives it a map with 5 versions.
import { spawnSync } from "node:child_process";
const repo = process.argv[2]; const git = (a, input) => { const r = spawnSync("git", a, { cwd: a[0] === "init" ? "." : repo, input, encoding: "utf8" }); if (r.status !== 0) throw Error(r.stderr); };
git(["init", "-q", "--bare", "-b", "main", repo]);
let out = "", at = Math.floor(Date.now() / 1000) - 90 * 86400;
const files = ["api", "core", "docs", "page", "tools"].flatMap((d) => [1, 2, 3, 4].map((n) => `${d}/file${n}.ts`));
for (let i = 0; i < 30; i++) { at += 86400; const text = `export const v${i} = ${i};\n`.repeat(10), what = `Change ${i}`; out += `commit refs/heads/main\ncommitter S <s@example.com> ${at} +0000\ndata ${what.length}\n${what}\n` + (i ? [files[i % 20]] : files).map((f) => `M 100644 inline ${f}\ndata ${text.length}\n${text}\n`).join("") + "\n"; }
git(["fast-import", "--quiet"], out);
