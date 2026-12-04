// The launch's moving pictures (`npm run snap:launch`, #982). `launchTimeline` is the Timeline GIF: Timeline mode (spec #1085) walking
// #1019's session in frame mode; the panel opens on the session, ▶ enters at the first unseen turn, → walks its two steps and on to the
// next turn, whose failed edit marks Core ✗, and Esc gives the map back (the checks are `panelTimelineKeys`'s). The five scenes below it
// are the demo video's.

import type { Fixture } from "./base.ts";
import { panelSession, panelTimeline, timelineCalls, timelineReply } from "./fixtures-panel.ts";
import { readmeBriefFixtures } from "./fixtures-readme-brief.ts";
import { readmeSessions } from "./fixtures-readme.ts";
import { mapOpened, runAt } from "./fixtures-shared.ts";
import { catchUpSteps, storedCatchUp } from "./fixtures-brief.ts";
import { cardRound, grilling } from "./rail-fixtures.ts";

const launchTimeline = (): Fixture =>
  panelTimeline(panelSession({ seen: 3, seen_at_selection: 3 }), `
      for (let i = 0; i < 20 && !steps().length; i++) await wait(50);
      if (bannerWhere() !== "Turn 4 of 9") return log("snap:fail ▶ entered at " + bannerWhere());
      await __snapFrame(3000);
      const go = async (k, want, hold) => {
        await key(k);
        await wait(300);
        if (bannerWhere() !== want) return log("snap:fail " + k + " goes to " + bannerWhere() + ", not " + want);
        await __snapFrame(hold);
      };
      await go("ArrowRight", "Turn 4 of 9 · step 1 of 2", 2000);
      await go("ArrowRight", "Turn 4 of 9 · step 2 of 2", 2000);
      await go("ArrowRight", "Turn 5 of 9", 2500);
      if (marks() !== "core✗") log("snap:fail turn 5's marks: " + marks());
      await __snapKey("Escape");
      await wait(400);
      if (document.getElementById("map-timeline")?.checkVisibility()) log("snap:fail Esc left the strip up");
      await __snapFrame(2000);`, {
    motion: "reduce", budget: 40000, realKeys: true,
  }, `
      const still = document.createElement("style");
      still.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(still);
      await __snapFrame(2500);`);

/**
 * The launch video (`snap:launch`, #982): five short scenes, each started already in its feature's state, filmed like a screen recording.
 * `kit` is the shared camera: a drawn cursor that glides (about 2000 px a second) and rings on a click, a keycap per key, and a caption
 * pill at the bottom; frames are kept every 33 ms of the page's time while something moves, one long frame while it is still.
 */
