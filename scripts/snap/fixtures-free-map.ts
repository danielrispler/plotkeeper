// The free map's screen (#1561): the scan of a repository with no map, its card, its drawers and its week. `freeMapFixtures` at the foot is
// what `fixtures.ts` spreads, so a new fixture is added there.

import type { MapDraft, MapScan } from "../../ui/types.ts";
import { base, type Fixture } from "./base.ts";
import { mapBaseOf, runsRefused, zonedPart, zonedSkeleton, zonedScan, draftOf, group, draftHarness, brokenFile, checkedBuild, savedBuild, savedCheckout, week } from "./fixtures-map.ts";
import { mapOpened, mapScanOf, mapState, session } from "./fixtures-shared.ts";

const draftTimeHint = "Uses your Claude subscription · about 10–40 s";

/**
 * A git repository without a map opens on the free scan (#753, ticket #760): its parts as grey plates, each with its folder and file count, no
 * fog or footprints, no badge while no session is on them (`mapFreeAgents`), the computed import links as lines, the languages line, Draft the map with its time hint, and the copy-prompt that
 * carries the skeleton. Nothing on it is a colour, and one lead line follows the title.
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
      if (screen.querySelector(".plate-fog, .plate-marks, .session-badge, .plate.fog-thin, .plate.fog-thick, .plate.foot-firm, .plate.foot-faint")) log("snap:fail a scan plate has fog, a footprint or a badge no session put there");
      const lines = [...screen.querySelectorAll(".map-links line.link")].map((l) => l.dataset.link);
      if (JSON.stringify(lines) !== JSON.stringify(["app-lib", "cli-lib"])) log("snap:fail the scan's lines: " + JSON.stringify(lines));
      for (const line of screen.querySelectorAll(".map-links line.link")) if (!(Number(line.getAttribute("x1")) > 0)) log("snap:fail a line is not placed: " + line.outerHTML);
      // The plates fit the canvas: none is cut by its edge.
      const area = screen.querySelector(".map-canvas").getBoundingClientRect();
      for (const plate of plates) {
        const box = plate.getBoundingClientRect();
        if (box.left < area.left - 1 || box.right > area.right + 1 || box.top < area.top - 1 || box.bottom > area.bottom + 1) log("snap:fail " + plate.dataset.id + "'s plate is cut by the canvas's edge");
      }
      const languages = screen.querySelector(".map-scan-languages")?.textContent;
      if (languages !== "Ruby: parts only, no links yet.") log("snap:fail the languages line says " + languages);
      const lead = screen.querySelector(".map-empty-title + .empty")?.textContent;
      if (lead !== "3 parts found") log("snap:fail the lead line says " + JSON.stringify(lead));
      const draft = [...screen.querySelectorAll("button")].find((b) => b.textContent === "Explain my map");
      if (!draft || draft.getAttribute("aria-disabled") === "true") return log("snap:fail Explain my map is missing or muted with claude found");
      if (/little use of the Map view/i.test(screen.textContent)) log("snap:fail the scan discourages using the Map view");
      if (/\\blaws?\\b/i.test(screen.querySelector(".map-draft").textContent.split("\\n\\n")[0])) log("snap:fail the prompt asks for laws");
      const usage = screen.querySelector(".map-scan-time");
      const time = usage?.checkVisibility() ? usage.textContent : "";
      if (time !== ${JSON.stringify(draftTimeHint)}) log("snap:fail the time hint says " + JSON.stringify(time));
      const tip = document.getElementById(draft.getAttribute("aria-describedby"));
      if (!tip?.textContent.includes("about 2–4% of the 5-hour window")) log("snap:fail no subscription share on the button");
      if (screen.textContent.includes("$")) log("snap:fail the scan screen shows a dollar figure");
      const prompt = screen.querySelector(".map-draft");
      if (!prompt?.textContent.includes('"src/lib/"') || !prompt.textContent.includes("npx plotkeeper map check")) log("snap:fail the copy-prompt lacks the skeleton or the check: " + prompt?.textContent);
      if (draft.compareDocumentPosition(prompt) & Node.DOCUMENT_POSITION_PRECEDING) log("snap:fail the copy-prompt leads while claude is found");
      const copy = screen.querySelector(".copy-icon");
      if (copy?.getAttribute("aria-label") !== "Copy the prompt") return log("snap:fail the copy-prompt has no copy icon");
      Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (words) => void (window.__copied = words) } });
      copy.click();
      await wait(150);
      if (window.__copied !== prompt.textContent) log("snap:fail the clipboard holds " + JSON.stringify(window.__copied) + ", not the prompt");
      // The card sits above the plates, centred, the drawers closed until pressed.
      const card = screen.querySelector(".map-scan-card");
      const box = card?.getBoundingClientRect();
      if (!box || Math.abs((box.left + box.right) / 2 - (area.left + area.right) / 2) > 2) log("snap:fail the card is not centred on the canvas");
      if (box.top < area.top || plates.some(plate => plate.getBoundingClientRect().top < box.bottom)) log("snap:fail a plate sits under the scan bar");
      if (screen.querySelector(".map-scan-drawer:popover-open")) log("snap:fail a drawer is open before any press");
      if (draft.compareDocumentPosition(card.querySelector(".map-scan-links")) & Node.DOCUMENT_POSITION_PRECEDING) log("snap:fail the drawers' openers come before Draft the map");
      frame("on the scan");
      checkColours("on the scan");
      // The Adjust drawer (#761): the copy left out.
      [...card.querySelectorAll(".map-scan-links button")].find((b) => b.textContent === "Adjust parts (optional)")?.click();
      await wait(100);
      const adjust = screen.querySelector(".map-scan-drawer:popover-open");
      if (!adjust) return log("snap:fail Adjust parts opens no drawer");
      const gone = [...adjust.querySelectorAll(".map-scan-chip.out code")].map((c) => c.textContent);
      if (JSON.stringify(gone) !== JSON.stringify(["vendor"])) log("snap:fail the left-out chips: " + JSON.stringify(gone));
      frame("with the Adjust drawer open");
      checkColours("with the Adjust drawer open");
      log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], ignore_candidates: [{ path: "vendor/", ticked: true }], estimate: { text: "about 2–4% of the 5-hour window, under 1% of the week", measured: "2026-12-01" } }) });
/** A large map warns even without a five-hour window. */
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
      const screen = document.querySelector("#map .map-scan");
      const lines = [...(screen?.querySelectorAll(".map-scan-draft .map-scan-time") ?? [])].filter(node => node.checkVisibility()).map((node) => node.textContent);
      if (JSON.stringify(lines) !== JSON.stringify([${JSON.stringify(expected)}])) return log("snap:fail the card's lines: " + JSON.stringify(lines));
      frame("with Draft the map's estimate");
      checkColours("with Draft the map's estimate");
      log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf({ placements: [], map: JSON.stringify(map), files, estimate }) });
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
      app.click();
      const menu = screen.querySelector(".map-scan-actions");
      menu.querySelector("select").value = "lib";
      menu.querySelector("form").requestSubmit();
      await new Promise((done) => setTimeout(done, 100));
      if (screen.querySelector(".plate[data-id=app]")) return log("snap:fail merge did not apply before reload");
      sessionStorage.reloaded = "yes";
      location.reload();
      return;
    }
    if (copy.value !== "off") return log("snap:fail copy placement lost on reload");
    if (pick.value !== "lib" || window.placed?.[0] !== "tests/app.test.ts") return log("snap:fail placement lost on reload");
    if (app || !screen.querySelector(".plate[data-id=lib]")) return log("snap:fail merge lost on reload");
    screen.querySelector("[data-key='scan placed line'] button").click();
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
    screen.querySelector("[data-key='scan placed line'] button").click();
    log("scan restored");`,
});

/**
 * A scan with no part (#1403, "No part"): the bar names what it did not recognise and Explain my map waits. One press sets those folders'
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
    const button = (words) => [...screen.querySelectorAll(".map-scan-card button")].find((b) => b.textContent === words && b.checkVisibility());
    const press = () => button("Make parts from these folders");
    const seen = () => ({
      lead: screen.querySelector("[data-key='scan lead']").textContent,
      plates: [...screen.querySelectorAll(".plate")].map((plate) => plate.dataset.id),
      press: !!press(),
      muted: button("Explain my map").getAttribute("aria-disabled") === "true",
      why: screen.querySelector(".map-scan-draft .map-scan-why")?.textContent ?? null,
    });
    const check = (when, want) => {
      if (JSON.stringify(seen()) !== JSON.stringify(want)) log("snap:fail " + when + ": " + JSON.stringify(seen()));
    };
    const none = { lead: "The scan found no code it recognises: lib/ holds 2 .xyz files and the root holds 1 .abc file", plates: [], press: true, muted: true, why: "No parts yet" };
    const made = { lead: "2 parts found", plates: ["root", "lib"], press: false, muted: false, why: null };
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
    const words = [...screen.querySelectorAll("[data-key='scan lead'] code")].map((code) => code.textContent);
    if (words.join() !== "lib/,.xyz,.abc" || screen.querySelector("[data-key='scan lead'] code:not([translate=no])")) log("snap:fail the folders and extensions are not in code: " + words);
    window.__edits.length = 0;
    press()?.click();
    await wait(200);
    check("after the press", made);
    const sent = window.__edits.map((edit) => [edit.kind, edit.folder ?? edit.files.length].join(" "));
    if (sent.join() !== "home 2,ignore-folder docs/,home 2") log("snap:fail the press replayed " + JSON.stringify(sent));
    if (!document.activeElement?.closest(".plate")) log("snap:fail focus left the page's new plates for " + document.activeElement?.outerHTML.slice(0, 80));
    await set("", "off");
    check("with one part taken back", { ...made, lead: "1 part found", plates: ["lib"] });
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
 * Merge into… on a scan's plate (#753, story 9; ticket #761): App's press opens its actions beside it, with the other parts to merge into and
 * Split by subfolders muted, as its folder has none. Merging it into Lib sends the held skeleton and the edit; the answer redraws the plates
 * and lines (Cli's line to Lib alone) while the card stays, the same node, and focus lands on Lib's plate.
 */
const mapScanMerge = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const side = screen.querySelector(".map-scan-panel");
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    const app = screen.querySelector(".plate[data-id=app] .plate-open");
    if (!app) return log("snap:fail App's plate has no button to press");
    app.click();
    await wait(100);
    const menu = screen.querySelector(".map-scan-actions");
    if (!menu?.matches(":popover-open")) return log("snap:fail App's press opens no actions");
    if (app.getAttribute("aria-expanded") !== "true") log("snap:fail App's plate does not say its actions are open");
    const [plateBox, menuBox] = [app.closest(".plate").getBoundingClientRect(), menu.getBoundingClientRect()];
    if (Math.abs(menuBox.top - plateBox.bottom) > 16 && Math.abs(plateBox.top - menuBox.bottom) > 16) log("snap:fail the actions are not beside App's plate: " + JSON.stringify([plateBox, menuBox]));
    // Placed by the badge list's rule (spec #1035): under the plate, their end edges together.
    if (Math.abs(menuBox.right - plateBox.right) > 1 || menuBox.top < plateBox.bottom) log("snap:fail App's actions are not under its plate, end to end: " + JSON.stringify([plateBox, menuBox]));
    const options = [...menu.querySelectorAll("select option")].map((o) => o.textContent);
    if (JSON.stringify(options) !== JSON.stringify(["Cli", "Lib"])) log("snap:fail Merge into offers " + JSON.stringify(options));
    const split = [...menu.querySelectorAll("button")].find((b) => b.textContent === "Split by subfolders");
    if (split?.getAttribute("aria-disabled") !== "true") log("snap:fail App's Split by subfolders is not muted, though its folder has no subfolders");
    split?.click();
    await wait(50);
    if (window.__sent.length) log("snap:fail a muted split was sent");
    frame("with App's actions open");
    // A manual camera separates placement from the following camera's refit.
    screen.querySelector(".map-canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: 60, bubbles: true, cancelable: true }));
    const survivors = [...screen.querySelectorAll(".plate:not([data-id=app])")].map(node => [node.dataset.id, node.getBoundingClientRect()]);
    menu.querySelector("select").value = "lib";
    menu.querySelector("form").requestSubmit();
    await wait(300);
    const sent = window.__sent[0];
    if (sent?.edit?.kind !== "merge" || sent.edit.part !== "app" || sent.edit.into !== "lib" || sent.project !== "/w/plotkeeper" || !sent.map?.includes('"src/app/"')) log("snap:fail the merge sent " + JSON.stringify(sent));
    if (menu.matches(":popover-open")) log("snap:fail the actions stay open after Merge");
    const after = document.querySelector("#map .map-scan");
    if (after !== screen) log("snap:fail the scan screen was drawn anew");
    for (const [id, before] of survivors) {
      const now = after.querySelector('.plate[data-id="' + id + '"]')?.getBoundingClientRect();
      if (!now || ["x","y","width","height"].some(key => Math.abs(now[key] - before[key]) > 1)) log("snap:fail merge moved " + id);
    }
    if (after.querySelector(".map-scan-panel") !== side) log("snap:fail the panel was drawn anew, not kept open");
    const plates = [...after.querySelectorAll(".plate")].map((p) => p.dataset.id);
    if (JSON.stringify(plates) !== JSON.stringify(["cli", "lib"])) log("snap:fail the plates after the merge: " + JSON.stringify(plates));
    const lines = [...after.querySelectorAll(".map-links line.link")].map((l) => l.dataset.link);
    if (JSON.stringify(lines) !== JSON.stringify(["cli-lib"])) log("snap:fail the lines after the merge: " + JSON.stringify(lines));
    for (const line of after.querySelectorAll(".map-links line.link")) if (!(Number(line.getAttribute("x1")) > 0)) log("snap:fail a line is not placed: " + line.outerHTML);
    const lib = after.querySelector(".plate[data-id=lib]");
    if (lib?.querySelector(".plate-caption")?.textContent !== "src/lib/ +1 · 42 files") log("snap:fail Lib's plate says " + lib?.textContent);
    if (document.activeElement !== lib?.querySelector(".plate-open")) log("snap:fail focus is not on the part merged into, but on " + document.activeElement?.outerHTML.slice(0, 80));
    if (!side.querySelector(".map-draft")?.textContent.includes('"src/app/"') || side.querySelector(".map-scan-proposes")) log("snap:fail the copy-prompt lost the merged folder");
    if (side.querySelector("[data-key='scan lead']")?.textContent !== "2 parts found") log("snap:fail the scan bar does not count the two remaining parts");
    frame("after the merge");
    checkColours("after the merge");
    // Stop before any writer lands starts a fresh scan, closing the gap.
    const centres = () => [...document.querySelectorAll("#map-body .plate")].map(n => [n.dataset.id, n.style.left, n.style.top]).join();
    const merged = centres();
    document.querySelector(".map-scan-draft button").click();
    await wait(250);
    if (centres() !== merged) return log("snap:fail Draft closed the merge gap");
    const stop = [...document.querySelectorAll("#map-build button")].find(b => b.textContent === "Stop");
    if (!stop) return log("snap:fail no Stop after merge");
    stop.click();
    await wait(300);
    const scan = document.querySelector(".map-scan.scan-card");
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
 * Placed for you (#1092, stories 4-13; ticket #1100): the scan placed every loose folder, so the card says "3 loose files placed for you (2 new
 * parts) · Review", and Review opens the Adjust drawer on a row a folder, each with its reason and a picker already on the scan's choice: Off
 * the map, Its own part or a part the scan proposed; a copy's, Keep or Off the map. A change replays the scan as it came, every placement in
 * order with the changed one, says "Your choice" in its row and recounts the card, the focus staying on the picker.
 */
const mapScanPlaced = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-card");
    const line = () => card.querySelector("[data-key='scan placed line']")?.textContent;
    if (line() !== "3 loose files placed for you (2 new parts) · Review") log("snap:fail the card's line says " + JSON.stringify(line()));
    const review = [...card.querySelectorAll("[data-key='scan placed line'] button")].find((b) => b.textContent === "Review");
    if (!review) return log("snap:fail the card's line has no Review");
    review.click();
    await wait(100);
    const drawer = screen.querySelector(".map-scan-drawer:popover-open");
    if (!drawer) return log("snap:fail Review opens no drawer");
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
    if (line() !== "3 loose files placed for you (1 new part) · Review") log("snap:fail the card's line after the change says " + JSON.stringify(line()));
    if (document.activeElement !== after?.querySelector("select")) log("snap:fail focus left the changed picker for " + document.activeElement?.outerHTML.slice(0, 80));
    frame("after a row is changed");
    log("base ok");`, { map_state: mapState({ status: "none", source: null, from: null }), map_scan: mapScanOf() });
