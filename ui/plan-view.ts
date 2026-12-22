// The plan view (spec #892, "The plan view (page)"; ticket #899): a plan the answer hook waits on opens in the left panel in place of
// the story, the B3 design (D21). Under the session's header: "Back to the story", a column of step numbers on the panel's left edge, the
// current step, and the decision bar at the panel's foot. The steps come from the plan's Markdown by fixed rules (`plan-rules.ts`), its
// files placed by the server (`plan_files`). Back to the story leaves it for the story, whose dock keeps one row that opens it again (D34).
// An answered plan opens here too, read-only, from the story (#901): the header's "Plan" link and the history's "Earlier plans"; and a plan
// the view showed stays in it, read-only, once it stops waiting (#892, story 4). Other asks of the session dock above the view (story 7).

import { asksKnown, openDecisions, sentTo, timedOutPlans } from "./answer.js";
import { railMode, releaseMode, shownMode } from "./banner.js";
import { planLine } from "./decisions.js";
import { code, element, failure, glyphOnly, hint, invoke, keyed, pressable, prose, statusLine, text } from "./dom.js";
import { pathLink } from "./editor-link.js";
import type { Law, Part } from "./map-model.js";
import { namedInStep, planRules } from "./plan-rules.js";
import { planAnswers, timedOutLine } from "./questions.js";
import { drawRoundView, leaveRoundView } from "./rounds.js";
import { setPlan, setPlanPreview, studio } from "./state.js";
import { type Ask, askKind, type Decision, type PlanFiles, type PlanMode, type Selection, type Session } from "./types.js";

// A plan the view can show: its session, its Markdown and the ask that waits on it, null once its wait timed out; or, read-only, the
// one quiet line of how it was answered.
type Shown = { session: Session; plan: string; ask: Ask | null; answered: string | null };
type Step = ReturnType<typeof planRules>["steps"][number];
type Placed = PlanFiles["files"][number];
/** What the plan view reads of the page: the map of a project, its parts' names and its laws, null while none is loaded. */
type PlanViewDeps = { mapOf: (project: string) => { parts: Part[]; laws: Law[] } | null };

const keyOf = (session: string, plan: string) => `${session}\n${plan}`;
// The plans Daniel went back to the story from, by key: they stay in the story until the dock's row opens them again.
const back = new Set<string>();
// The plan the dock's row opened last, shown before any other waiting plan.
let preferred = "";
// The answered plan shown while no plan waits: its session, and the decision's call and time when opened from the story (#901), "latest"
// for the Plan link's, which a later plan decision replaces; or, for a plan the view showed until it stopped waiting, its text, when it
// was asked, and its ask's nonce, for the answer the page sent it.
type Pin = { call: string; at: number } | "latest" | { plan: string; since: number; nonce: string | null };
let pinned: { session: string; decision: Pin } | null = null;
// The waiting plan the view shows: once it stops waiting, the view keeps it, pinned.
let following: Shown | null = null;
// The plan the view shows, its current step and the steps seen.
let open: { key: string; step: number; seen: Set<number> } | null = null;
// What the view drew last, so a redraw that changes nothing keeps its nodes.
let drawn = "";
// Each plan's files as the server placed them, by key, with the checkout the rules read its paths against; "asking" while the server
// has not answered, and "failed" when it could not be asked, which says so and is asked again by Try again; a refusal that the server answers
// (a session's folder outside git, say) is no files.
const placements = new Map<string, "asking" | "failed" | { root: string; files: Placed[] }>();
let deps: PlanViewDeps = { mapOf: () => null };

export function startPlanView(given: PlanViewDeps) {
  deps = given;
  element("plan-link").addEventListener("click", () => {
    const session = studio.selection?.session.id;
    if (session !== undefined) openAnswered(session, "latest");
  });
  hint(element("plan-link"), "Read the session's latest plan, as it was answered");
}

// The selected session's answered plans, oldest first (the decisions come with its cards).
const planDecisions = (): Decision[] =>
  studio.cards.decisions.filter((decision) => askKind(decision.tool) === "plan").sort((a, b) => a.at - b.at);

/** Opens an answered plan of `session` read-only: `decision`, or the latest one. */
export function openAnswered(session: string, decision: Decision | "latest") {
  pinned = { session, decision: decision === "latest" ? decision : { call: decision.call, at: decision.at } };
  redraw();
  // The pressed link or row is hidden now: the focus goes on to the view's first control.
  element("plan-view").querySelector<HTMLElement>(".plan-back")?.focus({ preventScroll: true });
}

