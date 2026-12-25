export const realClock = { set: (run, ms) => window.setTimeout(run, ms), clear: (timer) => window.clearTimeout(timer) };
const openAfter = 300;
const closeAfter = 400;
export function hover(clock, change) {
    const inside = new Set();
    let down = false;
    let open = false;
    let pinned = false;
    let timer = null;
    const cancel = () => {
        if (timer !== null)
            clock.clear(timer);
        timer = null;
    };
    const set = (value) => {
        cancel();
        if (value !== open) {
            open = value;
            change(open);
        }
        if (!open)
            pinned = false;
    };
    const settle = () => {
        cancel();
        if (!open && inside.size && !down)
            timer = clock.set(() => set(true), openAfter);
        else if (open && !pinned && !inside.size)
            timer = clock.set(() => set(false), closeAfter);
    };
    return {
        enter(zone) {
            inside.add(zone);
            settle();
        },
        leave(zone) {
            inside.delete(zone);
            settle();
        },
        pressed(value) {
            down = value;
            settle();
        },
        click() {
            if (open && pinned)
                return set(false);
            pinned = true;
            set(true);
        },
        toggle() {
            if (open)
                return set(false);
            pinned = true;
            set(true);
        },
        dismiss() {
            set(false);
        },
        get open() {
            return open;
        },
        get pinned() {
            return pinned;
        },
    };
}
