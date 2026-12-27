// The free map's screen (#1561): the scan of a repository with no map, its head and box, its drawers and its week. `freeMapFixtures` at the foot is
// what `fixtures.ts` spreads, so a new fixture is added there.

import type { MapDraft, MapScan } from "../../ui/types.ts";
import { base, type Fixture } from "./base.ts";
import { crewHarness } from "./fixtures-agents.ts";
import { mapBaseOf, runsRefused, zonedPart, zonedSkeleton, zonedScan, draftOf, group, draftHarness, brokenFile, checkedBuild, savedBuild, savedCheckout, week } from "./fixtures-map.ts";
import { mapOpened, mapScanOf, mapState, session } from "./fixtures-shared.ts";

// In a check: `adjustRow(kind, id)` opens Adjust parts from the ⋯ menu and unfolds the row of the part or zone `id` in it.
const adjustRow = `
    const adjustRow = async (kind, id) => {
      const drawer = document.querySelector("#map .map-scan-adjust");
      if (!drawer.matches(":popover-open")) {
        document.getElementById("map-more").click();
        document.getElementById("map-adjust").click();
      }
      const row = drawer.querySelector("[data-key='adjust " + kind + ":" + id + "']");
      if (row && !row.open) row.querySelector("summary").click();
      await wait(100);
      return row;
    };`;

const draftTimeHint = "Uses your Claude subscription · about 10–40 s";

/**
 * A git repository without a map opens on the free scan (#753, ticket #760): its parts as grey plates, each with its folder and file count, no
 * fog or footprints, no agent while no session is on them (`mapFreeAgents`), the computed import links as lines, Explain my map with its time hint in the head, no box over the map, and the copy-prompt that
 * carries the skeleton. Nothing on it is a colour.
 */
const mapScan = (): Fixture =>
  mapBaseOf(`
      const screen = document.querySelector("#map .map-scan");
      if (!screen) return log("snap:fail no scan screen: " + document.getElementById("map-body").textContent);
      if (document.querySelector("#map .map-empty")) log("snap:fail the empty screen shows beside the scan");
      const plates = [...screen.querySelectorAll(".plate")];
      if (plates.length !== 3 || plates.some((p) => !p.classList.contains("draft"))) log("snap:fail the scan's plates: " + plates.map((p) => p.className).join(" | "));
      const lib = screen.querySelector(".plate[data-id=lib]");
      if (lib?.querySelector(".plate-name")?.textContent !== "Lib" || lib.querySelector(".plate-caption")?.textContent !== "src/lib/ · 30 files") log("snap:fail lib's plate says " + lib?.textContent);
      if (screen.querySelector(".plate[data-id=cli] .plate-caption")?.textContent !== "src/cli/ · 1 file") log("snap:fail one file is not said so");
      if (screen.querySelector(".plate-fog, .plate-marks, .avatar, .plate.fog-thin, .plate.fog-thick, .plate.foot-firm, .plate.foot-faint")) log("snap:fail a scan plate has fog, a footprint or an agent no session put there");
      const lines = [...screen.querySelectorAll(".map-links line.link")].map((l) => l.dataset.link);
      if (JSON.stringify(lines) !== JSON.stringify(["app-lib", "cli-lib"])) log("snap:fail the scan's lines: " + JSON.stringify(lines));
      for (const line of screen.querySelectorAll(".map-links line.link")) if (!(Number(line.getAttribute("x1")) > 0)) log("snap:fail a line is not placed: " + line.outerHTML);
      // The plates fit the canvas: none is cut by its edge.
      const area = screen.querySelector(".map-canvas").getBoundingClientRect();
      for (const plate of plates) {
        const box = plate.getBoundingClientRect();
        if (box.left < area.left - 1 || box.right > area.right + 1 || box.top < area.top - 1 || box.bottom > area.bottom + 1) log("snap:fail " + plate.dataset.id + "'s plate is cut by the canvas's edge");
      }
      if (screen.querySelector(".map-scan-box")) log("snap:fail a box stands over a free map with nothing to act on");
      const head = document.getElementById("map-explain");
      const draft = [...head.querySelectorAll("button")].find((b) => b.textContent === "Explain my map");
      if (!draft || draft.getAttribute("aria-disabled") === "true") return log("snap:fail Explain my map is missing or muted with claude found");
      if (/little use of the Map view/i.test(screen.textContent)) log("snap:fail the scan discourages using the Map view");
      if (/\\blaws?\\b/i.test(screen.querySelector(".map-draft").textContent.split("\\n\\n")[0])) log("snap:fail the prompt asks for laws");
      const usage = head.querySelector(".map-scan-time");
      const time = usage?.checkVisibility() ? usage.textContent : "";
      if (time !== ${JSON.stringify(draftTimeHint)}) log("snap:fail the time hint says " + JSON.stringify(time));
      const tip = document.getElementById(draft.getAttribute("aria-describedby"));
      if (!tip?.textContent.includes("about 2–4% of the 5-hour window")) log("snap:fail no subscription share on the button");
      if ((head.textContent + screen.textContent).includes("$")) log("snap:fail the scan screen shows a dollar figure");
      const prompt = screen.querySelector(".map-draft");
      if (!prompt?.textContent.includes('"src/lib/"') || !prompt.textContent.includes("run \`plotkeeper map check --map .plotkeeper/system-map.json\`, or \`npx -y --fetch-retries=0 plotkeeper map check --map .plotkeeper/system-map.json\`")) log("snap:fail the copy-prompt lacks the skeleton or the check: " + prompt?.textContent);
      const copy = screen.querySelector(".copy-icon");
      if (copy?.getAttribute("aria-label") !== "Copy the prompt") return log("snap:fail the copy-prompt has no copy icon");
      Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (words) => void (window.__copied = words) } });
      copy.click();
      await wait(150);
      if (window.__copied !== prompt.textContent) log("snap:fail the clipboard holds " + JSON.stringify(window.__copied) + ", not the prompt");
      if (screen.querySelector(".map-scan-drawer:popover-open")) log("snap:fail a drawer is open before any press");
      frame("on the scan");
      checkColours("on the scan");
      // The Adjust drawer (#761): the copy left out.
      document.getElementById("map-more").click();
      document.getElementById("map-adjust").click();
      await wait(100);
      const adjust = screen.querySelector(".map-scan-drawer:popover-open");
      if (!adjust) return log("snap:fail Adjust parts opens no drawer");
      const gone = [...adjust.querySelectorAll(".map-scan-chip.out code")].map((c) => c.textContent);
      if (JSON.stringify(gone) !== JSON.stringify(["vendor"])) log("snap:fail the left-out chips: " + JSON.stringify(gone));
      frame("with the Adjust drawer open");
      checkColours("with the Adjust drawer open");
      log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], ignore_candidates: [{ path: "vendor/", ticked: true }], estimate: { text: "about 2–4% of the 5-hour window, under 1% of the week", measured: "2026-12-01" } }) });
/** A large map warns even without a five-hour window, and its many plates read on their solid ground (#1564, the contrast pass). */
const mapScanCost = (api = false): Fixture => {
  const estimate = api ? { text: "$0.64–$4.00", api: true, measured: null }
    : { text: "about 1% of the week", measured: "2026-12-01" };
  const expected = api ? "about $0.64–$4.00 · Large map · about 1–2 min"
    : "Uses your Claude subscription · about 1–2 min Large map: may use a large share of your plan's limit";
  const map = JSON.parse(mapScanOf().map);
  const files = { ...mapScanOf().files };
  for (let i = map.parts.length; i < 16; i++) {
    const id = `module-${i}`;
    map.parts.push({ ...map.parts[0], id, name: `Module ${i}`, paths: [`src/${id}/`] });
    files[id] = 3;
  }
  return mapBaseOf(`
      const lines = [...document.querySelectorAll("#map-explain .map-scan-time")].filter(node => node.checkVisibility()).map((node) => node.textContent);
      if (JSON.stringify(lines) !== JSON.stringify([${JSON.stringify(expected)}])) return log("snap:fail the head's lines: " + JSON.stringify(lines));
      frame("with Draft the map's estimate");
      checkColours("with Draft the map's estimate");
      log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], map: JSON.stringify(map), files, estimate }), contrast: true });
};
// The base scan with App merged into Lib: Lib holds both folders, and Cli's line to Lib is the one left.
const mergedScan = (() => {
  const map = JSON.parse(mapScanOf().map);
  const lib = map.parts.find((part: { id: string }) => part.id === "lib");
  lib.paths.push("src/app/");
  map.parts = map.parts.filter((part: { id: string }) => part.id !== "app");
  map.links = map.links.filter((link: { from: string }) => link.from !== "app");
  return JSON.stringify(map);
})();
/** #1277: only the stub server (here in sessionStorage) keeps the choices across a real page reload. */
const mapScanReload = (): Fixture => ({
  ...mapBaseOf("", { map_state: mapState({ status: "none", source: null, from: null }) }),
  budget: 10000,
  snapSetup: `
    const read = window.fetch;
    const saved = JSON.parse(sessionStorage.choices ?? "null");
    let interrupted = !!saved;
    if (saved) fixture.map_scan.choices = saved;
    window.fetch = async (url, init) => {
      if (url === "/api/map_scan_save") sessionStorage.choices = JSON.stringify(JSON.parse(init.body).choices);
      if (url === "/api/map_scan_edit") {
        const { edit } = JSON.parse(init.body);
        if (edit.kind === "split" && edit.part === "gone") return { ok: false, json: async () => "no part gone" };
        if (edit.kind === "merge" && interrupted) {
          interrupted = false;
          throw new TypeError("Failed to fetch");
        }
        if (edit.kind === "merge") return { ok: true, json: async () => ({ ...fixture.map_scan, map: ${JSON.stringify(mergedScan)} }) };
        if (edit.kind === "home" && edit.part === "lib") window.placed = edit.files;
      }
      return read(url, init);
    };`,
  snapScript: `
    const screen = document.querySelector("#map .map-scan");
    const pick = screen.querySelector("[data-key='scan placed tests/'] select");
    const app = screen.querySelector(".plate[data-id=app] .plate-open");
    const copy = screen.querySelector("[data-key='scan placed reference-copy/'] select");
    if (!sessionStorage.reloaded) {
      copy.value = "off";
      copy.dispatchEvent(new Event("change"));
      await new Promise((done) => setTimeout(done, 100));
      pick.value = "lib";
      pick.dispatchEvent(new Event("change"));
      await new Promise((done) => setTimeout(done, 100));
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      ${adjustRow}
      const held = await adjustRow("part", "app");
      held.querySelector("select").value = "lib";
      held.querySelector("form").requestSubmit();
      await new Promise((done) => setTimeout(done, 100));
      if (screen.querySelector(".plate[data-id=app]")) return log("snap:fail merge did not apply before reload");
      sessionStorage.reloaded = "yes";
      location.reload();
      return;
    }
    if (copy.value !== "off") return log("snap:fail copy placement lost on reload");
    if (pick.value !== "lib" || window.placed?.[0] !== "tests/app.test.ts") return log("snap:fail placement lost on reload");
    if (app || !screen.querySelector(".plate[data-id=lib]")) return log("snap:fail merge lost on reload");
    document.getElementById("map-more").click();
    document.getElementById("map-adjust").click();
    log("scan restored");`,
  snapDone: "scan restored",
});

/** A removed placement target and a stale split leave today's default and the still-valid merge. */
const mapScanReloadChanged = (): Fixture => ({
  ...mapScanReload(),
  map_scan: mapScanOf({ choices: {
    placed: { "tests/": "gone", "reference-copy/": "off" },
    own: [{ kind: "split", part: "gone" }, { kind: "merge", part: "app", into: "lib" }],
  } }),
  snapScript: `
    const screen = document.querySelector("#map .map-scan");
    const pick = screen.querySelector("[data-key='scan placed tests/'] select");
    if (pick.value !== "new") return log("snap:fail stale placement did not revert to the fresh scan");
    const reason = screen.querySelector("[data-key='scan failed']")?.textContent;
    if (!reason?.includes("tests/") || /gone|draft/i.test(reason)) return log("snap:fail dropped choice says " + reason);
    const kept = JSON.parse(sessionStorage.choices ?? "null");
    if (kept?.placed["tests/"] || kept?.placed["reference-copy/"] !== "off" || kept.own.length !== 1 || kept.own[0].kind !== "merge" || screen.querySelector(".plate[data-id=app]")) return log("snap:fail wrong choices after replay: " + JSON.stringify(kept));
    document.getElementById("map-more").click();
    document.getElementById("map-adjust").click();
    log("scan restored");`,
});

