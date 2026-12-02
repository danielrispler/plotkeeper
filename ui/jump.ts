// Jump (spec #873, ticket #880): from the selected session to its terminal. The header's "Open in <app>" and the
// `studio::JumpToTerminal` key ask the server's switchboard (`server/src/switchboard.rs`), which in Herdr shows the session's agent
// and brings Herdr to the front, and elsewhere brings the terminal's app to the front. Only on macOS, and only for an app the core
// knows by name.

import { failure, invoke } from "./dom.js";
import { type Platform, platform } from "./settings.js";
import { studio } from "./state.js";
import type { Session, Terminal } from "./types.js";

/** A session that runs directly in a Herdr.app terminal: the only one Send can type into. */
export const inHerdr = (session: Pick<Session, "terminal">) => Boolean(session.terminal?.herdr);

/** The jump's label for a session in `terminal`, such as "Open in Herdr"; none for an app the core doesn't know, or off macOS. */
export const jumpLabel = (terminal: Terminal | null | undefined, on: Platform = platform): string | null =>
  on === "mac" && terminal?.app ? `Open in ${terminal.app}` : null;

/** Why a session has no jump, in one line, as the switchboard words it: off macOS, or an app it doesn't know. */
export const jumpReason = (on: Platform = platform): string => (on === "mac" ? "plotkeeper doesn't know this session's terminal" : "Jump works on macOS only");

/** Asks the switchboard to bring session `session`'s terminal to the front; a refusal's reason shows in the notice line, or goes to `failed`. */
export const jump = (session: string, failed: (e: unknown) => void = failure("jump", "error")) => void invoke("jump", { session }).catch(failed);

/** `studio::JumpToTerminal`: the selected session's jump, and nothing where its header has none. */
export function jumpToTerminal() {
  const session = studio.selection?.session;
  if (session && jumpLabel(session.terminal)) jump(session.id);
}