// The selected session's waiting plans, the timed-out ones after.
function plansOf(session: Session): Shown[] {
  const asked = openDecisions()
    .filter((ask) => askKind(ask.tool_name) === "plan")
    .map((ask) => ({ session, plan: String(ask.tool_input.plan ?? ""), ask, answered: null }));
  const stopped = timedOutPlans().map((call) => ({ session, plan: String(call.input.plan ?? ""), ask: null, answered: null }));
  return [...asked, ...stopped];
}

// What the bar says of a plan that stopped waiting before its decision comes: the answer the page sent its ask `nonce`, else the terminal's.
function answeredLine(nonce: string | null): string {
  const reply = nonce === null ? null : sentTo(nonce);
  if (reply === null || !("decision" in reply)) return "Answered in the terminal";
  const { decision, mode = null, message = null } = reply as { decision: "allow" | "deny"; mode?: PlanMode; message?: string };
  return planLine({ answer: decision, mode, message, source: "card" });
}

// The plan the view shows: a waiting one first, which ends the reading of an answered one; else the plan the view showed until it stopped
// waiting, or the answered plan opened from the story.
function shownPlan(selected: Selection | null): Shown | null {
  if (selected === null) return null;
  const session = selected.session;
  // While Context mode is held over the story (ticket #977), a waiting plan stays in the dock, as one Daniel went back to the story from,
  // until he opens it. A plan view he is reading, a read-only plan's, is the layout held: a waiting plan takes it, as it always did (#901).
  const reading = open?.key.startsWith(`${session.id}\n`) ?? false;
  const held = shownMode(session.id) === "context" && !reading;
  const plans = plansOf(session).filter((one) => {
    const key = keyOf(one.session.id, one.plan);
    return !back.has(key) && (!held || key === preferred);
  });
  const waiting = plans.find((one) => keyOf(one.session.id, one.plan) === preferred) ?? plans[0];
  if (waiting) {
    following = waiting;
    pinned = null;
    return waiting;
  }
  if (following?.session.id === session.id) {
    // The page does not hold the session's asks (a hidden tab, or the server not answered yet): the plan may still wait.
    if (!asksKnown(session)) return { ...following, session };
    const { plan, ask } = following;
    pinned = { session: session.id, decision: { plan, since: ask?.asked_ms ?? 0, nonce: ask?.nonce ?? null } };
  }
  following = null;
  if (pinned?.session !== session.id) {
    pinned = null;
    return null;
  }
  const { decision: wanted } = pinned;
  const answered = planDecisions();
  if (typeof wanted === "object" && "plan" in wanted) {
    const decision = answered.filter((one) => String(one.input.plan ?? "") === wanted.plan && one.at >= wanted.since).at(-1);
    return { session, plan: wanted.plan, ask: null, answered: decision ? planLine(decision) : answeredLine(wanted.nonce) };
  }
  const decision = wanted === "latest" ? answered.at(-1) : answered.find((one) => one.call === wanted.call && one.at === wanted.at);
  return decision ? { session, plan: String(decision.input.plan ?? ""), ask: null, answered: planLine(decision) } : null;
}

const redraw = () => drawPlanView(studio.selection);

// The plan's rules, its absolute paths read against `root`; its `~/` paths go to the server as written (`plan_files`).
const rulesOf = (plan: string, root: string) => planRules(plan, { root });
const candidates = (rules: ReturnType<typeof planRules>) => [...new Set([...rules.steps.flatMap((step) => step.files), ...rules.alsoNamed])];

// Asks the server where the plan's files are. The rules read absolute paths against the session's folder first; when its checkout's
// top level is another folder, they are read again against that and asked once more.
async function place(key: string, session: Session, plan: string) {
  let root = session.cwd;
  for (let tries = 0; tries < 2; tries++) {
    const placed = await invoke("plan_files", { session: session.id, paths: candidates(rulesOf(plan, root)) });
    if (placed.root === root || tries === 1) return void placements.set(key, { root, files: placed.files });
    root = placed.root;
  }
}

/**
 * Draws the plan view for `selected`: shown while its session has a plan waiting (or timed out) that Daniel did not go back to the story
 * from. It is drawn again only when what it shows changed, so the focus and a typed change stay.
 */
