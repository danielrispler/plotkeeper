// Keep it current (#1282). Each opening asks for a fresh preview: a person may
// have committed the map or changed their agent instructions since the last one.
import { copyButton } from "./copy-button.js";
import { failure, hint, invoke, messageOf, pressable, text } from "./dom.js";
import type { MapSetup } from "./types.js";

let open: string | null = null;

/** Opens `project`'s card at its next draw: a closed PR's way forward has just put the map in place. */
export function askKeep(project: string) {
  open = project;
}

/** Wires Set up your agents: a press opens the shown project's card, or shuts it, and draws again. */
export function startKeep(button: HTMLElement, current: () => string | null, redraw: () => void) {
  button.addEventListener("click", () => {
    const project = current();
    if (project === null) return;
    open = open === project ? null : project;
    redraw();
  });
}

function snippet(heading: string, words: string, code: string, label: string): HTMLElement {
  const section = text("section", "", "map-keep-snippet");
  const head = text("div", "", "map-keep-head");
  head.append(text("h3", heading, "map-keep-title"), copyButton(`Copy ${label}`, `Copy ${label} to paste it yourself`, () => code));
  section.append(head, Object.assign(text("p", words, "map-keep-words"), { translate: false }), Object.assign(text("pre", code, "map-keep-code"), { translate: false }));
  return section;
}

function previews(agent: MapSetup["agent"], ci: MapSetup["ci"], personal: boolean, github: boolean) {
  const sections = [snippet("For your agents", agent.file, agent.preview, "the agent line")];
  if (ci) sections.push(snippet("For CI", ci.file, ci.preview, "the Actions workflow"));
  // CI is offered only on GitHub: elsewhere the card says nothing of it.
  else if (github) {
    const muted = text("section", "", "map-keep-snippet");
    muted.append(text("h3", "For CI", "map-keep-title"), text("p", personal ? "CI can't see a map kept out of Git" : "Track the map with Git to add the workflow", "map-keep-words"));
    sections.push(muted);
  }
  return sections;
}

/** Keep a selection in the snippets through redraws and ignore late replies after closing or switching projects. */
export function drawKeep(box: HTMLElement, button: HTMLElement, project: string | null, drawn: boolean, personal = false) {
  const shown = drawn && project !== null && open === project;
  button.hidden = !drawn;
  button.setAttribute("aria-expanded", String(shown));
  box.hidden = !shown;
  if (!shown) {
    if (box.dataset.key) box.replaceChildren();
    delete box.dataset.key;
    return;
  }
  const key = JSON.stringify([project, personal]);
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  const close = pressable(text("button", "Close", "btn quiet small"), null, () => {
    open = null;
    drawKeep(box, button, project, drawn);
    document.getElementById("map-more")?.focus();
  });
  hint(close, "Close the agent setup card");
  const head = text("div", "", "map-keep-head");
  head.append(text("h2", "Keep it current", "map-keep-heading"), close);
  const status = text("p", "Reading what to add…", "map-keep-words");
  status.setAttribute("role", "status");
  box.replaceChildren(head, status);

  const show = (found: MapSetup) => {
    if (box.firstElementChild !== head) return;
    const agent = found.agent;
    const ci = !personal && found.tracked ? found.ci : null;
    const sections = previews(agent, ci, personal, found.github);
    const files = [agent, ...(ci ? [ci] : [])];
    const present = files.filter((file) => file.present).map((file) => file.file);
    status.textContent = present.length ? `Already in place · ${present.join(", ")}` : "";
    if (files.length === present.length) return box.replaceChildren(head, status, ...sections);
    const label = agent.present ? "Add workflow" : ci && !ci.present ? "Add agent line and workflow" : "Add agent line";
    const save = pressable(text("button", label, "btn small primary"), null, async () => {
      save.disabled = true;
      status.textContent = "Saving…";
      try {
        show(await invoke("map_setup_agents", { project, agent: true, ci: ci !== null }));
        if (box.firstElementChild === head) close.focus();
      } catch (why) {
        failure("map_setup_agents")(why);
        status.textContent = `Could not finish setup. ${messageOf(why)} Reopen the card to check the files and try again.`;
        save.disabled = false;
      }
    });
    hint(save, `Write ${files.filter((file) => !file.present).map((file) => file.file).join(" and ")} in your checkout`);
    box.replaceChildren(head, save, status, ...sections);
  };
  invoke("map_setup", { project }).then(show, (why: unknown) => {
    failure("map_setup")(why);
    status.textContent = `Could not read the setup files. ${messageOf(why)} Reopen the card to try again.`;
  });
}