const kit = (caption: string, start: [number, number]) => `
      const pause = (ms) => new Promise((done) => setTimeout(done, ms));
      const still = document.createElement("style");
      still.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(still);
      const tick = 33;
      const cursor = document.createElement("div");
      cursor.innerHTML = '<svg width="26" height="30" viewBox="0 0 26 30"><path d="M3 2 L3 24 L9 18.5 L13 27.5 L17 25.8 L13 17 L21 17 Z" fill="#fff" stroke="#000" stroke-width="1.6" stroke-linejoin="round"/></svg>';
      cursor.style.cssText = "position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;filter:drop-shadow(0 2px 3px rgba(0,0,0,.5))";
      const ring = document.createElement("div");
      ring.style.cssText = "position:fixed;z-index:2147483646;pointer-events:none;border-radius:50%;border:3px solid rgba(255,255,255,.85);background:rgba(255,255,255,.18);opacity:0";
      const cap = document.createElement("div");
      cap.style.cssText = "position:fixed;left:50%;bottom:110px;transform:translateX(-50%);z-index:2147483647;pointer-events:none;min-width:64px;padding:12px 20px;border-radius:14px;font:600 30px var(--font);text-align:center;color:#fff;background:rgba(20,20,22,.82);border:1px solid rgba(255,255,255,.25);box-shadow:0 8px 30px rgba(0,0,0,.5);opacity:0";
      const pill = document.createElement("div");
      pill.textContent = ${JSON.stringify(caption)};
      pill.style.cssText = "position:fixed;left:50%;bottom:12px;transform:translateX(-50%);z-index:2147483647;pointer-events:none;max-width:1240px;white-space:nowrap;padding:10px 22px;border-radius:999px;font:600 19px var(--font);letter-spacing:-.005em;color:#fff;background:rgba(14,14,16,.86);border:1px solid rgba(255,255,255,.18);box-shadow:0 10px 34px rgba(0,0,0,.55)";
      const nudge = document.createElement("div");
      nudge.style.cssText = "position:fixed;right:0;bottom:0;width:1px;height:1px;z-index:2147483647;pointer-events:none;background:#000;opacity:.01";
      let nudges = 0;
      const shot = async (ms) => { nudge.style.opacity = String(0.01 + (nudges++ % 2) * 0.01); try { await __snapFrame(ms); } catch { await __snapFrame(ms); } };
      let x = ${start[0]}, y = ${start[1]};
      const put = () => { cursor.style.transform = "translate(" + (x - 3) + "px," + (y - 2) + "px)"; };
      const film = async (ms) => { for (let t = 0; t < ms; t += tick) { await pause(tick); await shot(tick); } };
      const hold = async (ms) => { await pause(tick); await shot(ms); };
      const centre = (node) => { const b = node.getBoundingClientRect(); return [b.left + Math.min(b.width / 2, 60), b.top + b.height / 2]; };
      const glide = async (node) => {
        if (!node?.checkVisibility()) return log("snap:fail the cursor's target is not on the page") || false;
        const [tx, ty] = centre(node), [fx, fy] = [x, y];
        const steps = Math.max(6, Math.round(Math.hypot(tx - fx, ty - fy) / 2000 * 1000 / tick));
        for (let i = 1; i <= steps; i++) {
          const k = i / steps, e = k < 0.5 ? 2 * k * k : 1 - (-2 * k + 2) ** 2 / 2;
          x = fx + (tx - fx) * e; y = fy + (ty - fy) * e; put();
          await shot(tick);
        }
        return true;
      };
      const ringAt = async () => {
        for (let i = 0; i < 5; i++) {
          const r = 10 + i * 6;
          ring.style.cssText += ";left:" + (x - r) + "px;top:" + (y - r) + "px;width:" + 2 * r + "px;height:" + 2 * r + "px;opacity:" + (1 - i / 5);
          await shot(tick);
        }
        ring.style.opacity = "0";
      };
      const click = async (node, act = (n) => n.click()) => {
        if (!(await glide(node))) return false;
        cursor.style.transform += " scale(.88)";
        await shot(tick * 2);
        act(node);
        put();
        await ringAt();
        return true;
      };
      const key = async (label, press) => {
        cap.textContent = label; cap.style.opacity = "1";
        await shot(tick * 3);
        await press();
        await film(200);
        cap.style.opacity = "0";
      };
      // Shown once the scene's state is set, so its first frame is already the feature.
      // They sit in a popover of their own, opened last, so they draw over the page's own top layer too (a modal dialog).
      const roll = () => {
        const host = document.createElement("div");
        host.popover = "manual";
        host.style.cssText = "position:fixed;inset:0;width:auto;height:auto;margin:0;padding:0;border:0;background:transparent;overflow:visible;pointer-events:none";
        host.append(ring, cap, pill, cursor, nudge);
        document.body.append(host);
        host.showPopover();
        put();
      };`;

// The map scenes' world: the real map with the README brief's PR #848 ready, and #1019's session among the busy ones.
const mapWorld = () => {
  const { snapScript: _, snapDone: __, ...brief } = readmeBriefFixtures.readmeBrief();
  const s = panelSession({ seen: 3, seen_at_selection: 3 });
  const sessions = [s, ...readmeSessions()];
  return {
    s,
    data: {
      ...brief,
      sessions,
      select: { __by: "id", values: Object.fromEntries(sessions.map((one) => [one.id, { session: one, agent: null }])) },
      selected: null,
      session_calls: timelineCalls(),
      turn_reply: timelineReply,
      issue_title: { title: "Studio: the session panel says what changed since you looked", url: "https://github.com/danielrispler/plotkeeper/issues/1019" },
      turn_summary: { __by: "id", values: { pt50: { summary: { summary: "", headline: "Drew the card: its purpose, its state and the parts it touched.", lines: [{ kind: "why", text: "The rows sort by what changed since you looked." }, { kind: "reported", text: "Agent says: the card stays still on hover." }], quiz: null } } } },
      projects: [{ path: "/w/plotkeeper", gone: false, temporary: false }],
    } as Fixture,
  };
};
const fit = `
      document.getElementById("fit-map-button").click();
      await pause(500);`;
const flags = { motion: "reduce", realKeys: true, budget: 900000 } as const;

