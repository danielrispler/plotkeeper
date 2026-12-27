// "Delete permanently" (spec #1521, #1542): the dialog that says what stays before a session is erased for good, the call, and the notice of the
// deletions that are not finished, with Retry and Forget. History (`history.ts`) gives the row it was pressed on.

import { availability, failure, invoke, isUnavailable, keyed, logLine, messageOf, patch, pressable, sayAction, text } from "./dom.js";
import { element } from "./elements.js";
import { dropNotice, showNotice } from "./notice.js";
import { messageToast } from "./toast-stack.js";
import type { EraseFacts, UnfinishedDeletion } from "./types.js";

/** How the reason of an `erase_session` starts when the session is gone all the same (`server/src/erase.rs`); any other means it is still there. */
const DELETED_BUT = "The session is deleted, but";

/**
 * The row "Delete permanently" was pressed on: whether its session has still ended, as only such a one can be deleted, and `take`, which takes
 * the row away and returns what to call once the server has answered, with whether the session is gone.
 */
export type Deleting = { id: string; name: () => string; ended: () => boolean; take: () => (gone: boolean) => void };

// The dialog that is open, and how many times it was opened: the facts of an earlier opening are dropped.
let asked: { row: Deleting; name: string } | null = null;
let opening = 0;

/** What the dialog's Delete says it does. */
export const YES = "Delete this session for good; this cannot be undone";

const dialog = () => element("delete-dialog") as HTMLDialogElement;

const startedAgain = (name: string) => showNotice(`${name} has started again, so it can’t be deleted`);

/** Closes the dialog when its session is no longer ended: it has started again. */
export function recheckDelete() {
  if (!asked || !dialog().open || asked.row.ended()) return;
  const { name } = asked;
  asked = null;
  dialog().close();
  startedAgain(name);
}

// The lines that only some sessions have.
const also = ({ retired_cards, unreadable }: EraseFacts) => [
  ...(retired_cards ? ["This session’s retired cards, in cards-v2.json and cards-v1.json"] : []),
  ...(unreadable.length ? [`Files plotkeeper can’t read that name it: ${unreadable.join(", ")}`] : []),
];

/** Asks whether to delete the session of `row` for good. Delete stays unavailable until the dialog says all that stays. */
export async function askDelete(row: Deleting) {
  const mine = ++opening;
  const name = row.name();
  const yes = element("delete-dialog-delete") as HTMLButtonElement;
  const checking = element("delete-checking");
  const lines = element("delete-also");
  element("delete-name").textContent = name;
  lines.replaceChildren();
  checking.textContent = "Checking what else stays…";
  availability(yes, YES, "plotkeeper is still checking what else stays");
  element("delete-form").onsubmit = (event) => {
    // Cancel closes it by itself.
    if ((event.submitter as HTMLButtonElement | null)?.value !== "delete") return;
    event.preventDefault();
    if (!dialog().open || isUnavailable(yes)) return;
    asked = null;
    // Closed before the row goes, so the keyboard is back on the row's button, which then hands it on.
    dialog().close();
    if (row.ended()) void erase(row, name);
    else startedAgain(name);
  };
  asked = { row, name };
  dialog().showModal();
  try {
    const facts = await invoke("erase_facts", { id: row.id });
    if (mine !== opening) return;
    lines.replaceChildren(...also(facts).map((words) => text("li", words)));
    checking.textContent = "";
    availability(yes, YES);
  } catch (e) {
    if (mine !== opening) return;
    failure("erase_facts")(e);
    checking.textContent = `plotkeeper could not check what else stays: ${messageOf(e)}. Close this and try again.`;
    availability(yes, YES, "plotkeeper could not check what else stays");
  }
}

// The sessions whose `erase_session` has not answered, with what the page says of each once it is slow: the server lists one as unfinished
// while git deletes its refs.
const running = new Map<string, string>();
/** How long an `erase_session` runs before the page says so: git and a large saved state take seconds, and the row is gone. */
const SLOW_MS = 1000;

async function erase(row: Deleting, name: string) {
  const done = row.take();
  const words = `Deleting ${name}…`;
  running.set(row.id, words);
  const slow = setTimeout(() => showNotice(words), SLOW_MS);
  const answered = () => {
    clearTimeout(slow);
    running.delete(row.id);
    // Another session of that name may still be on its way.
    if (![...running.values()].includes(words)) dropNotice(words);
  };
  try {
    await invoke("erase_session", { id: row.id });
    answered();
    done(true);
    sayAction(`${name} is deleted`);
  } catch (e) {
    answered();
    const reason = messageOf(e);
    const gone = reason.startsWith(DELETED_BUT);
    done(gone);
    logLine("warn", `erase_session: ${reason}`);
    showNotice(gone ? `${name}: ${reason}` : `${name} was not deleted: ${reason}`);
  }
  drawNotice();
  readDeletions();
}