/**
 * A scan with no part (#1403, "No part"): the box names what it did not recognise and Explain my map waits. One press sets those folders'
 * placement rows to Its own part and replays, no ignore before them (the stub refuses a file already left off, as the server does); with the
 * parts taken back Explain my map waits again, and the parts made are still there after a reload.
 */
const mapScanNoPart = (): Fixture => ({
  ...mapBaseOf("", {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: mapScanOf({
      map: JSON.stringify({ version: 2, extractors: [], parts: [], actors: [], links: [], ignored: [], laws: [] }),
      files: {}, read_languages: [], unread_languages: [], ignore_candidates: [], loose_tests: [], splits: {},
      loose_files: ["README.md", "main.abc", "docs/guide.md", "lib/a.xyz", "lib/b.xyz"],
      unrecognised: [{ folder: "lib/", extension: "xyz", count: 2 }, { folder: "", extension: "abc", count: 1 }],
      placements: [
        { folder: "", files: ["README.md", "main.abc"], place: "off", reason: "Config files at the root", holds_parts: false, copy: false },
        { folder: "docs/", files: ["docs/guide.md"], place: "off", reason: "No code", holds_parts: false, copy: false },
        { folder: "lib/", files: ["lib/a.xyz", "lib/b.xyz"], place: "off", reason: "No code", holds_parts: false, copy: false },
      ],
    }),
  }),
  budget: 10000,
  snapSetup: `
    const read = window.fetch;
    const saved = JSON.parse(sessionStorage.choices ?? "null");
    if (saved) fixture.map_scan.choices = saved;
    window.__edits = [];
    window.fetch = async (url, init) => {
      if (url === "/api/map_scan_save") sessionStorage.choices = JSON.stringify(JSON.parse(init.body).choices);
      if (url !== "/api/map_scan_edit") return read(url, init);
      const { map, edit } = JSON.parse(init.body);
      const doc = JSON.parse(map);
      window.__edits.push(edit);
      if (edit.kind === "home") {
        const off = edit.files.find((file) => doc.ignored.some((path) => file.startsWith(path)));
        if (off) return { ok: false, json: async () => off + " is not a loose file" };
        const id = edit.files[0].includes("/") ? edit.files[0].split("/")[0] : "root";
        doc.parts.push({ id, name: id[0].toUpperCase() + id.slice(1), caption: "Not yet described", purpose: "Not yet described.", holds: [], tier: "core", paths: id === "root" ? edit.files : [id + "/"] });
      } else doc.ignored.push(...(edit.kind === "off-files" ? edit.files : [edit.folder]));
      const files = Object.fromEntries(doc.parts.map((part) => [part.id, 2]));
      return { ok: true, json: async () => ({ ...fixture.map_scan, map: JSON.stringify(doc), files }) };
    };`,
  snapScript: `
    const wait = (ms) => new Promise((done) => setTimeout(done, ms));
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const button = (words) => [...document.querySelectorAll("#map-explain button, .map-scan-box button")].find((b) => b.textContent === words && b.checkVisibility());
    const press = () => button("Make parts from these folders");
    const seen = () => ({
      box: screen.querySelector(".map-scan-box [data-key='scan no part']")?.textContent ?? null,
      plates: [...screen.querySelectorAll(".plate")].map((plate) => plate.dataset.id),
      press: !!press(),
      muted: button("Explain my map").getAttribute("aria-disabled") === "true",
      why: document.querySelector("#map-explain .map-scan-why")?.textContent ?? null,
    });
    const check = (when, want) => {
      if (JSON.stringify(seen()) !== JSON.stringify(want)) log("snap:fail " + when + ": " + JSON.stringify(seen()));
    };
    const none = { box: "The scan found no code it recognises: lib/ holds 2 .xyz files and the root holds 1 .abc file", plates: [], press: true, muted: true, why: "No parts yet" };
    const made = { box: null, plates: ["root", "lib"], press: false, muted: false, why: null };
    const pick = (folder) => screen.querySelector("[data-key='scan placed " + folder + "'] select");
    const set = async (folder, choice) => {
      pick(folder).value = choice;
      pick(folder).dispatchEvent(new Event("change"));
      await wait(100);
    };
    if (sessionStorage.reloaded) {
      check("after a reload", made);
      if (["", "docs/", "lib/"].map((folder) => pick(folder).value).join() !== "new,off,new") log("snap:fail the placed rows after a reload");
      return log("parts kept");
    }
    check("before the press", none);
    const words = [...screen.querySelectorAll("[data-key='scan no part'] code")].map((code) => code.textContent);
    if (words.join() !== "lib/,.xyz,.abc" || screen.querySelector("[data-key='scan no part'] code:not([translate=no])")) log("snap:fail the folders and extensions are not in code: " + words);
    window.__edits.length = 0;
    press()?.click();
    await wait(200);
    check("after the press", made);
    const sent = window.__edits.map((edit) => [edit.kind, edit.folder ?? edit.files.length].join(" "));
    if (sent.join() !== "home 2,ignore-folder docs/,home 2") log("snap:fail the press replayed " + JSON.stringify(sent));
    if (!document.activeElement?.closest(".plate")) log("snap:fail focus left the page's new plates for " + document.activeElement?.outerHTML.slice(0, 80));
    await set("", "off");
    check("with one part taken back", { ...made, plates: ["lib"] });
    await set("lib/", "off");
    check("with both taken back", none);
    press()?.click();
    await wait(200);
    check("after a second press", made);
    if (sessionStorage.choices !== JSON.stringify({ placed: { "": "new", "lib/": "new" }, own: [] })) log("snap:fail the choices saved: " + sessionStorage.choices);
    sessionStorage.reloaded = "yes";
    location.reload();`,
  snapDone: "parts kept",
});

/**
 * Merge into… in Adjust parts (#753, story 9; tickets #761, #1564): App's row opens to the other parts to merge into and Split by subfolders
 * muted, as its folder has none. Merging it into Lib sends the held skeleton and the edit; the answer redraws the plates, the rows and the
 * lines (Cli's line to Lib alone) while the open drawer stays, the same node, and the focus goes to Lib's row.
 */
const mapScanMerge = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    ${adjustRow}
    const drawer = screen.querySelector(".map-scan-adjust");
    const held = await adjustRow("part", "app");
    if (!held) return log("snap:fail Adjust parts has no row for App");
    const rows = () => [...drawer.querySelectorAll(".map-scan-part summary")].map((each) => each.textContent);
    if (JSON.stringify(rows()) !== JSON.stringify(["Appsrc/app/ · 12 files", "Clisrc/cli/ · 1 file", "Libsrc/lib/ · 30 files"])) log("snap:fail the rows: " + JSON.stringify(rows()));
    const options = [...held.querySelectorAll("select option")].map((o) => o.textContent);
    if (JSON.stringify(options) !== JSON.stringify(["Merge into…", "Cli", "Lib"])) log("snap:fail Merge into offers " + JSON.stringify(options));
    if (!held.querySelector("select").labels?.length) log("snap:fail the part's select has no label");
    // With no part chosen Merge sends nothing.
    held.querySelector("form").requestSubmit();
    const split = [...held.querySelectorAll("button")].find((b) => b.textContent === "Split by subfolders");
    if (split?.getAttribute("aria-disabled") !== "true") log("snap:fail App's Split by subfolders is not muted, though its folder has no subfolders");
    split?.click();
    await wait(50);
    if (window.__sent.length) log("snap:fail a muted split, or a merge into no part, was sent");
    frame("with App's row open");
    checkColours("with App's row open");
    // A manual camera separates placement from the following camera's refit.
    screen.querySelector(".map-canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: 60, bubbles: true, cancelable: true }));
    const survivors = [...screen.querySelectorAll(".plate:not([data-id=app])")].map(node => [node.dataset.id, node.getBoundingClientRect()]);
    held.querySelector("select").value = "lib";
    held.querySelector("form").requestSubmit();
    await wait(300);
    const sent = window.__sent[0];
    if (sent?.edit?.kind !== "merge" || sent.edit.part !== "app" || sent.edit.into !== "lib" || sent.project !== "/w/plotkeeper" || !sent.map?.includes('"src/app/"')) log("snap:fail the merge sent " + JSON.stringify(sent));
    if (!drawer.matches(":popover-open") || JSON.stringify(rows()) !== JSON.stringify(["Clisrc/cli/ · 1 file", "Libsrc/lib/, src/app/ · 42 files"])) log("snap:fail the drawer after the merge: " + JSON.stringify(rows()));
    const after = document.querySelector("#map .map-scan");
    if (after !== screen) log("snap:fail the scan screen was drawn anew");
    for (const [id, before] of survivors) {
      const now = after.querySelector('.plate[data-id="' + id + '"]')?.getBoundingClientRect();
      if (!now || ["x","y","width","height"].some(key => Math.abs(now[key] - before[key]) > 1)) log("snap:fail merge moved " + id);
    }
    if (after.querySelector(".map-scan-adjust") !== drawer) log("snap:fail the drawer was drawn anew, not kept open");
    const plates = [...after.querySelectorAll(".plate")].map((p) => p.dataset.id);
    if (JSON.stringify(plates) !== JSON.stringify(["cli", "lib"])) log("snap:fail the plates after the merge: " + JSON.stringify(plates));
    const lines = [...after.querySelectorAll(".map-links line.link")].map((l) => l.dataset.link);
    if (JSON.stringify(lines) !== JSON.stringify(["cli-lib"])) log("snap:fail the lines after the merge: " + JSON.stringify(lines));
    for (const line of after.querySelectorAll(".map-links line.link")) if (!(Number(line.getAttribute("x1")) > 0)) log("snap:fail a line is not placed: " + line.outerHTML);
    const lib = after.querySelector(".plate[data-id=lib]");
    if (lib?.querySelector(".plate-caption")?.textContent !== "src/lib/ +1 · 42 files") log("snap:fail Lib's plate says " + lib?.textContent);
    if (document.activeElement !== drawer.querySelector("[data-key='adjust part:lib'] summary")) log("snap:fail focus is not on the row of the part merged into, but on " + document.activeElement?.outerHTML.slice(0, 80));
    if (!screen.querySelector(".map-draft")?.textContent.includes('"src/app/"')) log("snap:fail the copy-prompt lost the merged folder");
    frame("after the merge");
    checkColours("after the merge");
    // Stop before any writer lands starts a fresh scan, closing the gap.
    const centres = () => [...document.querySelectorAll("#map-body .plate")].map(n => [n.dataset.id, n.style.left, n.style.top]).join();
    const merged = centres();
    document.querySelector("#map-explain button").click();
    await wait(250);
    if (centres() !== merged) return log("snap:fail Draft closed the merge gap");
    const stop = [...document.querySelectorAll("#map-build button")].find(b => b.textContent === "Stop");
    if (!stop) return log("snap:fail no Stop after merge");
    stop.click();
    await wait(300);
    const scan = document.querySelector(".map-scan:not(.map-drafting)");
    if (!scan || centres() === merged) return log("snap:fail Stop kept the draft's layout");
    const area = scan.querySelector(".map-canvas").getBoundingClientRect();
    const bounds = [...scan.querySelectorAll(".plate")].map(n => n.getBoundingClientRect());
    if (Math.abs(Math.min(...bounds.map(b => b.left)) + Math.max(...bounds.map(b => b.right)) - area.left - area.right) > 2)
      log("snap:fail Stop left the new scan at the old camera");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    // No loose files placed, so no edit is replayed before the merge: the stub answers every edit with the merged skeleton.
    map_scan: mapScanOf({ placements: [] }),
    map_draft_start: draftOf([], { map: mergedScan, groups: [group(["cli", "lib"], "writing")] }),
    map_scan_edit: mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 } }),
  });
