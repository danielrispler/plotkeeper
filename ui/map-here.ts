// Who is on a part (spec danielrispler/plotkeeper#1556, ticket #1564): Here now, each agent on the part with its logo, its state and the files
// it changed there. It heads a part's sheet on the live map (`map-sheet.ts`), and it is the first thing in the free map's own panel, which a
// press on a part opens in the sheet's place (`#map-sheet`): the part's name, folders and number of files, Here now, This week's commits
// and, with nobody there, the parts it uses and is used by. A section with nothing in it is not drawn. Both follow the agents while open
// (`onAgents`), patched in place, so the focus and the scroll stay. The panel closes by its button and by Esc (the `sheet` layer), and with
// its part or its map: a merge, a rescan, a build, another project.

import { agentsHere, onAgents } from "./map-agents.js";
import type { AgentHere } from "./map-live.js";
import { onFreePress, onFreeWeek, syncSide } from "./map.js";
import { currentSurface, type MapSurface, onSurface } from "./map-surface.js";
import { closeButton, element, keyed, patch, text } from "./dom.js";
import { agentColours, logo, logoKey } from "./logos.js";
import { overlayFocus } from "./overlay-focus.js";
import { sessionName } from "./list-model.js";
import { lookWords, plural } from "./words.js";
import { own, type Part } from "./map-model.js";
import { weekList } from "./map-week.js";
import type { MapWeek } from "./types.js";

/** What the panel shows beside the surface and its agents: each part's number of files, and the week once it is read. */
export type FreeFacts = { files: Record<string, number>; week: MapWeek | null };
/** `facts` of the free map that shows (`map.ts`), and `besideSheet` as the live sheet takes it (`panel.ts`). */
export type HereDeps = { facts: () => FreeFacts | null; besideSheet: (plate: string) => void };
let deps: HereDeps;

// The part whose panel is open, and its project.
let open: { project: string; part: string } | null = null;
const slot = () => element("map-sheet");

const list = (rows: HTMLElement[], className = "here-list") => {
  const node = text("ul", "", className);
  // Safari drops a list's semantics under `list-style: none`; the role brings them back.
  node.setAttribute("role", "list");
  node.append(...rows);
  return node;
};
const path = (words: string) => Object.assign(text("code", words), { translate: false });

function section(heading: string, body: HTMLElement): HTMLElement {
  const node = keyed(text("section", "", "here-section"), heading);
  node.append(text("h3", heading, "sheet-heading here-heading"), body);
  return node;
}

// One agent's row. A subagent carries its session's logo and colour, and says whose it is.
function agentRow({ key, session, subagent, look, files }: AgentHere): HTMLElement {
  const row = keyed(text("li", "", "here-line here-agent"), `here ${key}`);
  const [kind, name] = [logoKey(session), sessionName(session)];
  const colours = agentColours(kind);
  row.style.setProperty("--agent", colours.disc);
  row.style.setProperty("--agent-logo", colours.logo);
  const disc = text("span", "", "here-disc");
  disc.append(logo(kind, undefined, `here-${key}`));
  const what = text("div", "", "here-what");
  what.append(
    text("span", subagent ? subagent.name : name, "here-name"), " ",
    ...(subagent ? [text("span", `in ${name}`, "here-of"), " "] : []),
    text("span", lookWords[look], `here-look${look === "needs-you" ? " needs-you" : ""}`),
    ...(files.length ? [" ", list(files.map((file) => {
      const item = keyed(text("li", "", "here-file"), file);
      item.append(path(file));
      return item;
    }), "here-files")] : []),
  );
  row.append(disc, what);
  return row;
}

function hereNow(part: string): HTMLElement[] {
  const agents = agentsHere([part]);
  return agents.length ? [section("Here now", list(agents.map(agentRow)))] : [];
}

/** Here now for `part`'s sheet on the live map, kept true while the sheet is open. Empty, and no room taken, with nobody there. */
export function hereSlot(part: string): HTMLElement {
  const node = text("div", "", "here-slot");
  node.dataset.part = part;
  node.append(...hereNow(part));
  return node;
}