// Scene 1: fog over Understanding, Server and Core, Understanding's sheet open on its catch-up; Catch up plays two steps of its story.
const launchFog = (): Fixture => {
  const { data } = mapWorld();
  // The real map's law in place of the fixtures map's.
  const real = <T>(value: T): T => JSON.parse(JSON.stringify(value).replaceAll("understanding-asked", "writer-has-no-tools"));
  const stored = real(storedCatchUp());
  const outline = { title: stored.brief.title, steps: real(catchUpSteps()).map((s) => ({ k: s.k, h: s.h, ...(s.law ? { law: s.law } : {}) })) };
  const entry = (c: string, pr: number, why: string[]) => ({ commit: c.repeat(40), strength: "thick" as const, pr, why });
  const state = data.map_state as Record<string, unknown> & { user: Record<string, unknown> };
  return {
    ...mapOpened(`${kit("Your codebase as a live map — fog dims what changed, Catch up walks you through it", [900, 560])}
      ${fit}
      document.querySelector("#map .plate[data-id=understanding]").click();
      await pause(400);
      const go = document.querySelector(".sheet .sheet-catch-up");
      if (!go?.checkVisibility()) return log("snap:fail no Catch up on Understanding's sheet");
      roll();
      await hold(1600);
      await click(go);
      await film(300);
      if (document.getElementById("map-brief").hidden) return log("snap:fail the catch-up did not open");
      await hold(1500);
      for (let i = 0; i < 2; i++) {
        await click(document.getElementById("brief-next"));
        await film(200);
        await hold(1300);
      }
      log("scene ok");`, {
      ...data,
      map_state: {
        ...state,
        fog: { understanding: "thick", server: "thin", core: "thin" },
        user: { ...state.user, fog: { first: null, processed: null, reads: {}, parts: { understanding: [entry("e", 598, ["paths"]), entry("d", 605, ["paths"]), entry("c", 612, ["law writer-has-no-tools", "paths"])] } } },
        catch_ups: { understanding: { kind: "catch-up", ready: true, writing: false, failed: false, outline } },
      } as never,
      part_catch_up: stored,
    }),
    ...flags, snapDone: "scene ok",
  };
};

// Scene 2: #1019's session open beside the map in Timeline mode; → walks Core, the failed cargo test and turn 5's ✗.
const launchReplay = (): Fixture => {
  const { s, data } = mapWorld();
  return {
    ...mapOpened(`${kit("Replay any agent session turn by turn — the map follows", [760, 520])}
      ${fit}
      const banner = () => document.querySelector("#map-timeline-banner .tl-banner-where")?.textContent ?? "";
      document.querySelector('#groups .session-row[data-key="${s.id} "]').dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, buttons: 1 }));
      await pause(500);
      document.querySelector("#session-panel .since-timeline").click();
      await pause(500);
      if (banner() !== "Turn 4 of 9") return log("snap:fail ▶ entered at " + banner());
      roll();
      await hold(1500);
      const arrow = () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true })); return pause(150); };
      for (const want of ["Turn 4 of 9 · step 1 of 2", "Turn 4 of 9 · step 2 of 2", "Turn 5 of 9"]) {
        await key("→", arrow);
        if (banner() !== want) return log("snap:fail → goes to " + banner() + ", not " + want);
        await hold(1400);
      }
      await hold(400);
      log("scene ok");`, data),
    ...flags, snapDone: "scene ok",
  };
};

// Scene 3: a grilling round full size on Q8; a pick, Next, "Undo instead" on Q9, and the cursor rests on Send.
const launchPlan = (): Fixture => ({
  ...grilling({ round: cardRound() }),
  snapScript: `${kit("Planning: the agent's questions become cards you answer in one place", [700, 600])}
      await pause(400);
      const expand = document.querySelector("#plan-view .round-expand");
      if (!expand) return log("snap:fail no ⤢ on the planning view");
      expand.click();
      await pause(400);
      const card = document.getElementById("round-full");
      if (!card?.matches(":modal")) return log("snap:fail the full-size round did not open");
      roll();
      await hold(1500);
      await click(card.querySelectorAll(".round-pick")[0]);
      await hold(800);
      await click(card.querySelector(".plan-moves .next"));
      await film(150);
      await hold(1000);
      const undo = [...card.querySelectorAll(".round-option")].find((o) => o.textContent.includes("Undo instead"))?.querySelector(".round-pick");
      if (!undo) return log("snap:fail Q9 has no Undo instead");
      await click(undo);
      await hold(800);
      const send = [...document.querySelectorAll("#round-full button, #plan-view button")].find((b) => b.textContent.startsWith("Send") && b.checkVisibility());
      if (!send) return log("snap:fail no Send button");
      await glide(send);
      await hold(1600);
      log("scene ok");`,
  ...flags, snapDone: "scene ok",
});