/**
 * Placed for you (#1092, stories 4-13; ticket #1100): the scan placed every loose folder, so Adjust parts says "3 loose files placed for you (2
 * new parts)", and has a row a folder, each with its reason and a picker already on the scan's choice: Off
 * the map, Its own part or a part the scan proposed; a copy's, Keep or Off the map. A change replays the scan as it came, every placement in
 * order with the changed one, says "Your choice" in its row and recounts them, the focus staying on the picker.
 */
const mapScanPlaced = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    ${adjustRow}
    await adjustRow("part", "app");
    const drawer = screen.querySelector(".map-scan-drawer:popover-open");
    if (!drawer) return log("snap:fail Adjust parts opens no drawer");
    const line = () => drawer.querySelector(".map-scan-sub").textContent;
    if (line() !== "Optional. Everything already has a place: 3 loose files placed for you (2 new parts).") log("snap:fail the drawer says " + JSON.stringify(line()));
    const section = drawer.querySelector(".map-scan-sec[data-key='scan placed']");
    if (section?.querySelector(".map-scan-h")?.textContent !== "Placed for you") return log("snap:fail the drawer has no Placed for you list");
    const off = [...section.querySelectorAll(":scope > .map-scan-sub")].filter((each) => each.textContent === "Off the map: no part, and its changes don't show.");
    if (off.length !== 1) log("snap:fail the list says what Off the map means " + off.length + " times");
    const rows = () => [...section.querySelectorAll(".map-scan-row")].map((row) => [row.querySelector(".map-scan-name").textContent, row.querySelector(".map-scan-count").textContent, row.querySelector(".map-scan-placed-why").textContent, row.querySelector("select").value]);
    const placed = [["src", "2 files", "Code beside src's parts, so its own part", "new"], ["tests", "1 file", "Code no part holds, so its own part", "new"], ["reference-copy", "copy", "May be a copy: leave it out if it is", "keep"]];
    if (JSON.stringify(rows()) !== JSON.stringify(placed)) log("snap:fail the placed rows: " + JSON.stringify(rows()));
    const offered = (name) => [...section.querySelector("[data-key='scan placed " + name + "'] select").options].map((o) => o.textContent);
    if (JSON.stringify(offered("src/")) !== JSON.stringify(["Off the map", "Its own part", "Into App", "Into Cli", "Into Lib"])) log("snap:fail a row offers " + JSON.stringify(offered("src/")));
    if (JSON.stringify(offered("reference-copy/")) !== JSON.stringify(["Keep on the map", "Off the map"])) log("snap:fail the copy's row offers " + JSON.stringify(offered("reference-copy/")));
    for (const pick of drawer.querySelectorAll("select")) if (!pick.labels?.length) log("snap:fail a select has no label");
    frame("with the Placed for you list");
    checkColours("with the Placed for you list");
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    const pick = section.querySelector("[data-key='scan placed tests/'] select");
    pick.focus();
    pick.value = "lib";
    pick.dispatchEvent(new Event("change"));
    await wait(500);
    const edits = window.__sent.map((call) => call.edit);
    const replayed = [{ kind: "home", files: ["src/index.ts", "src/main.ts"], part: null }, { kind: "home", files: ["tests/app.test.ts"], part: "lib" }];
    if (JSON.stringify(edits) !== JSON.stringify(replayed)) log("snap:fail the change replayed " + JSON.stringify(edits));
    if (window.__sent[0]?.map !== ${JSON.stringify(mapScanOf().map)}) log("snap:fail the replay did not start from the scan as it came");
    const after = drawer.querySelector(".map-scan-sec[data-key='scan placed'] [data-key='scan placed tests/']");
    if (after?.querySelector(".map-scan-placed-why")?.textContent !== "Your choice" || after.querySelector("select").value !== "lib") log("snap:fail the changed row says " + after?.textContent);
    if (line() !== "Optional. Everything already has a place: 3 loose files placed for you (1 new part).") log("snap:fail the drawer's line after the change says " + JSON.stringify(line()));
    if (document.activeElement !== after?.querySelector("select")) log("snap:fail focus left the changed picker for " + document.activeElement?.outerHTML.slice(0, 80));
    frame("after a row is changed");
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf() });
/**
 * When Claude Code cannot run, the head has Use your own agent and why in place of Explain my map, and its press opens the prompt; with no
 * part, the box says so too.
 */
