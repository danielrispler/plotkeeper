// The browser `npm run snap:all` renders in: `chrome-headless-shell`, Chrome's own headless build, at one exact version, so every clone
// and CI draw with the same one. The first call downloads it (about 100 MB) into plotkeeper's per-user cache folder, which every worktree
// shares; later calls only give its path. `CHROME=<path>` skips all of this and names another browser. `removeProfile` deletes the folder a
// browser ran in, for the demo's tools too.
import { existsSync, mkdirSync, mkdtempSync, renameSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const browser = /** @type {any} */ ("chrome-headless-shell");
export const shellVersion = "159.0.8154.113";

// `browsers/` in plotkeeper's per-user cache folder, beside the check slots: the rule scripts/check/cache.mjs follows, and `%LOCALAPPDATA%` on Windows.
const cacheFolder = () => {
  if (process.platform === "darwin") return join(homedir(), "Library/Caches/plotkeeper/browsers");
  if (process.platform === "win32") return join(process.env.LOCALAPPDATA ?? join(homedir(), "AppData/Local"), "plotkeeper/browsers");
  const xdg = process.env.XDG_CACHE_HOME;
  return join(xdg?.startsWith("/") ? xdg : join(homedir(), ".cache"), "plotkeeper/browsers");
};

/**
 * What downloads the browser: its URL, where its program is in a folder it was installed into, and the install itself, which calls `onSize`
 * with the download's size in bytes once it is known. The tests pass a stand-in.
 * @typedef {{ url: string, program: (folder: string) => string, install: (folder: string, onSize: (bytes: number) => void) => Promise<unknown> }} Installer
 */
/** @returns {Promise<Installer>} */
const puppeteer = async () => {
  const { computeExecutablePath, detectBrowserPlatform, getDownloadUrl, install } = await import("@puppeteer/browsers");
  const platform = detectBrowserPlatform();
  if (!platform) throw new Error(`snap: there is no ${browser} for ${process.platform} on ${process.arch}: set CHROME to a Chrome of your own`);
  const which = { browser, buildId: shellVersion, platform };
  return {
    url: String(getDownloadUrl(browser, platform, shellVersion)),
    program: (cacheDir) => computeExecutablePath({ ...which, cacheDir }),
    install: (cacheDir, onSize) => install({ ...which, cacheDir, downloadProgressCallback: (_, total) => onSize(total) }),
  };
};

/**
 * The browser's program, downloaded first when this user has none at this version. Each download goes to a folder of its own and is renamed
 * into place once complete, so the final folder is there only whole, however many worktrees ask at once and wherever one is cut off.
 * @param {{ chrome?: string, cache?: string, installer?: () => Promise<Installer>, say?: (line: string) => void }} [options]
 */
export async function browserPath({ chrome = process.env.CHROME, cache = cacheFolder(), installer = puppeteer, say = console.error } = {}) {
  if (chrome) return chrome;
  const { url, program, install } = await installer();
  const folder = join(cache, `${browser}-${shellVersion}`);
  if (!existsSync(folder)) {
    mkdirSync(cache, { recursive: true });
    const part = mkdtempSync(`${folder}.part-`);
    const clear = () => rmSync(part, { recursive: true, force: true });
    // A run stopped halfway, as with Ctrl+C, skips the `catch`.
    process.once("exit", clear);
    let said = false;
    try {
      await install(part, (bytes) => {
        if (!said) say(`snap: downloading ${browser} ${shellVersion}, ${Math.round(bytes / 1e6)} MB, once, into ${cache}`);
        said = true;
      });
      renameSync(part, folder);
    } catch (why) {
      clear();
      // Another caller's download can have got there first: its folder is whole, so it is the one to use.
      if (!existsSync(folder)) throw new Error(`snap: could not download ${url}: ${String(why?.message ?? why).replace(/\s*\n\s*/g, " ")}`, { cause: why });
    } finally {
      process.off("exit", clear);
    }
  }
  if (!existsSync(program(folder))) throw new Error(`snap: ${folder} holds no browser: delete it and run this again`);
  return program(folder);
}

/**
 * Deletes a browser's profile folder, or a folder that holds one, and throws when it is still there after `tries`, about 9 s. A helper that
 * outlives the browser can write one more file into it meanwhile, and `rmSync`'s own `maxRetries` never looks again at what is in the
 * folder (#1667). It waits without a promise, since an exit handler can't wait for one.
 * @param {string} profile
 */
export function removeProfile(profile, tries = 10) {
  for (let tried = 1; ; tried++) {
    try {
      return rmSync(profile, { recursive: true, force: true });
    } catch (why) {
      if (tried >= tries) throw why;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, tried * 200);
    }
  }
}
