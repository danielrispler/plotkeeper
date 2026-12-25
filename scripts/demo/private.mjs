// Which strings a recording may not hold when it is published (spec danielrispler/plotkeeper#1608, "The build"). One rule for the recorder,
// which names them, and the build, which refuses them.
import { hostname, userInfo } from "node:os";

// A person's folder: what follows `Users` or `home`, up to the next separator. `src/home/` in a repository is none.
const homes = /[\\/]Users[\\/]+([^\\/\s"'`<>|:,;)]+)|(?<![a-z0-9_.])\/home\/[^\\/\s"'`<>|:,;)]+/g;
// `logo@2x.png` and `git@github.com` are none.
const emails = /(?<![\w.+-])(?!git@)[\w.+-]+@(?!\dx\.)(?:[a-z0-9-]+\.)+[a-z]{2,}/gi;
// Only how a key starts, so naming one doesn't print it.
const keys = /(?<![A-Za-z0-9])(?:sk-(?:ant|proj|svcacct|admin|or)-|sk-(?=[A-Za-z0-9]{20})|[rs]k_live_|gh[oprsu]_|github_pat_|glpat-|npm_(?=[A-Za-z0-9]{20})|hf_(?=[A-Za-z0-9]{20})|xox[a-z]-|xapp-|ya29\.|A(?:KIA|SIA)(?=[A-Z0-9]{16})|AIza(?=[\w-]{20})|eyJ(?=[\w-]{10,}\.eyJ)|-----BEGIN [A-Z ]*PRIVATE KEY)/g;

// This machine's user and host name, looked for as whole words. None in CI, whose machine isn't the one that recorded.
function machineNames() {
  if (process.env.CI) return [];
  return [userInfo().username, hostname().split(".")[0]].filter(Boolean);
}

const wordsOf = (names) => names.map((name) => new RegExp(`(?<![\\p{L}\\p{N}])${name.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&")}(?![\\p{L}\\p{N}])`, "giu"));

// `text` as whoever unpacks it reads it: JSON inside a string has its line breaks as `\n`, whose letter would hide where the next word starts,
// and can have its `/` as `\/`; an address has its `/`, `@` and line breaks as percent signs; and a terminal's colour ends on a letter.
const unpacked = (text) => text
  .replace(/\\+(?:u([\da-fA-F]{4})|([bfnrt])|(?=\/))/g, (_, code, gap) => (code ? String.fromCharCode(Number.parseInt(code, 16)) : gap ? " " : ""))
  .replace(/%([0-7][\da-fA-F])/g, (_, code) => String.fromCharCode(Number.parseInt(code, 16)))
  // biome-ignore lint/suspicious/noControlCharactersInRegex: a colour starts with one.
  .replace(/\u001b\[[\d;]*m/g, " ");

// `text`, and what comes out of it each time it is unpacked: it can be packed more than once.
function* readings(text) {
  for (let [now, next] = [text, unpacked(text)]; ; [now, next] = [next, unpacked(next)]) {
    yield now;
    if (next === now) return;
  }
}

function* privateIn(text, words) {
  for (const [home, user] of text.matchAll(homes)) if (user?.replace(/\.+$/, "") !== "Shared") yield ["a home folder", home];
  for (const [email] of text.matchAll(emails)) yield ["an email", email];
  for (const word of words) for (const [name] of text.matchAll(word)) yield ["this machine's user or host name", name];
  for (const [token] of text.matchAll(/token=/gi)) yield ["a token", token];
  for (const [key] of text.matchAll(keys)) yield ["a key", key];
}

/** Every private string in `value`, a parsed JSON value, with its place in it: `names` are the words that name this machine. */
export function privateStrings(value, names = machineNames()) {
  const words = wordsOf(names);
  const all = [];
  const look = (text, place) => {
    const found = [];
    for (const [i, reading] of [...readings(text)].entries()) for (const each of privateIn(reading, words)) if (i === 0 || !found.some(([, string]) => string === each[1])) found.push(each);
    for (const [what, string] of found) all.push({ place, what, text: string });
  };
  const walk = (each, place) => {
    if (typeof each === "string") return look(each, place);
    if (Array.isArray(each)) return each.forEach((item, i) => walk(item, `${place}[${i}]`));
    if (each === null || typeof each !== "object") return;
    for (const [name, item] of Object.entries(each)) {
      look(name, `${place} (a name in it)`);
      walk(item, `${place}.${name}`);
    }
  };
  walk(value, "");
  return all;
}