const mapScanNoClaude = () => scanUnavailable("Needs the claude CLI, which is not on your PATH.");
const mapScanRunsRefused = () => scanUnavailable(runsRefused);
const mapScanNoPartNoClaude = () => scanUnavailable("Needs the claude CLI, which is not on your PATH.", {
  map: JSON.stringify({ version: 2, parts: [], actors: [], links: [], ignored: [], laws: [] }), files: {}, splits: {},
});
const scanUnavailable = (reason: string, scan: Partial<MapScan> = {}): Fixture =>
  mapOpened(`
    const head = document.getElementById("map-explain");
    const own = head.querySelector("button");
    if (head.querySelectorAll("button").length !== 1 || own.textContent !== "Use your own agent" || !own.checkVisibility()) return log("snap:fail the head holds " + head.textContent);
    if (head.querySelector(".map-scan-why")?.textContent !== ${JSON.stringify(reason)}) log("snap:fail the head gives no reason: " + head.textContent);
    if (!head.querySelector(".map-scan-alone")?.checkVisibility()) log("snap:fail the head does not say where the map goes: " + head.textContent);
    if (!!document.querySelector("#map .map-scan-box") !== ${"map" in scan}) log("snap:fail the box: " + document.querySelector("#map .map-scan-box")?.textContent);
    own.click();
    await wait(100);
    if (!document.querySelector("#map .map-scan-own-agent:popover-open .map-draft")) log("snap:fail Use your own agent opens no prompt");
    document.querySelector("#map .map-scan-own-agent").hidePopover();
    log("copy-prompt leads");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ run_unavailable: reason, placements: [], ...scan }) });
/**
 * The layout follows the payload while the Map view stays open (#760): a repository with no map shows a quiet line while its scan runs, then the
 * scan screen; once a map appears (the user's agent wrote it into the checkout), the window's focus draws the map, and the scan is gone.
 */
const mapScanSwitch = (): Fixture =>
  mapOpened(`
    const body = document.getElementById("map-body");
    if (!body.textContent.includes("Scanning")) log("snap:fail no line while the scan runs: " + body.textContent);
    if (body.querySelector(".map-scan")) log("snap:fail the scan screen shows before its scan");
    await wait(1500);
    if (!body.querySelector(".map-scan .plate.draft")) return log("snap:fail the scan did not draw once it came: " + body.textContent);
    const fetched = window.fetch;
    window.fetch = async (url, init) => {
      if (!String(url).endsWith("/api/map_state")) return fetched(url, init);
      return { ok: true, status: 200, json: async () => (${JSON.stringify(mapState({ from: "checkout" }))}) };
    };
    window.dispatchEvent(new Event("focus"));
    await wait(400);
    if (body.querySelector(".map-scan, .plate.draft")) log("snap:fail the scan stays once a map appears");
    if (!body.querySelector(".map-canvas .plate[data-id=shell]")) log("snap:fail the map that appeared is not drawn");
    if (document.getElementById("map-ref").textContent !== "Map not committed yet") log("snap:fail the head says " + document.getElementById("map-ref").textContent);
    log("switch ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: { __delay: 3500, value: mapScanOf() } as never, budget: 9000, snapDone: "switch ok" });
// Back to one part on the zone: Lib holds every path of the zone's parts, and the zone is gone.
const foldedScan = (() => {
  const { zones: _, ...map } = zonedSkeleton;
  const parts = [zonedPart("app", "App", ["src/app/"]), zonedPart("cli", "Cli", ["src/cli/"]), zonedPart("lib", "Lib", ["src/lib/index.ts", "src/lib/core/", "src/lib/net/"])];
  const links = [{ id: "app-lib", from: "app", to: "lib", kind: "import" }, { id: "cli-lib", from: "cli", to: "lib", kind: "import" }];
  return mapScanOf({ map: JSON.stringify({ ...map, parts, links }), files: { app: 12, cli: 1, lib: 30 }, splits: {} });
})();
/**
 * The scan screen with one zone (spec #855, "The scan screen"): the zone is an open frame, its name and part count on its header and its
 * parts' grey plates inside it, at the Map view's open-frame geometry, and the lines from App and Cli end at the frame, none drawn between
 * its own parts. In Adjust parts, Split's hint says it makes a zone in a top-level part's row and adds parts in a zone's. The header's press
 * opens the drawer at the zone's row, whose Back to one part sends `fold` and puts the focus on the merged part's row. Folding a zone keeps the per-part rate and shortens the estimate.
 */
const mapScanZone = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen: " + document.getElementById("map-body").textContent);
    const hintText = (node) => document.getElementById(node?.getAttribute("interestfor") ?? node?.getAttribute("data-hint") ?? "")?.textContent;
    const time = () => document.querySelector("#map-explain .map-scan-time")?.textContent;
    if (time() !== "Uses your Claude Code login · about 2–5 min") log("snap:fail the five-part fallback hint says " + JSON.stringify(time()));
    const zoneFrame = screen.querySelector(".zone-frame[data-id='src-lib']");
    if (!zoneFrame) return log("snap:fail the zone is not drawn as a frame");
    const head = zoneFrame.querySelector(".zone-head .plate-open");
    if (head?.querySelector(".plate-name")?.textContent !== "Lib" || head.querySelector(".plate-count")?.textContent !== "3 parts") log("snap:fail the frame's header says " + head?.textContent);
    // Its parts are plates inside it, on its grid; App and Cli stand outside it.
    const box = (node) => node.getBoundingClientRect();
    const within = (inner, outer) => inner.left >= outer.left - 1 && inner.right <= outer.right + 1 && inner.top >= outer.top - 1 && inner.bottom <= outer.bottom + 1;
    const plates = Object.fromEntries([...screen.querySelectorAll(".plate")].map((p) => [p.dataset.id, p]));
    if (JSON.stringify(Object.keys(plates)) !== JSON.stringify(["app", "cli", "lib", "core", "net"])) log("snap:fail the plates: " + JSON.stringify(Object.keys(plates)));
    for (const id of ["lib", "core", "net"]) if (!plates[id] || !within(box(plates[id]), box(zoneFrame))) log("snap:fail " + id + "'s plate is not inside the zone's frame");
    for (const id of ["app", "cli"]) if (!plates[id] || within(box(plates[id]), box(zoneFrame))) log("snap:fail " + id + "'s plate is inside the zone's frame");
    if (!(box(plates.lib).bottom <= box(plates.net).top || box(plates.core).bottom <= box(plates.net).top)) log("snap:fail the zone's third part is not on a second row");
    if (!(box(head).bottom <= box(plates.lib).top)) log("snap:fail the header overlaps the zone's first part");
    if (parseFloat(plates.core.style.top) - parseFloat(plates.lib.style.top) !== 12) log("snap:fail scan zone lost its stagger");
    // The lines are rolled up to the frame: one from App and one from Cli, each ending at its rim, none between the zone's parts.
    const lines = [...screen.querySelectorAll(".map-links line.link")];
    if (JSON.stringify(lines.map((l) => l.dataset.link)) !== JSON.stringify(["app-core", "cli-net"])) log("snap:fail the scan's lines: " + JSON.stringify(lines.map((l) => l.dataset.link)));
    const world = screen.querySelector(".map-world");
    const [w, h] = [parseFloat(zoneFrame.style.width), parseFloat(zoneFrame.style.height)];
    const [cx, cy] = [parseFloat(zoneFrame.style.left), parseFloat(zoneFrame.style.top)];
    for (const line of lines) {
      const [x, y] = [Number(line.getAttribute("x2")), Number(line.getAttribute("y2"))];
      const onRim = (Math.abs(Math.abs(x - cx) - w / 2) < 1 && Math.abs(y - cy) <= h / 2 + 1) || (Math.abs(Math.abs(y - cy) - h / 2) < 1 && Math.abs(x - cx) <= w / 2 + 1);
      if (!onRim) log("snap:fail " + line.dataset.link + " does not end at the frame's rim: " + line.outerHTML);
    }
    // Everything is fitted to the canvas as it is drawn, with no wait for a frame, which snap's Chrome may draw late.
    if (!world.style.transform.includes("scale")) log("snap:fail the world is not fitted");
    const area = box(screen.querySelector(".map-canvas"));
    for (const node of [zoneFrame, ...Object.values(plates)]) if (!within(box(node), area)) log("snap:fail " + (node.dataset.id ?? "a node") + " is cut by the canvas's edge");
    frame("with a zone");
    checkColours("with a zone");
    // Split's hint: a top-level part makes a zone, a zone's part adds parts to it; the label stays.
    ${adjustRow}
    const drawer = screen.querySelector(".map-scan-adjust");
    const inOrder = [...drawer.querySelectorAll(".map-scan-part")].map((each) => each.dataset.key.replace("adjust ", "")).join();
    if (inOrder !== "part:app,part:cli,zone:src-lib,part:lib,part:core,part:net") log("snap:fail the rows, a zone before its parts: " + inOrder);
    let held = await adjustRow("part", "app");
    let split = [...(held?.querySelectorAll("button") ?? [])].find((b) => b.dataset.key === "scan split app");
    if (split?.textContent !== "Split by subfolders") log("snap:fail App's Split is labelled " + split?.textContent);
    if (hintText(split) !== "Make a zone of src/app/api/ and src/app/web/") log("snap:fail App's Split hint says " + JSON.stringify(hintText(split)));
    held = await adjustRow("part", "core");
    split = [...(held?.querySelectorAll("button") ?? [])].find((b) => b.dataset.key === "scan split core");
    if (split?.textContent !== "Split by subfolders") log("snap:fail Core's Split is labelled " + split?.textContent);
    if (hintText(split) !== "Make a part of each of src/lib/core/disk/ and src/lib/core/mem/") log("snap:fail Core's Split hint says " + JSON.stringify(hintText(split)));
    frame("with a zone's part's row open");
    drawer.hidePopover();
    // The header's press opens Adjust parts at the zone's row, which holds Back to one part.
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    head.focus();
    head.click();
    await wait(100);
    held = drawer.querySelector("[data-key='adjust zone:src-lib']");
    if (!drawer.matches(":popover-open") || !held?.open) return log("snap:fail the header's press does not open Adjust parts at its zone");
    if (document.activeElement !== held.querySelector("summary")) log("snap:fail a key's press on the header leaves the focus on " + document.activeElement?.outerHTML.slice(0, 80));
    const [rowBox, drawerBox] = [box(held), box(drawer)];
    if (rowBox.top < drawerBox.top || rowBox.bottom > drawerBox.bottom) log("snap:fail the zone's row is out of sight: " + JSON.stringify([rowBox, drawerBox]));
    const fold = held.querySelector("button[data-key='scan fold src-lib']");
    if (fold?.textContent !== "Back to one part") return log("snap:fail the zone's row holds " + held.textContent);
    if (hintText(fold) !== "Merge its 3 parts into one") log("snap:fail Back to one part's hint says " + JSON.stringify(hintText(fold)));
    if (held.querySelector("select") || [...held.querySelectorAll("button")].some((b) => b.textContent === "Split by subfolders")) log("snap:fail the zone's row offers a part's");
    const initialCamera = world.style.transform;
    frame("with the zone's row open");
    checkColours("with the zone's row open");
    fold.click();
    await wait(300);
    const sent = window.__sent[0];
    if (sent?.edit?.kind !== "fold" || sent.edit.zone !== "src-lib" || !sent.map?.includes('"src-lib"')) log("snap:fail Back to one part sent " + JSON.stringify(sent));
    if (!drawer.matches(":popover-open")) log("snap:fail the drawer closed after Back to one part");
    if (screen.querySelector(".zone-frame")) log("snap:fail the frame stays after Back to one part");
    for (const id of ["app", "cli", "lib"]) {
      const node = screen.querySelector('.plate[data-id="' + id + '"]');
      if (node.style.left !== plates[id].style.left || node.style.top !== plates[id].style.top) log("snap:fail fold moved " + id);
    }
    const bounds = [...screen.querySelectorAll(".plate")].map(box);
    if (screen.querySelector(".map-world").style.transform === initialCamera ||
        Math.abs(Math.min(...bounds.map(b => b.left)) + Math.max(...bounds.map(b => b.right)) - area.left - area.right) > 2)
      log("snap:fail following camera did not refit on fold");
    if (time() !== "Uses your Claude Code login · about 1–4 min") log("snap:fail the three-part fallback hint says " + JSON.stringify(time()));
    const lib = screen.querySelector(".plate[data-id=lib]");
    if (lib?.querySelector(".plate-caption")?.textContent !== "src/lib/index.ts +2 · 30 files") log("snap:fail Lib's plate says " + lib?.textContent);
    const merged = drawer.querySelector("[data-key='adjust part:lib'] summary");
    if (document.activeElement !== merged) log("snap:fail focus is not on the merged part's row, but on " + document.activeElement?.outerHTML.slice(0, 80));
    // The header that opened the drawer went with its zone: closing it leaves the focus on the ⋯ menu's button.
    drawer.hidePopover();
    await wait(100);
    if (document.activeElement?.id !== "map-more") log("snap:fail closing the drawer dropped the focus on " + document.activeElement?.outerHTML.slice(0, 80));
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: zonedScan({ fallback: true, ms_per_part: 24000 }), map_scan_edit: { ...foldedScan, fallback: true, ms_per_part: 24000 } });
// Core merged into App out of the zone: Lib's zone keeps Lib and Net. Then Net merged into Cli leaves Lib alone, and the zone goes.
const zoneOfTwo = JSON.stringify({
  ...zonedSkeleton,
  parts: [zonedPart("app", "App", ["src/app/", "src/lib/core/"]), zonedPart("cli", "Cli", ["src/cli/"]), zonedPart("lib", "Lib", ["src/lib/index.ts"], "src-lib"), zonedPart("net", "Net", ["src/lib/net/"], "src-lib")],
  links: [{ id: "cli-net", from: "cli", to: "net", kind: "import" }, { id: "lib-app", from: "lib", to: "app", kind: "import" }, { id: "net-app", from: "net", to: "app", kind: "import" }],
});
const zoneGone = (() => {
  const { zones: _, ...map } = zonedSkeleton;
  const parts = [zonedPart("app", "App", ["src/app/", "src/lib/core/"]), zonedPart("cli", "Cli", ["src/cli/", "src/lib/net/"]), zonedPart("lib", "Lib", ["src/lib/index.ts"])];
  return JSON.stringify({ ...map, parts, links: [{ id: "cli-app", from: "cli", to: "app", kind: "import" }, { id: "lib-app", from: "lib", to: "app", kind: "import" }] });
})();
/**
 * The one-part rule on the scan screen (spec #855): an edit that leaves a zone with one part removes it, and Adjust parts says so in a polite
 * live region, "Lib had one part left, so it is no longer a zone.", until the next edit, whose answer clears it. `mapScanDissolvedNone`
 * is the line when no part is left.
 */
const mapScanDissolved = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-adjust");
    const region = card.querySelector("[data-key='scan dissolved']");
    if (region?.getAttribute("aria-live") !== "polite" || region.textContent !== "") return log("snap:fail the drawer has no quiet polite region before an edit: " + region?.outerHTML);
    // Each canvas an edit draws is fitted in the task that draws it, before Chrome draws a frame. Checked once the task's other microtasks have run, as no frame can come between them.
    const unfitted = [];
    new MutationObserver(() => queueMicrotask(() => {
      const world = screen.querySelector(".map-canvas .map-world");
      if (!world?.style.transform.includes("scale")) unfitted.push(world?.outerHTML.slice(0, 80));
    })).observe(screen, { childList: true });
    ${adjustRow}
    const merge = async (id, into) => {
      const held = await adjustRow("part", id);
      held.querySelector("select").value = into;
      held.querySelector("form").requestSubmit();
      await wait(300);
    };
    await merge("net", "cli");
    if (screen.querySelector(".zone-frame")) log("snap:fail the zone's frame stays once it has one part");
    const lines = [...region.querySelectorAll("p")].map((p) => p.textContent);
    if (JSON.stringify(lines) !== JSON.stringify(["Lib had one part left, so it is no longer a zone."])) log("snap:fail the drawer says " + JSON.stringify(region.textContent));
    if (card.querySelector("[data-key='scan dissolved']") !== region) log("snap:fail the live region was drawn anew, so it may not be read out");
    frame("with a zone dissolved");
    checkColours("with a zone dissolved");
    await merge("lib", "app");
    if (region.textContent !== "") log("snap:fail the next edit left the line: " + region.textContent);
    if (unfitted.length) log("snap:fail a canvas was drawn unfitted: " + JSON.stringify(unfitted));
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: zonedScan({ map: zoneOfTwo, files: { app: 30, cli: 1, lib: 2, net: 10 }, splits: {} }),
    // Each edit's answer by the skeleton it was sent: the first removes the zone, the next removes nothing.
    map_scan_edit: { __by: "map", values: { [zoneOfTwo]: mapScanOf({ map: zoneGone, dissolved: [{ name: "Lib", left: 1 }] }), [zoneGone]: mapScanOf({ map: zoneGone }) } } as never,
  });
// The zoned scan with a second zone, Vendor, of X and Y in vendor/, a folder that looks like a copy.
const vendorZoned = JSON.stringify({
  ...zonedSkeleton,
  parts: [...zonedSkeleton.parts, zonedPart("x", "X", ["vendor/x/"], "vendor"), zonedPart("y", "Y", ["vendor/y/"], "vendor")],
  zones: [...zonedSkeleton.zones, { id: "vendor", name: "Vendor", caption: "Not yet described", purpose: "Not yet described." }],
});
/**
 * The one-part rule when no part is left (spec #855): vendor/, which holds all of a zone's parts, looks like a copy, so the scan places it off
 * the map (#1092, story 8) and the zone goes, the drawer's line saying none was left, "Vendor had no parts left, so it is no longer a zone.",
 * not that one was. Keep in its Placed for you row replays the scan without it, bringing the zone back and clearing the line.
 */
const mapScanDissolvedNone = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-adjust");
    const region = card.querySelector("[data-key='scan dissolved']");
    await wait(300);
    if (screen.querySelector(".zone-frame[data-id=vendor]")) log("snap:fail the zone's frame stays with no part in it");
    const lines = [...region.querySelectorAll("p")].map((p) => p.textContent);
    if (JSON.stringify(lines) !== JSON.stringify(["Vendor had no parts left, so it is no longer a zone."])) log("snap:fail the drawer says " + JSON.stringify(region.textContent));
    frame("with a zone left with no parts");
    const pick = card.querySelector("[data-key='scan placed vendor/'] select");
    if (JSON.stringify([...(pick?.options ?? [])].map((o) => o.textContent)) !== JSON.stringify(["Keep on the map", "Off the map"])) return log("snap:fail the copy's row offers " + pick?.textContent);
    pick.value = "keep";
    pick.dispatchEvent(new Event("change"));
    await wait(300);
    if (!screen.querySelector(".zone-frame[data-id=vendor]")) log("snap:fail the zone is not back once the copy is kept");
    if (region.textContent !== "") log("snap:fail the line stays once the copy is kept: " + region.textContent);
    if (card.querySelector("[data-key='scan placed vendor/'] .map-scan-placed-why")?.textContent !== "Your choice") log("snap:fail the kept copy's row does not say it is the person's choice");
    log("base ok");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: zonedScan({ map: vendorZoned, files: { app: 12, cli: 1, lib: 2, core: 18, net: 10, x: 3, y: 2 }, ignore_candidates: [{ path: "vendor/", ticked: false }], placements: [{ folder: "vendor/", files: [], place: "off", reason: "Looks like a copy", holds_parts: false, copy: true }] }),
    map_scan_edit: { __by: "map", values: { [vendorZoned]: zonedScan({ map: JSON.stringify({ ...zonedSkeleton, ignored: ["vendor/"] }), ignore_candidates: [{ path: "vendor/", ticked: true }], dissolved: [{ name: "Vendor", left: 0 }] }) } } as never,
  });