// Scene 4: PR #848's panel open from the tray; Continue reading plays its brief on the map, Next walks it to Ratify, and Accept takes the zone.
const launchReview = (): Fixture => {
  const { data } = mapWorld();
  return {
    ...mapOpened(`${kit("Walk through a PR on the map — accept each change or overturn it", [520, 640])}
      ${fit}
      document.querySelector('#map-tray .tray-row[data-pr="848"]').click();
      await pause(600);
      if (document.body.dataset.panel !== "pr") return log("snap:fail the tray's row did not open the PR panel");
      roll();
      await hold(1300);
      await click(document.querySelector(".pr-continue"));
      await film(300);
      if (document.getElementById("map-brief").hidden) return log("snap:fail the brief did not open");
      await hold(1300);
      for (let i = 0; i < 4; i++) {
        await click(document.getElementById("brief-next"));
        await film(150);
        await hold(i < 3 ? 750 : 1000);
      }
      if (document.getElementById("brief-next").textContent !== "Done") return log("snap:fail the brief did not reach Ratify");
      const accept = [...document.querySelectorAll("#map-brief .ratify-row button")].find((b) => b.textContent === "Accept");
      await click(accept);
      await film(200);
      await hold(1400);
      log("scene ok");`, data),
    ...flags, snapDone: "scene ok",
  };
};

// Scene 5: Pre-flight on a real open issue, #948: its button lists the open issues, a pick asks the writer, and the predicted parts are
// framed on the map beside each one's laws on trust, fog and staleness. The map read after the prediction carries it.
const preFlightIssues = [
  { number: 948, title: "Windows — a session ends when its claude.exe exits, even after a resume" },
  { number: 1057, title: "Law draft — First map drafts laws onto an accepted map" },
  { number: 1110, title: "Update map shows its old estimate after the last Keep" },
  { number: 1111, title: "First map's cost estimates are far below the actual cost on Opus" },
];
const launchPreFlight = (): Fixture => {
  const { data } = mapWorld();
  const state = data.map_state as Record<string, unknown>;
  const pre = { issue: 948, title: preFlightIssues[0].title, parts: ["hook", "core"], predicted: true, at: runAt };
  return {
    ...mapOpened(`${kit("Pre-flight: before an agent starts, see what parts of the codebase it will touch", [700, 420])}
      ${fit}
      const served = window.fetch;
      let predicted = false;
      window.fetch = async (url, init) => {
        const reply = await served(url, init);
        if (String(url).endsWith("/pre_flight_predict")) predicted = true;
        if (!predicted || !String(url).endsWith("/map_state")) return reply;
        const body = await reply.json();
        return { ...reply, json: async () => ({ ...body, pre_flight: ${JSON.stringify(pre)} }) };
      };
      roll();
      await hold(700);
      await click(document.getElementById("pre-flight-button"));
      await film(300);
      const box = document.getElementById("map-pre-flight");
      const issue = [...box.querySelectorAll(".pre-flight-issue")].find((b) => b.textContent.startsWith("#948"));
      if (!issue) return log("snap:fail the pre-flight lists no #948: " + box.textContent);
      await hold(700);
      await click(issue);
      await film(700);
      for (let i = 0; i < 20 && !box.querySelector(".pre-flight-row"); i++) await film(100);
      if (!box.querySelector(".pre-flight-row")) return log("snap:fail the pre-flight result did not show: " + box.textContent);
      const framed = [...document.querySelectorAll(".plate.predicted")].map((p) => p.dataset.id).sort().join(",");
      if (framed !== "core,hook") log("snap:fail the framed plates: " + framed);
      await hold(1500);
      for (const row of box.querySelectorAll(".pre-flight-row")) { await glide(row); await hold(700); }
      // Its button again closes the overlay, and the map shows the parts framed.
      await click(document.getElementById("pre-flight-button"));
      await film(200);
      if (!box.hidden) log("snap:fail the overlay stayed open");
      await glide(document.querySelector('.plate.predicted[data-id="core"]'));
      await hold(1500);
      log("scene ok");`, {
      ...data,
      map_state: { ...state, fog: { understanding: "thick", core: "thin" }, stale: { hook: 1 } } as never,
      pre_flight_issues: preFlightIssues,
      pre_flight_predict: { __delay: 600, value: pre } as never,
    }),
    ...flags, snapDone: "scene ok",
  };
};

export const launchFixtures = { launchTimeline, launchFog, launchReplay, launchPlan, launchReview, launchPreFlight };
