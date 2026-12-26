// How long until the map shows: today's build against the built one.
// usage: node bench.mjs <where> <folder with one bin folder per config> <gh exe> <repo> <branch> <rounds> <configs, comma separated: now,built> [shots dir]
import { spawn, execFileSync } from "node:child_process";
import { once } from "node:events";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, writeFileSync, readFileSync, readdirSync, existsSync, rmSync, realpathSync, appendFileSync, copyFileSync } from "node:fs";
import { homedir, cpus, freemem } from "node:os";
import { join, delimiter, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
const [where, ...rest] = process.argv.slice(2), [bin, gh, source] = rest.slice(0, 3).map((p) => resolve(p)), [branch, rounds, list, shots] = rest.slice(3);
const configs = list.split(","), MANY = Number(process.env.MANY ?? 30);
const busy = () => cpus().reduce((n, c) => n + c.times.user + c.times.sys + c.times.nice + c.times.irq, 0);
const win = process.platform === "win32", exe = win ? ".exe" : "";
const chrome = [process.env.CHROME, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/usr/bin/google-chrome", "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe"].find((p) => p && existsSync(p));
const work = realpathSync(mkdtempSync(join(homedir(), ".plotkeeper-lookups-")));
const checkout = join(work, "app"), origin = join(work, "origin.git"), fake = join(work, "bin");
let kids = [];
const kill = (k) => { try { win ? execFileSync("taskkill", ["/T", "/F", "/PID", String(k.pid)], { stdio: "ignore" }) : process.kill(-k.pid, "SIGKILL"); } catch {} };
const gone = (d) => { try { rmSync(d, { recursive: true, force: true, maxRetries: 8, retryDelay: 250 }); } catch (e) { console.log("INFO left " + e.code); } };
process.on("SIGINT", () => { kids.forEach(kill); gone(work); process.exit(1); });
const base = { ...process.env, PATH: fake + delimiter + (process.env.PATH ?? process.env.Path), GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: win ? "NUL" : "/dev/null", GIT_AUTHOR_NAME: "S", GIT_AUTHOR_EMAIL: "s@example.com", GIT_COMMITTER_NAME: "S", GIT_COMMITTER_EMAIL: "s@example.com", PLOTKEEPER_NO_BROWSER: "1", PLOTKEEPER_CARD_WRITER: "fake" };
for (const k of Object.keys(base)) if ((k !== "PATH" && k.toUpperCase() === "PATH") || /TOKEN|^GITHUB_|^ACTIONS_/.test(k)) delete base[k];
const git = (cwd, ...args) => execFileSync("git", args, { cwd, env: base, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 28 }).trim();
let commits = 0, startAt = ""; const mine = [];
const commitOne = (map) => { commits++; const f = tracked[commits % tracked.length]; appendFileSync(join(checkout, f), `\n`); if (map) { const p = join(checkout, "system-map.json"), m = readFileSync(p, "utf8"); writeFileSync(p, m.replace(/"caption": "([^"]*)"/, (_, c) => `"caption": "${c.replace(/ \.+$/, "")} ${".".repeat(1 + (commits % 3))}"`)); } git(checkout, "commit", "-qam", `Local change ${commits} (#${70000 + commits})`); git(checkout, "push", "-q", "origin", "main"); mine.push(git(checkout, "rev-parse", "HEAD")); };
let tracked = [];
async function one(config, round) {
  git(checkout, "reset", "-q", "--hard", startAt); git(checkout, "push", "-q", "--force", "origin", "main"); commits = 0; mine.length = 0;
  const home = mkdtempSync(join(work, "home-")), trace = join(home, "trace"); mkdirSync(trace);
  const env = { ...base, HOME: home, USERPROFILE: home, APPDATA: join(home, "roaming"), LOCALAPPDATA: join(home, "local"), GIT_TRACE2_EVENT: trace };
  if (!win) { env.SHELL = join(fake, "shell"); }
  const calls = () => readdirSync(trace).length;
  let api = [], pending = new Map(), zero = 0;
  const quiet = async (still = 1200) => { let last = "", since = Date.now(); const end = Date.now() + 120000; while (Date.now() < end) { const now = `${calls()} ${pending.size} ${api.length}`; if (now !== last) { last = now; since = Date.now(); } else if (!pending.size && Date.now() - since > still) return since; await delay(40); } console.log(`INFO never went quiet ${config}`); return Date.now(); };
  let server = null, url;
  const start = async () => {
    server = spawn(join(bin, config, "plotkeeper" + exe), [], { cwd: checkout, env, stdio: ["ignore", "pipe", "pipe"], detached: !win }); kids.push(server);
    let said = ""; url = ""; server.stdout.on("data", (d) => { said += d; }); server.stderr.on("data", (d) => { said += d; });
    for (let i = 0; i < 800 && !url; i++) { await delay(25); url = said.match(/plotkeeper: (http:\/\/127\.0\.0\.1:\S+)/)?.[1] ?? ""; }
    if (!url) throw Error("no address: " + said);
  };
  const stop = async () => { kill(server); await delay(700); };
  try {
    const profile = join(home, "chrome");
    kids.push(spawn(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--no-first-run", "--disable-background-networking", `--user-data-dir=${profile}`, "--window-size=1480,900", "--remote-debugging-port=0", "--use-mock-keychain", "about:blank"], { stdio: "ignore", detached: !win }));
    const portFile = join(profile, "DevToolsActivePort");
    for (let i = 0; i < 800 && !existsSync(portFile); i++) await delay(25);
    await delay(200);
    const port = readFileSync(portFile, "utf8").split("\n")[0].trim();
    const target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
    const ws = new WebSocket(target.webSocketDebuggerUrl); await once(ws, "open");
    let id = 0; const wait = new Map();
    ws.addEventListener("message", ({ data }) => {
      const m = JSON.parse(data), p = m.params;
      if (m.id) return wait.get(m.id)?.(m);
      if (m.method === "Network.requestWillBeSent") { const path = new URL(p.request.url).pathname; if (path.startsWith("/api/") && !["/api/alive", "/api/log", "/api/events"].includes(path)) pending.set(p.requestId, [path.slice(5), Date.now() - zero]); }
      else if (m.method === "Network.loadingFinished" || m.method === "Network.loadingFailed") { const r = pending.get(p.requestId); if (r) { pending.delete(p.requestId); api.push([...r, Date.now() - zero]); } }
    });
    const cdp = (method, params = {}) => new Promise((ok) => { wait.set(++id, ok); ws.send(JSON.stringify({ id, method, params })); });
    const js = async (code) => { const r = await cdp("Runtime.evaluate", { expression: `(async()=>{${code}})()`, awaitPromise: true, returnByValue: true }); return r.result?.result?.value; };
    await cdp("Network.enable"); await cdp("Page.enable"); await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
    // Runs in the page: when the first part is on screen, where each part is then, and what the map says.
    await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `      globalThis.pkLook=()=>({at:Math.round(performance.now()),plates:Object.fromEntries([...document.querySelectorAll('#map-body .plate[data-id]')].map(n=>{const r=n.getBoundingClientRect();return[n.dataset.id,[r.x,r.y,r.width,r.height].map(v=>Math.round(v*10)/10)]})),text:(document.querySelector('#map')?.innerText??'').replace(/\\s+/g,' ')});
      globalThis.pkGap=0;{let last=0;const tick=(t)=>{if(last&&globalThis.pkFirst)globalThis.pkGap=Math.max(globalThis.pkGap,t-last);last=t;requestAnimationFrame(tick)};requestAnimationFrame(tick);}
      globalThis.pkHas=(w)=>(document.querySelector('nav.list')?.textContent??'').includes(w)||(document.querySelector('#map')?.textContent??'').includes(w);
      globalThis.pkSpot=()=>{for(const n of document.querySelectorAll('#map-body .plate[data-id] .plate-open')){const r=n.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;if(n.contains(document.elementFromPoint(x,y)))return{x,y,id:n.closest('.plate').dataset.id}}return null};
      globalThis.pkPress=()=>{const look=()=>{const s=document.querySelector('#map-sheet');if(!globalThis.pkPanel&&s&&s.childElementCount&&s.getBoundingClientRect().width>40)globalThis.pkPanel=Math.round(performance.now());else if(!globalThis.pkPanel)requestAnimationFrame(look)};look()};
      new MutationObserver(()=>{if(!globalThis.pkFirst&&document.querySelector('#map-body .plate[data-id]')){globalThis.pkFirst=1;requestAnimationFrame(()=>requestAnimationFrame(()=>{globalThis.pkFirst=pkLook()}))}}).observe(document,{childList:true,subtree:true});` });
    const shot = async (name) => { if (!shots) return; const r = await cdp("Page.captureScreenshot", { format: "png" }); writeFileSync(join(shots, name + ".png"), Buffer.from(r.result.data, "base64")); };
    const memory = () => { try {
      if (process.platform === "linux") return Math.round(Number(readFileSync(`/proc/${server.pid}/status`, "utf8").match(/VmHWM:\s+(\d+)/)[1]) / 1024);
      if (win) return Math.round(Number(execFileSync("powershell", ["-NoProfile", "-c", `(Get-Process -Id ${server.pid}).PeakWorkingSet64`], { encoding: "utf8" })) / 1048576);
      return Math.round(Number(execFileSync("ps", ["-o", "rss=", "-p", String(server.pid)], { encoding: "utf8" })) / 1024);
    } catch (e) { return null; } };
    // An agent's turn starts: the hook tells plotkeeper, and the page lists its session, found by its id: the fake writer renames a session within ms, so its prompt's words can be gone before a look. Answers in how many ms.
    const agent = async (word) => {
      const at = Date.now(), kid = spawn(join(bin, config, "plotkeeper-hook" + exe), ["--agent", "claude"], { cwd: checkout, env: { ...env, GIT_TRACE2_EVENT: "" }, stdio: ["pipe", "ignore", "ignore"] });
      kid.stdin.end(JSON.stringify({ session_id: `s-${word}`, hook_event_name: "UserPromptSubmit", cwd: checkout, prompt: `Look into ${word}`, prompt_id: `p-${word}` }));
      while (Date.now() - at < 60000) { if (await js(`return !!document.querySelector('nav.list [data-key="name-s-${word}"]')`)) return Date.now() - at; await delay(15); }
      return null;
    };
    const launch = async (op, landed, working) => {
      if (server) { await cdp("Page.navigate", { url: "about:blank" }); await stop(); }
      for (const m of landed) commitOne(m);
      const from = calls(), cpu0 = busy(), wall0 = Date.now(), free0 = freemem(); let least = free0;
      const watch = setInterval(() => { least = Math.min(least, freemem()); }, 60);
      await start(); api = []; pending = new Map(); zero = Date.now();
      await cdp("Page.navigate", { url });
      const words = [], waits = [];
      let sending = null;
      if (working) sending = (async () => { while (!(await js("return !!document.querySelector('nav.list')"))) await delay(20); for (let k = 0; k < working; k++) { const w = `zq${round}${op.length}x${k}`; words.push(w); waits.push(agent(w)); await delay(700); } })();
      let first; for (let i = 0; i < 24000 && !first?.at; i++) { await delay(8); first = await js("return globalThis.pkFirst&&globalThis.pkFirst.at?globalThis.pkFirst:null"); }
      // A real press on a part, the moment the map is there: until its panel shows.
      const spot = await js("return globalThis.pkSpot()"); let answered = null;
      if (spot) {
        await js("globalThis.pkPress()");
        for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: spot.x, y: spot.y, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
        for (let i = 0; i < 3000 && !answered; i++) { await delay(8); answered = await js("return globalThis.pkPanel ?? null"); }
      }
      if (sending) await sending;
      const lives = await Promise.all(waits);
      const end = (await quiet()) - zero; clearInterval(watch);
      const cpu = busy() - cpu0, wall = Date.now() - wall0, mem = memory();
      const idle0 = busy(), i0 = Date.now(); await delay(1500); const idle = (busy() - idle0) / (Date.now() - i0);
      const calm = [], burst = [];
      if (working) { for (let k = 0; k < 3; k++) calm.push(await agent(`zq${round}${op.length}y${k}`)); await quiet(); for (let k = 0; k < 6; k++) { burst.push(agent(`zq${round}${op.length}z${k}`)); await delay(700); } }
      const calmBurst = await Promise.all(burst);
      const gap = await js("return Math.round(globalThis.pkGap)");
      const text = await js("return (document.querySelector('#map-head, .map-head')?.innerText??'').replace(/\\s+/g,' ')");
      if (round === 1) await shot(`${where.replaceAll("/", "-")}-${config}-${op.replaceAll(" ", "-")}`.replaceAll("+", "-"));
      const state = await js(`const r=await fetch('/api/map_state',{method:'POST',body:JSON.stringify({project:${JSON.stringify(checkout)},fetch:false})}); return await r.text()`);
      let plain = state; mine.forEach((sha, i) => { plain = plain.replaceAll(sha, `c${i}`); }); plain = plain.replace(/\b1[789]\d{8}(\d{3})?\b/g, "0");
      const st = JSON.parse(plain), said = {}; for (const k of ["source", "drifted", "drift_flags", "fog", "unread", "next", "stale", "ratify"]) said[k] = createHash("sha1").update(JSON.stringify(st[k] ?? null)).digest("hex").slice(0, 6);
      const reads = {}; for (const [c, a, e] of api) (reads[c] ??= []).push([a, e]);
      console.log("DATA " + JSON.stringify({ where, config, round, op, git: calls() - from, shown: first?.at, answered, updated: end, week: Math.max(0, ...(reads.map_week ?? []).map((x) => x[1])), gap, cpu: Math.round(cpu - idle * wall), idle: +idle.toFixed(2), server_mb: mem, extra_mb: Math.round((free0 - least) / 1048576), lives, calm, calmBurst, working, said, fog: Object.keys(st.fog ?? {}).length, unread: Object.values(st.unread ?? {}).reduce((n, u) => n + (u.commits?.length ?? 0), 0), text: round === 1 ? text.slice(0, 160) : undefined }));
    };
    await launch("first launch", [], 0);
    await launch("repeated launch", [], 0);
    await launch("repeated launch again", [], 0);
    await launch(`launch after ${MANY} commits`, Array.from({ length: MANY }, (_, i) => i % 10 === 4), 0);
    await launch(`launch after ${MANY} more, agents working`, Array.from({ length: MANY }, (_, i) => i % 10 === 4), 6);
    await launch(`launch after ${MANY} more, one agent`, Array.from({ length: MANY }, (_, i) => i % 10 === 4), 1);
    ws.close();
  } finally { for (const k of kids) kill(k); kids = []; await delay(400); gone(home); }
}
try {
  mkdirSync(fake);
  copyFileSync(existsSync(gh) ? gh : gh + exe, join(fake, "gh" + exe));
  if (!win) writeFileSync(join(fake, "shell"), `#!/bin/sh\necho ${fake}/gh\n`, { mode: 0o755 });
  git(work, "clone", "-q", "--bare", "--single-branch", "-b", branch, source, origin);
  // No cleanup of git's own in the copies: each push would start one of the whole repository.
  for (const k of ["gc.auto", "maintenance.auto", "receive.autogc"]) git(origin, "config", k, k === "gc.auto" ? "0" : "false");
  if (branch !== "main") { git(origin, "branch", "-m", branch, "main"); }
  git(work, "clone", "-q", origin, checkout);
  for (const k of ["gc.auto", "maintenance.auto", "receive.autogc"]) git(checkout, "config", k, k === "gc.auto" ? "0" : "false");
  tracked = git(checkout, "ls-files").split("\n").filter((f) => /\.(rs|ts|c|h|sh|txt)$/.test(f)).filter((_, i, all) => i % (all.length > 400 ? 37 : 1) === 0).slice(0, 12);
  const prs = [];
  for (let i = 0; i < 3; i++) {
    const number = 9001 + i, b = `change-${number}`, file = tracked[i + 3];
    git(checkout, "checkout", "-q", "-b", b, "main");
    appendFileSync(join(checkout, file), Array.from({ length: 30 }, (_, k) => `// line ${k} of ${number}\n`).join(""));
    git(checkout, "commit", "-qam", `Change ${number}`);
    const head = git(checkout, "rev-parse", "HEAD");
    git(checkout, "push", "-q", "origin", b, `${b}:refs/pull/${number}/head`);
    prs.push({ number, title: `Change ${number}`, isDraft: false, state: "OPEN", headRefOid: head, headRefName: b, body: "Body.", closingIssuesReferences: [] });
    writeFileSync(join(fake, `pr-${number}.json`), JSON.stringify({ title: `Change ${number}`, body: "Body.", headRefOid: head, mergedAt: null, createdAt: "2026-12-20T00:00:00Z", statusCheckRollup: [], closingIssuesReferences: [] }));
  }
  writeFileSync(join(fake, "prs.json"), JSON.stringify(prs));
  git(checkout, "checkout", "-q", "main");
  for (const w of ["one", "two"]) git(checkout, "worktree", "add", "-q", "-b", w, `.claude/worktrees/${w}`);
  startAt = git(checkout, "rev-parse", "main");
  if (shots) mkdirSync(shots, { recursive: true });
  const stopAt = Date.now() + Number(process.env.MOST_MINUTES ?? 45) * 60000;
  for (let r = Number(process.env.FROM ?? 1); r <= Number(rounds) && Date.now() < stopAt; r++) for (let i = 0; i < configs.length; i++) await one(configs[(i + r - 1) % configs.length], r);
} finally { kids.forEach(kill); await delay(300); gone(work); }