const mapScanBecomesUnreadable = (): Fixture =>
  mapOpened(`
    ${draftHarness}
    const title = () => document.querySelector("#map-body .map-empty-title")?.textContent;
    if (!document.querySelector("#map-body .map-scan .plate")) return log("snap:fail the scan was missing before the file appeared");
    answer("map_state", ${JSON.stringify(mapState({ status: "unreadable", from: "checkout", source: null, note: brokenFile }))});
    window.dispatchEvent(new Event("focus"));
    await wait(400);
    if (title() !== "This map does not read" || document.querySelector("#map-body .map-scan")) return log("snap:fail the scan stayed over the unreadable file");
    log("unreadable checkout ok");`, { map_state: mapState({ status: "none", source: null, from: null }), snapDone: "unreadable checkout ok" });

// The same parts, links and ignored paths as `map`, each list and each link's fields the other way round.
const reordered = (map: string) => {
  const doc = JSON.parse(map);
  const links = doc.links.map((link: object) => Object.fromEntries(Object.entries(link).reverse()));
  return JSON.stringify({ ...doc, parts: doc.parts.toReversed(), links: links.toReversed(), ignored: doc.ignored.toReversed() });
};
const mapWeekScan = (building: boolean): Fixture =>
  mapOpened(`
    ${draftHarness}
    const marks = () => [...document.querySelectorAll(".plate.week-bracket")]
      .filter(node => getComputedStyle(node, "::after").content !== "none").map(node => node.dataset.id).sort().join();
    // The free map says its week in a part's panel alone (#1564): no line and no brackets, which a build has.
    const says = document.querySelector(".map-scan")?.textContent.includes("this week") ?? false;
    if (marks() !== "${building ? "app,lib" : ""}" || says !== ${building}) log("snap:fail the week line or the brackets: " + [says, marks()]);
    const line = document.getElementById("map-week");
    if (!${building} && !line.hidden) log("snap:fail the scan shows the live week line: " + line.textContent);
    if (${building}) {
      // #1475: the live map's own line, from before any text to after Ready.
      const says = (words, when) => {
        if (line.checkVisibility() !== !!words || (words && line.textContent !== words)) log("snap:fail " + when + " the week line says " + JSON.stringify([line.hidden, line.textContent]));
      };
      const summary = "2 areas changed this week, 1 by commits your agents co-wrote";
      const lead = (name) => summary + ". Start with " + name + ": most of this week's changes, and 2 parts depend on it";
      const refresh = async (answered) => {
        answer("map_week", answered);
        window.dispatchEvent(new Event("focus"));
        await wait(300);
      };
      const eachLine = async (when, name, quiet) => {
        await refresh(${JSON.stringify({ ...week, start: null })});
        says(summary, when + " with no starting part");
        await refresh(${JSON.stringify(base.map_week)});
        says(quiet, when + " in an empty week");
        await refresh(${JSON.stringify(week)});
        says(lead(name), when);
      };
      says(lead("Lib"), "before any text");
      await eachLine("while writing", "Lib", "");
      // A build the user zoomed stays where it is as the line comes (#1591). The map hears of its new size with a drawn frame.
      const drawnFrame = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const top = () => plate("lib").getBoundingClientRect().top;
      const canvas = document.querySelector("#map .map-canvas"), at = canvas.getBoundingClientRect();
      canvas.dispatchEvent(new WheelEvent("wheel", { ctrlKey: true, cancelable: true, deltaY: -60, clientX: at.x + at.width / 2, clientY: at.bottom - 20 }));
      await refresh(${JSON.stringify(base.map_week)});
      await drawnFrame();
      const mine = top();
      await refresh(${JSON.stringify(week)});
      await drawnFrame();
      if (Math.abs(top() - mine) > 1) log("snap:fail the week line moved the plates of a build the user zoomed by " + (top() - mine));
      answer("map_draft_stop", null);
      document.getElementById("build-stop").click();
      await wait(300);
      if (document.querySelector(".map-drafting")) log("snap:fail Stop did not return to the scan");
      says("", "after Stop returned to the scan");
      await land(${JSON.stringify(draftOf([], { groups: [group(["app"], "writing"), group(["lib", "cli"], "waiting")] }))});
      const start = line.querySelector("button");
      start?.click();
      const row = card("lib")?.querySelector("details[open]");
      if (!row?.checkVisibility() || document.activeElement !== row.querySelector("summary") || !row.textContent.includes("src/lib/") || !row.textContent.includes("Keep a backup (#42)")) log("snap:fail Start with did not open Lib's row: " + row?.textContent);
      if (document.querySelector(".sheet")) log("snap:fail Start with opened a sheet during the build");
      sent.length = 0;
      let hid = 0;
      new MutationObserver((changes) => { hid += changes.length; }).observe(line, { attributes: true, attributeFilter: ["hidden"] });
      await land(${JSON.stringify(draftOf(["app"], { groups: [group(["app"], "done"), group(["lib", "cli"], "writing")] }))});
      if (!card("lib")?.textContent.includes("This week") || !card("lib")?.textContent.includes("Keep a backup (#42)")) log("snap:fail missing week during writing");
      if (marks() !== "app,lib") log("snap:fail landing words lost the week's marks");
      await land(${JSON.stringify(checkedBuild)});
      says(lead("Store"), "at the last landing");
      // The save writes the same map in another order.
      answer("map_state", ${JSON.stringify({ ...savedCheckout, source: reordered(savedBuild.map) })});
      await land(${JSON.stringify(savedBuild)});
      if (document.querySelector(".map-drafting")) log("snap:fail Ready did not go live");
      says(lead("Store"), "at Ready");
      if (hid || sentOf("map_week").length || line.querySelector("button") !== start) log("snap:fail Ready hid, asked again or redrew the week line: " + [hid, sentOf("map_week").length]);
      document.querySelector(".sheet-close")?.click();
      start.click();
      if (!document.querySelector(".sheet[data-part=lib]")) log("snap:fail Start with did not open the sheet after Ready");
      await eachLine("after Ready", "Store", "Nothing changed this week");
    }
    log("week ok");`, {
    map_state: mapState({ status: "none", source: null, from: null,
      user: { positions: {}, tiers: {}, fog: { first: null, processed: null, parts: {}, reads: {}, misted: true } } }),
    map_week: week,
    map_draft: building ? draftOf([], { groups: [group(["app"], "writing"), group(["lib", "cli"], "waiting")] }) : null,
    ...(building ? { realTime: "the map hears of its new size with a drawn frame" } : {}),
    budget: 12000,
    snapDone: "week ok",
  });

// In a check, after `draftHarness`: `map_place` answers as the server does, by the paths of the map text it is sent, and `outside` holds
// what the page asked of another host.
const placesByPath = `
      const placing = window.fetch;
      const outside = [];
      window.fetch = async (url, init) => {
        if (new URL(String(url), location.href).origin !== location.origin) outside.push(String(url));
        if (!String(url).endsWith("/api/map_place")) return placing(url, init);
        const args = JSON.parse(init.body);
        sent.push(["map_place", args]);
        const parts = JSON.parse(args.map).parts;
        const owner = ([path]) => parts.filter((part) => part.paths.some((at) => path.startsWith(at))).map((part) => part.id).slice(-1);
        return { ok: true, status: 200, json: async () => Object.fromEntries(Object.entries(args.groups).map(([key, paths]) => [key, owner(paths)])) };
      };`;

/**
 * The agents on a map with no `system-map.json` (#1562): a session's first read puts its avatar on its part of the free map, with nothing pressed,
 * no run started and nothing sent but the one local question of which part has the file. A session whose file no part owns is counted beside
 * the map when it needs you. A merge takes the avatar to the part merged into, and it stays through Explain my map: on the draft, while a group
 * lands, and on the live map the save leaves. `map_place` answers here as the server does, by the paths of the map text it is sent.
 */
const mapFreeAgents = (): Fixture => {
  const touch = (path: string, changed = false) => ({ last_touch: { path: `/w/plotkeeper/${path}`, changed, at: Date.now() } });
  const started = session("f1", "Smoother laser trail", "running");
  const asking = session("f2", "Which Ruby?", "needs_you", touch("README.md"));
  const reading = { ...started, ...touch("src/app/main.ts") };
  // The merged skeleton with the texts of the parts that landed.
  const landed = (parts: string[], extra: Partial<MapDraft>): MapDraft => {
    const [map, texts] = [JSON.parse(mergedScan), JSON.parse(draftOf(parts).map).parts as { id: string; name: string; caption: string; purpose: string }[]];
    for (const part of map.parts) {
      const { name, caption, purpose } = texts.find(({ id }) => id === part.id) ?? part;
      Object.assign(part, { name, caption, purpose });
    }
    return { ...draftOf(parts, extra), map: JSON.stringify(map) };
  };
  const live = landed(["cli", "lib"], { groups: [group(["cli", "lib"], "done")], ready: true, save: { state: "saved", exclude_failed: false } });
  return {
    ...mapOpened(`
      ${draftHarness}
      ${placesByPath}
      ${crewHarness}
      const line = () => document.querySelector("#map-not-placed .not-placed-line");
            if (!document.querySelector("#map .map-scan")) return log("snap:fail no free map");
      standing("", "before a file was read");
      sent.length = 0;
      await update(${JSON.stringify([reading])});
      standing("app:f1-reading", "at the first read");
      // The page's own sign of life goes on, as before the session read anything, and a changed History has it read its deletions' notice.
      const asked = sent.filter(([command]) => command !== "alive" && command !== "unfinished_deletions");
      if (asked.length !== 1 || asked[0][0] !== "map_place" || JSON.stringify(Object.keys(asked[0][1].groups)) !== '["src/app/main.ts"]') log("snap:fail the first read sent " + JSON.stringify(sent));
      if (outside.length || document.querySelector("#map .map-drafting, #map-build:not([hidden])")) log("snap:fail the first read ran or sent something: " + outside);
      const one = avatar("f1");
      if (!one) return;
      if (!one.matches(".plate-open ~ .plate-chips > button[data-on-plate]")) log("snap:fail the avatar is no button after its part's");
      await __snapClick(one);
      await wait(200);
      if (document.getElementById("session-name").textContent !== "Smoother laser trail") log("snap:fail the avatar's press opened " + document.getElementById("session-name").textContent);
      if (document.querySelector("#map-sheet > *")) log("snap:fail the avatar's press opened the part's panel");
      document.getElementById("panel-close").click();
      await wait(200);
      await update(${JSON.stringify([reading, asking])});
      standing("app:f1-reading", "with a session on no part");
      if (!line()?.checkVisibility() || line().textContent !== "1 needs you \u00B7 not on the map") log("snap:fail beside the free map: " + line()?.textContent);
      await __snapFrame(1000);
      // Merge App into Lib.
      answer("map_scan_edit", ${JSON.stringify(mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 } }))});
      ${adjustRow}
      const held = await adjustRow("part", "app");
      held.querySelector("select").value = "lib";
      held.querySelector("form").requestSubmit();
      await wait(300);
      document.querySelector("#map .map-scan-adjust").hidePopover();
      standing("lib:f1-reading", "after the merge");
      const kept = avatar("f1");
      answer("map_draft_start", ${JSON.stringify(landed([], { groups: [group(["cli", "lib"], "writing")] }))});
      button(document.querySelector("#map"), "Explain my map").click();
      await wait(300);
      if (!document.querySelector("#map .map-drafting")) return log("snap:fail Explain my map drew no draft");
      standing("lib:f1-reading", "on the draft");
      if (!line()) log("snap:fail the line is gone on the draft");
      const asks = sentOf("map_place").length;
      if (avatar("f1") !== kept) log("snap:fail the draft drew another avatar");
      kept.focus();
      await land(${JSON.stringify(landed(["cli", "lib"], { groups: [group(["cli", "lib"], "checking")] }))});
      standing("lib:f1-reading", "as a group lands");
      if (document.activeElement !== kept) log("snap:fail a landed group took the focus off the avatar, to " + document.activeElement?.className);
      if (sentOf("map_place").length !== asks) log("snap:fail landed words asked for the places again");
      const [state, stood] = [plateOf("lib").querySelector(".plate-state"), kept].map((node) => node.getBoundingClientRect());
      if (state.top < stood.bottom) log("snap:fail the stage word runs under the avatar: " + JSON.stringify([state, stood]));
      await __snapFrame(1000);
      document.getElementById("build-details").click();
      await wait(200);
      const panel = document.querySelector(".map-drafting-panel").getBoundingClientRect();
      if (!panel.width || line().getBoundingClientRect().right > panel.left) log("snap:fail the line is under the build's panel: " + JSON.stringify([panel, line().getBoundingClientRect()]));
      await __snapFrame(1000);
      answer("map_state", ${JSON.stringify(mapState({ from: "checkout", source: live.map, personal: true }))});
      await land(${JSON.stringify(live)});
      if (document.querySelector("#map .map-scan")) return log("snap:fail the save left the draft up");
      standing("lib:f1-reading", "on the live map");
      if (line()?.textContent !== "1 needs you \u00B7 not on the map") log("snap:fail the line is gone on the live map");
      log("free agents ok");`, {
      select: { session: reading, agent: null },
      map_state: mapState({ status: "none", source: null, from: null }),
      map_scan: mapScanOf({ placements: [] }),
    }),
    sessions: [started],
    selected: { session: started, agent: null },
    realPointer: true,
    realKeys: true,
    budget: 9000,
    snapDone: "free agents ok",
  };
};