export function drawPlanView(selected: Selection | null) {
  const view = element("plan-view");
  const shown = shownPlan(selected);
  if (shown === null) return drawNoPlan(view, selected);
  leaveRoundView(selected);
  view.hidden = false;
  syncDock(keyOf(shown.session.id, shown.plan));
  element("plan-link").hidden = true;
  view.setAttribute("aria-label", "Plan");
  const { session, plan } = shown;
  const key = keyOf(session.id, plan);
  if (open?.key !== key) open = { key, step: 0, seen: new Set([0]) };
  if (!placements.has(key)) {
    placements.set(key, "asking");
    void place(key, session, plan)
      .catch((e: unknown) => {
        placements.set(key, "failed");
        failure("plan_files")(e);
      })
      .then(redraw);
  }
  const placed = placements.get(key);
  const files = placed === undefined || placed === "asking" || placed === "failed" ? null : placed;
  const failed = placed === "failed";
  const map = deps.mapOf(session.project);
  const { step: at, seen } = open;
  const names = map?.parts.map((part) => [part.id, part.name]) ?? null;
  const line = shown.answered;
  const signature = JSON.stringify([key, shown.ask?.nonce ?? null, line, at, [...seen], files !== null, failed, names, map?.laws ?? null]);
  if (signature === drawn) return;
  drawn = signature;
  const rules = rulesOf(plan, files?.root ?? session.cwd);
  const unread = () => {
    placements.delete(key);
    drawn = "";
    redraw();
  };
  const context: Context = { session, map, files, unread: failed ? unread : null, steps: rules.steps, alsoNamed: rules.alsoNamed };
  setPlan({ session: session.id, project: session.project, step: at, steps: rules.steps.map((step, i) => ({ title: step.title, parts: lightOf(stepFiles(context, i)) })) });
  const toStory = pressable(text("button", "Back to the story", "plan-back small quiet"), null, () => {
    if (line !== null) pinned = null;
    else {
      back.add(key);
      following = null;
    }
    redraw();
    if (line !== null) element("plan-link").focus({ preventScroll: true });
  });
  hint(toStory, line !== null ? "Show the session's story" : "Show the session's story; the plan still waits in the dock");
  const body = text("div", "", "plan-body");
  body.append(railOf(rules.steps, at, seen), ...(rules.steps[at] ? [stepElement(context, at)] : []));
  // A focus in the bar, on an answer just pressed, goes to the line that replaces it, not to the page.
  const barFocused = view.querySelector(".plan-bar")?.contains(document.activeElement) ?? false;
  view.replaceChildren(toStory, body, barOf(shown, line));
  if (barFocused && line !== null) view.querySelector<HTMLElement>(".plan-answered")?.focus({ preventScroll: true });
}

// The view with no plan to show: the planning view's when a round of questions waits (ticket #978), else hidden, the Plan link shown
// while the session has answered a plan.
function drawNoPlan(view: HTMLElement, selected: Selection | null) {
  const round = drawRoundView(selected);
  view.hidden = round === null;
  syncDock(round);
  element("plan-link").hidden = !view.hidden || selected === null || planDecisions().length === 0;
  open = null;
  drawn = "";
  setPlan(null);
}

// What a step is drawn from: its session, its project's map, the plan's files as placed (null until they are) and its steps.
type Context = {
  session: Session;
  map: { parts: Part[]; laws: Law[] } | null;
  files: { root: string; files: Placed[] } | null;
  // Set when the server could not be asked for them: what Try again runs.
  unread: (() => void) | null;
  steps: Step[];
  alsoNamed: string[];
};

/** Goes to step `n` of the shown plan, marking it seen (its rail and Back and Next, and a press on a planned part on the map, #900). */
export function goTo(n: number) {
  if (open === null) return;
  open.step = n;
  open.seen.add(n);
  redraw();
}

// The column of step numbers (D21): filled for the current step, a ring once seen, the title on hover.
function railOf(steps: Step[], at: number, seen: Set<number>): HTMLElement {
  const rail = document.createElement("nav");
  rail.className = "plan-steps";
  rail.setAttribute("aria-label", "Steps");
  rail.append(
    ...steps.map((step, i) => {
      const button = keyed(pressable(text("button", String(i + 1), seen.has(i) ? "seen" : ""), null, () => goTo(i)), `plan-step-${i}`);
      button.setAttribute("aria-label", `Step ${i + 1}: ${step.title}`);
      if (i === at) button.setAttribute("aria-current", "step");
      hint(button, `${i + 1}. ${step.title}`);
      // The map previews the step's parts while the pointer or the keyboard is on its number (#900).
      for (const on of ["pointerenter", "focus"] as const) button.addEventListener(on, () => setPlanPreview(i));
      for (const off of ["pointerleave", "blur"] as const) button.addEventListener(off, () => setPlanPreview(null));
      return button;
    }),
  );
  return rail;
}