/** Either reason mutes Draft the map and puts the copy-prompt first. */
const mapScanNoClaude = () => scanUnavailable("Needs the claude CLI, which is not on your PATH.");
const mapScanRunsRefused = () => scanUnavailable(runsRefused);
/** With no part, Explain my map gives that reason first, then why it could not run anyway. */
const mapScanNoPartNoClaude = () => scanUnavailable("Needs the claude CLI, which is not on your PATH.", "No parts yet. Needs the claude CLI, which is not on your PATH.", {
  map: JSON.stringify({ version: 2, parts: [], actors: [], links: [], ignored: [], laws: [] }), files: {}, splits: {},
});
const scanUnavailable = (reason: string, shown = reason, scan: Partial<MapScan> = {}): Fixture =>
  mapOpened(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const draft = [...screen.querySelectorAll("button")].find((b) => b.textContent === "Explain my map");
    if (draft?.getAttribute("aria-disabled") !== "true") return log("snap:fail Explain my map is missing or not muted");
    const why = screen.querySelector(".map-scan-why")?.textContent ?? "";
    if (why !== ${JSON.stringify(shown)}) log("snap:fail the muted button gives no reason: " + JSON.stringify(why));
    const own = screen.querySelector(".map-scan-own");
    if (own?.textContent !== "Use your own agent" || !(draft.compareDocumentPosition(own) & Node.DOCUMENT_POSITION_PRECEDING)) log("snap:fail the copy-prompt's opener does not lead");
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
    if (!document.getElementById("map-legend").hidden) log("snap:fail the map's legend shows on the scan");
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
 * its own parts. Split's hint says it makes a zone on a top-level plate and adds parts on a zone's. The header's press opens Back to one
 * part beside it, which sends `fold` and puts the focus on the merged plate. Folding a zone keeps the per-part rate and shortens the estimate.
 */
const mapScanZone = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen: " + document.getElementById("map-body").textContent);
    const hintText = (node) => document.getElementById(node?.getAttribute("interestfor") ?? node?.getAttribute("data-hint") ?? "")?.textContent;
    const time = () => screen.querySelector(".map-scan-draft .map-scan-time")?.textContent;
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
    const actionsOf = async (id) => {
      plates[id].querySelector(".plate-open").click();
      await wait(100);
      return screen.querySelector(".map-scan-actions:popover-open");
    };
    let menu = await actionsOf("app");
    let split = [...(menu?.querySelectorAll("button") ?? [])].find((b) => b.dataset.key === "scan split app");
    if (split?.textContent !== "Split by subfolders") log("snap:fail App's Split is labelled " + split?.textContent);
    if (hintText(split) !== "Make a zone of src/app/api/ and src/app/web/") log("snap:fail App's Split hint says " + JSON.stringify(hintText(split)));
    menu?.hidePopover();
    menu = await actionsOf("core");
    split = [...(menu?.querySelectorAll("button") ?? [])].find((b) => b.dataset.key === "scan split core");
    if (split?.textContent !== "Split by subfolders") log("snap:fail Core's Split is labelled " + split?.textContent);
    if (hintText(split) !== "Make a part of each of src/lib/core/disk/ and src/lib/core/mem/") log("snap:fail Core's Split hint says " + JSON.stringify(hintText(split)));
    frame("with a zone's part's actions open");
    menu?.hidePopover();
    // The header's press opens Back to one part beside it.
    window.__sent = [];
    const real = window.fetch;
    window.fetch = (url, init) => {
      if (String(url).endsWith("/map_scan_edit")) window.__sent.push(JSON.parse(init.body));
      return real(url, init);
    };
    head.focus();
    head.click();
    await wait(100);
    menu = screen.querySelector(".map-scan-actions:popover-open");
    if (!menu) return log("snap:fail the header's press opens no actions");
    if (head.getAttribute("aria-expanded") !== "true") log("snap:fail the header does not say its actions are open");
    const [headBox, menuBox] = [box(head.closest(".zone-head")), box(menu)];
    if (Math.abs(menuBox.top - headBox.bottom) > 16 && Math.abs(headBox.top - menuBox.bottom) > 16) log("snap:fail the actions are not beside the header");
    const fold = menu.querySelector("button[data-key='scan fold src-lib']");
    if (fold?.textContent !== "Back to one part") return log("snap:fail the zone's actions hold " + menu.textContent);
    if (hintText(fold) !== "Merge its 3 parts into one") log("snap:fail Back to one part's hint says " + JSON.stringify(hintText(fold)));
    if (menu.querySelector("select") || [...menu.querySelectorAll("button")].some((b) => b.textContent === "Split by subfolders")) log("snap:fail the zone's actions offer a part's");
    const initialCamera = world.style.transform;
    frame("with the zone's actions open");
    fold.click();
    await wait(300);
    const sent = window.__sent[0];
    if (sent?.edit?.kind !== "fold" || sent.edit.zone !== "src-lib" || !sent.map?.includes('"src-lib"')) log("snap:fail Back to one part sent " + JSON.stringify(sent));
    if (menu.matches(":popover-open")) log("snap:fail the actions stay open after Back to one part");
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
    if (document.activeElement !== lib?.querySelector(".plate-open")) log("snap:fail focus is not on the merged plate, but on " + document.activeElement?.outerHTML.slice(0, 80));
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
 * The one-part rule on the scan screen (spec #855): an edit that leaves a zone with one part removes it, and the card says so in a polite
 * live region, "Lib had one part left, so it is no longer a zone.", until the next edit, whose answer clears it. `mapScanDissolvedNone`
 * is the line when no part is left.
 */
const mapScanDissolved = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-card");
    const region = card.querySelector("[data-key='scan dissolved']");
    if (region?.getAttribute("aria-live") !== "polite" || region.textContent !== "") return log("snap:fail the card has no quiet polite region before an edit: " + region?.outerHTML);
    // Each canvas an edit draws is fitted in the task that draws it, before Chrome draws a frame: a fit on its first frame would close the
    // actions opened before it. Checked once the task's other microtasks have run, as no frame can come between them.
    const unfitted = [];
    new MutationObserver(() => queueMicrotask(() => {
      const world = screen.querySelector(".map-canvas .map-world");
      if (!world?.style.transform.includes("scale")) unfitted.push(world?.outerHTML.slice(0, 80));
    })).observe(screen, { childList: true });
    const merge = async (id, into) => {
      screen.querySelector(".plate[data-id=" + id + "] .plate-open").click();
      await wait(100);
      const menu = screen.querySelector(".map-scan-actions:popover-open");
      menu.querySelector("select").value = into;
      menu.querySelector("form").requestSubmit();
      await wait(300);
    };
    await merge("net", "cli");
    if (screen.querySelector(".zone-frame")) log("snap:fail the zone's frame stays once it has one part");
    const lines = [...region.querySelectorAll("p")].map((p) => p.textContent);
    if (JSON.stringify(lines) !== JSON.stringify(["Lib had one part left, so it is no longer a zone."])) log("snap:fail the card says " + JSON.stringify(region.textContent));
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
 * the map (#1092, story 8) and the zone goes, the card's line saying none was left, "Vendor had no parts left, so it is no longer a zone.",
 * not that one was. Keep in its Placed for you row replays the scan without it, bringing the zone back and clearing the line.
 */
const mapScanDissolvedNone = (): Fixture =>
  mapBaseOf(`
    const screen = document.querySelector("#map .map-scan");
    if (!screen) return log("snap:fail no scan screen");
    const card = screen.querySelector(".map-scan-card");
    const region = card.querySelector("[data-key='scan dissolved']");
    await wait(300);
    if (screen.querySelector(".zone-frame[data-id=vendor]")) log("snap:fail the zone's frame stays with no part in it");
    const lines = [...region.querySelectorAll("p")].map((p) => p.textContent);
    if (JSON.stringify(lines) !== JSON.stringify(["Vendor had no parts left, so it is no longer a zone."])) log("snap:fail the card says " + JSON.stringify(region.textContent));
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
    if (title() !== "No map yet") return log("snap:fail the scan was missing before the file appeared");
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
    if (marks() !== "app,lib" || !document.querySelector(".map-scan")?.textContent.includes("Your project changed in 2 areas this week")) log("snap:fail missing week or wrong brackets " + marks());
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
      const eachLine = async (when, name) => {
        await refresh(${JSON.stringify({ ...week, start: null })});
        says(summary, when + " with no starting part");
        await refresh(${JSON.stringify(base.map_week)});
        says("", when + " in an empty week");
        await refresh(${JSON.stringify(week)});
        says(lead(name), when);
      };
      says(lead("Lib"), "before any text");
      await eachLine("while writing", "Lib");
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
      await eachLine("after Ready", "Store");
    }
    log("week ok");`, {
    map_state: mapState({ status: "none", source: null, from: null,
      user: { positions: {}, tiers: {}, fog: { first: null, processed: null, parts: {}, reads: {}, misted: true } } }),
    map_week: week,
    map_draft: building ? draftOf([], { groups: [group(["app"], "writing"), group(["lib", "cli"], "waiting")] }) : null,
    budget: 12000,
    snapDone: "week ok",
  });

/**
 * The agents on a map with no `system-map.json` (#1562): a session's first read puts a badge on its part of the free map, with nothing pressed,
 * no run started and nothing sent but the one local question of which part has the file. A session whose file no part owns is counted beside
 * the map when it needs you. A merge takes the badge to the part merged into, and it stays through Explain my map: on the draft, while a group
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
      };
      const badges = () => [...document.querySelectorAll("#map-body .session-badge")].map((b) => b.closest(".plate").dataset.id + ":" + b.textContent + (b.checkVisibility() ? "" : " hidden")).sort().join();
      const stands = (want, when) => { if (badges() !== want) log("snap:fail " + when + " the badges are " + badges() + ", not " + want); };
      const line = () => document.querySelector("#map-not-placed .not-placed-line");
      const update = async (sessions) => { __snapEmit("sessions", sessions); await wait(200); };
      if (!document.querySelector("#map .map-scan.scan-card")) return log("snap:fail no free map");
      stands("", "before a file was read");
      sent.length = 0;
      await update(${JSON.stringify([reading])});
      stands("app:1", "at the first read");
      // The page's own sign of life goes on, as before the session read anything.
      const asked = sent.filter(([command]) => command !== "alive");
      if (asked.length !== 1 || asked[0][0] !== "map_place" || JSON.stringify(Object.keys(asked[0][1].groups)) !== '["src/app/main.ts"]') log("snap:fail the first read sent " + JSON.stringify(sent));
      if (outside.length || document.querySelector("#map .map-drafting, #map-build:not([hidden])")) log("snap:fail the first read ran or sent something: " + outside);
      const badge = document.querySelector("#map-body .session-badge");
      if (!badge.matches(".plate-open ~ .plate-chips > button[data-on-plate]")) log("snap:fail the badge is no button after its part's");
      await __snapClick(badge);
      await wait(100);
      const list = document.getElementById("map-badge-list");
      if (!list.matches(":popover-open") || list.querySelector(".session-pick-name")?.textContent !== "Smoother laser trail") log("snap:fail the badge's list: " + list.textContent);
      if (document.querySelector(".map-scan-actions:popover-open")) log("snap:fail the badge's press opened the part's actions");
      await __snapKey("Escape");
      await update(${JSON.stringify([reading, asking])});
      stands("app:1", "with a session on no part");
      const [bar, words] = [document.querySelector(".map-scan-card"), line()].map((node) => node?.getBoundingClientRect());
      if (!(words?.top >= bar.bottom)) log("snap:fail the line is not under the free map's bar: " + JSON.stringify([bar, words]));
      if (!line()?.checkVisibility() || line().textContent !== "1 needs you \u00B7 not on the map") log("snap:fail beside the free map: " + line()?.textContent);
      await __snapFrame(1000);
      // Merge App into Lib.
      answer("map_scan_edit", ${JSON.stringify(mapScanOf({ map: mergedScan, files: { cli: 1, lib: 42 } }))});
      document.querySelector("#map .plate[data-id=app] .plate-open").click();
      await wait(100);
      document.querySelector(".map-scan-actions select").value = "lib";
      document.querySelector(".map-scan-actions form").requestSubmit();
      await wait(300);
      stands("lib:1", "after the merge");
      answer("map_draft_start", ${JSON.stringify(landed([], { groups: [group(["cli", "lib"], "writing")] }))});
      button(document.querySelector("#map"), "Explain my map").click();
      await wait(300);
      if (!document.querySelector("#map .map-drafting")) return log("snap:fail Explain my map drew no draft");
      stands("lib:1", "on the draft");
      if (!line()) log("snap:fail the line is gone on the draft");
      const asks = sentOf("map_place").length;
      const kept = document.querySelector("#map-body .session-badge");
      kept.focus();
      await land(${JSON.stringify(landed(["cli", "lib"], { groups: [group(["cli", "lib"], "checking")] }))});
      stands("lib:1", "as a group lands");
      if (document.activeElement?.closest(".plate")?.dataset.id !== "lib" || !document.activeElement.matches(".session-badge")) log("snap:fail a landed group took the focus off the badge, to " + document.activeElement?.className);
      if (sentOf("map_place").length !== asks) log("snap:fail landed words asked for the places again");
      const [state, count] = [".plate-state", ".session-badge"].map((one) => document.querySelector("#map .plate[data-id=lib] " + one).getBoundingClientRect());
      if (state.right > count.left) log("snap:fail the stage word runs under the badge: " + JSON.stringify([state, count]));
      await __snapFrame(1000);
      document.getElementById("build-details").click();
      await wait(200);
      const panel = document.querySelector(".map-drafting-panel").getBoundingClientRect();
      if (!panel.width || line().getBoundingClientRect().right > panel.left) log("snap:fail the line is under the build's panel: " + JSON.stringify([panel, line().getBoundingClientRect()]));
      await __snapFrame(1000);
      answer("map_state", ${JSON.stringify(mapState({ from: "checkout", source: live.map, personal: true }))});
      await land(${JSON.stringify(live)});
      if (document.querySelector("#map .map-scan")) return log("snap:fail the save left the draft up");
      stands("lib:1", "on the live map");
      if (line()?.textContent !== "1 needs you \u00B7 not on the map") log("snap:fail the line is gone on the live map");
      log("free agents ok");`, {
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

export const freeMapFixtures = {
  // The free scan of a repository with no map (#760): its grey plates and lines, Draft the map muted without claude, and the layout following the payload.
  mapScan,
  mapScanNarrow: mapScan,
  mapScanBecomesUnreadable,
  mapScanMerge,
  // The agents on the free map, through a merge and Explain my map into the live map (#1562).
  mapFreeAgents,
  // Placed for you (#1092, ticket #1100): the card's line and the list of loose folders placed by the scan's rule.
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
