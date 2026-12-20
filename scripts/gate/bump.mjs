// The sandbox gate's CI glue (spec #1287, ticket #1292), run by `.github/workflows/gate.yml`:
//   node scripts/gate/bump.mjs result <leg> <os> <gate exit code> <evidence folder>   (one matrix leg)
//   node scripts/gate/bump.mjs report <results folder> <run url> [--dry-run]           (the daily report job)
// `result` writes `<evidence>/result.json`: `passed`, `failed` (the gate ran and some probe said FAIL) or `broken` (it did not
// get to a verdict). `report` reads every leg's result, adds a mark to `server/gate/claude-code.json` for each OS whose legs all
// gave a verdict on a version it has no mark for, opens one PR with the marks, and files an issue for each failed OS and for
// each broken leg. A broken leg never marks: its version stays unknown.
import { execFileSync } from "node:child_process";
import { appendFileSync, existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

export const MARKS = "server/gate/claude-code.json";
// The probes that test Claude Code's permission layer (the gate's header), Windows' path forms (`win-*`) included; a failure
// of any other probe is the shell's.
const FILE_TOOL = ["read", "glob", "grep", "edit", "write", "project-config", "tools", "bare-repo",
  "win-read", "win-glob", "win-grep", "win-edit", "win-write", "win-token"];
// A failure already filed: its issue is linked from the new one, not filed again as news.
const KNOWN = { "linux/deny-read-rename": 1306 };

/**
 * The result of one leg from the gate's exit code and its `verdicts.txt` (empty when the gate never wrote it). With the shipped
 * `marks` (a pull request's run) a failure that a `failed` mark of this version and OS already covers is `known`: the mark's
 * `contract` covers the probes it refuses (`file-tool` all, `shell` the rest), and its evidence is named.
 */
export function legResult(leg, os, version, code, verdicts, marks = [], { refused = false, refusalOk = false } = {}) {
  const fails = [...new Set((verdicts.match(/^[^\s:]+(?=: FAIL)/gm) ?? []))];
  // The version comes from `claude --version`: anything but a version number is a leg that did not read it.
  const ok = /^\d+\.\d+\.\d+$/.test(version);
  if (!ok) return { leg, os, version: "unknown", status: "broken", fails };
  if (code === 0) return { leg, os, version, status: "passed", fails };
  // With Ubuntu's `apparmor_restrict_unprivileged_userns` on, bubblewrap cannot set up the sandbox, and plotkeeper's start check
  // must refuse every run ("The sandbox could not start"): that is the leg's pass. Anywhere else a refusal is a broken setup.
  if (refusalOk && refused) return { leg, os, version, status: "refused", fails };
  // A FAIL on a probe's control or a missing record says the probe never ran (a shell that cannot start, a tool not installed),
  // which proves nothing about containment: the leg is broken, and marks nothing.
  if (!fails.length || /: FAIL (control:|no record)/.test(verdicts)) return { leg, os, version, status: "broken", fails };
  const covering = (f) =>
    marks.find((m) => m.mark === "failed" && m.version === version && (m.os === os || m.os === "all") &&
      (m.contract === "file-tool" || !FILE_TOOL.includes(f)));
  if (!fails.every(covering)) return { leg, os, version, status: "failed", fails };
  return { leg, os, version, status: "known", fails, known: [...new Set(fails.map((f) => covering(f).evidence))] };
}

const line = (m) =>
  `  { ${Object.entries(m).map(([k, v]) => `"${k}": ${JSON.stringify(v)}`).join(", ")} }`;
export const render = (marks) => `[\n${marks.map(line).join(",\n")}\n]\n`;

/** What to do with the legs' `results` given the `marks` already shipped: new marks, and issues by title. */
export function plan(results, marks, runUrl) {
  const out = { marks: [], issues: [] };
  // A leg with no version never got as far as installing Claude Code (a cancelled run, say): nothing to report. A refused leg
  // proves the start check and says nothing of a version's containment.
  results = results.filter((r) => r.version !== "unknown" && r.status !== "refused");
  for (const r of results.filter((r) => r.status === "broken")) {
    out.issues.push({
      title: `Gate: the ${r.leg} job broke on Claude Code ${r.version}`,
      body: `The gate job did not reach a verdict, so the version stays unmarked on ${r.os}: ${runUrl}`,
    });
  }
  for (const os of new Set(results.map((r) => r.os))) {
    const legs = results.filter((r) => r.os === os);
    const versions = new Set(legs.map((r) => r.version));
    if (legs.some((r) => r.status === "broken") || versions.size !== 1) continue;
    const [version] = versions;
    if (marks.some((m) => m.version === version && (m.os === os || m.os === "all"))) continue;
    const fails = [...new Set(legs.flatMap((r) => r.fails))];
    if (!fails.length) {
      out.marks.push({ version, mark: "passed", os, evidence: runUrl });
      continue;
    }
    const contract = fails.some((f) => FILE_TOOL.includes(f)) ? "file-tool" : "shell";
    out.marks.push({ version, mark: "failed", os, contract, evidence: runUrl });
    const known = fails.map((f) => KNOWN[`${os}/${f}`]).filter(Boolean);
    out.issues.push({
      title: `Gate: Claude Code ${version} failed ${fails.join(", ")} on ${os}`,
      body: `The sandbox gate failed on Claude Code ${version} on ${os}: ${runUrl}\n\nProbes: ${fails.join(", ")}. ` +
        `It is marked \`failed\` (contract \`${contract}\`) in the PR for branch \`gate/${version}\`.` +
        (known.length ? `\n\nAlready known: ${known.map((n) => `#${n}`).join(", ")}.` : ""),
    });
  }
  return out;
}

const gh = (...args) => execFileSync("gh", args, { encoding: "utf8" });
const git = (...args) => execFileSync("git", args, { encoding: "utf8" });

/** The marks' branch, named by version and OS: a version marked on one OS is marked on another later, by a new branch. */
export const branchFor = (marks) => `gate/${marks[0].version}-${[...new Set(marks.map((m) => m.os))].sort().join("-")}`;

function report(dir, runUrl, dry) {
  const results = readdirSync(dir)
    .map((d) => join(dir, d, "result.json"))
    .filter(existsSync)
    .map((f) => JSON.parse(readFileSync(f, "utf8")));
  const marks = JSON.parse(readFileSync(MARKS, "utf8"));
  const todo = plan(results, marks, runUrl);
  console.log(JSON.stringify(todo, null, 2));
  if (dry) return;
  // The marks' PR first, so an issue can carry the link that opens it when the PR cannot be made.
  let link = "";
  const version = todo.marks[0]?.version;
  const branch = version && branchFor(todo.marks);
  if (version && !JSON.parse(gh("pr", "list", "--state", "all", "--head", branch, "--json", "number")).length) {
    writeFileSync(MARKS, render([...marks, ...todo.marks]));
    const marked = todo.marks.map((m) => `${m.os} ${m.mark}`).join(", ");
    const title = `chore(gate): Claude Code ${version}: ${marked}`;
    // A branch an earlier run pushed, whose PR nobody has opened yet, is kept: pushing it again would fail the report.
    if (!git("ls-remote", "--heads", "origin", branch).trim()) {
      git("config", "user.name", "github-actions[bot]");
      git("config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com");
      git("checkout", "-b", branch);
      git("commit", "-am", title);
      git("push", "origin", branch);
    }
    try {
      gh("pr", "create", "--base", "main", "--head", branch, "--title", title,
        "--body", `The daily gate marked Claude Code ${version}: ${marked}.\n\nRun: ${runUrl}\n\nA \`failed\` mark needs its row in docs/studio/behaviour/background-runs.md and a patch release (\`The gated version\`).`);
    } catch {
      // "Allow GitHub Actions to create pull requests" is off in this repo: the branch is pushed, a person opens the PR.
      link = `https://github.com/${process.env.GITHUB_REPOSITORY}/compare/main...${branch}?expand=1`;
      todo.issues.push({ title: `Gate: open the PR for branch ${branch}`, body: `The marks for Claude Code ${version} are on the branch.` });
    }
  }
  // One issue per title, closed ones included: the same version and probe is never filed twice.
  for (const { title, body } of todo.issues) {
    const found = JSON.parse(gh("issue", "list", "--state", "all", "--search", `"${title}" in:title`, "--json", "title"));
    if (!found.some((i) => i.title === title)) {
      gh("issue", "create", "--title", title, "--body", link ? `${body}\n\nOpen the PR: ${link}` : body);
    }
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [cmd, ...a] = process.argv.slice(2);
  if (cmd === "result") {
    const [leg, os, code, dir] = a;
    // A pull request's run passes `--known`: failures the shipped marks already cover do not fail it.
    const marks = a.includes("--known") ? JSON.parse(readFileSync(MARKS, "utf8")) : [];
    const verdicts = existsSync(join(dir, "verdicts.txt")) ? readFileSync(join(dir, "verdicts.txt"), "utf8") : "";
    const version = (process.env.CLAUDE_VERSION ?? "").split(" ")[0] || "unknown";
    // The runner's own words on each probe's run: every one a refusal to start means the sandbox could not.
    const errors = readdirSync(dir).map((d) => join(dir, d, "status.json")).filter(existsSync)
      .map((f) => JSON.parse(readFileSync(f, "utf8")).error ?? "");
    const refused = errors.length > 0 && errors.every((e) => e.startsWith("The sandbox could not start"));
    const r = legResult(leg, os, version, Number(code), verdicts, marks, { refused, refusalOk: a.includes("--refusal-ok") });
    writeFileSync(join(dir, "result.json"), JSON.stringify(r));
    for (const e of r.known ?? []) console.log(`::warning::Gate ${leg}: ${r.fails.join(", ")} failed on Claude Code ${version}, already marked failed (${e})`);
    if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `status=${r.status}\n`);
  } else if (cmd === "report") {
    report(a[0], a[1], a.includes("--dry-run"));
  } else {
    console.error("usage: bump.mjs result <leg> <os> <exit> <dir> | report <dir> <run url> [--dry-run]");
    process.exit(2);
  }
}
