import { pageStore } from "./dom.js";
const looking = () => document.visibilityState === "visible" && document.hasFocus();
export const titleFor = (unseen, base = "plotkeeper") => (unseen > 0 ? `(${unseen}) ${base}` : base);
export function showTitle(unseen) {
    document.title = titleFor(unseen);
}
export function notifyIfAway({ title, body, session }, select) {
    if (looking() || typeof Notification === "undefined" || Notification.permission !== "granted")
        return false;
    const notice = new Notification(title, { body, tag: "plotkeeper" });
    notice.onclick = () => {
        window.focus();
        if (session !== null)
            void select?.(session);
    };
    return true;
}
export async function askOnce() {
    if (typeof Notification === "undefined" || Notification.permission !== "default")
        return;
    const asked = pageStore("notifications-asked");
    if (asked.get())
        return;
    asked.set("1");
    await Notification.requestPermission();
}
