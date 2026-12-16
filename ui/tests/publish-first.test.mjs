// The first publish of the Windows packages (danielrispler/plotkeeper#1150): `scripts/npm/publish-first.sh` publishes a release
// run's two tarballs by hand, and publishes nothing when a check refuses. `gh` and `npm` are stand-ins.
// Run: `npm test`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const X64 = "@danielrispler/plotkeeper-win32-x64";
const ARM64 = "@danielrispler/plotkeeper-win32-arm64";

// The file `npm pack` writes for a scoped package.
const tarball = (name) => name.slice(1).replace("/", "-");

const good = {
  run: { workflowName: "npm package", headBranch: "main", headSha: "abc", conclusion: "success" },
  released: "0.9.0",
  packed: { [X64]: "0.9.0", [ARM64]: "0.9.0" },
  whoami: "daniel",
  // What `npm view <name>` finds: nothing for a free name.
  registry: {},
};

// Answers as gh or npm would for $STATE, and logs each publish.
const standIn = `#!${process.execPath}
const fs = require("node:fs");
const { join, basename } = require("node:path");
const { spawnSync } = require("node:child_process");
const state = JSON.parse(process.env.STATE);
const args = process.argv.slice(2);
const refuse = (text) => { process.stderr.write(text + "\\n"); process.exit(1); };
if (basename(process.argv[1]) === "gh") {
  if (args[0] === "api") process.stdout.write(JSON.stringify({ version: state.released }));
  else if (args[1] === "view") process.stdout.write(Object.values(state.run).join("\\t") + "\\n");
  else {
    const out = args[args.indexOf("--dir") + 1];
    for (const [name, version] of Object.entries(state.packed)) {
      const folder = join(out, name.replace("@danielrispler/plotkeeper", "npm"));
      fs.mkdirSync(join(folder, "package"), { recursive: true });
      fs.writeFileSync(join(folder, "package", "package.json"), JSON.stringify({ name, version }));
      spawnSync("tar", ["-czf", join(folder, name.slice(1).replace("/", "-") + "-" + version + ".tgz"), "-C", folder, "package"]);
    }
  }
} else if (args[0] === "whoami") {
  if (!state.whoami) refuse("npm error code ENEEDAUTH");
  console.log(state.whoami);
} else if (args[0] === "owner") console.log("daniel <d@example.com>");
else if (args[0] === "view") {
  const found = state.registry[args[1]] ?? "npm error code E404";
  if (found.startsWith("npm error")) refuse(found);
  console.log(found);
} else if (args[0] === "publish") {
  if (args[1].includes(state.refused)) refuse("npm error code E403");
  fs.appendFileSync(process.env.PUBLISHED, basename(args[1]) + "\\n");
}
`;

function publish(t, state, input = "y\n") {
  const dir = mkdtempSync(join(tmpdir(), "plotkeeper-publish-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  mkdirSync(join(dir, "bin"));
  for (const name of ["gh", "npm"]) {
    writeFileSync(join(dir, "bin", name), standIn);
    chmodSync(join(dir, "bin", name), 0o755);
  }
  const published = join(dir, "published");
  const { status, stdout, stderr } = spawnSync("/bin/sh", [resolve(root, "scripts/npm/publish-first.sh"), "123"], {
    encoding: "utf8",
    input,
    env: {
      ...process.env,
      PATH: [join(dir, "bin"), dirname(process.execPath), process.env.PATH].join(delimiter),
      STATE: JSON.stringify({ ...good, ...state }),
      PUBLISHED: published,
    },
  });
  const tarballs = existsSync(published) ? readFileSync(published, "utf8").trim().split("\n") : [];
  return { status, said: stdout + stderr, tarballs };
}

test("publish-first publishes the run's two Windows tarballs", (t) => {
  const { status, said, tarballs } = publish(t, {});
  assert.equal(status, 0, said);
  assert.deepEqual(tarballs, [`${tarball(X64)}-0.9.0.tgz`, `${tarball(ARM64)}-0.9.0.tgz`]);
});

/** @type {[why: string, state: object, message: RegExp, input?: string][]} */
const refusals = [
  ["nobody is logged in to npm", { whoami: "" }, /npm login/],
  ["the login does not own plotkeeper", { whoami: "eve" }, /eve is not an owner of plotkeeper/],
  ["the run failed", { run: { ...good.run, conclusion: "failure" } }, /not a successful run/],
  ["the run is another branch's", { run: { ...good.run, headBranch: "issue-1" } }, /not a successful run/],
  ["the run is another workflow's", { run: { ...good.run, workflowName: "Windows" } }, /not a successful run/],
  ["a tarball has another version", { packed: { ...good.packed, [ARM64]: "0.8.0" } }, /plotkeeper-win32-arm64-0\.9\.0\.tgz/],
  ["a name is taken", { registry: { [ARM64]: "0.0.1" } }, /@danielrispler\/plotkeeper-win32-arm64 is already on npm/],
  ["npm cannot say whether a name is free", { registry: { [X64]: "npm error code ETIMEDOUT" } }, /ETIMEDOUT/],
  ["Daniel does not confirm", {}, /nothing published/, "n\n"],
];
for (const [why, state, message, input] of refusals) {
  test(`publish-first publishes nothing when ${why}`, (t) => {
    const { status, said, tarballs } = publish(t, state, input);
    assert.notEqual(status, 0, said);
    assert.match(said, message);
    assert.deepEqual(tarballs, []);
  });
}

test("publish-first stops when npm refuses the first package", (t) => {
  const { status, said, tarballs } = publish(t, { refused: tarball(X64) });
  assert.notEqual(status, 0, said);
  assert.match(said, /E403/);
  assert.deepEqual(tarballs, []);
});
