// The page opened at an address (#879), shared by the tests of the address: each test file is its own process, so the page's modules start
// fresh in each, as a load does.
import { El, fakeDocument, tauri } from "./dom.mjs";

// The page on the tests' small DOM (`dom.mjs`), opened at `hash`, with the page's own map, selection and panel: three sessions in two saved
// projects, s2 cleared once (its latest conversation is c2) and s3 ended; the stand-in server selects what it is asked to, as the core does.
export async function openPage(hash) {
  const els = new Map();
  const get = (id) => {
    if (!els.has(id)) els.set(id, Object.assign(new El("div"), { hidden: false }));
    return els.get(id);
  };
  const body = { classList: { contains: () => true, add() {}, remove() {}, toggle() {} }, dataset: {} };
  // The rail and the panel's other parts, looked up by selector, are stand-ins too.
  globalThis.document = fakeDocument({ getElementById: get, querySelector: get, body, createElementNS: (_ns, tag) => new El(tag) });
  /** @type {string[]} */
  const replaced = [];
  globalThis.history = /** @type {any} */ ({ replaceState: (_state, _title, url) => replaced.push(url) });
  globalThis.location = /** @type {any} */ ({ hash, pathname: "/", search: "" });
  globalThis.matchMedia = /** @type {any} */ (() => ({ matches: false, addEventListener() {} }));
  globalThis.requestAnimationFrame = /** @type {any} */ (() => 0);
  const session = (id, resume_id, project, state) => /** @type {any} */ ({
    id, resume_id, project, state, name: id, cwd: project, folder_name: "", prompt_name: null, agents: [], turns: [], last_step: null, cleared: [], questions: [],
    capabilities: { turn_trees: true }, identity: { name: id }, unseen: false, transcript: { context: null },
  });
  const sessions = [session("s1", "s1", "/w/a", "running"), session("s2", "c2", "/w/b", "needs_you"), session("s3", "c3", "/w/b", "ended")];
  const cards = { brief: null, goal: null, answers: [], open: [], design: [], decisions: [], risk_notes: [], decision_notes: [] };
  tauri([], (command, args) => (command === "cards" ? cards : command === "select" ? { session: sessions.find((each) => each.id === args.id), agent: null } : null));
  /** @type {Record<string, () => void>} */
  const listeners = {};
  const page = /** @type {any} */ (globalThis.window);
  Object.assign(page, { addEventListener: (name, run) => (listeners[name] = run) });
  page.__TAURI__.event = { listen: async () => () => {} };
  const { setListed, setProjects } = await import("../../dist/state.js");
  const map = await import("../../dist/map.js");
  const { deselect, pressSession, select } = await import("../../dist/selection.js");
  const { panelShown, startPanel } = await import("../../dist/panel.js");
  const pressed = { history: 0 };
  map.startMap({ selectedProject: () => null, removeProject() {}, shown() {}, select, history: () => void pressed.history++ });
  startPanel({ history() {}, diff() {}, log: async () => {}, pr() {}, deselect: () => void deselect() });
  setProjects([{ path: "/w/a", gone: false, temporary: false }, { path: "/w/b", gone: false, temporary: false }]);
  setListed(sessions);
  const settle = () => new Promise((done) => setTimeout(done, 10));
  return {
    map, pressSession, pressed, replaced, settle, ended: get("map-address"),
    // The shown project and the session whose story the panel shows.
    shows: () => {
      const panel = panelShown();
      return [map.shownProject(), panel?.kind === "story" ? panel.session : null];
    },
    // A link opened in the open page.
    hashed: async (to) => {
      location.hash = to;
      listeners.hashchange();
      await settle();
    },
  };
}