// An agent on `paths`' part, its last touch the first of them: what it only read, or what its running turn changed there.
const touching = (changed: boolean, ...paths: string[]) => ({
  last_touch: { path: `/w/plotkeeper/${paths[0]}`, changed, at: Date.now() },
  turns: changed ? [{ started_at: Date.now() - 600e3, ended_at: null, prompt: "", id: null, message: null, checks: [], listed: [], files: { files: paths.map((path) => ({ root: "/w/plotkeeper", path, from: null, added: 3, removed: 1, agent: null })), merged: 0 } }] : [],
});
// In a check: the free map's panel, the part's button on the map, and what the panel's sections say, a list a heading.
const freePanel = `
      const panel = () => document.querySelector("#map-sheet .free-part");
      const press = (id) => document.querySelector("#map .plate[data-id=" + id + "] .plate-open");
      const said = () => [...(panel()?.querySelectorAll(".here-section") ?? [])].map((part) => part.querySelector("h3").textContent + ": " + [...part.querySelectorAll(".here-line, .week-list > div > a")].map((line) => line.innerText.replace(/\\s+/g, " ").trim()).join(" | ")).join("; ");
      const says = (want, when) => { if (said() !== want) log("snap:fail " + when + " the panel says " + JSON.stringify(said()) + ", not " + JSON.stringify(want)); };
      const at = () => document.activeElement?.outerHTML.slice(0, 90);
      const update = async (sessions) => { __snapEmit("sessions", sessions); await wait(200); };`;
const freeMapPage = (check: string, done: string, extra: Fixture = {}): Fixture => ({
  ...mapOpened(`
      ${draftHarness}
      ${placesByPath}
      ${freePanel}
      if (!document.querySelector("#map .plate")) return log("snap:fail no map");
      ${check}
      log("${done}");`, {
    map_state: mapState({ status: "none", source: null, from: null }),
    map_scan: mapScanOf({ placements: [] }),
    map_week: week,
  }),
  sessions: [],
  realPointer: true,
  realKeys: true,
  contrast: true,
  motion: "reduce",
  budget: 12000,
  snapDone: done,
  ...extra,
});

/**
 * A press on a free map's part with nobody on it (#1564), by the keyboard alone: Enter opens its panel in the sheet's place,
 * with its folder, its files, its week and what it connects to, the focus on Close; Esc and Close each give it back to the part. A part
 * with no commits shows no week. Nothing in it runs, costs or names a model.
 */
const mapFreePanelQuiet = (): Fixture => freeMapPage(`
      press("lib").focus();
      await __snapKey("Enter");
      await wait(150);
      const connected = "Connected to: Used by App, Cli";
      says("This week: Keep a backup (#42) | Read records (#42); " + connected, "with nobody on Lib");
      if (panel()?.querySelector(".sheet-name").textContent !== "Lib" || panel().querySelector(".here-where").textContent !== "src/lib/ · 30 files") return log("snap:fail Lib's panel: " + panel()?.innerText);
      if (!document.activeElement?.matches("#map-sheet .sheet-close")) log("snap:fail a key's press leaves the focus on " + at());
      if (!press("lib").closest(".plate").matches(".open")) log("snap:fail Lib's plate is not marked open");
      const others = [...panel().querySelectorAll("button")].filter((each) => !each.matches(".sheet-close, .week-pr, .path-link"));
      if (others.length || /[$]|Explain|Claude|tokens/.test(panel().textContent)) log("snap:fail the panel offers more than facts: " + panel().innerText);
      const [area, box] = [document.querySelector("#map .map-canvas"), panel().closest("#map-sheet")].map((node) => node.getBoundingClientRect());
      if (Math.abs(document.getElementById("map-side").getBoundingClientRect().top - area.top - 22) > 1 || box.right > innerWidth || box.width > 301) log("snap:fail the panel's place: " + JSON.stringify([area, box]));
      const own = press("lib").closest(".plate").getBoundingClientRect();
      if (own.right > box.left && own.bottom > box.top) log("snap:fail the panel covers its part: " + JSON.stringify([own, box]));
      await __snapKey("Escape");
      await wait(100);
      if (panel() || document.activeElement !== press("lib")) log("snap:fail Esc leaves " + [!!panel(), at()]);
      if (document.querySelector("#map .plate.open")) log("snap:fail a plate stays marked open");
      press("cli").focus();
      await __snapKey("Enter");
      await wait(150);
      says("Connected to: Uses Lib", "with no commits on Cli");
      await __snapKey("Enter");
      await wait(100);
      if (panel() || document.activeElement !== press("cli")) log("snap:fail Close leaves " + [!!panel(), at()]);
      // A press of the pointer opens it and leaves the focus on the map; one on the empty map closes it.
      await __snapClick(press("lib"));
      await wait(150);
      if (!panel() || panel().contains(document.activeElement)) log("snap:fail a pointer's press: " + at());
      await __snapClick(document.querySelector("#map .map-canvas"));
      await wait(150);
      if (panel()) log("snap:fail a press on the empty map leaves the panel open");
      await __snapClick(press("lib"));
      await wait(150);
      if (outside.length || sentOf("map_draft_start").length) log("snap:fail a press ran or sent something: " + outside);`, "quiet panel ok");

/**
 * The panel with agents on its part (#1564), as the sessions change under it: each has its logo, its state and what it changed there, the one
 * that needs you first, and Connected to gives way to them. An update leaves the focus on a commit, the scroll, and, with Adjust parts
 * open, its unfolded row, the part chosen in it and the drawer's scroll where they were.
 */
const mapFreePanel = (): Fixture => {
  const codex = { ...session("p2", "Port the parser", "running").capabilities, agent: "codex" };
  const reading = session("p1", "Smoother laser trail", "running", touching(false, "src/lib/read.ts"));
  const editing = { ...reading, ...touching(true, "src/lib/read.ts", "src/lib/records/on-disk/keep-a-backup-before-writing.ts", "src/app/main.ts") };
  const asking = session("p2", "Port the parser", "needs_you", { ...touching(false, "src/lib/parse.ts"), capabilities: codex });
  const done = session("p3", "Tidy the readers", "your_turn", { unseen: true, ...touching(true, "src/lib/tidy.ts"), last_touch: { path: "/w/plotkeeper/src/lib/tidy.ts", changed: true, at: Date.now() } });
  return freeMapPage(`
      await __snapClick(press("lib"));
      await wait(150);
      const side = document.getElementById("map-side");
      side.style.maxHeight = "200px";
      const commit = panel().querySelectorAll(".week-list a")[1];
      commit.focus();
      side.scrollTop = 60;
      const kept = panel();
      const stays = (when) => { if (panel() !== kept || document.activeElement !== commit || side.scrollTop < 40) log("snap:fail " + when + " moved the focus or the scroll: " + [panel() === kept, side.scrollTop, at()]); };
      const weekly = "; This week: Keep a backup (#42) | Read records (#42)";
      await update(${JSON.stringify([reading])});
      says("Here now: Smoother laser trail Reading" + weekly, "as an agent arrives");
      stays("an agent's arrival");
      const files = "src/lib/read.ts src/lib/records/on-disk/keep-a-backup-before-writing.ts";
      await update(${JSON.stringify([editing, asking, done])});
      const all = "Here now: Port the parser Needs you | Smoother laser trail Editing " + files + " | Tidy the readers Finished src/lib/tidy.ts" + weekly;
      says(all, "with three agents");
      stays("two more arrivals");
      await update(${JSON.stringify([{ ...editing, name: "Laser trail" }, asking, done])});
      says(all.replace("Smoother laser trail", "Laser trail"), "after a rename");
      await update(${JSON.stringify([asking])});
      says("Here now: Port the parser Needs you" + weekly, "as two leave");
      stays("two leaving");
      side.style.maxHeight = "";
      const logos = [...panel().querySelectorAll(".here-disc .logo")].map((one) => one.dataset.logo).join();
      if (logos !== "codex") log("snap:fail the logos: " + logos);
      ${adjustRow}
      const held = await adjustRow("part", "cli");
      const pick = held.querySelector("select");
      pick.value = "lib";
      pick.focus();
      const drawer = document.querySelector("#map .map-scan-adjust");
      drawer.style.height = "160px";
      drawer.scrollTop = 40;
      const top = drawer.scrollTop;
      await update(${JSON.stringify([editing, asking, done])});
      if (!top || drawer.scrollTop !== top || !held.isConnected || !held.open || !pick.isConnected || pick.value !== "lib" || document.activeElement !== pick) log("snap:fail an update moved the open drawer: " + JSON.stringify([top, drawer.scrollTop, held.open, pick.value, at()]));
      drawer.style.height = "";
      drawer.hidePopover();
      await wait(100);
      says(all, "under the drawer");
      side.scrollTop = 0;`, "busy panel ok");
};

/**
 * What an open panel does as its part or its map goes (#1564): a merge from Adjust parts closes it, the focus in the drawer's row; a merge
 * elsewhere keeps it, with the new facts; Explain my map and the live map it leads to close it, and no sheet comes back in its place.
 */
