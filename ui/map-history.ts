// The part history strip and time travel of the Map view (spec danielrispler/plotkeeper#306, ticket #313). A part's sheet lists the
// first page of commits that touched it, oldest first. A click shows the commit's map or today's,
// read-only: no fog, no broken-law mark, no live agents, and a quiet banner "Viewing <commit> · Back to now". A commit's "Files" opens
// its changed files and diffs in the drawer. Esc returns to now (the `scrubbed` layer), after a drawer and before the sheet.
//
// `scrubTo` is the one place a scrub happens (on the server side, the `map_at` command): a ticket that records that Daniel looked back
// hooks there.

import { logStop } from "./stop-rules.js";
import { failure, hint, invoke, pressable, statusLine, text } from "./dom.js";
import { currentMap, currentScrub, onDraw, onUnread, registerLayer, setScrub, trackMap, type MapView } from "./map.js";
import { closeDrawer, openDrawer } from "./map-drawer.js";
import { hideAgents } from "./map-agents.js";
import { type Scrub, briefOffer, commitDrawer, own, scrubBanner, scrubTickets, stripOf } from "./map-model.js";
import type { HistoryEntry, HistoryPage } from "./types.js";

const tickets = scrubTickets();

/** What the strip asks of the brief, which imports this module: a merged PR's panel, opened. Given by `startMapHistory`. */
type HistoryDeps = { openPrPanel(project: string, number: number, chapter: undefined, landed: string): void };
let deps: HistoryDeps = { openPrPanel: () => {} };

/** Shows the map as of `commit` read-only, or now again with null. */
export async function scrubTo(commit: string | null) {
  if (commit === null) {
    // Back to now works whenever a scrub is set, also when its commit's map cannot be read and no view is drawn.
    tickets.cancel();
    closeDrawer();
    return setScrub(null);
  }
  const view = currentMap();
  if (!view) return;
  const ticket = tickets.start();
  const at = await invoke("map_at", { project: view.project, commit });
  // The view may have moved on while git read, or Daniel went back to now or clicked another commit.
  if (!tickets.live(ticket) || currentMap()?.project !== view.project) return;
  logStop("scrub", view.project);
  setScrub({ commit: at.commit, short: at.short, label: at.label, source: at.source });
}

// The history of a part, as last read, so a redraw of the sheet asks nothing again; it is read again when the branch moves or the part's fog changes.
const known = new Map<string, { version: string; entries: HistoryEntry[] }>();

function rows(view: MapView, list: HTMLElement, entries: HistoryEntry[]) {
  if (!entries.length && view.state.personal && !view.scrub) {
    const line = text("li", "No commits for this part on this page", "empty");
    if (view.state.ignored_by) line.append(text("p", `Ignored by ${view.state.ignored_by}`));
    else {
      const track = pressable(text("button", "Track with Git", "btn link small"), null, () => void trackMap(view.project));
      line.append(" ", hint(track, "Let Git see system-map.json so you can commit it"));
    }
    return list.replaceChildren(line);
  }
  if (!entries.length) return list.replaceChildren(statusLine("empty", "No commits for this part on this page", null, "li"));
  list.replaceChildren(
    ...stripOf(entries, view.scrub?.commit ?? null).reverse().map((row) => {
      const item = text("li", "", `hist-row${row.fogged ? " fogged" : ""}${row.current ? " current" : ""}`);
      item.dataset.commit = row.commit;
      const scrub = pressable(text("button", row.label, "btn quiet hist-commit"), null);
      hint(scrub, row.title);
      scrub.setAttribute("aria-pressed", String(row.current));
      scrub.addEventListener("click", () => scrubTo(row.current ? null : row.commit).catch(failure("map_at")));
      const files = pressable(text("button", "Files", "btn quiet hist-files"), null);
      hint(files, `Show the files and diff of ${row.short}`);
      files.addEventListener("click", () => {
        invoke("map_commit", { project: view.project, commit: row.commit })
          .then((found) => openDrawer(commitDrawer(found)))
          .catch(failure("map_commit"));
      });
      item.append(text("span", "", "hist-dot"), scrub, text("span", row.short, "hist-sha"));
      // A commit whose PR has a stored brief offers it; the button opens that PR's panel.
      const actions = text("span", "", "hist-actions");
      const offer = briefOffer(row);
      if (offer) {
        const brief = pressable(text("button", offer.label, "btn quiet hist-brief"), null);
        hint(brief, offer.title);
        brief.addEventListener("click", () => deps.openPrPanel(view.project, offer.number, undefined, row.commit));
        actions.append(brief);
      }
      actions.append(files);
      item.append(actions);
      return item;
    }),
  );
}

/** Fills `slot` (the body of the sheet's History fold, whose summary is its heading, #637) with the strip of `part`. */
export function drawStrip(view: MapView, part: string, slot: HTMLElement) {
  const key = JSON.stringify([view.project, part]);
  const version = (history: HistoryPage["history"]) => JSON.stringify([
    history?.head, history?.map_hash, own(view.state.fog, part), own(view.state.unread, part)?.commits.map((c) => c.commit),
  ]);
  const list = text("ul", "", "hist");
  slot.replaceChildren(list);
  const found = known.get(key);
  if (found?.version === version(view.state.history)) {
    rows(view, list, found.entries);
    list.scrollTop = list.scrollHeight;
    return;
  }
  list.append(statusLine("loading", "Reading the history…", null, "li"));
  invoke("map_history", { project: view.project, part })
    .then((page) => {
      const entries = page.entries;
      known.set(key, { version: version(page.history), entries });
      if (!list.isConnected) return;
      rows(view, list, entries);
      list.scrollTop = list.scrollHeight;
    })
    .catch((e: unknown) => {
      failure("map_history")(e);
      if (list.isConnected) list.replaceChildren(statusLine("error", "The history could not be read.", () => drawStrip(view, part, slot), "li"));
    });
}

/** The banner: "Viewing <commit> · Back to now" while `scrub` is set, empty with none. A commit whose map cannot be read keeps it too. */
export function showBanner(banner: HTMLElement, scrub: Scrub | null) {
  if (!scrub) {
    return banner.replaceChildren();
  }
  const words = scrubBanner(scrub);
  const back = pressable(text("button", words.back, "btn quiet banner-back"), null);
  hint(back, "Show the map as it is now");
  back.addEventListener("click", () => scrubTo(null).catch(failure("map_at")));
  hint(banner, scrub.label);
  banner.replaceChildren(text("span", words.text, "banner-text"), " · ", back);
}

// The banner while a past commit shows, the live agents hidden for as long.
let hidden = false;

// Esc leaves a scrub (the `scrubbed` layer) wherever this module is loaded, as `scrubTo` is: it is the one way back to now, so it
// registers on load rather than waiting for `startMapHistory` (`ui/tests/map-scrub-unread.test.mjs` presses Esc with only the map and
// this module loaded).
registerLayer("scrubbed", { open: () => currentScrub() !== null, close: () => void scrubTo(null) });

/** Hooks the banner into the map's draws, and takes what the strip asks of the brief. */
export function startMapHistory(given: HistoryDeps) {
  deps = given;
  onDraw((view) => {
    // Every draw makes new plates, so what is hidden is hidden again; going back to now shows them once.
    if (view.scrub !== null || hidden) hideAgents(view.scrub !== null);
    hidden = view.scrub !== null;
    showBanner(view.slots.banner, view.scrub);
  });
  onUnread((banner, scrub) => showBanner(banner, scrub));
}