// The notice. Two deletions can have one id, so each is known by its id and time.
const keyOf = ({ id, at }: Pick<UnfinishedDeletion, "id" | "at">) => `${id} ${at}`;
let unfinished: UnfinishedDeletion[] = [];
let latest = 0;
// What runs for a deletion, and why the last try of it failed.
const busy = new Map<string, "retry_deletion" | "forget_deletion">();
const failed = new Map<string, string>();
// The deletions the notice holds, and those it held when it was dismissed: it stays closed while they are the same.
let held = "";
let dismissed = "";

/** Reads the deletions that are not finished, and draws the notice. */
export function readDeletions() {
  const mine = ++latest;
  invoke("unfinished_deletions")
    .then((list) => {
      if (mine !== latest) return;
      unfinished = list;
      drawNotice();
    })
    .catch(failure("unfinished_deletions"));
}

async function act(command: "retry_deletion" | "forget_deletion", { id, at }: UnfinishedDeletion) {
  const key = keyOf({ id, at });
  if (busy.has(key)) return;
  busy.set(key, command);
  failed.delete(key);
  drawNotice();
  try {
    await invoke(command, { id, at });
    sayAction(command === "retry_deletion" ? "The deletion is finished" : "The deletion is forgotten");
  } catch (e) {
    failure(command)(e);
    failed.set(key, messageOf(e));
  }
  busy.delete(key);
  drawNotice();
  readDeletions();
}

// One of a deletion's buttons. `patch` keeps the first one, so its listener holds only what its key says.
function button(command: "retry_deletion" | "forget_deletion", deletion: UnfinishedDeletion, when: string): HTMLElement {
  const [verb, doing, about] =
    command === "retry_deletion"
      ? ["Retry", "Retrying…", "Try to erase the rest now"]
      : ["Forget", "Forgetting…", "Stop trying: those refs stay in the repository"];
  const running = busy.get(keyOf(deletion));
  const node = pressable(text("button", running === command ? doing : verb, "btn small"), null, () => void act(command, deletion));
  keyed(node, `${keyOf(deletion)} ${verb.toLowerCase()}`);
  node.setAttribute("aria-label", `${running === command ? doing : verb} (session deleted ${when})`);
  availability(node, about, running ? "plotkeeper is at work on this deletion" : null);
  return node;
}

// A line a screen reader says as it comes.
function alert(line: HTMLElement) {
  line.setAttribute("role", "alert");
  return line;
}

function entry(deletion: UnfinishedDeletion): HTMLElement {
  const key = keyOf(deletion);
  const when = new Date(deletion.at).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const node = keyed(text("div", "", "deletion"), `deletion ${key}`);
  const left = text("ul", "");
  left.append(...deletion.left.map((words) => text("li", words)));
  // Keyed, so a line that comes above them leaves them, and the keyboard on one, where they are.
  const buttons = keyed(text("div", "", "deletion-buttons"), "buttons");
  buttons.append(button("retry_deletion", deletion, when), ...(deletion.can_forget ? [button("forget_deletion", deletion, when)] : []));
  const why = failed.get(key);
  node.append(
    text("p", `Session deleted ${when}. Still there:`),
    left,
    ...(deletion.can_forget ? [text("p", "Forget: plotkeeper stops trying, and those refs stay in the repository.")] : []),
    ...(why ? [alert(keyed(text("p", why, "deletion-failed"), "failed"))] : []),
    buttons,
  );
  return node;
}

function drawNotice() {
  const toast = globalThis.document?.getElementById?.("deletion-toast");
  if (!toast) return;
  const listed = unfinished.filter(({ id }) => !running.has(id));
  held = listed.map(keyOf).join("\n");
  const count = listed.length;
  const words = held === dismissed || !count ? "" : count === 1 ? "A deletion is not finished" : `${count} deletions are not finished`;
  const focused = toast.contains(document.activeElement);
  messageToast("deletion-toast", words, {
    dismiss: () => {
      dismissed = held;
    },
    content: (body) => {
      let list = body.querySelector<HTMLElement>(".deletions");
      if (!list) {
        list = text("div", "", "deletions");
        body.append(list);
      }
      // With nothing to say the toast closes as it is, which hands the keyboard on.
      if (!words) return;
      patch(list, listed.map(entry));
    },
  });
  if (!count) toast.querySelector<HTMLElement>(".deletions")?.replaceChildren();
  // An entry that went took the keyboard with it.
  else if (words && focused && !toast.contains(document.activeElement)) toast.querySelector<HTMLElement>(".deletions button")?.focus();
}