const mapFreePanelGoes = (): Fixture => {
  const merged = mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 }, placements: [] });
  const live = mapState({ from: "checkout", source: mergedScan, personal: true });
  return freeMapPage(`
      ${adjustRow}
      answer("map_scan_edit", ${JSON.stringify(merged)});
      const merge = async (id, into) => {
        const held = await adjustRow("part", id);
        held.querySelector("select").value = into;
        held.querySelector("form").requestSubmit();
        await wait(300);
      };
      const drawer = document.querySelector("#map .map-scan-adjust");
      press("app").focus();
      await __snapKey("Enter");
      await wait(150);
      await merge("app", "lib");
      if (panel()) log("snap:fail the panel of a merged part stays");
      if (document.activeElement !== drawer.querySelector("[data-key='adjust part:lib'] summary")) log("snap:fail the merge left the focus on " + at());
      drawer.hidePopover();
      await wait(100);
      press("lib").focus();
      await __snapKey("Enter");
      await wait(150);
      if (panel()?.querySelector(".here-where").textContent !== "src/lib/, src/app/ · 42 files") log("snap:fail the merged part's panel: " + panel()?.innerText);
      // The same answer to an edit of another part draws the map again under the panel.
      const [kept, closer] = [panel(), document.activeElement];
      const canvas = document.querySelector("#map .map-canvas .plate[data-id=lib]");
      answer("map_scan_edit", ${JSON.stringify(merged)});
      await merge("cli", "lib");
      if (document.querySelector("#map .map-canvas .plate[data-id=lib]") === canvas) log("snap:fail the edit did not draw the plates again");
      if (panel() !== kept || !closer.isConnected || !press("lib").closest(".plate").matches(".open")) log("snap:fail an edit elsewhere closed the panel or lost its mark");
      drawer.hidePopover();
      await wait(100);
      panel().querySelector(".sheet-close").focus();
      answer("map_draft_start", ${JSON.stringify(draftOf([], { map: mergedScan, groups: [group(["cli", "lib"], "writing")] }))});
      button(document.querySelector("#map"), "Explain my map").click();
      await wait(300);
      if (!document.querySelector("#map .map-drafting")) return log("snap:fail Explain my map drew no draft");
      if (panel() || document.querySelector("#map-sheet > *") || !document.getElementById("map-side").hidden) log("snap:fail the panel stays over the draft");
      if (document.activeElement === document.body || document.activeElement?.closest(".plate")) log("snap:fail the draft left the focus on " + at());
      // Straight to a live map, as another agent's file does.
      answer("map_draft_stop", null);
      document.getElementById("build-stop").click();
      await wait(300);
      await __snapClick(press("lib"));
      await wait(150);
      if (!panel()) return log("snap:fail no panel after Stop returned to the free map");
      panel().querySelector(".sheet-close").focus();
      answer("map_state", ${JSON.stringify(live)});
      window.dispatchEvent(new Event("focus"));
      await wait(400);
      if (document.querySelector("#map .map-scan")) return log("snap:fail the map that appeared is not drawn");
      if (document.querySelector("#map-sheet > *") || document.querySelector("#map .plate.open")) log("snap:fail the panel, or a sheet in its place, is on the live map");
      if (!document.activeElement?.matches(".map-canvas")) log("snap:fail the live map left the focus on " + at());`, "panel goes ok");
};

/**
 * Adjust parts with its rows (#1564), as a zone's header opens it: a key's press on the header unfolds the zone's row and takes the focus into
 * it, Esc gives the focus back to the header, and a pointer's press leaves it on the header. The shot has a part's row unfolded too.
 */
const mapAdjustParts = (): Fixture => freeMapPage(`
      ${adjustRow}
      const drawer = document.querySelector("#map .map-scan-adjust");
      const head = document.querySelector("#map .zone-frame[data-id=src-lib] .plate-open");
      const zone = () => drawer.querySelector("[data-key='adjust zone:src-lib']");
      head.focus();
      await __snapKey("Enter");
      await wait(150);
      if (!drawer.matches(":popover-open") || !zone().open || document.activeElement !== zone().querySelector("summary")) return log("snap:fail Enter on the zone's header: " + at());
      if (panel()) log("snap:fail the zone's header opened a panel");
      await __snapKey("Escape");
      await wait(100);
      if (drawer.matches(":popover-open") || document.activeElement !== head) log("snap:fail Esc leaves the focus on " + at());
      await __snapClick(head);
      await wait(150);
      if (!drawer.matches(":popover-open") || drawer.contains(document.activeElement)) log("snap:fail a pointer's press on the header: " + at());
      const core = await adjustRow("part", "core");
      const [zoneLeft, partLeft] = [zone(), core].map((one) => one.getBoundingClientRect().left);
      if (!(partLeft > zoneLeft)) log("snap:fail a zone's part does not stand in from its zone");
      // Two rows open hold the same words: each control's name says whose it is.
      const named = [...drawer.querySelectorAll(".map-scan-part[open] .map-scan-part-body button")].map((each) => each.getAttribute("aria-label") ?? each.textContent);
      if (named.join(" | ") !== "Back to one part: Lib | Merge: Core | Split by subfolders: Core") log("snap:fail the rows' controls are named " + named.join(" | "));
      await __snapMove(document.querySelector("#map .map-canvas"));`, "adjust ok", { map_scan: zonedScan({ placements: [] }) });

/**
 * Here now at the head of a part's sheet on the live map (#1564), under its purpose: the agents on the part as the sessions change, the focus
 * and the scroll of the sheet kept.
 */
const mapSheetHereNow = (): Fixture => {
  const core = session("p1", "#311 · Live agents", "running", touching(true, "core/lib.rs"));
  const asking = session("p2", "Port the parser", "needs_you", touching(false, "core/parse.rs"));
  return {
    ...mapOpened(`
      const lines = () => [...document.querySelectorAll("#map-sheet .here-line")].map((line) => line.innerText.replace(/\\s+/g, " ").trim()).join(" | ");
      const update = async (sessions) => { __snapEmit("sessions", sessions); await wait(200); };
      document.querySelector("#map .plate[data-id=core] .plate-open").click();
      await wait(300);
      const sheet = document.querySelector("#map-sheet .sheet");
      const slot = sheet?.querySelector(".here-slot");
      if (!slot?.previousElementSibling?.matches(".sheet-purpose, .sheet-caption")) return log("snap:fail Here now does not head the sheet");
      if (lines() !== "#311 · Live agents Editing core/lib.rs") log("snap:fail Here now says " + lines());
      const details = sheet.querySelector(".sheet-details");
      details.focus();
      await update(${JSON.stringify([core, asking])});
      if (lines() !== "Port the parser Needs you | #311 · Live agents Editing core/lib.rs") log("snap:fail after an agent came Here now says " + lines());
      if (document.querySelector("#map-sheet .sheet") !== sheet || document.activeElement !== details) log("snap:fail an update drew the sheet anew or took its focus");
      await update([]);
      if (slot.checkVisibility()) log("snap:fail Here now takes room with nobody there");
      await update(${JSON.stringify([core, asking])});
      log("sheet here ok");`, { map_state: mapState(), map_place: { "core/lib.rs": ["core"], "core/parse.rs": ["core"] } }),
    sessions: [core],
    contrast: true,
    motion: "reduce",
    budget: 8000,
    snapDone: "sheet here ok",
  };
};

/**
 * The free map's first screen (#1566): the head alone has the ways on, commit, Fit, Explain my map outlined with its cost beside it, and the ⋯
 * menu, with no box over the map, at three widths. By the keyboard the menu opens on Adjust parts, whose drawer takes its place, and Esc gives the
 * focus back to the ⋯ button.
 */
const mapFreeHead = (): Fixture => freeMapPage(`
      const head = document.querySelector("#map .map-head");
      const shown = [...head.querySelectorAll("#map-ref, button, .map-scan-time")].filter((one) => one.checkVisibility());
      const words = shown.map((one) => one.textContent).join(" | ");
      if (!/^origin\\/main · [0-9a-f]{7} \\| Fit \\| Explain my map \\| Uses your Claude Code login · about .* \\| ⋯$/.test(words)) log("snap:fail the head holds " + words);
      const room = head.getBoundingClientRect();
      const boxes = shown.map((one) => one.getBoundingClientRect());
      if (boxes.some((box) => box.left < room.left || box.right > room.right || box.bottom > room.bottom)) log("snap:fail the head cuts what it holds");
      if (boxes.some((box, i) => boxes.some((other, j) => j > i && box.left < other.right && other.left < box.right && box.top < other.bottom && other.top < box.bottom))) log("snap:fail two of the head's controls overlap");
      const look = getComputedStyle(button(head, "Explain my map"));
      if (look.borderTopWidth !== "1px" || look.borderTopColor === "rgba(0, 0, 0, 0)" || look.backgroundColor !== "rgba(0, 0, 0, 0)") log("snap:fail Explain my map is not a quiet outlined button: " + [look.borderTopWidth, look.borderTopColor, look.backgroundColor]);
      if (document.querySelector("#map .map-scan-box")) log("snap:fail a box stands over the map with nothing to act on");
      const more = document.getElementById("map-more");
      const menu = document.getElementById("map-actions");
      more.focus();
      await __snapKey("Enter");
      await wait(150);
      const items = [...menu.querySelectorAll("button, p")].filter((one) => one.checkVisibility());
      if (items.map((one) => one.textContent).join() !== "Adjust parts,Use your own agent" || document.activeElement !== items[0]) log("snap:fail the menu holds " + items.map((one) => one.textContent) + ", the focus on " + at());
      for (const [i, drawer] of [[0, ".map-scan-adjust"], [1, ".map-scan-own-agent"]]) {
        if (!menu.matches(":popover-open")) await __snapKey("Enter");
        await wait(100);
        items[i].focus();
        await __snapKey("Enter");
        await wait(150);
        if (menu.matches(":popover-open") || !document.querySelector(drawer).matches(":popover-open")) log("snap:fail Enter on " + items[i].textContent + " did not put its drawer in the menu's place");
        await __snapKey("Escape");
        await wait(100);
        if (document.querySelector(".map-scan-drawer:popover-open") || document.activeElement !== more) log("snap:fail Esc leaves the focus on " + at());
      }`, "free head ok");

/**
 * Explain my map from the free map (#1566): a refused start says why in the box, the focus on the button pressed; the next press starts the
 * run, which takes the box and the button away, the focus going to the map; Stop comes back to the free map with no box, and so does the
 * live map that replaces it, each leaving the focus on the map. `refused` stops at the first, for its picture.
 */
const mapFreeRuns = (refused = false): Fixture => freeMapPage(`
      const screen = () => document.querySelector("#map .map-scan");
      const box = () => document.querySelector("#map .map-scan-box");
      const explain = () => button(document.getElementById("map-explain"), "Explain my map");
      const onMap = (when) => { if (!document.activeElement?.matches("#map .map-canvas")) log("snap:fail " + when + " left the focus on " + at()); };
      answer("map_draft_start", { refuse: "a run of this project is already going" });
      explain().focus();
      await __snapKey("Enter");
      await wait(300);
      const why = "It did not start: a run of this project is already going";
      if (box()?.innerText !== why || screen().querySelector("[role=status]").textContent !== why) log("snap:fail a refused start says " + JSON.stringify(box()?.innerText));
      if (document.activeElement !== explain()) log("snap:fail a refused start moved the focus to " + at());
      if (${refused}) return log("free runs ok");
      answer("map_draft_start", ${JSON.stringify(draftOf([], { groups: [group(["app", "lib", "cli"], "writing")] }))});
      await __snapKey("Enter");
      await wait(300);
      if (sentOf("map_draft_start").length !== 2 || JSON.stringify(sentOf("map_draft_start")[0]) !== JSON.stringify(sentOf("map_draft_start")[1])) log("snap:fail the second press did not start the same run");
      if (!document.querySelector("#map .map-drafting") || box() || document.querySelector("#map-explain > *") || !document.getElementById("map-more").hidden) return log("snap:fail the build shows the free map's box, head or menu");
      onMap("the start");
      answer("map_draft_stop", null);
      document.getElementById("build-stop").focus();
      await __snapKey("Enter");
      await wait(300);
      if (!explain() || box()) return log("snap:fail Stop did not come back to a free map without a box");
      onMap("Stop");
      // The run ends elsewhere, or another agent writes the file: its map shows, with the menu open and with a drawer open.
      const live = ${JSON.stringify(mapState({ from: "checkout" }))};
      const free = ${JSON.stringify(mapState({ status: "none", source: null, from: null }))};
      const more = document.getElementById("map-more");
      for (const [open, pressed] of [["the head's button", explain], ["the menu", () => more], ["a drawer", () => (more.click(), document.getElementById("map-adjust"))]]) {
        const target = pressed();
        target.focus();
        if (open !== "the head's button") await __snapKey("Enter");
        await wait(150);
        if (open === "a drawer" && !document.querySelector(".map-scan-adjust:popover-open")) log("snap:fail no drawer to leave");
        answer("map_state", live);
        window.dispatchEvent(new Event("focus"));
        await wait(400);
        if (screen() || document.querySelector("#map-explain > *")) return log("snap:fail the free map stays over the live one");
        if (document.getElementById("map-actions").matches(":popover-open") || document.querySelector(".map-scan-drawer")) log("snap:fail the live map left the free map's menu or drawer open");
        // The menu and the drawer it opened have the ⋯ button to go back to, which the live map has too.
        if (open !== "the head's button" ? document.activeElement !== more : !document.activeElement?.matches("#map .map-canvas")) log("snap:fail the live map, from " + open + ", left the focus on " + at());
        more.click();
        await wait(100);
        const items = [...document.querySelectorAll("#map-actions button")].filter((one) => one.checkVisibility()).map((one) => one.textContent);
        if (items.join() !== "Share with the team…,Make it Personal again,Start over") log("snap:fail the live map's menu holds " + items);
        document.getElementById("map-actions").hidePopover();
        answer("map_state", free);
        window.dispatchEvent(new Event("focus"));
        await wait(500);
        if (!explain()) return log("snap:fail the free map did not come back");
      }`, "free runs ok", { budget: 20000 });