// The placed files among `paths`, in their order: those the server took for files.
const filesOf = (context: Context, paths: string[]) => paths.flatMap((path) => context.files?.files.find((one) => one.path === path && one.file) ?? []);
// Step `i`'s files: its own, and on the last step the "Files to modify" files no step names ("Also named").
const stepFiles = (context: Context, i: number) => ({
  own: filesOf(context, context.steps[i]?.files ?? []),
  also: i === context.steps.length - 1 ? filesOf(context, context.alsoNamed) : [],
});
const partsOf = (files: Placed[]) => [...new Set(files.flatMap((one) => (one.part === null ? [] : [one.part])))];
// A step's parts for the map's light, each with its new files.
const lightOf = ({ own, also }: { own: Placed[]; also: Placed[] }) =>
  partsOf([...own, ...also]).map((id) => ({ id, fresh: [...own, ...also].flatMap((one) => (one.part === id && !one.exists ? [one.path] : [])) }));
const partName = (context: Context, id: string) => context.map?.parts.find((part) => part.id === id)?.name ?? id;

// A section of the step, divided from the one above by a hairline, with its small label.
function section(label: string, ...content: HTMLElement[]): HTMLElement {
  const node = text("section", "", "plan-section");
  node.append(text("h3", label, "label"), ...content);
  return node;
}
function list(items: string[], className: string): HTMLElement {
  const node = text("ul", "", className);
  node.append(...items.map((item) => prose("li", item)));
  return node;
}
function callout(title: string, body: HTMLElement, className = "plan-callout"): HTMLElement {
  const node = text("div", "", className);
  node.append(text("p", title, "ct"), body);
  return node;
}

// The current step (D21): its tags, its title and its muted lead, then its sections, and Back and Next, which names the next step.
function stepElement(context: Context, at: number): HTMLElement {
  const { steps } = context;
  const step = steps[at] as Step;
  const { own, also } = stepFiles(context, at);
  const parts = partsOf([...own, ...also]);
  const node = text("article", "", "plan-step");
  const tags = text("p", "", "plan-tags");
  tags.append(text("span", `Step ${at + 1} of ${steps.length}`), ...parts.map((id) => text("span", partName(context, id), "tag")));
  node.append(tags, text("h2", step.title, "plan-title"));
  if (step.lead !== null) {
    const lead = prose("p", step.lead);
    lead.className = "plan-lead";
    node.append(lead);
  }
  const changes = [
    ...(step.points.length ? [list(step.points, "plan-points")] : []),
    ...step.changes.map((line) => callout("Changes how it works", prose("p", line))),
    ...step.code.map((block) => {
      const pre = text("pre", "", "plan-code");
      pre.translate = false;
      pre.append(code(block.text));
      return pre;
    }),
  ];
  if (changes.length) node.append(section("What changes", ...changes));
  if (step.runs.length) node.append(section("Runs", runsOf(step.runs)));
  if (step.checks.length) node.append(section("Checks", list(step.checks, "plan-checks")));
  // A plan whose files could not be read says so, in the place of its files, rather than showing none.
  const names = step.files.length > 0 || (at === steps.length - 1 && context.alsoNamed.length > 0);
  const lines = context.unread
    ? names ? [statusLine("error", "The plan's files could not be read.", context.unread)] : []
    : [...filesByPart(context, own), ...(also.length ? [fileLine(context, "Also named", also)] : [])];
  if (lines.length) node.append(section("Files", ...lines));
  const laws = (context.map?.laws ?? []).filter((law) => parts.includes(law.on));
  if (laws.length) node.append(section("Laws on these parts", ...laws.map((law) => lawElement(context, law, namedInStep(law.text, step.text)))));
  const moves = text("p", "", "plan-moves");
  if (at > 0) moves.append(hint(pressable(text("button", "Back"), null, () => goTo(at - 1)), "The step before"));
  const next = steps[at + 1];
  if (next) moves.append(hint(pressable(text("button", `Next: ${next.title}`, "next"), null, () => goTo(at + 1)), "The next step"));
  node.append(moves);
  return node;
}

