const start = String.raw `(?:[A-Za-z]:\/|(?:~|\.{1,2})?\/?)`;
const segment = String.raw `[\w.@+-]+`;
const suffix = String.raw `(?::(\d+)(?:-\d+|:(\d+))?|#L(\d+)(?:-L\d+)?)`;
const path = new RegExp(String.raw `(?<![\w:/.~-])${start}${segment}(?:\/${segment})+${suffix}?`, "g");
const drive = /^[A-Za-z]:\//;
export const absolutePath = (file) => file.startsWith("/") || drive.test(file);
const fold = (text) => text.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
export const pathKey = (path) => (drive.test(path) ? fold(path) : path);
export const samePath = (a, b) => pathKey(a) === pathKey(b);
export function pathUnder(file, root) {
    const base = `${root.replace(/\/$/, "")}/`;
    const prefix = file.slice(0, base.length);
    const inside = drive.test(base) ? fold(prefix) === fold(base) : prefix === base;
    return inside ? file.slice(base.length) : null;
}
export const shortPath = (p) => p.split("/").filter(Boolean).slice(-2).join("/");
export function shortPaths(line) {
    const shown = line.replace(path, (p) => (p.replace(drive, "").split("/").filter(Boolean).length > 2 ? shortPath(p) : p));
    return [shown, shown === line ? "" : line];
}