/**
 * The free map's box as what it says ends (#1566): a refused edit brings it up beside the open drawer, the focus on the control pressed; the
 * next edit that applies takes it away, with its Adjust parts button, so the drawer it opened gives the focus to the ⋯ button. Claude Code
 * found by an edit's answer puts Explain my map in the head in place of Use your own agent, a focus there going to the map. `failed` stops at the box.
 */
const mapFreeBox = (failed = false): Fixture => freeMapPage(`
      ${adjustRow}
      const box = () => document.querySelector("#map .map-scan-box");
      const head = () => document.getElementById("map-explain").textContent;
      const drawer = document.querySelector("#map .map-scan-adjust");
      const more = document.getElementById("map-more");
      if (!head().startsWith("Use your own agent" + ${JSON.stringify(runsRefused)})) log("snap:fail without Claude Code the head says " + head());
      const merge = async (id, into) => {
        const held = await adjustRow("part", id);
        held.querySelector("select").value = into;
        const send = held.querySelector("form button");
        send.focus();
        await __snapKey("Enter");
        await wait(300);
        return send;
      };
      answer("map_scan_edit", { refuse: "Lib is gone" });
      const send = await merge("app", "lib");
      if (box()?.innerText.replace(/\\s+/g, " ") !== "A change did not apply. Open Adjust parts to see why. Adjust parts") log("snap:fail a refused edit's box says " + JSON.stringify(box()?.innerText));
      if (drawer.querySelector("[data-key='scan failed']")?.textContent !== "That change did not apply because Lib is gone. Try again, or explain the map as it is.") log("snap:fail the drawer does not say why");
      if (!drawer.matches(":popover-open") || document.activeElement !== send) log("snap:fail a refused edit moved the focus to " + at());
      await __snapKey("Escape");
      await wait(100);
      if (document.activeElement !== more) log("snap:fail Esc after a refused edit leaves the focus on " + at());
      if (${failed}) return log("free box ok");
      button(box(), "Adjust parts").focus();
      await __snapKey("Enter");
      await wait(150);
      if (!drawer.matches(":popover-open")) return log("snap:fail the box's button opens no drawer");
      answer("map_scan_edit", ${JSON.stringify(mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 }, placements: [], run_unavailable: runsRefused }))});
      await merge("app", "lib");
      if (box()) log("snap:fail the box stays once an edit applied: " + box().innerText);
      if (!drawer.matches(":popover-open") || document.activeElement !== drawer.querySelector("[data-key='adjust part:lib'] summary")) log("snap:fail the box took the drawer or its focus with it: " + at());
      await __snapKey("Escape");
      await wait(100);
      if (document.activeElement !== more) log("snap:fail the drawer whose button went leaves the focus on " + at());
      // Claude Code is found while the focus is on the button that goes: the answer to an edit still on its way.
      let release;
      const answered = window.fetch;
      window.fetch = async (url, init) => {
        if (String(url).endsWith("/map_scan_edit")) await new Promise((done) => (release = done));
        return answered(url, init);
      };
      answer("map_scan_edit", ${JSON.stringify(mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 }, placements: [] }))});
      const row = await adjustRow("part", "cli");
      row.querySelector("select").value = "lib";
      row.querySelector("form").requestSubmit();
      await wait(100);
      drawer.hidePopover();
      await wait(100);
      button(document.getElementById("map-explain"), "Use your own agent").focus();
      release();
      await wait(300);
      if (!head().startsWith("Explain my mapUses your Claude")) log("snap:fail with Claude Code found the head says " + head());
      if (!document.activeElement?.matches("#map .map-canvas")) log("snap:fail with Claude Code found the focus went to " + at());`, "free box ok", { map_scan: mapScanOf({ placements: [], run_unavailable: runsRefused }) });

/** A lost map's box (#1566): Restore brings the copy back by the keyboard, and the box goes with the focus on the map. */
const mapFreeRestored = (): Fixture => freeMapPage(`
      const restore = button(document.querySelector("#map .map-scan-box"), "Restore your map");
      if (!restore) return log("snap:fail no Restore in the box");
      answer("map_restore", { exclude_failed: false });
      answer("map_state", ${JSON.stringify(mapState({ from: "checkout" }))});
      restore.focus();
      await __snapKey("Enter");
      await wait(400);
      if (sentOf("map_restore").length !== 1 || document.querySelector("#map .map-scan")) return log("snap:fail Restore did not bring the map back");
      if (!document.activeElement?.matches("#map .map-canvas")) log("snap:fail Restore left the focus on " + at());`, "restored ok", { map_state: mapState({ status: "none", source: null, from: null, backup: "available" }) });

/**
 * The legend behind the "?" at the map's lower right (#1566), on the free map and the live one: opened by the keyboard, over the map in the
 * window, the agents' marks first; Esc closes it before a part's open panel, the focus on its button; a press on the map closes it too.
 */
const mapLegendOn = (rows: string[], extra: Fixture = {}): Fixture => freeMapPage(`
      const mark = document.getElementById("map-legend-button");
      const legend = document.getElementById("map-legend");
      const area = document.querySelector("#map .map-stage").getBoundingClientRect();
      const place = mark.getBoundingClientRect();
      if (Math.abs(area.right - place.right - 22) > 1 || Math.abs(area.bottom - place.bottom - 22) > 1) log("snap:fail the ? is not at the map's lower right: " + JSON.stringify([area, place]));
      if (mark.getAttribute("aria-label") !== "Legend" || mark.popoverTargetElement !== legend) log("snap:fail the ? does not name and hold its legend");
      press("lib").focus();
      await __snapKey("Enter");
      await wait(200);
      const sheet = () => document.querySelector("#map-sheet > *");
      if (!sheet()) return log("snap:fail no panel beside the legend");
      const side = document.getElementById("map-side").getBoundingClientRect();
      if (side.bottom > place.top) log("snap:fail the part's panel covers the ?");
      mark.focus();
      await __snapKey("Enter");
      await wait(150);
      if (!legend.matches(":popover-open") || document.activeElement !== mark) return log("snap:fail Enter on the ? : " + at());
      const listed = [...legend.querySelectorAll("li")].map((row) => row.innerText.trim());
      if (JSON.stringify(listed) !== ${JSON.stringify(JSON.stringify(rows))}) log("snap:fail the legend says " + JSON.stringify(listed));
      await __snapKey("Escape");
      await wait(150);
      if (legend.matches(":popover-open") || !sheet() || document.activeElement !== mark) log("snap:fail Esc closed more than the legend, or lost its focus: " + [!!sheet(), at()]);
      await __snapKey("Escape");
      await wait(150);
      if (sheet()) log("snap:fail the next Esc did not close the part's panel");
      await __snapClick(mark);
      await wait(150);
      if (!legend.matches(":popover-open")) log("snap:fail a press on the ? opens nothing");
      await __snapClick(document.querySelector("#map .map-canvas"));
      await wait(150);
      if (legend.matches(":popover-open")) log("snap:fail a press on the map leaves the legend open");
      await __snapClick(mark);
      await wait(150);
      const box = legend.getBoundingClientRect();
      if (box.bottom > place.top || Math.abs(box.right - place.right) > 1 || box.left < 0 || box.top < 0) log("snap:fail the legend does not stand over the ?: " + JSON.stringify([box, place]));
      if ([...legend.querySelectorAll("li")].some((row) => row.scrollWidth > row.clientWidth + 1)) log("snap:fail a row of the legend is cut");`, "legend ok", extra);
const agentMarks = ["Editing, on the part where it last changed a file", "Reading, it has changed nothing this turn", "A file it changed", "Needs you", "Finished, and you haven't looked yet"];
const mapFreeLegend = (): Fixture => mapLegendOn([...agentMarks, "Ruby: parts only, no links yet."]);
const mapLegend = (): Fixture => mapLegendOn([
  ...agentMarks, "A law, backed by a check", "A law, on trust", "A test that backs a law failed on main", "Mist: changes you haven't caught up on", "Stronger mist: laws, links or flows changed",
], { map_state: mapState({ from: "checkout", source: mapScanOf().map, fog: { lib: "thin" } }), map_draft: null });

export const freeMapFixtures = {
  // The first screen (#1566): the head at three widths and without Claude Code (`mapScanNoClaude`), each box, each one ending, and the legend.
  mapFreeHead,
  mapFreeHeadNarrow: mapFreeHead,
  mapFreeHeadSmall: mapFreeHead,
  mapFreeRuns: () => mapFreeRuns(),
  mapFreeRefused: () => mapFreeRuns(true),
  mapFreeBox: () => mapFreeBox(),
  mapFreeFailed: () => mapFreeBox(true),
  mapFreeRestored,
  mapFreeLegend,
  mapFreeLegendNarrow: mapFreeLegend,
  mapLegend,
  mapAdjustParts,
  mapSheetHereNow,
  // Who is on a part of the free map (#1564): the panel with nobody there and with agents, and as its part or its map goes.
  mapFreePanel,
  mapFreePanelNarrow: mapFreePanel,
  mapFreePanelQuiet,
  mapFreePanelGoes,
  // The free scan of a repository with no map (#760): its grey plates and lines, Draft the map muted without claude, and the layout following the payload.
  mapScan,
  mapScanNarrow: mapScan,
  mapScanBecomesUnreadable,
  mapScanMerge,
  // The agents on the free map, through a merge and Explain my map into the live map (#1562).
  mapFreeAgents,
  // Placed for you (#1092, ticket #1100): the drawer's line and the list of loose folders placed by the scan's rule.
  mapScanNoPart,
  mapScanNoPartNoClaude,
  mapScanReload,
  mapScanReloadChanged,
  mapScanPlaced,
  mapScanPlacedNarrow: mapScanPlaced,
  mapScanNoClaude,
  mapScanRunsRefused,
  mapScanCost,
  mapScanCost1280: mapScanCost,
  mapScanCost1440: mapScanCost,
  mapScanCostNarrow: () => mapScanCost(true),
  mapScanSwitch,
  // Zones on the scan screen (spec #855): the open frame with Split's hints and Back to one part, and the line when an edit removes a zone,
  // with one part left or none.
  mapScanZone,
  mapScanDissolved,
  mapScanDissolvedNone,
  // The week on the free map, then through a build to the live map (#1475).
  mapWeekScan: () => mapWeekScan(false),
  mapWeekBuild: () => mapWeekScan(true),
} satisfies Record<string, () => Fixture>;