// The commands a step runs, one a line after a prompt that is not read out.
function runsOf(runs: string[]): HTMLElement {
  const pre = text("pre", "", "plan-runs");
  pre.translate = false;
  runs.forEach((run, i) => {
    if (i > 0) pre.append("\n");
    pre.append(glyphOnly("$ ", "prompt"), run);
  });
  return pre;
}

// One line per part: its name, then its files; the files on no part last, as not on the map.
function filesByPart(context: Context, files: Placed[]): HTMLElement[] {
  const groups = new Map<string | null, Placed[]>();
  for (const one of files) groups.set(one.part, [...(groups.get(one.part) ?? []), one]);
  const order = [...groups.keys()].sort((a, b) => Number(a === null) - Number(b === null));
  return order.map((part) => fileLine(context, part === null ? "Not on the map" : partName(context, part), groups.get(part) ?? []));
}

// A line of files: a file that is there opens in the editor, in the session's checkout (#882); a new one is text, tagged `new` (D12).
function fileLine(context: Context, label: string, files: Placed[]): HTMLElement {
  const line = text("p", "", "plan-files");
  const root = context.files?.root;
  const list = text("span", "", "list");
  line.append(text("span", label, "part"), list);
  list.append(
    ...files.map((one) => {
      const path = one.relative ?? one.path;
      if (one.exists) return pathLink(context.session.project, path, root === undefined ? {} : { root });
      const fresh = text("span", "", "plan-new");
      const name = code(path);
      name.translate = false;
      fresh.append(name, text("span", "new", "tag"));
      return fresh;
    }),
  );
  return line;
}

// A law on one of the step's parts, marked when the step quotes it (four words in a row).
function lawElement(context: Context, law: Law, named: boolean): HTMLElement {
  const backing = law.backing === "check" ? "checked" : "trusted";
  const node = callout(`Law on ${partName(context, law.on)} · ${backing}`, text("p", law.text), named ? "plan-law named" : "plan-law");
  if (named) node.querySelector(".ct")?.append(" · ", text("span", "named in the plan", "tag light"));
  return node;
}

// The decision bar (#892), one row: "Waiting" and the plan's three answers; once the hook stopped waiting, one line that says so with the
// Jump; for an answered plan, one quiet line of how it was answered (#901). Only a waiting plan has anything for the keys to press.
function barOf(shown: Shown, line: string | null): HTMLElement {
  const bar = text("div", "", "decision plan-bar");
  if (line !== null) {
    const said = text("p", line, "plan-answered");
    // It takes the focus from the answer that turned the bar into it.
    said.tabIndex = -1;
    bar.append(said);
  }
  else if (shown.ask) {
    const status = text("span", "Waiting", "plan-status");
    status.prepend(glyphOnly("", "live"));
    bar.append(status, ...planAnswers(shown.ask));
  } else bar.append(timedOutLine());
  return bar;
}

/** Where the answer keys act (`studio::Answer`, #892): the plan view's decision bar while the view shows, else the dock. */
export const answerPlace = (): HTMLElement => (element("plan-view").hidden ? element("dock") : element("plan-view"));

// The dock above the plan view (story 7): its row for the plan the view shows is hidden, as the view is that plan, and the dock goes when
// nothing else is in it. The story draws the dock before the view, so the view sets this after every draw of either.
function syncDock(shown: string | null) {
  const dock = element("dock");
  for (const row of dock.querySelectorAll<HTMLElement>(".plan-row")) row.hidden = row.dataset.plan === shown;
  dock.hidden = ![...dock.children].some((node) => !(node as HTMLElement).hidden);
}

/** The dock's one row for a waiting plan (D34): it opens the plan view on it. */
export function planRow(session: string, plan: string): HTMLElement {
  const key = keyOf(session, plan);
  const row = pressable(text("button", "Plan waiting: open the plan view", "plan-row"), null, () => {
    back.delete(key);
    preferred = key;
    // Opening it is an act in the view: the rail's mode is decided again, now, so an answer that comes before the next draw finds it (#1463).
    releaseMode();
    if (studio.selection) railMode(studio.selection.session);
    redraw();
  });
  row.dataset.plan = key;
  return hint(row, "Read the plan step by step and answer it");
}
