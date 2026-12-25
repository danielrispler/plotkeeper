export function offsetManualView(camera, dy) {
    return camera.mode === "fitted" || camera.mode === "following" ? camera : { ...camera, y: camera.y + dy };
}
const zoomLimits = { min: 0.4, max: 2 };
export function zoomAt(camera, factor, px, py) {
    const floor = Math.min(zoomLimits.min, camera.scale);
    const scale = Math.min(zoomLimits.max, Math.max(floor, camera.scale * factor));
    const r = scale / camera.scale;
    return { scale, x: px - (px - camera.x) * r, y: py - (py - camera.y) * r };
}
export const panTo = (start, from, at) => ({ scale: start.scale, x: start.x + at.x - from.x, y: start.y + at.y - from.y });
export function fitCamera(box, area, gutter) {
    const room = { w: Math.max(1, area.w - 2 * gutter), h: Math.max(1, area.h - 2 * gutter) };
    const scale = Math.min(room.w / Math.max(1, box.x1 - box.x0), room.h / Math.max(1, box.y1 - box.y0), 1.25);
    return { scale, x: area.w / 2 - ((box.x0 + box.x1) / 2) * scale, y: area.h / 2 - ((box.y0 + box.y1) / 2) * scale };
}
export function firstCamera(box, area, gutter) {
    const fitted = fitCamera(box, area, gutter);
    return fitted.scale >= 0.5 ? fitted : { scale: 0.5, x: gutter - box.x0 * 0.5, y: gutter - box.y0 * 0.5 };
}
export function zoomBand(scale, zoneOpen) {
    if (scale >= 12 / 12.5)
        return "detail";
    if (scale >= 12 / 14)
        return "captions";
    if (scale >= 0.65)
        return "overview-near";
    if (scale >= 0.5)
        return "overview-middle";
    return scale >= (zoneOpen ? 0.4 : 0.33) ? "overview-far" : "overview-far-line";
}
export function revealPan(camera, left, right, band, wanted) {
    const [lo, hi] = [left * camera.scale + camera.x, right * camera.scale + camera.x];
    const gutter = Math.min(wanted, (band.right - band.left - (hi - lo)) / 2);
    if (gutter < 0)
        return camera;
    if (hi + gutter > band.right)
        return { ...camera, x: camera.x + band.right - (hi + gutter) };
    if (lo - gutter < band.left)
        return { ...camera, x: camera.x + band.left - (lo - gutter) };
    return camera;
}
export function cameraRig(start) {
    let user = start;
    let borrowed = null;
    return {
        shown: () => borrowed ?? user,
        user: () => user,
        lent: () => borrowed !== null,
        move: (to, mode = "yours") => {
            if (borrowed)
                return false;
            user = { ...to, mode };
            return true;
        },
        resize: (before, after, fit) => {
            const windowChanged = before.windowWidth !== after.windowWidth || before.windowHeight !== after.windowHeight;
            if (windowChanged && (user.mode === "following" || user.mode === "fitted")) {
                user = { ...fit(), mode: user.mode };
                return;
            }
            const dx = windowChanged ? (after.w - before.w) / 2 : before.x - after.x;
            const dy = windowChanged ? (after.h - before.h) / 2 : before.y - after.y;
            if (dx || dy)
                user = { ...user, x: user.x + dx, y: user.y + dy };
        },
        setUser: (saved) => { user = saved; },
        lend: (to) => {
            borrowed = to;
        },
        giveBack: () => {
            borrowed = null;
            return user;
        },
    };
}
