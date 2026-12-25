export const modeOf = (state) => (state === "needs_you" ? "decision" : "context");
const decided = (session) => ({ session: session.id, turns: session.turns.length, mode: modeOf(session.state), released: false });
export function heldMode(hold, session) {
    if (hold === null || hold.session !== session.id || hold.turns !== session.turns.length)
        return decided(session);
    if (hold.released) {
        const next = decided(session);
        return next.mode === hold.mode ? { ...next, released: true } : next;
    }
    return hold;
}
let held = null;
export function railMode(session) {
    held = heldMode(held, session);
    return held;
}
export const shownHold = () => held;
export const shownMode = (id) => (held?.session === id ? held.mode : null);
export function releaseMode() {
    if (held)
        held = { ...held, released: true };
}
export function forgetMode() {
    held = null;
}