// The parts `part` uses and is used by, each named once, in the map's order.
function connected(surface: MapSurface, part: string): HTMLElement[] {
  const names = (ids: string[]) => surface.doc.parts.filter((each) => ids.includes(each.id)).map((each) => each.name).join(", ");
  const uses = names(surface.doc.links.flatMap((link) => (link.from === part ? [link.to] : [])));
  const usedBy = names(surface.doc.links.flatMap((link) => (link.to === part ? [link.from] : [])));
  const line = (says: string, of: string) => (of ? [keyed(text("li", `${says} ${of}`, "here-line"), says)] : []);
  const rows = [...line("Uses", uses), ...line("Used by", usedBy)];
  return rows.length ? [section("Connected to", list(rows))] : [];
}

function panelOf(surface: MapSurface, part: Part): HTMLElement {
  const { files, week } = deps.facts() ?? { files: {}, week: null };
  const panel = keyed(text("div", "", "sheet free-part"), `free part ${surface.project} ${part.id}`);
  panel.dataset.part = part.id;
  const header = text("div", "", "sheet-header");
  header.append(text("h2", part.name, "sheet-name"), keyed(closeButton("Close the panel", closeFreePart, "sheet-close"), "close free part"));
  const where = text("p", "", "here-where");
  where.append(...part.paths.flatMap((each, i) => (i ? [", ", path(each)] : [path(each)])), ` · ${plural(own(files, part.id) ?? 0, "file")}`);
  const here = hereNow(part.id);
  const commits = own(week?.parts, part.id)?.commits ?? [];
  panel.append(header, where, ...here,
    ...(commits.length ? [section("This week", weekList(surface.project, commits))] : []),
    ...(here.length ? [] : connected(surface, part.id)));
  return panel;
}

// Marks the open part's plate, on a canvas an edit may have drawn anew.
function markPlate(part: string | null) {
  for (const plate of currentSurface()?.canvas.querySelectorAll<HTMLElement>(".plate[data-id]") ?? []) plate.classList.toggle("open", plate.dataset.id === part);
}

/** Draws what is open again in place: the free map's panel, or Here now on the live map's sheet. */
export function refreshHereNow() {
  const surface = currentSurface();
  if (!open) {
    for (const node of slot().querySelectorAll<HTMLElement>(".here-slot")) patch(node, hereNow(node.dataset.part ?? ""));
    return;
  }
  const free = surface?.kind === "scan" && surface.project === open.project ? surface : null;
  const part = free?.doc.parts.find((each) => each.id === open?.part);
  if (!free || !part) return leave();
  const focused = slot().contains(document.activeElement);
  patch(slot(), [panelOf(free, part)]);
  // What held the focus went, such as a commit now over a week old.
  if (focused && !slot().contains(document.activeElement)) slot().querySelector<HTMLElement>(".sheet-close")?.focus({ preventScroll: true });
  markPlate(part.id);
}

// The open part is gone, or its map is. A focus in the panel goes to the map in its place, never to another part.
function leave() {
  const inside = slot().contains(document.activeElement);
  close(false);
  if (inside) currentSurface()?.canvas.focus({ preventScroll: true });
  syncSide();
}

function close(giveBack: boolean) {
  if (!open) return;
  open = null;
  slot().querySelector(".free-part")?.remove();
  overlayFocus("free part", slot(), null, undefined, giveBack);
}

/** The part whose panel is open on the free map, null with none. */
export const freePart = (): string | null => open?.part ?? null;

/** Closes the free map's panel, the focus back on its part. */
export function closeFreePart() {
  if (!open) return;
  close(true);
  markPlate(null);
  syncSide();
}

/** Opens the panel of `part` of the free map that shows. */
export function openFreePart(part: string) {
  const surface = currentSurface();
  if (surface?.kind !== "scan") return;
  deps.besideSheet(part);
  const side = element("map-side");
  if (open?.part !== part) side.scrollTop = 0;
  open = { project: surface.project, part };
  refreshHereNow();
  syncSide();
  overlayFocus("free part", slot(), part);
}

/** Wires the panel to the free map's presses and week, and both to the agents. After `startMapAgents`, whose places it reads. */
export function startMapHere(given: HereDeps) {
  deps = given;
  onFreePress(openFreePart);
  onFreeWeek(refreshHereNow);
  onAgents(refreshHereNow);
  onSurface((change) => {
    if (change === "drawn" || change === "swapped") refreshHereNow();
  });
}
