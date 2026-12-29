//! `plotkeeper install` and `plotkeeper uninstall` (#357; spec #320, "Install and distribution").
//!
//! Install copies the hook binaries into the data folder's `bin/`, renders each harness's plugin with that path into
//! the data folder, and wires the harnesses it finds on the PATH at user level, each through its own CLI where it has
//! one: Claude Code with `claude plugin`, agy with `agy plugin`, Copilot with `copilot plugin` (#361). Codex has none for its hooks, so install adds its
//! entries to `~/.codex/hooks.json` itself (#359). It also removes the archived app's setup, so no event is recorded twice:
//! the `CLAUDE_CODE_PLUGIN_DIRS` entries in `~/.zshrc` that name a data folder's `checkout/plugin`, and agy's plugin
//! `studio`. What it changes it backs up first (of `~/.zshrc`, only the lines it removes), and `uninstall` puts it
//! back.
//!
//! plotkeeper never opens Claude Code's settings files (AGENTS.md, Hard rules; spec #320, "Install obeys the
//! credentials rule"): `claude plugin` writes them. `~/.codex/hooks.json` holds no credentials: Codex's hook docs
//! (https://learn.chatgpt.com/docs/hooks, read 2026-11-23) give it a `description` and a `hooks` object of handlers
//! (`type`, `command`, `timeout`, `async`, `statusMessage`, an MCP tool's `server`, `tool` and `input`), and no field
//! for a key, a token or an environment; Codex keeps its login elsewhere. `~/.codex/config.toml`, which can hold a
//! provider's token, is never opened.
//!
//! Cursor's plugins have no install command its docs give, so install adds its entries to the user-level
//! `~/.cursor/hooks.json` (#362), never a project's `.cursor/hooks.json`. That file holds no credentials: Cursor's hook
//! docs (https://cursor.com/docs/hooks, read 2026-11-23) give it a `version` and a `hooks` object of entries
//! (`command`, `type`, `prompt`, `timeout`, `loop_limit`, `failClosed`, `matcher`), and no field for a key or a token.
//! No other file in `~/.cursor` is opened.
//!
//! Copilot's plugin goes in with `copilot plugin install` of the folder install renders, and out with `copilot plugin
//! uninstall`; no file under `~/.copilot`, where Copilot keeps its settings and may keep its login, is opened (#361).
//!
//! Qwen Code's hooks would otherwise go in `~/.qwen/settings.json`, which can hold API keys (its `env` block and
//! `security.auth.apiKey`), so plotkeeper never opens it (#379). Its hooks go in an extension instead: a native
//! extension's `qwen-extension.json` may carry a `hooks` object, which Qwen Code loads for every active extension
//! (QwenLM/qwen-code at c134a03e5, `packages/core/src/extension/extensionManager.ts` `loadExtension`, and
//! `packages/core/src/hooks/hookRegistry.ts`, "Extension hooks are always loaded"). Install renders `plugin-qwen/` and
//! runs `qwen extensions install <folder> --consent`, which copies it into Qwen Code's own extension folder; uninstall
//! runs `qwen extensions uninstall plotkeeper`. No file under `~/.qwen` is opened.
//!
//! OpenCode 2 has no command for a local plugin file and loads every `.js` file in `~/.config/opencode/plugins/`
//! (https://opencode.ai/docs/plugins, read at anomalyco/opencode v2.4.2), so install writes plotkeeper's plugin there
//! itself, as `plotkeeper.js`, and uninstall removes it with the folders install made for it (#370). No other file of
//! OpenCode's is opened: `opencode.json(c)` and its login can hold keys.
// shortcut: OpenCode's config folder can move (`XDG_CONFIG_HOME`); install writes the default one only.
//!
//! Cline keeps its API keys in its config folder (`~/.cline` by default), so no file there is opened (#371). Its plugin
//! goes in with `cline plugin install <folder>` of the folder install renders, which copies it into
//! `~/.cline/plugins/_installed/`, and out with `cline plugin uninstall plotkeeper`. Install takes an earlier install
//! out first: Cline CLI 3.0.76 refuses to install over one.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use studio_workbench::{
    agy_plugin,
    clock::now_ms,
    run::{RunError, run_until},
};

use crate::hook_copies::{self, Refresh};

/// Whether the archived macOS app's `~/.zshrc` setup can exist here, so install and uninstall touch that file.
const OLD_APP_SETUP: bool = cfg!(target_os = "macos");
/// The plugin's and its marketplace's name for Claude Code.
const NAME: &str = "plotkeeper";
/// The plugin id `claude plugin` knows it by.
const CLAUDE_ID: &str = "plotkeeper@plotkeeper";
const PLACEHOLDER: &str = "__PLOTKEEPER_BIN__";
const PLUGIN_JSON: &str = include_str!("../../plugin/.claude-plugin/plugin.json");
const HOOKS_JSON: &str = include_str!("../../plugin/hooks/hooks.json");
/// plotkeeper's entries for Codex's hook file, one recording group per event.
const CODEX_HOOKS_JSON: &str = include_str!("../../plugin-codex/hooks.json");
/// plotkeeper's plugin for Copilot (#361): its manifest and its hooks, one camelCase event an entry.
const COPILOT_PLUGIN_JSON: &str = include_str!("../../plugin-copilot/plugin.json");
const COPILOT_HOOKS_JSON: &str = include_str!("../../plugin-copilot/hooks.json");
/// plotkeeper's entries for Cursor's user-level hook file, one per event (#362).
const CURSOR_HOOKS_JSON: &str = include_str!("../../plugin-cursor/hooks.json");
/// plotkeeper's extension for Qwen Code (#379): its manifest, which holds its hooks.
const QWEN_EXTENSION_JSON: &str = include_str!("../../plugin-qwen/qwen-extension.json");
/// plotkeeper's plugin for OpenCode (#370), one file.
const OPENCODE_PLUGIN_JS: &str = include_str!("../../plugin-opencode/plotkeeper.js");
/// plotkeeper's plugin for Cline (#371): its package, which names its entry, and the entry.
const CLINE_PACKAGE_JSON: &str = include_str!("../../plugin-cline/package.json");
const CLINE_PLUGIN_JS: &str = include_str!("../../plugin-cline/plotkeeper.js");
/// The archived app's plugin for agy, by its folder's name.
const OLD_AGY_PLUGIN: &str = "studio";

/// What install did, kept in the data folder so uninstall undoes that and nothing else.
#[derive(Default, Serialize, Deserialize)]
struct State {
    /// The marketplace was added with `claude plugin`.
    claude: bool,
    /// An uninstall that failed partway took the Claude Code plugin out but not its marketplace.
    #[serde(default)]
    claude_plugin_gone: bool,
    /// plotkeeper's agy plugin was installed with `agy plugin`.
    agy: bool,
    /// A record from before #376's review: `~/.zshrc` was rewritten to this text, and its old bytes are in
    /// `backups/zshrc`. Install no longer writes it; uninstall still undoes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zshrc: Option<String>,
    /// The lines install took out of `~/.zshrc`, and where.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zshrc_edits: Option<ZshrcRecord>,
    /// agy plugins whose folders were backed up under `backups/agy/<name>` before install replaced or removed them.
    agy_backups: Vec<String>,
    /// What install did to `~/.codex/hooks.json`.
    codex: Option<HookFileRecord>,
    /// What install did to `~/.cursor/hooks.json` (#362), recorded as Codex's file is.
    cursor: Option<HookFileRecord>,
    /// plotkeeper's Copilot plugin was installed with `copilot plugin` (#361).
    #[serde(default)]
    copilot: bool,
    /// plotkeeper's Qwen Code extension was installed with `qwen extensions` (#379).
    #[serde(default)]
    qwen: bool,
    /// plotkeeper's OpenCode plugin file was written (#370), and the folders made for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opencode: Option<OpencodeRecord>,
    /// plotkeeper's Cline plugin was installed with `cline plugin` (#371).
    #[serde(default)]
    cline: bool,
    /// Each harness the user answered for, by its id (`claude`, `agy`, `codex`, `cursor`, `copilot`, `qwen`,
    /// `opencode`, `cline`); a harness with none has not been asked (#434).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    harnesses: BTreeMap<String, HarnessRecord>,
    /// Written by a build that keeps answers (#434), on every save, and kept through uninstall, so a harness with no
    /// answer here is unasked even when an uninstall that failed partway left its old-style flag set. Without it, the
    /// record is from before answers, and reading it gives each flagged harness a wired answer (`State::with_answers`).
    #[serde(default)]
    answers_kept: bool,
}

/// What install did for OpenCode: the folders it made for its plugin file, outermost first, which uninstall removes
/// when they are empty, and whether a `plotkeeper.js` not plotkeeper's was there, backed up as
/// `opencode-plotkeeper.js`.
#[derive(Default, Serialize, Deserialize)]
struct OpencodeRecord {
    made: Vec<PathBuf>,
    #[serde(default)]
    backed_up: bool,
}

/// Install's record of one harness.
#[derive(Clone, Serialize, Deserialize)]
struct HarnessRecord {
    answer: Answer,
    /// For a wired harness, the fingerprint of what install rendered for it (#438), which a start compares with what
    /// it would render now. A wired record with none, from a build before #438 or rewritten by one, or of a renewal of
    /// the same hooks that did not finish ([`wire_and_record`]), is rewired by the next start, which then stores it. An
    /// older build ignores the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fingerprint: Option<String>,
    /// For a wired harness, since when it is connected, in Unix ms (#1549): when it went from not connected to
    /// connected, and for Codex also when its hooks last changed, as it skips them until they are trusted again. A record
    /// from before has none; an older build ignores the field and drops it on its next save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    connected_at: Option<u64>,
}

/// A fingerprint of `files`, (name, text) pairs: their 64-bit FNV-1a hash in hex, which, unlike std's hasher, stays the
/// same across builds.
fn fingerprint(files: &[(String, String)]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, text) in files {
        for byte in name.bytes().chain([0]).chain(text.bytes()).chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

impl State {
    /// A record from before answers were kept (no `answers_kept`) gets an answer, wired with no fingerprint, for each
    /// harness its flags say install wired, so the first save keeps them and the next start rewires each once. A later
    /// record is taken as it is: a harness with no answer there is unasked, whatever an uninstall that failed partway
    /// left flagged.
    fn with_answers(mut self) -> State {
        if !self.answers_kept {
            for harness in HARNESSES {
                if harness.flagged(&self) {
                    self.harnesses
                        .entry(harness.id().to_owned())
                        .or_insert(HarnessRecord {
                            answer: Answer::Wired,
                            fingerprint: None,
                            connected_at: None,
                        });
                }
            }
        }
        self
    }
}

impl HarnessRecord {
    const DECLINED: HarnessRecord = HarnessRecord {
        answer: Answer::Declined,
        fingerprint: None,
        connected_at: None,
    };

    /// The record of `harness` just wired with the hooks of `fingerprint`, carrying over from the `earlier` one since when
    /// it is connected.
    fn wired(
        harness: Harness,
        fingerprint: String,
        earlier: Option<&HarnessRecord>,
    ) -> HarnessRecord {
        // One with a time and no fingerprint is of a renewal of the same hooks that did not finish.
        let same = |e: &HarnessRecord| match &e.fingerprint {
            Some(before) => *before == fingerprint,
            None => e.connected_at.is_some(),
        };
        let connected_at = match earlier {
            Some(e) if e.answer == Answer::Wired && (harness != Harness::Codex || same(e)) => {
                e.connected_at
            }
            _ => Some(now_ms()),
        };
        HarnessRecord {
            answer: Answer::Wired,
            fingerprint: Some(fingerprint),
            connected_at,
        }
    }
}

/// The user's answer for a harness: picking or naming it to `plotkeeper install`, or picking it at a start, records it
/// wired; leaving it out, or `plotkeeper uninstall` with its name, declined.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Answer {
    Wired,
    Declined,
}

/// The folders install writes in the data folder: the plugins it renders, and its own record with the backups.
fn plugins_dir(home: &Path) -> PathBuf {
    studio_hook::data_dir(home).join("plugins")
}

fn record_dir(home: &Path) -> PathBuf {
    record_folder(&studio_hook::data_dir(home))
}

/// The folder of install's own record in the data folder `data`.
pub fn record_folder(data: &Path) -> PathBuf {
    data.join("install")
}

fn load(home: &Path) -> Result<Option<State>, String> {
    load_from(&record_dir(home))
}

/// Install's record kept in `dir`; none when there is none.
fn load_from(dir: &Path) -> Result<Option<State>, String> {
    let path = dir.join("state.json");
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map(|state: State| Some(state.with_answers()))
            .map_err(|e| format!("could not read {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    }
}

fn save(home: &Path, state: &State) -> Result<(), String> {
    let dir = record_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let mut value = serde_json::to_value(state).map_err(|e| e.to_string())?;
    value["answers_kept"] = Value::Bool(true);
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    write_whole(&dir.join("state.json"), text)
        .map_err(|e| format!("could not record the install: {e}"))
}

/// Waits for any other plotkeeper that changes the record of `home`, which it says to `out`, and keeps the next one
/// waiting while the value lives: from reading the record to the last save, so that two at once both stay recorded. Never
/// while a question waits, and never twice in one process, which would wait for itself.
fn hold_record(home: &Path, out: &mut dyn Write) -> Option<fs::File> {
    try_hold_record(home).unwrap_or_else(|taken| {
        say_line(
            out,
            "Waiting for another plotkeeper to finish connecting or disconnecting agents…",
        );
        // A disk that cannot lock goes without.
        taken.lock().ok();
        Some(taken)
    })
}

/// [`hold_record`] with no wait: an error, the file to lock, while another holds it. None on a disk that cannot lock.
fn try_hold_record(home: &Path) -> Result<Option<fs::File>, fs::File> {
    // Outside the data folder, which a full uninstall removes.
    #[cfg(unix)]
    let file = fs::File::open(home);
    // Windows locks no folder.
    #[cfg(windows)]
    let file = {
        let id = fingerprint(&[(home.display().to_string(), String::new())]);
        fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(std::env::temp_dir().join(format!("plotkeeper-install-{id}.lock")))
    };
    let Ok(file) = file else {
        return Ok(None);
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Err(file),
        Err(fs::TryLockError::Error(_)) => Ok(None),
    }
}

/// Writes `text` as the whole of `file`, or leaves `file` as it was: the text goes to a temp file in the same folder,
/// which is then renamed over it, so a crash mid-write never leaves half a `~/.zshrc`. A symlink is resolved first,
/// so the file it points at is replaced and the link stays a link. The file keeps its permissions.
fn write_whole(file: &Path, text: impl AsRef<[u8]>) -> std::io::Result<()> {
    let target = match fs::canonicalize(file) {
        Ok(target) => target,
        // A link to a file that is not there: writing through it makes the file and keeps the link.
        Err(_) if file.is_symlink() => return fs::write(file, text),
        Err(_) => file.to_path_buf(),
    };
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temp = target.with_file_name(format!(".{name}.plotkeeper-{}.tmp", std::process::id()));
    let written = (|| {
        let mut out = fs::File::create(&temp)?;
        out.write_all(text.as_ref())?;
        if let Ok(old) = fs::metadata(&target) {
            out.set_permissions(old.permissions())?;
        }
        out.sync_all()?;
        fs::rename(&temp, &target)
    })();
    if written.is_err() {
        // Best effort: the write's own error is the one returned.
        fs::remove_file(&temp).ok();
    }
    written
}

/// The program `name` in a folder of `path` (a PATH value), as `command -v` finds it: the first file with an execute bit.
#[cfg(unix)]
pub(crate) fn on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    std::env::split_paths(path?)
        .map(|dir| dir.join(name))
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

/// The program `name` in a folder of `path` (a PATH value), as Windows finds it: `name` with each of `PATHEXT`'s extensions.
#[cfg(windows)]
pub(crate) fn on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    studio_workbench::windows_path_program_in(
        name,
        &std::env::current_dir().ok()?,
        path?,
        std::env::var("PATHEXT").ok().as_deref(),
        Path::is_file,
    )
}

/// Runs `program` with `args`, with no input; its stderr is the error.
fn run(program: &Path, args: &[&OsStr]) -> Result<(), String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run {}: {e}", program.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let words: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    Err(format!(
        "{} {} failed: {}",
        program.display(),
        words.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// [`run`] of a harness's own command that takes plotkeeper's plugin out. `gone`, the harness's words for one it does not
/// have, as when the user took it out, counts as done: with the plugin's name where they give it, as an error can say that
/// something else is missing.
fn take_out(program: &Path, args: &[&OsStr], gone: &str) -> Result<(), String> {
    run(program, args).or_else(|e| if e.contains(gone) { Ok(()) } else { Err(e) })
}

/// The first Claude Code with exec-form hooks, the form Windows needs (`docs/studio/research/windows.md`, "Claude Code's
/// exec form and older versions").
const CLAUDE_FOR_WINDOWS: [u32; 3] = [2, 1, 139];

/// How long an agent's `--version` may take. A test's fake can take over 5 seconds to start on a slow runner, so no
/// test covers the real limit.
const VERSION_LIMIT: Duration = Duration::from_secs(if cfg!(test) { 30 } else { 5 });

/// The version `program` says it is with `--version` (`2.1.139 (Claude Code)`, `codex-cli 0.180.0`); none when it cannot
/// be read, or does not come within `limit`.
fn version_of(program: &Path, limit: Duration) -> Option<[u32; 3]> {
    // The wiring of a start runs before the page is served, so a program that hangs must not hold it back.
    let out = match run_until(Command::new(program).arg("--version"), limit) {
        Ok(out) | Err(RunError::Failed(out)) => out,
        Err(_) => return None,
    };
    let text = String::from_utf8(out.stdout).ok()?;
    text.split_whitespace().find_map(|word| {
        // A pre-release counts as its release.
        let parts = word.split(['-', '+']).next()?.split('.');
        let parts: Vec<u32> = parts.map(|part| part.parse().ok()).collect::<Option<_>>()?;
        parts.try_into().ok()
    })
}

fn dotted(version: [u32; 3]) -> String {
    version.map(|part| part.to_string()).join(".")
}

/// Whether `claude` can run plotkeeper's hooks on Windows, by its version: an error when it is too old, and a line to say
/// when its version cannot be read.
fn claude_for_windows(claude: &Path) -> Result<Option<String>, String> {
    let needed = dotted(CLAUDE_FOR_WINDOWS);
    match version_of(claude, VERSION_LIMIT) {
        Some(version) if version < CLAUDE_FOR_WINDOWS => Err(format!(
            "version {} is too old for plotkeeper's hooks on Windows, which need {needed} or later; to update: claude update",
            dotted(version)
        )),
        Some(_) => Ok(None),
        None => Ok(Some(format!(
            "Claude Code: could not read its version; plotkeeper's hooks on Windows need {needed} or later"
        ))),
    }
}

fn say(out: &mut dyn Write, line: impl AsRef<str>) {
    // Output only: a closed terminal is no error.
    writeln!(out, "  {}", line.as_ref()).ok();
}

/// [`say`] with no indent.
fn say_line(out: &mut dyn Write, line: impl AsRef<str>) {
    // Output only: a closed terminal is no error.
    writeln!(out, "{}", line.as_ref()).ok();
}

/// Whether an entry of `CLAUDE_CODE_PLUGIN_DIRS` is the archived app's plugin, through a data folder's `checkout`
/// link, by either of its folder's names (spec #320, "Install cleans up the old names").
fn old_plugin_dir(entry: &str) -> bool {
    let entry = entry.trim_end_matches('/');
    entry.ends_with("/plotkeeper/checkout/plugin")
        || entry.ends_with("/dev.falinks.studio/checkout/plugin")
}

/// Lines install took out of `~/.zshrc` at one place: what they were and what it wrote instead. Only these are kept,
/// never the rest of the file, which may export a token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ZshrcEdit {
    /// The index, among the lines of the file install wrote, of the first line after the removed ones.
    at: usize,
    /// The removed lines, each with its line ending.
    removed: Vec<String>,
    /// The line install wrote in their place, with the entries that were not plotkeeper's, if any were left.
    kept: Option<String>,
}

/// What install did to `~/.zshrc`: the line count of the text it wrote, and its edits in order.
#[derive(Serialize, Deserialize)]
struct ZshrcRecord {
    lines: usize,
    edits: Vec<ZshrcEdit>,
}

/// `profile` without the old plugin entries of its `export CLAUDE_CODE_PLUGIN_DIRS=` lines, and the edits that undo
/// it: a line left with no entry goes, one with others keeps them, and the archived app's comment above a changed
/// line goes too.
// shortcut: reads `export NAME=value` lines only, quoted or bare, as the archived app wrote them.
fn without_old_plugin_dirs(profile: &str) -> (String, Vec<ZshrcEdit>) {
    const EXPORT: &str = "export CLAUDE_CODE_PLUGIN_DIRS=";
    let mut lines: Vec<String> = Vec::new();
    let mut edits = Vec::new();
    for piece in profile.split_inclusive('\n') {
        let line = piece.trim_end_matches('\n');
        let ending = &piece[line.len()..];
        let indent = &line[..line.len() - line.trim_start().len()];
        let Some(value) = line.trim_start().strip_prefix(EXPORT) else {
            lines.push(piece.to_owned());
            continue;
        };
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        if !value.split(':').any(old_plugin_dir) {
            lines.push(piece.to_owned());
            continue;
        }
        let mut removed = Vec::new();
        // The comment is the previous source line only when no edit already holds it.
        let after_edit = edits
            .last()
            .is_some_and(|e: &ZshrcEdit| e.at + usize::from(e.kept.is_some()) == lines.len());
        if !after_edit
            && lines.last().is_some_and(|l| {
                l.trim_start().starts_with('#')
                    && l.trim_end().ends_with("for every claude session (#21).")
            })
        {
            removed.extend(lines.pop());
        }
        removed.push(piece.to_owned());
        let kept: Vec<_> = value
            .split(':')
            .filter(|d| !d.is_empty() && !old_plugin_dir(d))
            .collect();
        let kept =
            (!kept.is_empty()).then(|| format!("{indent}{EXPORT}\"{}\"{ending}", kept.join(":")));
        edits.push(ZshrcEdit {
            at: lines.len(),
            removed,
            kept: kept.clone(),
        });
        lines.extend(kept);
    }
    (lines.concat(), edits)
}

/// `now`, the text install wrote to `~/.zshrc`, with `record`'s removed lines put back, or `None` when the lines it
/// wrote are no longer where it wrote them.
fn with_removed_lines(now: &str, record: &ZshrcRecord) -> Option<String> {
    let lines: Vec<&str> = now.split_inclusive('\n').collect();
    if lines.len() != record.lines {
        return None;
    }
    let mut out = String::new();
    let mut next = 0;
    for edit in &record.edits {
        out.push_str(&lines.get(next..edit.at)?.concat());
        out.push_str(&edit.removed.concat());
        next = edit.at;
        if let Some(kept) = &edit.kept {
            if lines.get(next) != Some(&kept.as_str()) {
                return None;
            }
            next += 1;
        }
    }
    out.push_str(&lines.get(next..)?.concat());
    Some(out)
}

/// `template`, a hook file, with the path of `bin` in place of its placeholder. The path sits in a JSON string, inside
/// the shell's double quotes, so it is escaped as one.
fn render(template: &str, bin: &Path) -> Result<String, String> {
    let path = serde_json::to_string(&bin.display().to_string()).map_err(|e| e.to_string())?;
    Ok(template.replace(PLACEHOLDER, &path[1..path.len() - 1]))
}

/// The folder `bin`, with its separator, as an entry of Codex's or Cursor's names it. On Windows the entry is
/// PowerShell's, which expands `$` and the backtick inside double quotes and takes a curly double quote for one.
fn entry_bin(bin: &Path, windows: bool) -> String {
    if !windows {
        return format!("{}/", bin.display());
    }
    let mut named = String::new();
    for c in bin.display().to_string().replace('/', "\\").chars() {
        if matches!(c, '$' | '`' | '\u{201c}' | '\u{201d}' | '\u{201e}') {
            named.push('`');
        }
        named.push(c);
    }
    named + "\\"
}

/// [`render`] for Codex's and Cursor's templates: on Windows each quoted hook binary becomes PowerShell's call of it,
/// as PowerShell reads a quoted path alone as a string (`docs/studio/research/windows.md`, "Round 2").
fn render_entries(template: &str, bin: &Path, windows: bool) -> Result<String, String> {
    if !windows {
        return render(template, bin);
    }
    let call = format!("& \"{}plotkeeper-hook.exe\"", entry_bin(bin, windows));
    let call = serde_json::to_string(&call).map_err(|e| e.to_string())?;
    let hook = format!(r#"\"{PLACEHOLDER}/plotkeeper-hook\""#);
    Ok(template.replace(&hook, &call[1..call.len() - 1]))
}

/// Claude Code runs each Windows entry directly, with the binary path and arguments in separate fields.
fn claude_hooks(bin: &Path, windows: bool) -> Result<String, String> {
    if !windows {
        return render(HOOKS_JSON, bin);
    }
    let bin = bin.display().to_string().replace('/', "\\");
    let mut template: Value = serde_json::from_str(HOOKS_JSON).map_err(|e| e.to_string())?;
    let events = template["hooks"]
        .as_object_mut()
        .ok_or("expected Claude hook events")?;
    for groups in events.values_mut() {
        for group in groups.as_array_mut().ok_or("expected Claude hook groups")? {
            for entry in group["hooks"]
                .as_array_mut()
                .ok_or("expected Claude hook entries")?
            {
                let (name, words) = entry["command"]
                    .as_str()
                    .and_then(|cmd| cmd.strip_prefix("\"__PLOTKEEPER_BIN__/"))
                    .and_then(|cmd| cmd.split_once('"'))
                    .ok_or("expected a quoted hook binary in the Claude template")?;
                let command = format!("{bin}\\{name}.exe");
                entry["args"] = words.split_ascii_whitespace().collect::<Vec<_>>().into();
                entry["command"] = command.into();
            }
        }
    }
    Ok(template.to_string())
}

/// Claude Code's plugin for the binaries in `bin`, as a marketplace of one plugin, which is how `claude plugin
/// install` takes a local folder: each file by its path in that folder.
fn claude_files(bin: &Path, windows: bool) -> Result<Vec<(String, String)>, String> {
    let marketplace = serde_json::json!({
        "name": NAME,
        "owner": { "name": "plotkeeper" },
        "metadata": { "description": "plotkeeper's hooks, rendered by plotkeeper install" },
        "plugins": [{ "name": NAME, "source": format!("./{NAME}"), "description": "Appends Claude Code hook events to plotkeeper's event log" }]
    });
    let files = [
        (
            ".claude-plugin/marketplace.json".to_owned(),
            marketplace.to_string(),
        ),
        (
            format!("{NAME}/.claude-plugin/plugin.json"),
            PLUGIN_JSON.to_owned(),
        ),
        (
            format!("{NAME}/hooks/hooks.json"),
            claude_hooks(bin, windows)?,
        ),
    ];
    Ok(files.into())
}

/// Writes Claude Code's plugin for the binaries in `bin` into `dir`.
fn render_claude(dir: &Path, bin: &Path, windows: bool) -> Result<(), String> {
    for (name, text) in claude_files(bin, windows)? {
        let file = dir.join(name);
        fs::create_dir_all(file.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
        fs::write(&file, text).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    }
    Ok(())
}

/// Copies the folder `from` to `to`, files and folders only.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// What install and a first start say of what leaves the machine (#1206, #1486), the privacy policy's address last. Without
/// Claude Code nothing sends a PR's code, so the line is of the turn summaries: `summaries`, the caller's words (#1673).
fn privacy_notice(home: &Path, path: Option<&OsStr>, summaries: &str, out: &mut dyn Write) {
    say(
        out,
        "the record stays on this machine, in plotkeeper's data folder",
    );
    if Harness::Claude.found(home, path) {
        say(
            out,
            "PR briefs and map text reviews send a PR's code to the provider behind Claude Code only when you ask, or turn them on for a project",
        );
    } else {
        say(out, summaries);
    }
    say(out, "privacy policy: https://plotkeeper.dev/privacy.html");
}

/// The terminal a question is asked in: where its answers are read, and where it is written. That is stderr, so
/// `plotkeeper install > log` still shows it.
pub type Terminal<'a> = (&'a mut dyn BufRead, &'a mut dyn Write);

/// `plotkeeper install` for `home`, with the hook binaries taken from `beside` and the harnesses found on `path`.
/// Wires the harnesses `names`, and leaves every other answer alone; one not found is an error before anything is said or
/// changed. With no names it asks on `terminal` which of those found to wire ([`choose`]), and with no terminal it wires
/// each one found that the user has not declined. Prints each step to `out`, and `summaries` in its privacy notice. A harness that fails is said on its line and
/// the others are still wired, each recorded for uninstall as it succeeds, and the error names the failed ones.
pub fn install(
    home: &Path,
    beside: &Path,
    path: Option<&OsStr>,
    summaries: &str,
    names: &[Harness],
    terminal: Option<Terminal>,
    out: &mut dyn Write,
) -> Result<(), String> {
    install_on(
        home,
        beside,
        path,
        summaries,
        names,
        cfg!(windows),
        terminal,
        out,
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "`install`'s own inputs and the platform, which its tests choose"
)]
fn install_on(
    home: &Path,
    beside: &Path,
    path: Option<&OsStr>,
    summaries: &str,
    names: &[Harness],
    windows: bool,
    terminal: Option<Terminal>,
    out: &mut dyn Write,
) -> Result<(), String> {
    let found = found(home, path);
    let missing: Vec<_> = names
        .iter()
        .filter(|h| !found.contains(h))
        .map(|h| h.not_found(windows))
        .collect();
    if !missing.is_empty() {
        return Err(nothing_changed(&missing.join("; ")));
    }
    say_line(out, "plotkeeper install");
    privacy_notice(home, path, summaries, out);
    let terminal = terminal.filter(|_| names.is_empty() && !found.is_empty());
    // With no question to wait for, the answers are read once no other plotkeeper changes them.
    let held = terminal.is_none().then(|| hold_record(home, out));
    let (mut picked, mut left, mut declined) = (names.to_vec(), Vec::new(), Vec::new());
    if names.is_empty() {
        let state = load(home)?.unwrap_or_default();
        let listed: Vec<_> = found.iter().map(|h| (*h, h.answer(&state))).collect();
        picked = match terminal {
            Some((answers, question)) => {
                say_not_found(home, path, windows, question);
                let changes = changes(home, path, &found, windows);
                choose(&listed, &changes, answers, question).ok_or(
                    "no answer, so nothing was changed; to connect without a question, run plotkeeper install --yes",
                )?
            }
            None => {
                let missing = HARNESSES.iter().filter(|h| !found.contains(h));
                missing.for_each(|h| say(out, h.skipped(windows)));
                not_declined(&listed)
            }
        };
        for (harness, answer) in listed {
            match answer {
                _ if picked.contains(&harness) => {}
                None => left.push(harness),
                Some(Answer::Declined) => declined.push(harness),
                Some(Answer::Wired) => {}
            }
        }
    }
    let mut failed = Vec::new();
    if !picked.is_empty() {
        connecting(out);
        let wired = {
            let _held = held.unwrap_or_else(|| hold_record(home, out));
            wire(home, beside, path, &picked, windows, out)?
        };
        crate::hook_check::check(&studio_hook::bin_dir(home), windows, true, out);
        say_connected(&wired.connected, out);
        if !wired.renewed.is_empty() {
            say_line(out, format!("Renewed: {}", labels(&wired.renewed)));
        }
        failed = wired
            .failed
            .into_iter()
            .map(|(harness, _)| harness)
            .collect();
    } else if left.is_empty() {
        say_line(out, "Nothing was changed.");
    }
    for harness in declined {
        say_line(
            out,
            format!(
                "{}: skipped, as you said no; to connect it: plotkeeper install {}",
                harness.label(),
                harness.id()
            ),
        );
    }
    decline(home, &left, out)?;
    if failed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "could not connect {}; run plotkeeper install {} to retry",
        labels(&failed),
        ids(&failed)
    ))
}

/// Said before wiring, as the agents' own commands take a few seconds.
fn connecting(out: &mut dyn Write) {
    say_line(out, "Connecting…");
}

/// What [`wire`] leaves to say.
struct Wired {
    /// The harnesses just connected, and Codex when its hooks changed; one only wired again is not among them.
    connected: Vec<Harness>,
    /// Those that were connected already, and were only wired again.
    renewed: Vec<Harness>,
    /// The harnesses that failed, with their errors.
    failed: Vec<(Harness, String)>,
    /// What the user should know of one that was wired.
    notes: Vec<String>,
}

/// Wires `harnesses`, found on `path`, in install's order, and records each as wired. A harness that fails is said to
/// `out` and goes on to the next; the failed ones come back with their errors, and the notes said to `out` come back
/// too. An error before the harnesses (the hook copies, the record) stops it all. The caller holds the record
/// ([`hold_record`]).
fn wire(
    home: &Path,
    beside: &Path,
    path: Option<&OsStr>,
    harnesses: &[Harness],
    windows: bool,
    out: &mut dyn Write,
) -> Result<Wired, String> {
    let bin = studio_hook::bin_dir(home);
    match hook_copies::refresh(beside, &bin)
        .map_err(|e| format!("could not copy the hook binaries: {e}"))?
    {
        Refresh::Missing(missing) => {
            return Err(format!(
                "{} not found in {}; nothing was changed",
                missing.join(" and "),
                beside.display()
            ));
        }
        _ => say(out, format!("hook binaries: copied into {}", bin.display())),
    }
    let mut state = load(home)?.unwrap_or_default();

    // The archived app's line in `~/.zshrc`, once: a second install keeps the first record. Only the removed lines
    // are recorded, never a copy of the file, which may export a token.
    // Only on macOS, where the archived app ran: elsewhere `~/.zshrc` is never read or written (#701).
    let zshrc = home.join(".zshrc");
    if OLD_APP_SETUP
        && state.zshrc.is_none()
        && state.zshrc_edits.is_none()
        && let Ok(text) = fs::read_to_string(&zshrc)
    {
        let (cleaned, edits) = without_old_plugin_dirs(&text);
        if !edits.is_empty() {
            state.zshrc_edits = Some(ZshrcRecord {
                lines: cleaned.split_inclusive('\n').count(),
                edits,
            });
            save(home, &state)?;
            write_whole(&zshrc, cleaned).map_err(|e| format!("could not write ~/.zshrc: {e}"))?;
            say(
                out,
                "~/.zshrc: removed the old plugin path from CLAUDE_CODE_PLUGIN_DIRS (the removed lines are kept for uninstall)",
            );
        }
    }
    save(home, &state)?;

    let (mut connected, mut renewed) = (Vec::new(), Vec::new());
    let (mut failed, mut notes) = (Vec::new(), Vec::new());
    for harness in HARNESSES {
        if !harnesses.contains(&harness) {
            continue;
        }
        match wire_and_record(harness, home, &bin, path, windows, &mut state, out) {
            Ok((note, new)) => {
                if new {
                    connected.push(harness);
                } else {
                    renewed.push(harness);
                }
                if let Some(note) = note {
                    say(out, &note);
                    notes.push(note);
                }
            }
            Err(e) => {
                say(out, format!("{}: failed: {e}", harness.label()));
                failed.push((harness, e));
            }
        }
    }
    Ok(Wired {
        connected,
        renewed,
        failed,
        notes,
    })
}

/// [`wire_one`], and records `harness` as wired in `state`. Gives its line, and whether it is newly connected, as Codex is
/// too when its hooks changed.
fn wire_and_record(
    harness: Harness,
    home: &Path,
    bin: &Path,
    path: Option<&OsStr>,
    windows: bool,
    state: &mut State,
    out: &mut dyn Write,
) -> Result<(Option<String>, bool), String> {
    let id = harness.id();
    let fingerprint = harness.fingerprint(home, bin, windows)?;
    let earlier = state.harnesses.get(id).cloned();
    // The steps below may take the old plugin out first. Without its fingerprint, the next start wires it again should
    // they fail or be killed; one of other hooks does the same, and keeps saying that they changed.
    if let Some(record) = state.harnesses.get_mut(id)
        && record.fingerprint.as_ref() == Some(&fingerprint)
    {
        record.fingerprint = None;
        save(home, state)?;
    }
    let note = wire_one(harness, home, bin, path, windows, state, out)?;
    let record = HarnessRecord::wired(harness, fingerprint, earlier.as_ref());
    let new = earlier.is_none_or(|e| e.connected_at != record.connected_at);
    state.harnesses.insert(id.to_owned(), record);
    save(home, state)?;
    Ok((note, new))
}

/// Wires one harness found on `path` to the hook binaries in `bin`, recording each step in `state` for uninstall.
/// Gives a line the user should see even where the steps are not said.
fn wire_one(
    harness: Harness,
    home: &Path,
    bin: &Path,
    path: Option<&OsStr>,
    windows: bool,
    state: &mut State,
    out: &mut dyn Write,
) -> Result<Option<String>, String> {
    let found = |name: &str| on_path(name, path).ok_or_else(|| format!("`{name}` not found"));
    let mut note = None;
    match harness {
        Harness::Claude => {
            let claude = found("claude")?;
            if windows {
                note = claude_for_windows(&claude)?;
            }
            let dir = plugins_dir(home).join("claude");
            render_claude(&dir, bin, windows)?;
            if state.claude {
                // A second install starts from none; either may already be gone. What went is recorded, so an install
                // that fails below leaves uninstall nothing to undo that is not there.
                let plugin: [&OsStr; 3] =
                    ["plugin".as_ref(), "uninstall".as_ref(), CLAUDE_ID.as_ref()];
                state.claude_plugin_gone |= run(&claude, &plugin).is_ok();
                let marketplace: [&OsStr; 4] = [
                    "plugin".as_ref(),
                    "marketplace".as_ref(),
                    "remove".as_ref(),
                    NAME.as_ref(),
                ];
                state.claude = run(&claude, &marketplace).is_err();
                save(home, state)?;
            }
            run(
                &claude,
                &[
                    "plugin".as_ref(),
                    "marketplace".as_ref(),
                    "add".as_ref(),
                    dir.as_os_str(),
                ],
            )?;
            // Until the plugin is in, only the marketplace is there to remove.
            state.claude_plugin_gone |= !state.claude;
            state.claude = true;
            save(home, state)?;
            say(
                out,
                format!(
                    "Claude Code: claude plugin marketplace add {}",
                    dir.display()
                ),
            );
            run(
                &claude,
                &["plugin".as_ref(), "install".as_ref(), CLAUDE_ID.as_ref()],
            )?;
            state.claude_plugin_gone = false;
            save(home, state)?;
            say(
                out,
                format!("Claude Code: claude plugin install {CLAUDE_ID}"),
            );
        }
        Harness::Agy => {
            let agy = found("agy")?;
            let backups = record_dir(home).join("backups");
            for name in [OLD_AGY_PLUGIN, agy_plugin::NAME] {
                let installed = agy_plugin::installed(home, name);
                let ours = name == agy_plugin::NAME && state.agy;
                if ours || state.agy_backups.iter().any(|n| n == name) || !installed.is_dir() {
                    continue;
                }
                let backup = backups.join("agy").join(name);
                // One an uninstall by name put back already would leave its files among the new ones.
                fs::remove_dir_all(&backup).ok();
                copy_dir(&installed, &backup)
                    .map_err(|e| format!("could not back up {}: {e}", installed.display()))?;
                state.agy_backups.push(name.to_owned());
                save(home, state)?;
                if name == OLD_AGY_PLUGIN {
                    agy_plugin::uninstall(&agy, name, home)?;
                    say(
                        out,
                        format!(
                            "Antigravity CLI: removed the old plugin `{name}` (backup in {})",
                            backups.display()
                        ),
                    );
                }
            }
            let dir = plugins_dir(home).join("agy").join(agy_plugin::NAME);
            agy_plugin::render(&dir, &bin.join("plotkeeper-hook"), windows)?;
            state.agy = true;
            save(home, state)?;
            agy_plugin::install(&agy, &dir, home)?;
            let done = harness.plan(home, windows);
            done.iter().for_each(|line| say(out, line));
        }
        Harness::Codex => {
            codex_file(home, windows).install(home, bin, state, |s| &mut s.codex, out)?;
        }
        Harness::Cursor => {
            cursor_file(home, windows).install(home, bin, state, |s| &mut s.cursor, out)?;
        }
        Harness::Copilot => install_copilot(home, bin, &found("copilot")?, windows, state, out)?,
        Harness::Qwen => install_qwen(home, bin, &found("qwen")?, windows, state, out)?,
        Harness::Opencode => install_opencode(home, bin, windows, state, out)?,
        Harness::Cline => install_cline(home, bin, &found("cline")?, windows, state, out)?,
    }
    Ok(note.or_else(|| harness.version_note(path)))
}

/// The harnesses plotkeeper wires, in the order install goes through them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Harness {
    Claude,
    Agy,
    Codex,
    Cursor,
    Copilot,
    Qwen,
    Opencode,
    Cline,
}

const HARNESSES: [Harness; 8] = [
    Harness::Claude,
    Harness::Agy,
    Harness::Codex,
    Harness::Cursor,
    Harness::Copilot,
    Harness::Qwen,
    Harness::Opencode,
    Harness::Cline,
];

/// The harnesses found on `path`.
fn found(home: &Path, path: Option<&OsStr>) -> Vec<Harness> {
    let mut found = HARNESSES.to_vec();
    found.retain(|h| h.found(home, path));
    found
}

/// The agents that `words` name, in install's order, a word that is no name read by `number`; else the first word not
/// understood.
fn agents_in<'w>(
    words: &[&'w str],
    number: impl Fn(&str) -> Option<Harness>,
) -> Result<Vec<Harness>, &'w str> {
    let mut named = Vec::new();
    let mut rest = words;
    while let [first, ..] = rest {
        let one = Harness::leading(rest).or_else(|| Some((number(first)?, 1)));
        let (harness, used) = one.ok_or(*first)?;
        named.push(harness);
        rest = &rest[used..];
    }
    let agents = HARNESSES.into_iter();
    Ok(agents.filter(|h| named.contains(h)).collect())
}

/// The agents the arguments `args` of `plotkeeper install` or `uninstall` name, in install's order. A name of two words
/// may be one argument or two. An argument that is empty is an unknown name too, never no name: a script's unset
/// variable must not uninstall every agent.
pub fn parse_names(args: &[&str]) -> Result<Vec<Harness>, String> {
    let unknown = |word: &str| nothing_changed(&format!("unknown agent {word:?}"));
    if args.iter().any(|arg| arg.trim().is_empty()) {
        return Err(unknown(""));
    }
    let words: Vec<_> = args.iter().flat_map(|a| a.split_whitespace()).collect();
    agents_in(&words, |_| None).map_err(unknown)
}

/// The error for `why` the agents named cannot be used, with the names plotkeeper knows.
fn nothing_changed(why: &str) -> String {
    let names = HARNESSES.map(Harness::id).join(", ");
    format!("{why}; nothing was changed. The names are {names}")
}

/// What an agent just connected needs before its sessions show (spec #1548, "After connecting").
#[derive(Clone, Copy, serde::Serialize)]
pub struct NextStep {
    /// The words, one or more lines, that the terminal and the page both show.
    pub next: &'static str,
    /// Whether it needs a step; without one, the next prompt is enough.
    pub step: bool,
    /// Whether the words were tried with the agent (`docs/studio/plugin.md` names the version).
    pub tried: bool,
}

impl Harness {
    /// Its key in install's record, and its sessions' `capabilities.agent`.
    fn id(self) -> &'static str {
        match self {
            Harness::Claude => "claude",
            Harness::Agy => "agy",
            Harness::Codex => "codex",
            Harness::Cursor => "cursor",
            Harness::Copilot => "copilot",
            Harness::Qwen => "qwen",
            Harness::Opencode => "opencode",
            Harness::Cline => "cline",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Harness::Claude => "Claude Code",
            Harness::Agy => "Antigravity CLI",
            Harness::Codex => "Codex",
            Harness::Cursor => "Cursor",
            Harness::Copilot => "Copilot",
            Harness::Qwen => "Qwen Code",
            Harness::Opencode => "OpenCode",
            Harness::Cline => "Cline",
        }
    }

    /// What of plotkeeper needs a version of it, each with the first that has it. Below one the agent is connected all the
    /// same, unlike a Claude Code that can't run the hooks at all ([`claude_for_windows`]).
    fn needs(self) -> &'static [(&'static str, [u32; 3])] {
        match self {
            Harness::Agy => &[
                (
                    "its subagents under the session that started them need",
                    [1, 5, 22],
                ),
                ("a subagent's approvals need", [1, 5, 28]),
            ],
            Harness::Codex => &[("a command's exit code needs", [0, 172, 0])],
            _ => &[],
        }
    }

    /// The line that says what is missing at the version of its program on `path`, or could be when it can't be read; none
    /// when nothing is.
    fn version_note(self, path: Option<&OsStr>) -> Option<String> {
        let needs = self.needs();
        if needs.is_empty() {
            return None;
        }
        let version = version_of(&on_path(self.id(), path)?, VERSION_LIMIT);
        let missing: Vec<_> = (needs.iter())
            .filter(|(_, first)| version.is_none_or(|version| version < *first))
            .map(|(what, first)| format!("{what} {} or later", dotted(*first)))
            .collect();
        if missing.is_empty() {
            return None;
        }
        let (label, id) = (self.label(), self.id());
        let now = match version {
            Some(version) => format!(
                "{label} {} is connected, but too old for all of plotkeeper: ",
                dotted(version)
            ),
            None => format!("{label}: could not read its version; "),
        };
        Some(format!(
            "{now}{}; to update: {id} update",
            missing.join(", ")
        ))
    }

    /// The file at a repository's root that it reads its instructions from.
    fn agent_file(self) -> &'static str {
        match self {
            Harness::Claude => CLAUDE,
            Harness::Agy
            | Harness::Codex
            | Harness::Cursor
            | Harness::Copilot
            | Harness::Qwen
            | Harness::Opencode
            | Harness::Cline => AGENTS,
        }
    }

    /// The agent a user calls `name`, in any case: by its command, or by its name in full.
    fn named(name: &str) -> Option<Harness> {
        let name = name.to_lowercase();
        HARNESSES.into_iter().find(|h| {
            name == h.id()
                || name == h.label().to_lowercase()
                || (*h == Harness::Agy && name == "antigravity")
        })
    }

    /// The agent named at the start of `words`, and by how many of them. The longer name first: "claude code" is one
    /// agent, not "claude" and an unknown word.
    fn leading(words: &[&str]) -> Option<(Harness, usize)> {
        [2, 1]
            .into_iter()
            .find_map(|n| Some((Harness::named(&words.get(..n)?.join(" "))?, n)))
    }

    /// What it needs once connected.
    fn next_step(self) -> NextStep {
        let (next, step, tried) = match self {
            Harness::Claude | Harness::Agy | Harness::Opencode => (
                "Send your next prompt there, and the session shows in plotkeeper.",
                false,
                true,
            ),
            Harness::Codex => (
                "Codex runs new hooks only after you trust them.\n\
                 New session: when Codex asks, choose \"Review hooks\" and trust the 8 that run plotkeeper-hook.\n\
                 Session already open: /fork, then /hooks, and trust the same 8. This keeps the conversation.\n\
                 One at a time: Enter on its event, then t. In the list of events, t trusts every hook, not only these.\n\
                 Then send a prompt, and the session shows in plotkeeper.",
                true,
                true,
            ),
            Harness::Qwen => (
                "Qwen Code session already open: /reload-plugins, then a prompt. A new session needs nothing.",
                true,
                true,
            ),
            Harness::Copilot => (
                "Copilot session already open: /new, then a prompt. A new session needs nothing.",
                true,
                true,
            ),
            Harness::Cline => (
                "Cline session already open: /new, then a prompt. A new session needs nothing.",
                true,
                true,
            ),
            Harness::Cursor => (
                "Send your next prompt; if nothing shows, restart Cursor. Not tested by us yet.",
                false,
                false,
            ),
        };
        NextStep { next, step, tried }
    }

    /// Whether it is on this machine: its program on `path`, or for Cursor its folder, which its IDE and its CLI
    /// make, or its programs, the IDE's `cursor` and the CLI's `agent`.
    fn found(self, home: &Path, path: Option<&OsStr>) -> bool {
        match self {
            Harness::Cursor => {
                home.join(".cursor").is_dir()
                    || on_path("cursor", path).is_some()
                    || on_path("agent", path).is_some()
            }
            _ => on_path(self.id(), path).is_some(),
        }
    }

    /// Says it is not found, by what was looked for.
    fn not_found(self, windows: bool) -> String {
        match self {
            Harness::Claude if windows => {
                "Claude Code: `claude.exe` not found (install Claude Code's native build)".into()
            }
            Harness::Cursor => "Cursor: `~/.cursor`, `cursor` and `agent` not found".into(),
            _ => format!("{}: `{}` not found", self.label(), self.id()),
        }
    }

    /// The line install prints when it is not found.
    fn skipped(self, windows: bool) -> String {
        format!("{}, skipped", self.not_found(windows))
    }

    /// What wiring it would change, in the words install prints when it does.
    fn plan(self, home: &Path, windows: bool) -> Vec<String> {
        let plugins = plugins_dir(home);
        match self {
            Harness::Claude => vec![
                format!(
                    "Claude Code: claude plugin marketplace add {}",
                    plugins.join("claude").display()
                ),
                format!("Claude Code: claude plugin install {CLAUDE_ID}"),
            ],
            Harness::Agy => vec![format!(
                "Antigravity CLI: agy plugin install {}",
                plugins.join("agy").join(agy_plugin::NAME).display()
            )],
            Harness::Codex => vec![format!(
                "Codex: add plotkeeper's hooks to {} (a backup is kept)",
                codex_file(home, windows).shown()
            )],
            Harness::Cursor => vec![format!(
                "Cursor: add plotkeeper's hooks to {} (a backup is kept)",
                cursor_file(home, windows).shown()
            )],
            Harness::Copilot => vec![format!(
                "Copilot: copilot plugin install {}",
                plugins.join("copilot").join(NAME).display()
            )],
            Harness::Qwen => vec![format!(
                "Qwen Code: qwen extensions install {}",
                plugins.join("qwen").join(NAME).display()
            )],
            Harness::Opencode => vec![opencode_line(home)],
            Harness::Cline => vec![cline_line(home)],
        }
    }

    /// The fingerprint of what install renders for it with the hook binaries in `bin`: Claude Code's, agy's and
    /// Copilot's plugin folders, Codex's and Cursor's entries, Qwen Code's extension, OpenCode's and Cline's plugins. It changes
    /// when a template does, and when the binaries' path does.
    fn fingerprint(self, home: &Path, bin: &Path, windows: bool) -> Result<String, String> {
        let entries = |file: HookFile| -> Result<Vec<(String, String)>, String> {
            let ours = Value::Object(file.ours(bin)?);
            Ok(vec![("hooks".into(), ours.to_string())])
        };
        let files = match self {
            Harness::Claude => claude_files(bin, windows)?,
            Harness::Agy => agy_plugin::rendered(&bin.join("plotkeeper-hook"), windows)?
                .map(|(name, text)| (name.to_owned(), text))
                .into(),
            Harness::Codex => entries(codex_file(home, windows))?,
            Harness::Cursor => entries(cursor_file(home, windows))?,
            Harness::Copilot => copilot_files(bin, windows)?,
            Harness::Qwen => vec![("qwen-extension.json".into(), qwen_extension(bin, windows)?)],
            Harness::Opencode => vec![("plotkeeper.js".into(), opencode_js(bin, windows)?)],
            Harness::Cline => cline_files(bin, windows)?,
        };
        Ok(fingerprint(&files))
    }

    /// Its answer in `state`; none when it has not been asked.
    fn answer(self, state: &State) -> Option<Answer> {
        state.harnesses.get(self.id()).map(|record| record.answer)
    }

    /// Whether install's flags in `state` say it wired this harness.
    fn flagged(self, state: &State) -> bool {
        match self {
            Harness::Claude => state.claude,
            Harness::Agy => state.agy,
            Harness::Codex => state.codex.is_some(),
            Harness::Cursor => state.cursor.is_some(),
            Harness::Copilot => state.copilot,
            Harness::Qwen => state.qwen,
            Harness::Opencode => state.opencode.is_some(),
            Harness::Cline => state.cline,
        }
    }

    /// Whether an uninstall by name has something to do for it: it is wired, or an uninstall or an install that failed
    /// partway left something of it recorded.
    fn to_undo(self, state: &State) -> bool {
        self.answer(state) == Some(Answer::Wired)
            || self.flagged(state)
            || (self == Harness::Agy && !state.agy_backups.is_empty())
    }
}

/// Says of the agents just `connected` which show at their next prompt and which need a step first.
fn say_connected(connected: &[Harness], out: &mut dyn Write) {
    let (waiting, ready): (Vec<_>, Vec<_>) =
        connected.iter().copied().partition(|h| h.next_step().step);
    if !ready.is_empty() {
        say_line(out, format!("Connected: {}", labels(&ready)));
        let (tried, untried): (Vec<_>, Vec<_>) =
            ready.into_iter().partition(|h| h.next_step().tried);
        // The tried ones share their words.
        if let Some(harness) = tried.first() {
            say(out, harness.next_step().next);
            say(
                out,
                "One that is working now shows after its next prompt, not during this turn.",
            );
        }
        for harness in untried {
            say(
                out,
                format!("{}: {}", harness.label(), harness.next_step().next),
            );
        }
    }
    if !waiting.is_empty() {
        say_line(out, format!("One step left: {}", labels(&waiting)));
        for harness in waiting {
            say_next(harness, out);
        }
    }
}

/// Says what `harness` needs, a line each.
fn say_next(harness: Harness, out: &mut dyn Write) {
    for line in harness.next_step().next.lines() {
        say(out, line);
    }
}

/// The names of `harnesses`, as a user reads them.
fn labels(harnesses: &[Harness]) -> String {
    let labels: Vec<_> = harnesses.iter().map(|h| h.label()).collect();
    labels.join(", ")
}

/// The names of `harnesses`, as `plotkeeper install` takes them.
fn ids(harnesses: &[Harness]) -> String {
    let ids: Vec<_> = harnesses.iter().map(|h| h.id()).collect();
    ids.join(" ")
}

/// What a sentence about `harnesses` calls them next.
fn it_or_them(harnesses: &[Harness]) -> &'static str {
    if harnesses.len() == 1 { "it" } else { "them" }
}

/// A connected agent, as the page is told of it.
#[derive(serde::Serialize)]
pub struct ConnectedAgent {
    /// Its name in a session's `capabilities.agent`.
    pub id: &'static str,
    pub name: &'static str,
    /// Unix ms.
    pub connected_at: u64,
    #[serde(flatten)]
    pub next_step: NextStep,
}

/// Whether install's record says any harness is wired, read afresh, so the page's "not recording" notice (#437) goes as
/// soon as `plotkeeper install` wires one, and the wired ones it holds a time for (#1549). A record that cannot be read
/// counts as nothing wired.
pub fn wiring(home: &Path) -> (bool, Vec<ConnectedAgent>) {
    let state = load(home).ok().flatten().unwrap_or_default();
    let wired = || {
        HARNESSES
            .into_iter()
            .filter(|h| h.answer(&state) == Some(Answer::Wired))
    };
    let agents = wired().filter_map(|h| {
        Some(ConnectedAgent {
            id: h.id(),
            name: h.label(),
            connected_at: state.harnesses.get(h.id())?.connected_at?,
            next_step: h.next_step(),
        })
    });
    (wired().next().is_some(), agents.collect())
}

/// The instruction file Claude Code reads at a repository's root.
pub(crate) const CLAUDE: &str = "CLAUDE.md";

/// The one every other agent reads.
pub(crate) const AGENTS: &str = "AGENTS.md";

/// The instruction files that the agents wired by install's own record in `record` ([`record_folder`]) read, each once (#1789): the
/// map's line goes into them. Only this record is read, never an agent's settings (AGENTS.md, Hard rules). A record that cannot be
/// read counts as nothing wired.
pub fn agent_files(record: &Path) -> Vec<&'static str> {
    let state = load_from(record).ok().flatten().unwrap_or_default();
    let wired = (HARNESSES.into_iter()).filter(|h| h.answer(&state) == Some(Answer::Wired));
    let read: Vec<_> = wired.map(Harness::agent_file).collect();
    [CLAUDE, AGENTS]
        .into_iter()
        .filter(|file| read.contains(file))
        .collect()
}

/// The wiring step of a bare `plotkeeper` start (#434). First it rewires, without asking, each wired harness whose
/// fingerprint changed (#438), with or without a terminal. Then it asks on `terminal` which of the harnesses found on
/// `path` that have no answer yet to connect ([`choose`]), wires those with the hook binaries from `beside`, and records
/// the others as declined. With no terminal, or one closed before an answer, it wires nothing, records nothing and prints
/// the command that wires. When every harness found has an answer and an equal fingerprint, it runs no harness CLI.
/// While another plotkeeper holds the record, it says so and does none of this.
pub fn wire_on_start(
    home: &Path,
    beside: &Path,
    path: Option<&OsStr>,
    summaries: &str,
    windows: bool,
    terminal: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<(), String> {
    let found = found(home, path);
    match try_hold_record(home) {
        Ok(_held) => rewire_changed(home, path, &found, windows, out)?,
        // The other may be stuck in an agent's own command, and the page must not wait for that.
        Err(_) => {
            say_line(
                out,
                "plotkeeper: another plotkeeper is connecting or disconnecting agents, so this start leaves yours as they are; the next one renews or asks about them",
            );
            return Ok(());
        }
    }
    let state = load(home)?.unwrap_or_default();
    let mut unasked = found;
    unasked.retain(|h| h.answer(&state).is_none());
    if unasked.is_empty() {
        return Ok(());
    }
    let picked = terminal.and_then(|terminal| {
        say_line(
            out,
            "plotkeeper shows your coding agents on a map of your code.\n\
             To see them, it adds its hooks to each agent you connect.",
        );
        privacy_notice(home, path, summaries, out);
        say(out, "to undo it: plotkeeper uninstall");
        say_not_found(home, path, windows, out);
        let listed: Vec<_> = unasked.iter().map(|h| (*h, None)).collect();
        let changes = changes(home, path, &unasked, windows);
        choose(&listed, &changes, terminal, out)
    });
    let Some(picked) = picked else {
        say_line(
            out,
            format!(
                "plotkeeper: {} not connected, as there is no terminal to ask in; to connect, run: plotkeeper install --yes",
                labels(&unasked)
            ),
        );
        return Ok(());
    };
    let mut left = unasked;
    left.retain(|h| !picked.contains(h));
    if !picked.is_empty() {
        // `?` says each step, so they are not said as they run.
        connecting(out);
        let Wired {
            connected,
            failed,
            notes,
            ..
        } = {
            let _held = hold_record(home, out);
            wire(home, beside, path, &picked, windows, &mut std::io::sink())?
        };
        say_connected(&connected, out);
        notes.iter().for_each(|note| say(out, note));
        for (harness, e) in &failed {
            say_line(
                out,
                format!(
                    "plotkeeper: could not connect {}: {e}; run plotkeeper install {} to retry",
                    harness.label(),
                    harness.id()
                ),
            );
        }
    }
    decline(home, &left, out)
}

/// Records each of `left`, the agents the user left out, as declined, so a start never asks about it again, and says so
/// with the command that connects them. One answered meanwhile, as by another plotkeeper while the question stood, keeps
/// that answer and is not named unless it is declined. Called last, so a wiring that stopped declines nothing and the next start asks about them all.
fn decline(home: &Path, left: &[Harness], out: &mut dyn Write) -> Result<(), String> {
    if left.is_empty() {
        return Ok(());
    }
    let _held = hold_record(home, out);
    let mut state = load(home)?.unwrap_or_default();
    let mut declined = left.to_vec();
    declined.retain(|harness| {
        let answer = state.harnesses.entry(harness.id().to_owned());
        answer.or_insert(HarnessRecord::DECLINED).answer == Answer::Declined
    });
    save(home, &state)?;
    if declined.is_empty() {
        return Ok(());
    }
    say_line(
        out,
        format!(
            "Not connected: {}. To connect {} later: plotkeeper install {}",
            labels(&declined),
            it_or_them(&declined),
            ids(&declined)
        ),
    );
    Ok(())
}

/// Says the agents not found on `path` in one line. Claude Code on Windows keeps its own, as it says what to install.
fn say_not_found(home: &Path, path: Option<&OsStr>, windows: bool, out: &mut dyn Write) {
    let mut missing: Vec<_> = HARNESSES
        .into_iter()
        .filter(|h| !h.found(home, path))
        .collect();
    if windows && missing.contains(&Harness::Claude) {
        say(out, Harness::Claude.skipped(windows));
        missing.retain(|h| *h != Harness::Claude);
    }
    if !missing.is_empty() {
        say(out, format!("Not found: {}", labels(&missing)));
    }
}

/// What connecting `harnesses` would change, a line each, then the agents not found on `path` and why, and where the
/// hook binaries go.
fn changes(home: &Path, path: Option<&OsStr>, harnesses: &[Harness], windows: bool) -> Vec<String> {
    let missing = HARNESSES.into_iter().filter(|h| !h.found(home, path));
    let bin = studio_hook::bin_dir(home);
    harnesses
        .iter()
        .flat_map(|h| h.plan(home, windows))
        .chain(missing.map(|h| h.skipped(windows)))
        .chain([format!("hook binaries: copied into {}", bin.display())])
        .collect()
}

/// Asks on `terminal` which of the agents `listed`, each with its present answer, to connect, until a line is
/// understood ([`read_answer`]), and gives those picked. `?` says `changes`. None when the terminal closes first.
fn choose(
    listed: &[(Harness, Option<Answer>)],
    changes: &[String],
    terminal: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Option<Vec<Harness>> {
    let numbered: Vec<_> = (1..).zip(listed.iter().copied()).collect();
    let (connected, offered): (Vec<_>, Vec<_>) = numbered
        .iter()
        .partition(|(_, (_, answer))| *answer == Some(Answer::Wired));
    // The example is a declined agent, if there is one, as only its number or its name connects it.
    let declined = offered.iter().find(|(_, (_, answer))| answer.is_some());
    let (number, (example, _)) = declined.or(offered.first()).or(connected.first())?;
    let picks = match listed.len() {
        1 | 2 => format!("{number} or {} = only that one", example.id()),
        _ => format!("1 3 or {} = only those", example.id()),
    };
    let keys = match listed.len() {
        _ if !unanswered(listed) => {
            format!("Which to connect? Enter = {KEEP_AND_ADD} · {picks} · n = add none")
        }
        1 => "Connect it? Enter = yes · n = no".to_owned(),
        _ => format!("Connect them? Enter = all · {picks} · n = none"),
    };
    let width = listed.iter().map(|(h, _)| h.label().len()).max()?;
    let mut lines = vec![String::new()];
    lines.extend(numbered.iter().map(|(number, (harness, answer))| {
        let mark = match answer {
            None => "",
            Some(Answer::Wired) => "connected",
            Some(Answer::Declined) => "not connected, you said no",
        };
        let line = format!("  {number}  {:width$}  {mark}", harness.label());
        line.trim_end().to_owned()
    }));
    lines.extend([String::new(), format!("{keys} · ? = what changes")]);
    if let Some((_, (harness, _))) = connected.first() {
        lines.push(format!(
            "Connected agents stay connected; to disconnect one: plotkeeper uninstall {}",
            harness.id()
        ));
    }
    if let Some((_, (last, _))) = offered.last() {
        let others = if connected.is_empty() { "" } else { " others" };
        lines.push(format!(
            "Any{others} you leave out stay off, and plotkeeper won't ask about them again."
        ));
        lines.push(format!(
            "To connect one later: plotkeeper install {}",
            last.id()
        ));
    }
    let question = lines.join("\n");
    let mut said = question.clone();
    loop {
        // Output only: a closed terminal is no error.
        write!(out, "{said}\n> ").ok();
        // Output only: a closed terminal is no error.
        out.flush().ok();
        let mut line = Vec::new();
        if terminal.read_until(b'\n', &mut line).unwrap_or(0) == 0 {
            say_line(out, "");
            return None;
        }
        match read_answer(&String::from_utf8_lossy(&line), listed) {
            Reply::Connect(picked) => return Some(picked),
            Reply::Explain => {
                changes.iter().for_each(|change| say(out, change));
                said.clone_from(&question);
            }
            // The list still stands just above.
            Reply::AskAgain(why) => said = why,
        }
    }
}

/// What a line typed at the agents' question says.
#[derive(PartialEq, Eq, Debug)]
enum Reply {
    /// Connect these, in the list's order; empty for none.
    Connect(Vec<Harness>),
    /// Say what connecting would change.
    Explain,
    /// Not understood: the line that says why.
    AskAgain(String),
}

/// What Enter does once some agents have an answer.
const KEEP_AND_ADD: &str = "keep connected, add new";

/// Whether none of `listed` has an answer yet, as at the first start, so Enter is all of them.
fn unanswered(listed: &[(Harness, Option<Answer>)]) -> bool {
    listed.iter().all(|(_, answer)| answer.is_none())
}

/// Those of `listed`, each with its present answer, that the user has not declined.
fn not_declined(listed: &[(Harness, Option<Answer>)]) -> Vec<Harness> {
    let kept = listed.iter().filter(|(_, a)| *a != Some(Answer::Declined));
    kept.map(|(harness, _)| *harness).collect()
}

/// Reads one `line` typed at the question about the agents `listed`, each with its present answer. A yes is every
/// agent not declined, a no none, and anything else numbers of the list and agents' names. A line with any other word is
/// asked again, so a typo never declines an agent.
fn read_answer(line: &str, listed: &[(Harness, Option<Answer>)]) -> Reply {
    let line = line.trim();
    if line.is_empty() {
        return Reply::Connect(not_declined(listed));
    }
    // Quoted with its control characters escaped, as it goes back to the terminal.
    let ask_again = || {
        let keys = if unanswered(listed) {
            "Enter for all, or n for none".to_owned()
        } else {
            format!("Enter to {KEEP_AND_ADD}, or n to add none")
        };
        Reply::AskAgain(format!(
            "I didn't understand {line:?}. Type numbers or names from the list, {keys}."
        ))
    };
    let lower = line.to_lowercase().replace([',', '&', '+'], " ");
    let words: Vec<_> = lower
        .split_whitespace()
        .filter(|word| !["and", "only", "just", "connect", "please"].contains(word))
        .collect();
    match words[..] {
        [] => return ask_again(),
        ["y" | "yes" | "all"] => return Reply::Connect(not_declined(listed)),
        ["n" | "no" | "none"] => return Reply::Connect(Vec::new()),
        ["?"] => return Reply::Explain,
        _ => {}
    }
    let number = |word: &str| {
        let index = word.parse::<usize>().ok()?.checked_sub(1)?;
        Some(listed.get(index)?.0)
    };
    let is_listed = |harness: &Harness| listed.iter().any(|(h, _)| h == harness);
    match agents_in(&words, number) {
        Ok(picked) if picked.iter().all(is_listed) => Reply::Connect(picked),
        _ => ask_again(),
    }
}

/// Rewires, without asking, each harness found on `path` that is wired and whose fingerprint differs from what install
/// would render for it now, or that has none (#438), saying so in one line each; for Codex, also that its hooks must
/// be trusted again. Runs no harness CLI when every fingerprint is equal. A declined harness is never rewired. One
/// that fails to rewire is said, and the rest are still rewired. The caller holds the record ([`try_hold_record`]).
fn rewire_changed(
    home: &Path,
    path: Option<&OsStr>,
    found: &[Harness],
    windows: bool,
    out: &mut dyn Write,
) -> Result<(), String> {
    let Some(mut state) = load(home)? else {
        return Ok(());
    };
    let bin = studio_hook::bin_dir(home);
    for &harness in found {
        if harness.answer(&state) != Some(Answer::Wired) {
            continue;
        }
        let rewired = harness.fingerprint(home, &bin, windows).and_then(|now| {
            let stored = state
                .harnesses
                .get(harness.id())
                .and_then(|r| r.fingerprint.as_deref());
            if stored == Some(now.as_str()) {
                return Ok(None);
            }
            // Its steps are install's; the start says it in one line.
            let quiet = &mut std::io::sink();
            wire_and_record(harness, home, &bin, path, windows, &mut state, quiet).map(Some)
        });
        let (note, new) = match rewired {
            Ok(Some(rewired)) => rewired,
            Ok(None) => continue,
            Err(e) => {
                // The others are still rewired, and the asking step still runs.
                say_line(
                    out,
                    format!(
                        "plotkeeper: could not renew {}: {e}; run plotkeeper install {} to retry",
                        harness.label(),
                        harness.id()
                    ),
                );
                continue;
            }
        };
        say_line(
            out,
            format!(
                "plotkeeper: renewed {}, as plotkeeper's hooks for it changed",
                harness.label()
            ),
        );
        if let Some(note) = note {
            say(out, note);
        }
        if harness == Harness::Codex && new {
            // Codex skips a changed hook until it is trusted again.
            say_next(harness, out);
        }
    }
    Ok(())
}

/// Where OpenCode loads plotkeeper's plugin from: its user-level plugins folder.
fn opencode_plugin(home: &Path) -> PathBuf {
    home.join(".config/opencode/plugins")
        .join(format!("{NAME}.js"))
}

/// What install says when it writes OpenCode's plugin.
fn opencode_line(home: &Path) -> String {
    format!(
        "OpenCode: write plotkeeper's plugin to {}",
        opencode_plugin(home).display()
    )
}

/// The name of the backup of a `plotkeeper.js` that was not plotkeeper's.
const OPENCODE_BACKUP: &str = "opencode-plotkeeper.js";

/// Whether `file` is plotkeeper's OpenCode plugin for the binaries in `bin`, of this template or an older one: it runs
/// their hook.
fn opencode_ours(file: &Path, bin: &Path) -> bool {
    let Ok(hook) = render("const HOOK = \"__PLOTKEEPER_BIN__/plotkeeper-hook", bin) else {
        return false;
    };
    // Both spellings: `plotkeeper-hook` and, on Windows, `plotkeeper-hook.exe`.
    fs::read_to_string(file).is_ok_and(|text| {
        text.contains(&format!("{hook}\";")) || text.contains(&format!("{hook}.exe\";"))
    })
}

/// `plugin-opencode/plotkeeper.js` for the binaries in `bin`; on Windows it names `plotkeeper-hook.exe`.
fn opencode_js(bin: &Path, windows: bool) -> Result<String, String> {
    plugin_js(OPENCODE_PLUGIN_JS, bin, windows)
}

/// A plugin's JavaScript, whose `HOOK` ends in `/plotkeeper-hook";`, for the binaries in `bin`; on Windows it names
/// `plotkeeper-hook.exe`.
fn plugin_js(js: &str, bin: &Path, windows: bool) -> Result<String, String> {
    let text = render(js, bin)?;
    Ok(if windows {
        text.replace("/plotkeeper-hook\";", "/plotkeeper-hook.exe\";")
    } else {
        text
    })
}

/// Writes `plugin-opencode/plotkeeper.js` for the binaries in `bin` into OpenCode's plugins folder, which OpenCode
/// watches and reloads. The folders it makes, and a `plotkeeper.js` already there that is not plotkeeper's, are
/// recorded first, once, the file backed up, so uninstall leaves them as they were.
fn install_opencode(
    home: &Path,
    bin: &Path,
    windows: bool,
    state: &mut State,
    out: &mut dyn Write,
) -> Result<(), String> {
    let file = opencode_plugin(home);
    let dir = file.parent().unwrap_or(home);
    if state.opencode.is_none() {
        let mut made: Vec<PathBuf> = dir
            .ancestors()
            .take_while(|d| *d != home && !d.exists())
            .map(Path::to_path_buf)
            .collect();
        made.reverse();
        state.opencode = Some(OpencodeRecord {
            made,
            backed_up: false,
        });
        save(home, state)?;
    }
    // A file of the user's own, there before the first install or written over plotkeeper's since, is kept; one
    // backup only, so a second such file in a later install is replaced.
    let record = state.opencode.as_mut().ok_or("no OpenCode record")?;
    if !record.backed_up && file.exists() && !opencode_ours(&file, bin) {
        let backups = record_dir(home).join("backups");
        fs::create_dir_all(&backups)
            .map_err(|e| format!("could not make {}: {e}", backups.display()))?;
        fs::copy(&file, backups.join(OPENCODE_BACKUP))
            .map_err(|e| format!("could not back up {}: {e}", file.display()))?;
        record.backed_up = true;
        save(home, state)?;
    }
    fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    write_whole(&file, opencode_js(bin, windows)?)
        .map_err(|e| format!("could not write {}: {e}", file.display()))?;
    say(out, opencode_line(home));
    Ok(())
}

/// `plugin-qwen/qwen-extension.json` for the binaries in `bin`. On Windows each hook names `plotkeeper-hook.exe` and
/// starts it through Qwen Code's `args` form, which runs an executable with no shell (`docs/studio/research/windows.md`,
/// "D3"): no window, and no quoting of the path. Elsewhere it is the template as it is.
fn qwen_extension(bin: &Path, windows: bool) -> Result<String, String> {
    if !windows {
        return render(QWEN_EXTENSION_JSON, bin);
    }
    let mut template: Value =
        serde_json::from_str(QWEN_EXTENSION_JSON).map_err(|e| e.to_string())?;
    let hook = bin.join("plotkeeper-hook.exe").display().to_string();
    for entries in template["hooks"]
        .as_object_mut()
        .ok_or("expected Qwen hook events")?
        .values_mut()
    {
        for entry in entries.as_array_mut().ok_or("expected Qwen hook entries")? {
            for command in entry["hooks"]
                .as_array_mut()
                .ok_or("expected Qwen hook commands")?
            {
                command["command"] = hook.replace('/', "\\").into();
                command["args"] = serde_json::json!(["--agent", "qwen"]);
            }
        }
    }
    Ok(template.to_string())
}

/// `qwen extensions uninstall plotkeeper`, with the words of Qwen Code's `extensionManager.ts` for one it does not have.
fn uninstall_qwen(qwen: &Path) -> Result<(), String> {
    take_out(
        qwen,
        &["extensions".as_ref(), "uninstall".as_ref(), NAME.as_ref()],
        "Extension not found.",
    )
}

/// Renders `plugin-qwen/` for the binaries in `bin` into the data folder and installs it with `qwen extensions install
/// --consent`, which copies it into Qwen Code's own extension folder without a prompt; a second install replaces the
/// first, as Qwen Code refuses an extension already installed ("Please uninstall it first", `extensionManager.ts`).
/// plotkeeper opens no file of Qwen Code's.
fn install_qwen(
    home: &Path,
    bin: &Path,
    qwen: &Path,
    windows: bool,
    state: &mut State,
    out: &mut dyn Write,
) -> Result<(), String> {
    let dir = plugins_dir(home).join("qwen").join(NAME);
    fs::create_dir_all(&dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let file = dir.join("qwen-extension.json");
    fs::write(&file, qwen_extension(bin, windows)?)
        .map_err(|e| format!("could not write {}: {e}", file.display()))?;
    if state.qwen {
        // Once it is out, nothing is installed until the install below, so one that fails leaves uninstall nothing to
        // undo for Qwen Code. An uninstall that failed may have left it in, so the record stays.
        if uninstall_qwen(qwen).is_ok() {
            state.qwen = false;
            save(home, state)?;
        }
    }
    run(
        qwen,
        &[
            "extensions".as_ref(),
            "install".as_ref(),
            dir.as_os_str(),
            "--consent".as_ref(),
        ],
    )?;
    state.qwen = true;
    save(home, state)?;
    say(
        out,
        format!("Qwen Code: qwen extensions install {}", dir.display()),
    );
    Ok(())
}

/// Cline's plugin for the binaries in `bin`: each file by its path in its folder. On Windows the plugin names
/// `plotkeeper-hook.exe`.
fn cline_files(bin: &Path, windows: bool) -> Result<Vec<(String, String)>, String> {
    Ok(vec![
        ("package.json".into(), CLINE_PACKAGE_JSON.to_owned()),
        (
            "plotkeeper.js".into(),
            plugin_js(CLINE_PLUGIN_JS, bin, windows)?,
        ),
    ])
}

/// The folder in the data folder install renders Cline's plugin into.
fn cline_plugin(home: &Path) -> PathBuf {
    plugins_dir(home).join("cline").join(NAME)
}

fn cline_line(home: &Path) -> String {
    format!(
        "Cline: cline plugin install {}",
        cline_plugin(home).display()
    )
}

/// `cline plugin uninstall plotkeeper`, with Cline CLI 3.0.76's words for a plugin it does not have.
fn uninstall_cline(cline: &Path) -> Result<(), String> {
    take_out(
        cline,
        &["plugin".as_ref(), "uninstall".as_ref(), NAME.as_ref()],
        "No plugin found matching",
    )
}

/// Renders `plugin-cline/` for the binaries in `bin` into the data folder and installs it with `cline plugin
/// install`, which copies it into Cline's own plugin folder. An install of the same folder is taken out first: Cline
/// CLI 3.0.76 refuses to install over one. plotkeeper opens no file of Cline's (#371).
fn install_cline(
    home: &Path,
    bin: &Path,
    cline: &Path,
    windows: bool,
    state: &mut State,
    out: &mut dyn Write,
) -> Result<(), String> {
    let dir = cline_plugin(home);
    fs::create_dir_all(&dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    for (name, text) in cline_files(bin, windows)? {
        let file = dir.join(name);
        fs::write(&file, text).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    }
    // Every install, as a record lost with the data folder leaves Cline's copy behind. An uninstall that fails keeps
    // the record, so a later uninstall retries it.
    uninstall_cline(cline)?;
    state.cline = false;
    save(home, state)?;
    run(
        cline,
        &["plugin".as_ref(), "install".as_ref(), dir.as_os_str()],
    )?;
    state.cline = true;
    save(home, state)?;
    say(out, cline_line(home));
    Ok(())
}

/// Renders `plugin-copilot/` for the binaries in `bin` into the data folder and installs it with `copilot plugin
/// install`, which copies it into Copilot's own plugin folder; a second install replaces the first. plotkeeper opens
/// no file of Copilot's: `copilot` writes what it keeps of the install.
fn install_copilot(
    home: &Path,
    bin: &Path,
    copilot: &Path,
    windows: bool,
    state: &mut State,
    out: &mut dyn Write,
) -> Result<(), String> {
    let dir = plugins_dir(home).join("copilot").join(NAME);
    fs::create_dir_all(&dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    for (name, text) in copilot_files(bin, windows)? {
        let file = dir.join(name);
        fs::write(&file, text).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    }
    if state.copilot {
        // Already gone is fine: the install below puts it back. One that fails leaves uninstall nothing to undo.
        let gone = run(
            copilot,
            &["plugin".as_ref(), "uninstall".as_ref(), NAME.as_ref()],
        );
        state.copilot = gone.is_err();
        save(home, state)?;
    }
    run(
        copilot,
        &["plugin".as_ref(), "install".as_ref(), dir.as_os_str()],
    )?;
    state.copilot = true;
    save(home, state)?;
    say(
        out,
        format!("Copilot: copilot plugin install {}", dir.display()),
    );
    Ok(())
}

/// Copilot's plugin for the binaries in `bin`, each file by its name in the plugin's folder.
fn copilot_files(bin: &Path, windows: bool) -> Result<Vec<(String, String)>, String> {
    Ok(vec![
        ("plugin.json".into(), COPILOT_PLUGIN_JSON.to_owned()),
        ("hooks.json".into(), copilot_hooks(bin, windows)?),
    ])
}

/// `plugin-copilot/hooks.json` for the binaries in `bin`. On Windows each entry also gets a `powershell` field in
/// PowerShell's call form, which Copilot runs there: it would copy the shell-form `command` to it, where a quoted path
/// alone is a string and runs nothing. Elsewhere it is the template as it is.
fn copilot_hooks(bin: &Path, windows: bool) -> Result<String, String> {
    if !windows {
        return render(COPILOT_HOOKS_JSON, bin);
    }
    let mut template: Value =
        serde_json::from_str(COPILOT_HOOKS_JSON).map_err(|e| e.to_string())?;
    let call = format!("& \"{}plotkeeper-hook.exe\"", entry_bin(bin, windows));
    for entries in template["hooks"]
        .as_object_mut()
        .ok_or("expected Copilot hook events")?
        .values_mut()
    {
        for entry in entries
            .as_array_mut()
            .ok_or("expected Copilot hook entries")?
        {
            let (_, words) = entry["command"]
                .as_str()
                .and_then(|cmd| cmd.split_once("plotkeeper-hook\""))
                .ok_or("expected a quoted hook binary in the Copilot template")?;
            entry["powershell"] = format!("{call}{words}").into();
        }
    }
    render(&template.to_string(), bin)
}

/// Install's record of a hook file it edits itself, Codex's or Cursor's.
#[derive(Serialize, Deserialize)]
struct HookFileRecord {
    /// The file's text as install last wrote it.
    written: String,
    /// The file was there before install; its old bytes, without plotkeeper's entries, are in the file's backup.
    existed: bool,
    /// Install made the file's folder for it.
    made_dir: bool,
}

/// A harness's user-level hook file that install edits itself, as neither Codex nor Cursor has a command for its hooks:
/// plotkeeper's entries go in beside the user's own, and come out again at uninstall.
struct HookFile {
    /// The harness's name in what install prints.
    label: &'static str,
    file: PathBuf,
    /// The backup's file name in the record's `backups/`.
    backup: &'static str,
    /// plotkeeper's entries, with the binaries' path a placeholder.
    template: &'static str,
    /// Whether its commands run in PowerShell, as on native Windows.
    windows: bool,
    /// The file's content when install makes it.
    fresh: fn() -> Value,
}

/// `~/.codex/hooks.json`: one recording group per event (#359).
fn codex_file(home: &Path, windows: bool) -> HookFile {
    HookFile {
        label: "Codex",
        file: home.join(".codex").join("hooks.json"),
        backup: "codex-hooks.json",
        template: CODEX_HOOKS_JSON,
        windows,
        fresh: || Value::Object(Default::default()),
    }
}

/// `~/.cursor/hooks.json`, never a project's: one entry per event (#362).
fn cursor_file(home: &Path, windows: bool) -> HookFile {
    HookFile {
        label: "Cursor",
        file: home.join(".cursor").join("hooks.json"),
        backup: "cursor-hooks.json",
        template: CURSOR_HOOKS_JSON,
        windows,
        fresh: || serde_json::json!({ "version": 1 }),
    }
}

impl HookFile {
    fn shown(&self) -> std::path::Display<'_> {
        self.file.display()
    }

    /// The file's text; `None` when it is missing.
    fn read(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(&self.file) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!(
                "{}: could not read {}: {e}",
                self.label,
                self.shown()
            )),
        }
    }

    fn parse(&self, text: &str) -> Result<Value, String> {
        serde_json::from_str(text)
            .map_err(|e| format!("{}: could not read {}: {e}", self.label, self.shown()))
    }

    /// The events of hook file `hooks`, which must be an object whose `hooks`, if any, is an object of arrays.
    fn events<'a>(
        &self,
        hooks: &'a mut Value,
    ) -> Result<&'a mut serde_json::Map<String, Value>, String> {
        let bad = || {
            format!(
                "{0}: {1} is not a hook file {0} reads",
                self.label,
                self.shown()
            )
        };
        let events = hooks
            .as_object_mut()
            .ok_or_else(bad)?
            .entry("hooks")
            .or_insert_with(|| Value::Object(Default::default()))
            .as_object_mut()
            .ok_or_else(bad)?;
        if events.values().all(Value::is_array) {
            Ok(events)
        } else {
            Err(bad())
        }
    }

    /// plotkeeper's entries, rendered for the binaries in `bin`, by event.
    fn ours(&self, bin: &Path) -> Result<serde_json::Map<String, Value>, String> {
        let rendered: Value =
            serde_json::from_str(&render_entries(self.template, bin, self.windows)?)
                .map_err(|e| e.to_string())?;
        match rendered.get("hooks") {
            Some(Value::Object(events)) => Ok(events.clone()),
            _ => Err(format!(
                "{}: plotkeeper's hooks.json has no hooks",
                self.label
            )),
        }
    }

    /// `text` without plotkeeper's entries, any template's (#435); `text` itself, byte for byte, when it has none.
    // shortcut: a file that had some is written back with its keys sorted, as serde_json writes them.
    fn without_ours(&self, text: &str, bin: &Path) -> Result<String, String> {
        let mut hooks = self.parse(text)?;
        if !self.remove_ours(&mut hooks, bin)? {
            return Ok(text.to_owned());
        }
        Ok(serde_json::to_string_pretty(&hooks).map_err(|e| e.to_string())? + "\n")
    }

    /// Takes plotkeeper's entries out of `hooks`: those whose command names `bin`, whatever template wrote them, so a
    /// rewire leaves no stale entry (#434, "The fingerprint"). An event left empty goes. Whether any was taken out.
    fn remove_ours(&self, hooks: &mut Value, bin: &Path) -> Result<bool, String> {
        let bin = entry_bin(bin, self.windows);
        let names_bin = |handler: &Value| {
            handler
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(|c| c.contains(&bin))
        };
        // Cursor's entry is a handler; Codex's is a group of handlers.
        let ours = |entry: &Value| {
            names_bin(entry)
                || entry
                    .get("hooks")
                    .and_then(Value::as_array)
                    .is_some_and(|handlers| handlers.iter().any(names_bin))
        };
        let events = self.events(hooks)?;
        let mut removed = false;
        events.retain(|_, entries| {
            let entries = entries.as_array_mut().expect("checked to be an array");
            let before = entries.len();
            entries.retain(|entry| !ours(entry));
            removed |= entries.len() != before;
            entries.len() == before || !entries.is_empty()
        });
        Ok(removed)
    }

    /// Puts plotkeeper's current entries beside the user's own, in place of any it had there. Before the first install, and before one that finds
    /// the file changed since install last wrote it, the file is backed up without plotkeeper's entries, so uninstall
    /// gives back the user's latest hooks.
    // shortcut: the file is written back with its keys sorted, as serde_json writes them; uninstall restores its bytes.
    fn install(
        &self,
        home: &Path,
        bin: &Path,
        state: &mut State,
        record: fn(&mut State) -> &mut Option<HookFileRecord>,
        out: &mut dyn Write,
    ) -> Result<(), String> {
        let dir = self.file.parent().unwrap_or(home);
        let old = self.read()?;
        let mut hooks = match &old {
            Some(text) => self.parse(text)?,
            None => (self.fresh)(),
        };
        self.remove_ours(&mut hooks, bin)?;
        let events = self.events(&mut hooks)?;
        for (event, ours) in self.ours(bin)? {
            let entries = events
                .entry(event)
                .or_insert_with(|| Value::Array(Vec::new()));
            let entries = entries.as_array_mut().expect("checked to be an array");
            entries.extend(ours.as_array().into_iter().flatten().cloned());
        }
        let text = serde_json::to_string_pretty(&hooks).map_err(|e| e.to_string())? + "\n";
        let changed = record(state)
            .as_ref()
            .is_none_or(|r| old.as_deref() != Some(r.written.as_str()));
        if changed {
            if let Some(old) = &old {
                let backups = record_dir(home).join("backups");
                fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
                fs::write(backups.join(self.backup), self.without_ours(old, bin)?)
                    .map_err(|e| format!("could not back up {}: {e}", self.shown()))?;
            }
            let made_dir = record(state).as_ref().map_or(!dir.is_dir(), |r| r.made_dir);
            *record(state) = Some(HookFileRecord {
                written: String::new(),
                existed: old.is_some(),
                // A second install keeps knowing the folder was install's.
                made_dir,
            });
            save(home, state)?;
        }
        fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
        write_whole(&self.file, &text)
            .map_err(|e| format!("could not write {}: {e}", self.shown()))?;
        if let Some(record) = record(state).as_mut() {
            record.written = text;
        }
        save(home, state)?;
        say(
            out,
            format!(
                "{}: added plotkeeper's hooks to {}",
                self.label,
                self.shown()
            ),
        );
        Ok(())
    }

    /// Takes install's change back: the file as it was when it is as install left it, else the file without
    /// plotkeeper's entries.
    fn uninstall(
        &self,
        home: &Path,
        record: &HookFileRecord,
        bin: &Path,
        out: &mut dyn Write,
    ) -> Result<(), String> {
        let Some(now) = self.read()? else {
            return Ok(());
        };
        if now == record.written {
            if record.existed {
                let old = fs::read(record_dir(home).join("backups").join(self.backup))
                    .map_err(|e| format!("could not read the backup of {}: {e}", self.shown()))?;
                write_whole(&self.file, old)
                    .map_err(|e| format!("could not write {}: {e}", self.shown()))?;
            } else {
                fs::remove_file(&self.file)
                    .map_err(|e| format!("could not remove {}: {e}", self.shown()))?;
                if record.made_dir {
                    // Best effort: a folder that is not empty stays.
                    fs::remove_dir(self.file.parent().unwrap_or(home)).ok();
                }
            }
            say(
                out,
                format!("{}: {} put back as it was", self.label, self.shown()),
            );
            return Ok(());
        }
        let text = self.without_ours(&now, bin)?;
        if text != now {
            write_whole(&self.file, text)
                .map_err(|e| format!("could not write {}: {e}", self.shown()))?;
        }
        say(
            out,
            format!(
                "{}: {} changed since install, so only plotkeeper's hooks were taken out of it",
                self.label,
                self.shown()
            ),
        );
        Ok(())
    }
}

/// `plotkeeper uninstall` for `home`, with the harnesses found on `path`: undoes what install recorded, restores its
/// backups, and removes the data folder's `bin/`, the rendered plugins and the record. Prints each step to `out`. Every
/// recorded step runs: one that fails, such as a harness's CLI no longer on the PATH, is said and stays recorded, with
/// everything in the data folder kept, so running uninstall again retries only the steps that failed.
pub fn uninstall(home: &Path, path: Option<&OsStr>, out: &mut dyn Write) -> Result<(), String> {
    uninstall_with(home, path, out, || 0)
}

/// Count the command's saved-diff failures alongside the wiring failures. Only a wiring
/// failure needs the install backups, and neither step prevents the other from running.
pub fn uninstall_with(
    home: &Path,
    path: Option<&OsStr>,
    out: &mut dyn Write,
    diffs: impl FnOnce() -> usize,
) -> Result<(), String> {
    let wiring = unwire(home, path, cfg!(windows), out);
    let failed = diffs() + wiring?;
    if failed == 0 {
        Ok(())
    } else {
        Err(format!(
            "{failed} step(s) failed, said above. Run `plotkeeper uninstall` again to retry them"
        ))
    }
}

/// `plotkeeper uninstall` for the harnesses `names` alone: undoes what install recorded for each, and records it as
/// declined, so a start neither wires it nor asks about it. The other harnesses, the data folder's `bin/` and `plugins/`,
/// the record and the saved diffs stay. A harness that is not wired is said and is left as it is. A step that fails is
/// said and stays recorded, as in [`uninstall`], so the same command retries it.
pub fn uninstall_named(
    home: &Path,
    path: Option<&OsStr>,
    names: &[Harness],
    out: &mut dyn Write,
) -> Result<(), String> {
    let _held = hold_record(home, out);
    let mut state = load(home)?.unwrap_or_default();
    let (wired, not): (Vec<_>, Vec<_>) = names.iter().copied().partition(|h| h.to_undo(&state));
    for harness in not {
        say(out, format!("{}: not connected", harness.label()));
    }
    if wired.is_empty() {
        return Ok(());
    }
    // First, so an uninstall that stops or fails partway is not wired again by a start.
    for harness in &wired {
        let id = harness.id().to_owned();
        state.harnesses.insert(id, HarnessRecord::DECLINED);
    }
    save(home, &state)?;
    let mut undo = Undo::new(home, path, cfg!(windows), state, out);
    let (mut gone, mut failed) = (Vec::new(), Vec::new());
    for harness in wired {
        let before = undo.failed;
        undo.harness(harness);
        save(home, &undo.state)?;
        if undo.failed == before {
            gone.push(harness);
        } else {
            failed.push(harness);
        }
    }
    if !gone.is_empty() {
        say_line(
            undo.out,
            format!(
                "Disconnected: {}. A session that is open now may still be recorded until it ends. To connect {} again: plotkeeper install {}",
                labels(&gone),
                it_or_them(&gone),
                ids(&gone)
            ),
        );
    }
    if failed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "could not disconnect {}; run plotkeeper uninstall {} to retry",
        labels(&failed),
        ids(&failed)
    ))
}

/// [`uninstall`] for entries rendered for native Windows, or not.
fn unwire(
    home: &Path,
    path: Option<&OsStr>,
    windows: bool,
    out: &mut dyn Write,
) -> Result<usize, String> {
    let _held = hold_record(home, out);
    let Some(mut state) = load(home)? else {
        say(out, "no agent is connected, so there is nothing to undo");
        return Ok(0);
    };
    // Every answer is forgotten, so the next start asks again as on a first run.
    state.harnesses.clear();
    let mut undo = Undo::new(home, path, windows, state, out);
    for harness in [
        Harness::Codex,
        Harness::Cursor,
        Harness::Copilot,
        Harness::Qwen,
        Harness::Opencode,
        Harness::Cline,
        Harness::Agy,
        Harness::Claude,
    ] {
        undo.harness(harness);
    }
    if OLD_APP_SETUP {
        undo.zshrc();
        undo.zshrc_edits();
    }
    let Undo {
        out,
        bin,
        state,
        failed,
        ..
    } = undo;
    if failed > 0 {
        // The hooks of a harness not undone still run the binaries, and a rerun needs the backups.
        save(home, &state)?;
        return Ok(failed);
    }
    let mut gone = vec![bin, plugins_dir(home)];
    if state.zshrc.is_some() || state.zshrc_edits.is_some() {
        save(home, &state)?;
    } else {
        gone.push(record_dir(home));
    }
    for dir in gone {
        #[cfg(windows)]
        if dir == studio_hook::bin_dir(home) && dir.is_dir() && !dir.is_symlink() {
            let left = hook_copies::remove_for_uninstall(&dir)
                .map_err(|e| format!("could not remove {}: {e}", dir.display()))?;
            if !left.is_empty() {
                for path in left {
                    say(
                        out,
                        format!("delete {} after its session ends", path.display()),
                    );
                }
                continue;
            }
        }
        match fs::remove_dir_all(&dir) {
            Ok(()) => say(out, format!("removed {}", dir.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not remove {}: {e}", dir.display())),
        }
    }
    // A data folder install made and left empty goes too.
    let data = studio_hook::data_dir(home);
    fs::remove_dir(&data).ok();
    // Uninstall keeps what was recorded, and cannot remove the package it runs from: it says both.
    let kept_history = data.exists();
    #[cfg(windows)]
    let kept_history = kept_history
        && fs::read_dir(&data)
            .is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| e.file_name() != "bin")));
    if kept_history {
        say(
            out,
            format!(
                "your recorded history stays in {}; delete that folder to remove it too",
                data.display()
            ),
        );
    }
    say(
        out,
        "if you installed plotkeeper with npm i -g, remove it with: npm uninstall -g plotkeeper",
    );
    Ok(0)
}

/// One uninstall's steps: each undoes one thing the record holds and clears it from `state` once
/// done, or says why it failed and counts it, leaving it recorded for a rerun.
struct Undo<'a> {
    home: &'a Path,
    path: Option<&'a OsStr>,
    windows: bool,
    out: &'a mut dyn Write,
    /// Where install kept the files it replaced.
    backups: PathBuf,
    bin: PathBuf,
    state: State,
    failed: usize,
}

impl<'a> Undo<'a> {
    fn new(
        home: &'a Path,
        path: Option<&'a OsStr>,
        windows: bool,
        state: State,
        out: &'a mut dyn Write,
    ) -> Undo<'a> {
        Undo {
            home,
            path,
            windows,
            out,
            backups: record_dir(home).join("backups"),
            bin: studio_hook::bin_dir(home),
            state,
            failed: 0,
        }
    }

    fn fail(&mut self, e: String) {
        say(self.out, format!("failed: {e}"));
        self.failed += 1;
    }

    /// The steps of one harness.
    fn harness(&mut self, harness: Harness) {
        match harness {
            Harness::Claude => self.claude(),
            Harness::Agy => self.agy(),
            Harness::Codex => self.codex(),
            Harness::Cursor => self.cursor(),
            Harness::Copilot => self.copilot(),
            Harness::Qwen => self.qwen(),
            Harness::Opencode => self.opencode(),
            Harness::Cline => self.cline(),
        }
    }

    /// Codex's hooks file.
    fn codex(&mut self) {
        let Some(codex) = &self.state.codex else {
            return;
        };
        let file = codex_file(self.home, self.windows);
        match file.uninstall(self.home, codex, &self.bin, self.out) {
            Ok(()) => self.state.codex = None,
            Err(e) => self.fail(e),
        }
    }

    /// Cursor's hooks file.
    fn cursor(&mut self) {
        let Some(cursor) = &self.state.cursor else {
            return;
        };
        let file = cursor_file(self.home, self.windows);
        match file.uninstall(self.home, cursor, &self.bin, self.out) {
            Ok(()) => self.state.cursor = None,
            Err(e) => self.fail(e),
        }
    }

    fn copilot(&mut self) {
        if !self.state.copilot {
            return;
        }
        let done = on_path("copilot", self.path)
            .ok_or_else(|| {
                "Copilot: `copilot` not found, so its plugin cannot be uninstalled".to_owned()
            })
            .and_then(|copilot| {
                // Copilot CLI 1.0.129's words.
                take_out(
                    &copilot,
                    &["plugin".as_ref(), "uninstall".as_ref(), NAME.as_ref()],
                    r#"Plugin "plotkeeper" is not installed"#,
                )
            });
        match done {
            Ok(()) => {
                say(
                    self.out,
                    format!("Copilot: copilot plugin uninstall {NAME}"),
                );
                self.state.copilot = false;
            }
            Err(e) => self.fail(e),
        }
    }

    fn qwen(&mut self) {
        if !self.state.qwen {
            return;
        }
        let done = on_path("qwen", self.path)
            .ok_or_else(|| {
                "Qwen Code: `qwen` not found, so its extension cannot be uninstalled".to_owned()
            })
            .and_then(|qwen| uninstall_qwen(&qwen));
        match done {
            Ok(()) => {
                say(
                    self.out,
                    format!("Qwen Code: qwen extensions uninstall {NAME}"),
                );
                self.state.qwen = false;
            }
            Err(e) => self.fail(e),
        }
    }

    /// OpenCode's plugin file, and the folders install made for it, when nothing else is in them.
    fn opencode(&mut self) {
        let Some((made, backed_up)) =
            (self.state.opencode.as_ref()).map(|r| (r.made.clone(), r.backed_up))
        else {
            return;
        };
        let file = opencode_plugin(self.home);
        let backup = self.backups.join(OPENCODE_BACKUP);
        let restore = backed_up && backup.exists();
        if opencode_ours(&file, &self.bin) {
            let done = if restore {
                fs::copy(&backup, &file).map(|_| ())
            } else {
                fs::remove_file(&file)
            };
            if let Err(e) = done {
                return self.fail(format!("could not put back {}: {e}", file.display()));
            }
            say(
                self.out,
                format!("OpenCode: removed plotkeeper's {}", file.display()),
            );
        } else if restore && file.exists() {
            // Both are the user's: the one there now, and the one install backed up, which is not dropped.
            return self.fail(format!(
                "OpenCode: {} is not plotkeeper's now, and install kept your earlier one at {}; move one of them and run uninstall again",
                file.display(),
                backup.display()
            ));
        } else if file.exists() {
            say(
                self.out,
                format!(
                    "OpenCode: {} is not plotkeeper's now, so it is left as it is",
                    file.display()
                ),
            );
        } else if restore && let Err(e) = fs::copy(&backup, &file) {
            return self.fail(format!("could not put back {}: {e}", file.display()));
        }
        fs::remove_file(&backup).ok();
        for dir in made.iter().rev() {
            // A folder that holds something else stays.
            fs::remove_dir(dir).ok();
        }
        self.state.opencode = None;
    }

    /// Cline's plugin, by `cline plugin uninstall`.
    fn cline(&mut self) {
        if !self.state.cline {
            return;
        }
        let done = on_path("cline", self.path)
            .ok_or_else(|| {
                "Cline: `cline` not found, so its plugin cannot be uninstalled".to_owned()
            })
            .and_then(|cline| uninstall_cline(&cline));
        match done {
            Ok(()) => {
                say(self.out, format!("Cline: cline plugin uninstall {NAME}"));
                self.state.cline = false;
            }
            Err(e) => self.fail(e),
        }
    }

    /// agy's plugin, and the plugins of the same name install moved aside.
    fn agy(&mut self) {
        if !self.state.agy && self.state.agy_backups.is_empty() {
            return;
        }
        let Some(agy) = on_path("agy", self.path) else {
            self.fail(
                "Antigravity CLI: `agy` not found, so its plugin cannot be uninstalled".into(),
            );
            return;
        };
        if self.state.agy {
            match agy_plugin::uninstall(&agy, agy_plugin::NAME, self.home) {
                Ok(()) => {
                    say(
                        self.out,
                        format!("Antigravity CLI: agy plugin uninstall {}", agy_plugin::NAME),
                    );
                    self.state.agy = false;
                }
                // As after an install that failed.
                Err(_) if !agy_plugin::installed(self.home, agy_plugin::NAME).exists() => {
                    self.state.agy = false;
                }
                Err(e) => self.fail(e),
            }
        }
        let mut left = Vec::new();
        for name in std::mem::take(&mut self.state.agy_backups) {
            if self.state.agy && name == agy_plugin::NAME {
                // plotkeeper's own is still in its place, so the rerun would take this one out.
                left.push(name);
                continue;
            }
            match agy_plugin::install(&agy, &self.backups.join("agy").join(&name), self.home) {
                Ok(()) => say(
                    self.out,
                    format!("Antigravity CLI: put back the plugin `{name}`"),
                ),
                Err(e) => {
                    self.fail(e);
                    left.push(name);
                }
            }
        }
        self.state.agy_backups = left;
    }

    /// Claude Code's plugin, then its marketplace.
    fn claude(&mut self) {
        if !self.state.claude {
            return;
        }
        let Some(claude) = on_path("claude", self.path) else {
            self.fail(
                "Claude Code: `claude` not found, so its plugin cannot be uninstalled".into(),
            );
            return;
        };
        if !self.state.claude_plugin_gone {
            // Claude Code 2.1.357's words, here and below.
            match take_out(
                &claude,
                &["plugin".as_ref(), "uninstall".as_ref(), CLAUDE_ID.as_ref()],
                r#"Plugin "plotkeeper@plotkeeper" not found in installed plugins"#,
            ) {
                Ok(()) => {
                    say(
                        self.out,
                        format!("Claude Code: claude plugin uninstall {CLAUDE_ID}"),
                    );
                    self.state.claude_plugin_gone = true;
                }
                Err(e) => self.fail(e),
            }
        }
        if self.state.claude_plugin_gone {
            match take_out(
                &claude,
                &[
                    "plugin".as_ref(),
                    "marketplace".as_ref(),
                    "remove".as_ref(),
                    NAME.as_ref(),
                ],
                "Marketplace 'plotkeeper' not found",
            ) {
                Ok(()) => {
                    say(
                        self.out,
                        format!("Claude Code: claude plugin marketplace remove {NAME}"),
                    );
                    self.state.claude = false;
                    self.state.claude_plugin_gone = false;
                }
                Err(e) => self.fail(e),
            }
        }
    }

    /// The `~/.zshrc` install wrote whole, put back from its backup while it is as install left it.
    fn zshrc(&mut self) {
        let Some(written) = &self.state.zshrc else {
            return;
        };
        let zshrc = self.home.join(".zshrc");
        let backup = self.backups.join("zshrc");
        if fs::read_to_string(&zshrc).is_ok_and(|now| &now == written) {
            let put_back = fs::read(&backup)
                .map_err(|e| format!("could not read the backup of ~/.zshrc: {e}"))
                .and_then(|old| {
                    write_whole(&zshrc, old).map_err(|e| format!("could not write ~/.zshrc: {e}"))
                });
            match put_back.and_then(|()| {
                fs::remove_file(&backup)
                    .map_err(|e| format!("could not delete the backup of ~/.zshrc: {e}"))
            }) {
                Ok(()) => {
                    say(self.out, "~/.zshrc: put back as it was");
                    self.state.zshrc = None;
                }
                Err(e) => self.fail(e),
            }
        } else {
            // Not a failure: only the backup of `~/.zshrc` is left to give back, so the record stays for it.
            say(
                self.out,
                format!(
                    "~/.zshrc changed since install, so it is left as it is; its old copy is {}",
                    backup.display()
                ),
            );
        }
    }

    /// The lines install removed from `~/.zshrc`, put back where they were.
    fn zshrc_edits(&mut self) {
        let Some(record) = &self.state.zshrc_edits else {
            return;
        };
        let zshrc = self.home.join(".zshrc");
        let put_back = fs::read_to_string(&zshrc)
            .ok()
            .and_then(|now| with_removed_lines(&now, record));
        match put_back {
            Some(text) => match write_whole(&zshrc, text) {
                Ok(()) => {
                    say(self.out, "~/.zshrc: put back as it was");
                    self.state.zshrc_edits = None;
                }
                Err(e) => self.fail(format!("could not write ~/.zshrc: {e}")),
            },
            None => {
                // Not a failure: only these lines are left to give back, so the record stays for them.
                let lines: String = record
                    .edits
                    .iter()
                    .flat_map(|e| e.removed.iter().map(String::as_str))
                    .collect();
                say(
                    self.out,
                    format!(
                        "~/.zshrc changed since install, so it is left as it is; the lines install removed were:\n{}",
                        lines.trim_end()
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_plugin_preserves_the_hook_template_in_both_command_forms() {
        for (windows, bin) in [(false, "/Agent Tools/bin"), (true, r"C:\Agent Tools\bin")] {
            let files = claude_files(Path::new(bin), windows).unwrap();
            let (_, hooks) = files
                .iter()
                .find(|(name, _)| name.ends_with("/hooks/hooks.json"))
                .unwrap();
            if !windows {
                assert_eq!(hooks, &HOOKS_JSON.replace(PLACEHOLDER, bin));
                continue;
            }
            // Translate just the two exec fields back to the template's shell string. Comparing the
            // entire document also checks every event, group, entry and unrelated field.
            let mut actual: Value = serde_json::from_str(hooks).unwrap();
            let mut binaries = std::collections::BTreeSet::new();
            for groups in actual["hooks"].as_object_mut().unwrap().values_mut() {
                for group in groups.as_array_mut().unwrap() {
                    for entry in group["hooks"].as_array_mut().unwrap() {
                        let command = entry["command"].as_str().unwrap();
                        assert!(command.starts_with(r"C:\Agent Tools\bin\"), "{command}");
                        let name = command
                            .strip_prefix(r"C:\Agent Tools\bin\")
                            .unwrap()
                            .strip_suffix(".exe")
                            .unwrap()
                            .to_owned();
                        binaries.insert(name.clone());
                        let args = entry.as_object_mut().unwrap().remove("args").unwrap();
                        assert_eq!(args, serde_json::json!(["--agent", "claude"]));
                        entry["command"] =
                            format!("\"{PLACEHOLDER}/{name}\" --agent claude").into();
                    }
                }
            }
            assert_eq!(
                binaries.into_iter().collect::<Vec<_>>(),
                ["plotkeeper-answer", "plotkeeper-hook"]
            );
            assert_eq!(actual, serde_json::from_str::<Value>(HOOKS_JSON).unwrap());
        }
    }

    /// Every command in `events`, a hook file's `hooks`: Cursor's entries are handlers, Codex's are groups of them.
    fn commands(events: &mut serde_json::Map<String, Value>) -> Vec<&mut Value> {
        let entries = events
            .values_mut()
            .flat_map(|e| e.as_array_mut().unwrap().iter_mut());
        entries
            .flat_map(|entry| match entry.get("hooks") {
                Some(_) => entry["hooks"].as_array_mut().unwrap().iter_mut(),
                None => std::slice::from_mut(entry).iter_mut(),
            })
            .map(|handler| &mut handler["command"])
            .collect()
    }

    #[test]
    fn codex_and_cursor_entries_call_the_hook_in_the_platforms_shell() {
        for (windows, bin, hook) in [
            (
                false,
                "/Agent Tools/$bin",
                r#""/Agent Tools/$bin/plotkeeper-hook""#,
            ),
            (
                true,
                r"C:\Agent Tools\bin",
                r#"& "C:\Agent Tools\bin\plotkeeper-hook.exe""#,
            ),
            (
                true,
                "C:\\$HOME `n \u{201c}x\u{201d}\\bin",
                "& \"C:\\`$HOME ``n `\u{201c}x`\u{201d}\\bin\\plotkeeper-hook.exe\"",
            ),
        ] {
            let home = Path::new("/home");
            for (file, agent) in [
                (codex_file(home, windows), "codex"),
                (cursor_file(home, windows), "cursor"),
            ] {
                let mut ours = file.ours(Path::new(bin)).unwrap();
                for command in commands(&mut ours) {
                    assert_eq!(*command, format!("{hook} --agent {agent}"));
                    *command = format!("\"{PLACEHOLDER}/plotkeeper-hook\" --agent {agent}").into();
                }
                // Nothing but the commands differs from the template.
                let template: Value = serde_json::from_str(file.template).unwrap();
                assert_eq!(Value::Object(ours), template["hooks"]);
            }
        }
    }

    #[test]
    fn copilots_windows_entry_adds_a_powershell_call_and_its_other_entry_is_the_template() {
        let template: Value = serde_json::from_str(COPILOT_HOOKS_JSON).unwrap();
        for (windows, bin, powershell) in [
            (false, "/Agent Tools/$bin", None),
            (
                true,
                "C:\\Agent Tools\\$h`ome",
                Some("& \"C:\\Agent Tools\\`$h``ome\\plotkeeper-hook.exe\""),
            ),
        ] {
            let text = copilot_hooks(Path::new(bin), windows).unwrap();
            if !windows {
                // Byte for byte what nobody is asked again for.
                assert_eq!(text, COPILOT_HOOKS_JSON.replace(PLACEHOLDER, bin));
            }
            let mut hooks: Value = serde_json::from_str(&text).unwrap();
            let mut count = 0;
            for (event, entries) in hooks["hooks"].as_object_mut().unwrap() {
                for entry in entries.as_array_mut().unwrap() {
                    count += 1;
                    let want = powershell.map(|p| format!("{p} --agent copilot --event {event}"));
                    assert_eq!(
                        entry.get("powershell").and_then(Value::as_str),
                        want.as_deref()
                    );
                    entry.as_object_mut().unwrap().remove("powershell");
                    let command = entry["command"].as_str().unwrap();
                    assert!(command.contains(&format!("--agent copilot --event {event}")));
                }
            }
            assert_eq!(count, 8);
            // Nothing but the added field differs from the template, once the placeholder is filled.
            let filled = COPILOT_HOOKS_JSON.replace(PLACEHOLDER, &bin.replace('\\', "\\\\"));
            assert_eq!(hooks, serde_json::from_str::<Value>(&filled).unwrap());
        }
        assert_eq!(template["hooks"].as_object().unwrap().len(), 8);
    }

    #[test]
    fn qwens_windows_extension_starts_the_hook_through_args_and_its_other_entry_is_the_template() {
        for (windows, bin) in [
            (false, "/Agent Tools/$bin"),
            (true, "C:\\Agent Tools\\$h`ome"),
        ] {
            let text = qwen_extension(Path::new(bin), windows).unwrap();
            if !windows {
                // Byte for byte what nobody is asked again for.
                assert_eq!(text, QWEN_EXTENSION_JSON.replace(PLACEHOLDER, bin));
                continue;
            }
            let mut count = 0;
            let mut extension: Value = serde_json::from_str(&text).unwrap();
            for entries in extension["hooks"].as_object_mut().unwrap().values_mut() {
                for command in entries[0]["hooks"].as_array_mut().unwrap() {
                    count += 1;
                    assert_eq!(command["command"], format!("{bin}\\plotkeeper-hook.exe"));
                    assert_eq!(command["args"], serde_json::json!(["--agent", "qwen"]));
                    // Nothing but the two fields differs from the template.
                    command["command"] = "-".into();
                    command.as_object_mut().unwrap().remove("args");
                }
            }
            assert_eq!(count, 10);
            let mut template: Value = serde_json::from_str(QWEN_EXTENSION_JSON).unwrap();
            for entries in template["hooks"].as_object_mut().unwrap().values_mut() {
                entries[0]["hooks"][0]["command"] = "-".into();
            }
            assert_eq!(extension, template);
        }
    }

    #[test]
    fn opencodes_plugin_names_the_platforms_hook_hides_its_window_and_is_ours_in_either_spelling() {
        for (windows, bin, hook) in [
            (
                false,
                "/Agent Tools/$bin",
                "/Agent Tools/$bin/plotkeeper-hook\";",
            ),
            (
                true,
                "C:\\Agent Tools\\$b`in",
                "C:\\\\Agent Tools\\\\$b`in/plotkeeper-hook.exe\";",
            ),
        ] {
            let text = opencode_js(Path::new(bin), windows).unwrap();
            assert!(text.contains(&format!("const HOOK = \"{hook}")), "{text}");
            assert!(text.contains("windowsHide: true"), "{text}");
            assert!(!text.contains(PLACEHOLDER), "{text}");
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("plotkeeper.js");
            // Rendered for either platform, by this plotkeeper or an older one, the file is ours.
            for ours in [text.clone(), text.replace(".exe", "")] {
                fs::write(&file, ours).unwrap();
                assert!(opencode_ours(&file, Path::new(bin)));
            }
            fs::write(&file, text.replace("plotkeeper-hook", "other")).unwrap();
            assert!(!opencode_ours(&file, Path::new(bin)));
        }
    }

    #[test]
    fn clines_plugin_names_the_platforms_hook_and_hides_its_window() {
        for (windows, bin, hook) in [
            (
                false,
                "/Agent Tools/$bin",
                "/Agent Tools/$bin/plotkeeper-hook\";",
            ),
            (
                true,
                "C:\\Agent Tools\\$b`in",
                "C:\\\\Agent Tools\\\\$b`in/plotkeeper-hook.exe\";",
            ),
        ] {
            let files = cline_files(Path::new(bin), windows).unwrap();
            let text = &files
                .iter()
                .find(|(name, _)| name == "plotkeeper.js")
                .unwrap()
                .1;
            assert!(text.contains(&format!("const HOOK = \"{hook}")), "{text}");
            assert!(text.contains("windowsHide: true"), "{text}");
            assert!(!text.contains(PLACEHOLDER), "{text}");
        }
    }

    /// A scratch home whose name has a space and a `$`, and a folder with the hook binaries and the fake `agent`.
    fn machine(
        agent: &str,
        behaviour: &studio_test_support::fake::Behaviour,
    ) -> (tempfile::TempDir, PathBuf, PathBuf) {
        // Keep the data folder under the scratch home even when the user has set XDG_DATA_HOME.
        #[cfg(target_os = "linux")]
        // SAFETY: nextest runs each test in its own process, before any thread or fake starts.
        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
        let root = tempfile::tempdir().unwrap();
        let (home, tools) = (root.path().join("my $home"), root.path().join("tools"));
        fs::create_dir(&home).unwrap();
        fs::create_dir(&tools).unwrap();
        for name in studio_hook::HOOK_BINARIES {
            fs::write(tools.join(name), name).unwrap();
        }
        studio_test_support::fake::fake(&tools, agent, behaviour);
        (root, home, tools)
    }

    #[test]
    fn codex_and_cursor_entries_of_either_platform_are_replaced_and_removed_beside_the_users_own() {
        let agents = [(Harness::Codex, "Stop"), (Harness::Cursor, "stop")];
        for (harness, stop, windows) in agents
            .into_iter()
            .flat_map(|(h, s)| [(h, s, false), (h, s, true)])
        {
            let (_root, home, tools) = machine(harness.id(), &Default::default());
            let path = Some(tools.as_os_str());
            let row = format!("{}, windows {windows}", harness.label());
            let file = match harness {
                Harness::Cursor => cursor_file(&home, windows),
                _ => codex_file(&home, windows),
            };
            let own = |event: &str, command: &str| {
                let mut hooks = fs::read_to_string(&file.file)
                    .map_or(serde_json::json!({}), |text| {
                        serde_json::from_str(&text).unwrap()
                    });
                let handler = serde_json::json!({ "type": "command", "command": command });
                let entry = match harness {
                    Harness::Cursor => handler,
                    _ => serde_json::json!({ "hooks": [handler] }),
                };
                match hooks["hooks"][event].as_array_mut() {
                    Some(entries) => entries.push(entry),
                    None => hooks["hooks"][event] = serde_json::json!([entry]),
                }
                fs::write(&file.file, hooks.to_string()).unwrap();
            };
            let found = || -> Vec<String> {
                let text = fs::read_to_string(&file.file).unwrap();
                let mut hooks: Value = serde_json::from_str(&text).unwrap();
                let mut found: Vec<_> = commands(hooks["hooks"].as_object_mut().unwrap())
                    .into_iter()
                    .map(|c| c.as_str().unwrap().to_owned())
                    .collect();
                found.sort();
                found
            };
            fs::create_dir(file.file.parent().unwrap()).unwrap();
            own(stop, "echo mine");
            let mut wired = file.ours(&studio_hook::bin_dir(&home)).unwrap();
            let mut wired: Vec<_> = commands(&mut wired)
                .into_iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .chain(["echo mine".to_owned()])
                .collect();
            wired.sort();

            for install in ["first", "second"] {
                let wired_now = wire(
                    &home,
                    &tools,
                    path,
                    &[harness],
                    windows,
                    &mut std::io::sink(),
                );
                assert_eq!(wired_now.unwrap().failed, [], "{row}");
                assert_eq!(found(), wired, "{row}, {install} install");
            }

            // As an older template left it.
            let old = fs::read_to_string(&file.file)
                .unwrap()
                .replace(" --agent ", " --old --agent ");
            fs::write(&file.file, &old).unwrap();
            let mut state = load(&home).unwrap().unwrap();
            let record = match harness {
                Harness::Cursor => &mut state.cursor,
                _ => &mut state.codex,
            };
            record.as_mut().unwrap().written = old;
            state.harnesses.get_mut(harness.id()).unwrap().fingerprint = None;
            save(&home, &state).unwrap();
            let mut out = Vec::new();
            wire_on_start(&home, &tools, path, "", windows, None, &mut out).unwrap();
            let said = String::from_utf8(out).unwrap();
            assert!(
                said.contains(&format!("renewed {}", harness.label())),
                "{row}: {said}"
            );
            assert_eq!(found(), wired, "{row}, rewired");

            own("sessionStart", "echo later");
            unwire(&home, path, windows, &mut std::io::sink()).unwrap();
            assert_eq!(found(), ["echo later", "echo mine"], "{row}, uninstalled");
        }
    }

    #[test]
    fn an_agent_below_its_minimum_version_is_told_of_and_only_claude_code_on_windows_is_not_wired()
    {
        use Harness::{Agy, Claude, Codex};
        use studio_test_support::fake::{Behaviour, calls, fake, fake_by_args};
        let claude_old = "version 2.1.138 is too old for plotkeeper's hooks on Windows, which need 2.1.139 or later; to update: claude update";
        let claude_unread = "Claude Code: could not read its version; plotkeeper's hooks on Windows need 2.1.139 or later";
        let agy_old = "Antigravity CLI 1.5.21 is connected, but too old for all of plotkeeper: its subagents under the session that started them need 1.5.22 or later, a subagent's approvals need 1.5.28 or later; to update: agy update";
        let agy_at_first = "Antigravity CLI 1.5.22 is connected, but too old for all of plotkeeper: a subagent's approvals need 1.5.28 or later; to update: agy update";
        let agy_unread = "Antigravity CLI: could not read its version; its subagents under the session that started them need 1.5.22 or later, a subagent's approvals need 1.5.28 or later; to update: agy update";
        let codex_old = "Codex 0.171.9 is connected, but too old for all of plotkeeper: a command's exit code needs 0.172.0 or later; to update: codex update";
        let codex_unread = "Codex: could not read its version; a command's exit code needs 0.172.0 or later; to update: codex update";
        for (harness, windows, version, wired, line) in [
            (
                Claude,
                true,
                "2.1.138 (Claude Code)",
                false,
                Some(claude_old),
            ),
            (Claude, true, "2.1.139 (Claude Code)", true, None),
            (Claude, true, "2.2.0 (Claude Code)", true, None),
            (Claude, true, "no version here", true, Some(claude_unread)),
            (Claude, false, "2.1.138 (Claude Code)", true, None),
            (Agy, false, "1.5.21", true, Some(agy_old)),
            (Agy, false, "1.5.22", true, Some(agy_at_first)),
            (Agy, false, "1.5.28", true, None),
            (Agy, false, "1.10.0", true, None),
            (Agy, true, "", true, Some(agy_unread)),
            (Codex, false, "codex-cli 0.171.9", true, Some(codex_old)),
            (Codex, false, "codex-cli 0.172.0", true, None),
            (Codex, false, "codex-cli 0.180.0-alpha.2", true, None),
            (Codex, true, "codex-cli 1.0.0", true, None),
            (Codex, false, "codex-cli unknown", true, Some(codex_unread)),
        ] {
            for start in [false, true] {
                let id = harness.id();
                let row = format!("{id} {version}, windows {windows}, start {start}");
                let (_root, home, tools) = machine("cursor", &Behaviour::default());
                let recorded = Behaviour {
                    record: true,
                    ..Default::default()
                };
                let answer = Behaviour {
                    stdout: version.into(),
                    ..Default::default()
                };
                let program = fake_by_args(&tools, id, &recorded, &[(&["--version"], answer)]);
                let path = Some(tools.as_os_str());
                let mut out = Vec::new();
                if start {
                    let mut yes = &b"y\n"[..];
                    wire_on_start(&home, &tools, path, "", windows, Some(&mut yes), &mut out)
                        .unwrap();
                } else {
                    install_on(&home, &tools, path, "", &[], windows, None, &mut out).ok();
                }
                let said = String::from_utf8(out).unwrap();

                let state = load(&home).unwrap().unwrap();
                assert_eq!(
                    harness.answer(&state),
                    wired.then_some(Answer::Wired),
                    "{row}: {said}"
                );
                assert_eq!(
                    Harness::Cursor.answer(&state),
                    Some(Answer::Wired),
                    "{row}: {said}"
                );
                // Said once, and nothing else of a version.
                let line = line.unwrap_or_default();
                assert!(said.contains(line), "{row}: {said}");
                let rest = said.replacen(line, "", 1);
                assert!(!rest.contains("or later"), "{row}: {said}");
                let calls: Vec<_> = calls(&program).into_iter().map(|c| c.args).collect();
                let asked = calls.contains(&vec!["--version".to_owned()]);
                assert_eq!(asked, windows || harness != Claude, "{row}: {calls:?}");
                let plugin = calls.iter().any(|args| args[0] == "plugin");
                assert_eq!(plugin, wired && harness != Codex, "{row}: {calls:?}");
            }
        }

        // One that prints its version and then hangs is not waited for, and its version counts as unread.
        let dir = tempfile::tempdir().unwrap();
        let hangs = Behaviour {
            stdout: "2.1.139 (Claude Code)".into(),
            wait: Duration::from_secs(30),
            ..Default::default()
        };
        let program = fake(dir.path(), "claude", &hangs);
        assert_eq!(version_of(&program, Duration::from_secs(1)), None);
    }

    #[test]
    fn on_windows_every_agent_found_is_wired() {
        use studio_test_support::fake::{Behaviour, fake};
        let home = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        // Keep the data folder under the scratch home even when the user has set XDG_DATA_HOME.
        #[cfg(target_os = "linux")]
        // SAFETY: nextest runs this test in its own process, before any thread or fake starts.
        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
        let bin = studio_hook::bin_dir(home.path());
        fs::create_dir_all(&bin).unwrap();
        for name in ["plotkeeper-hook", "plotkeeper-answer"] {
            fake(tools.path(), name, &Behaviour::default());
            fake(&bin, name, &Behaviour::default());
        }
        for harness in HARNESSES {
            fake(tools.path(), harness.id(), &Behaviour::default());
        }
        let mut out = Vec::new();
        install_on(
            home.path(),
            tools.path(),
            Some(tools.path().as_os_str()),
            "",
            &[],
            true,
            None,
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("not on native Windows"), "{text}");
        let after_wiring = text
            .split_once("Claude Code: claude plugin install plotkeeper@plotkeeper")
            .unwrap()
            .1;
        for name in studio_hook::HOOK_BINARIES {
            assert!(
                after_wiring.contains(&format!("{} started", bin.join(name).display())),
                "{text}"
            );
        }
        let step = "One step left: Codex, Copilot, Qwen Code, Cline";
        assert_eq!(text.matches(step).count(), 1, "{text}");
        let state = load(home.path()).unwrap().unwrap();
        assert_eq!(
            state.harnesses.keys().collect::<Vec<_>>(),
            [
                "agy", "claude", "cline", "codex", "copilot", "cursor", "opencode", "qwen"
            ]
        );
        assert!(opencode_plugin(home.path()).exists(), "{text}");

        let shims = tempfile::tempdir().unwrap();
        fs::write(shims.path().join("claude.cmd"), "").unwrap();
        let mut out = Vec::new();
        install_on(
            home.path(),
            tools.path(),
            Some(shims.path().as_os_str()),
            "",
            &[],
            true,
            None,
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("(install Claude Code's native build), skipped"),
            "{text}"
        );
    }

    #[test]
    fn after_connecting_each_agent_is_in_the_group_of_what_it_needs() {
        const SEND: &str = "  Send your next prompt there, and the session shows in plotkeeper.
  One that is working now shows after its next prompt, not during this turn.
";
        const CURSOR: &str = "  Cursor: Send your next prompt; if nothing shows, restart Cursor. Not tested by us yet.
";
        const CODEX: &str = "  Codex runs new hooks only after you trust them.
  New session: when Codex asks, choose \"Review hooks\" and trust the 8 that run plotkeeper-hook.
  Session already open: /fork, then /hooks, and trust the same 8. This keeps the conversation.
  One at a time: Enter on its event, then t. In the list of events, t trusts every hook, not only these.
  Then send a prompt, and the session shows in plotkeeper.
";
        use Harness::{Agy, Claude, Cline, Codex, Copilot, Cursor, Opencode, Qwen};
        let cases: [(&[Harness], String); 7] = [
            (&[], String::new()),
            (
                &[Claude, Agy, Opencode],
                format!("Connected: Claude Code, Antigravity CLI, OpenCode\n{SEND}"),
            ),
            (&[Codex], format!("One step left: Codex\n{CODEX}")),
            (
                &[Claude, Agy, Codex],
                format!(
                    "Connected: Claude Code, Antigravity CLI\n{SEND}One step left: Codex\n{CODEX}"
                ),
            ),
            (&[Cursor], format!("Connected: Cursor\n{CURSOR}")),
            (
                &[Claude, Cursor],
                format!("Connected: Claude Code, Cursor\n{SEND}{CURSOR}"),
            ),
            (
                &[Copilot, Qwen, Cline],
                "One step left: Copilot, Qwen Code, Cline
  Copilot session already open: /new, then a prompt. A new session needs nothing.
  Qwen Code session already open: /reload-plugins, then a prompt. A new session needs nothing.
  Cline session already open: /new, then a prompt. A new session needs nothing.
"
                .to_owned(),
            ),
        ];
        let said = |connected: &[Harness]| {
            let mut out = Vec::new();
            say_connected(connected, &mut out);
            String::from_utf8(out).unwrap()
        };
        for (connected, block) in cases {
            assert_eq!(said(connected), block, "{connected:?}");
        }
        // The words name the count, so a hook added to the template changes them too.
        let hooks: Value = serde_json::from_str(CODEX_HOOKS_JSON).unwrap();
        assert_eq!(hooks["hooks"].as_object().unwrap().len(), 8);
        assert!(!said(&HARNESSES).contains("Trust all"));
    }

    #[test]
    fn a_line_picks_agents_from_the_list_or_is_asked_again() {
        use Harness::{Agy, Claude, Codex, Qwen};
        let listed = [Claude, Agy, Codex, Qwen].map(|h| (h, None));
        for (line, agents) in [
            ("", &[Claude, Agy, Codex, Qwen][..]),
            ("  \r\n", &[Claude, Agy, Codex, Qwen]),
            ("y", &[Claude, Agy, Codex, Qwen]),
            ("Yes please", &[Claude, Agy, Codex, Qwen]),
            ("ALL\n", &[Claude, Agy, Codex, Qwen]),
            ("n", &[]),
            ("No", &[]),
            ("none", &[]),
            ("1", &[Claude]),
            ("1,3", &[Claude, Codex]),
            ("1 and 3", &[Claude, Codex]),
            ("3+1 & codex", &[Claude, Codex]),
            ("only claude", &[Claude]),
            ("just connect 2", &[Agy]),
            ("Claude Code", &[Claude]),
            ("antigravity cli", &[Agy]),
            ("antigravity 3", &[Agy, Codex]),
            ("agy", &[Agy]),
            ("claude codex", &[Claude, Codex]),
            ("qwen claude code", &[Claude, Qwen]),
            ("qwen code", &[Qwen]),
        ] {
            let read = read_answer(line, &listed);
            assert_eq!(read, Reply::Connect(agents.to_vec()), "{line:?}");
        }
        for line in [
            "only",
            ",",
            "0",
            "9",
            "all codex",
            "n codex",
            "not codex",
            "all but codex",
            "all except codex",
            "cursor",
            "code",
            "? codex",
        ] {
            let why = format!(
                "I didn't understand \"{line}\". Type numbers or names from the list, Enter for all, or n for none."
            );
            assert_eq!(read_answer(line, &listed), Reply::AskAgain(why));
        }
        assert_eq!(read_answer(" ?\n", &listed), Reply::Explain);

        // Once some have an answer, Enter is not all of them.
        let answered = [(Claude, Some(Answer::Wired)), (Codex, None)];
        let why = "I didn't understand \"9\". Type numbers or names from the list, Enter to keep connected, add new, or n to add none.";
        assert_eq!(read_answer("9", &answered), Reply::AskAgain(why.to_owned()));

        // Enter never undoes a decline; naming the agent does.
        let declined = [
            (Claude, Some(Answer::Wired)),
            (Codex, Some(Answer::Declined)),
        ];
        for (line, agents) in [("", &[Claude][..]), ("codex", &[Codex])] {
            let read = read_answer(line, &declined);
            assert_eq!(read, Reply::Connect(agents.to_vec()), "{line:?}");
        }
    }

    #[test]
    fn a_line_that_is_not_utf_8_is_asked_again() {
        let mut out = Vec::new();
        let listed = [(Harness::Claude, None), (Harness::Codex, None)];
        let picked = choose(&listed, &[], &mut &b"cod\xe9x\n2\n"[..], &mut out);
        assert_eq!(picked, Some(vec![Harness::Codex]));
        let said = String::from_utf8(out).unwrap();
        assert!(
            said.contains("I didn't understand \"cod\u{fffd}x\"."),
            "{said}"
        );
    }

    const SUMMARIES: &str = "turn summaries, once a writer passes its Test in Settings, send your prompts, your agents' replies and parts of your diffs to Google (writer: Antigravity)";
    const BRIEFS: &str = "PR briefs and map text reviews send a PR's code to the provider behind Claude Code only when you ask, or turn them on for a project";
    const LEFT_OUT: &str =
        "Any you leave out stay off, and plotkeeper won't ask about them again.\n";

    /// The rows a question takes at 80 columns, where a longer line wraps; the last is the `>`.
    fn terminal_rows(question: &str) -> usize {
        let rows = |line: &str| line.chars().count().div_ceil(80).max(1);
        question.lines().map(rows).sum::<usize>() + 1
    }

    #[test]
    fn the_question_names_the_agents_and_fits_a_small_terminal() {
        use Harness::{Agy, Claude, Codex, Copilot, Cursor};
        for (windows, found, sent, rest) in [
            (
                false,
                &[Claude, Agy, Codex][..],
                BRIEFS,
                format!(
                    "  Not found: Cursor, Copilot, Qwen Code, OpenCode, Cline

  1  Claude Code
  2  Antigravity CLI
  3  Codex

Connect them? Enter = all · 1 3 or claude = only those · n = none · ? = what changes
{LEFT_OUT}To connect one later: plotkeeper install codex
"
                ),
            ),
            (
                false,
                &HARNESSES,
                BRIEFS,
                format!(
                    "
  1  Claude Code
  2  Antigravity CLI
  3  Codex
  4  Cursor
  5  Copilot
  6  Qwen Code
  7  OpenCode
  8  Cline

Connect them? Enter = all · 1 3 or claude = only those · n = none · ? = what changes
{LEFT_OUT}To connect one later: plotkeeper install cline
"
                ),
            ),
            (
                true,
                &[Codex, Cursor, Copilot],
                SUMMARIES,
                format!(
                    "  Claude Code: `claude.exe` not found (install Claude Code's native build), skipped
  Not found: Antigravity CLI, Qwen Code, OpenCode, Cline

  1  Codex
  2  Cursor
  3  Copilot

Connect them? Enter = all · 1 3 or codex = only those · n = none · ? = what changes
{LEFT_OUT}To connect one later: plotkeeper install copilot
"
                ),
            ),
            (
                false,
                &[Claude, Codex],
                BRIEFS,
                format!(
                    "  Not found: Antigravity CLI, Cursor, Copilot, Qwen Code, OpenCode, Cline

  1  Claude Code
  2  Codex

Connect them? Enter = all · 1 or claude = only that one · n = none · ? = what changes
{LEFT_OUT}To connect one later: plotkeeper install codex
"
                ),
            ),
            (
                false,
                &[Agy],
                SUMMARIES,
                format!(
                    "  Not found: Claude Code, Codex, Cursor, Copilot, Qwen Code, OpenCode, Cline

  1  Antigravity CLI

Connect it? Enter = yes · n = no · ? = what changes
{LEFT_OUT}To connect one later: plotkeeper install agy
"
                ),
            ),
        ] {
            let quiet = studio_test_support::fake::Behaviour::default();
            let (_root, home, tools) = machine(found[0].id(), &quiet);
            for harness in &found[1..] {
                studio_test_support::fake::fake(&tools, harness.id(), &quiet);
            }
            let mut out = Vec::new();
            let mut closed = &b""[..];
            let path = Some(tools.as_os_str());
            wire_on_start(&home, &tools, path, SUMMARIES, windows, Some(&mut closed), &mut out).unwrap();
            let said = String::from_utf8(out).unwrap();
            let (question, _) = said.split_once("> ").unwrap();
            assert_eq!(question, format!("\
plotkeeper shows your coding agents on a map of your code.
To see them, it adds its hooks to each agent you connect.
  the record stays on this machine, in plotkeeper's data folder
  {sent}
  privacy policy: https://plotkeeper.dev/privacy.html
  to undo it: plotkeeper uninstall
{rest}"));
            let rows = terminal_rows(question);
            assert!(rows <= 24, "{rows} rows:\n{question}");
        }
    }

    #[test]
    fn once_agents_are_answered_the_question_marks_them_and_says_what_each_key_does() {
        use Harness::{Agy, Claude, Codex};
        const CONNECTED: Option<Answer> = Some(Answer::Wired);
        const DECLINED: Option<Answer> = Some(Answer::Declined);
        const KEEPS: &str =
            "Connected agents stay connected; to disconnect one: plotkeeper uninstall claude";
        const LEFT_OUT: &str =
            "Any others you leave out stay off, and plotkeeper won't ask about them again.
To connect one later: plotkeeper install codex";
        for (listed, question) in [
            (
                &[(Claude, CONNECTED), (Agy, None), (Codex, DECLINED)][..],
                format!(
                    "
  1  Claude Code      connected
  2  Antigravity CLI
  3  Codex            not connected, you said no

Which to connect? Enter = keep connected, add new · 1 3 or codex = only those · n = add none · ? = what changes
{KEEPS}
{LEFT_OUT}
> "
                ),
            ),
            (
                &[(Claude, CONNECTED), (Codex, None)],
                format!(
                    "
  1  Claude Code  connected
  2  Codex

Which to connect? Enter = keep connected, add new · 2 or codex = only that one · n = add none · ? = what changes
{KEEPS}
{LEFT_OUT}
> "
                ),
            ),
            (
                &[(Claude, CONNECTED)],
                format!(
                    "
  1  Claude Code  connected

Which to connect? Enter = keep connected, add new · 1 or claude = only that one · n = add none · ? = what changes
{KEEPS}
> "
                ),
            ),
            (
                &[(Codex, DECLINED)],
                "
  1  Codex  not connected, you said no

Which to connect? Enter = keep connected, add new · 1 or codex = only that one · n = add none · ? = what changes
Any you leave out stay off, and plotkeeper won't ask about them again.
To connect one later: plotkeeper install codex
> ".to_owned(),
            ),
        ] {
            let mut out = Vec::new();
            choose(listed, &[], &mut &b"\n"[..], &mut out).unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), question);
        }
    }

    /// A record of `harnesses` as an older build reads and writes it: #436's an answer alone, #438's with a fingerprint.
    #[derive(Deserialize)]
    struct Older<Record> {
        harnesses: BTreeMap<String, Record>,
    }

    #[derive(Deserialize)]
    struct Before438 {
        answer: Answer,
    }

    #[derive(Deserialize)]
    struct Before1549 {
        answer: Answer,
        #[serde(default)]
        fingerprint: Option<String>,
    }

    #[test]
    fn a_record_with_fingerprints_and_times_reads_in_older_builds_and_one_without_reads_here() {
        let mut state = State::default();
        state.harnesses.insert(
            "codex".into(),
            HarnessRecord {
                answer: Answer::Wired,
                fingerprint: Some("0123456789abcdef".into()),
                connected_at: Some(1_798_000_000_000),
            },
        );
        let text = serde_json::to_string(&state).unwrap();
        assert!(
            text.contains("\"fingerprint\":\"0123456789abcdef\""),
            "{text}"
        );
        assert!(text.contains("\"connected_at\":1798000000000"), "{text}");
        let old: Older<Before438> = serde_json::from_str(&text).unwrap();
        assert_eq!(old.harnesses["codex"].answer, Answer::Wired);
        let old: Older<Before1549> = serde_json::from_str(&text).unwrap();
        assert_eq!(old.harnesses["codex"].answer, Answer::Wired);
        assert_eq!(
            old.harnesses["codex"].fingerprint.as_deref(),
            Some("0123456789abcdef")
        );

        let text = r#"{"claude":false,"agy":false,"agy_backups":[],"codex":null,"cursor":null,"harnesses":{"codex":{"answer":"wired"},"agy":{"answer":"declined"},"claude":{"answer":"wired","fingerprint":"0123456789abcdef"}},"answers_kept":true}"#;
        let state: State = serde_json::from_str(text).unwrap();
        assert_eq!(state.harnesses["codex"].answer, Answer::Wired);
        assert_eq!(state.harnesses["codex"].fingerprint, None);
        assert_eq!(state.harnesses["agy"].answer, Answer::Declined);
        assert_eq!(state.harnesses["claude"].answer, Answer::Wired);
        assert_eq!(state.harnesses["claude"].connected_at, None);
        // Saved again, it holds no time.
        let text = serde_json::to_string(&state).unwrap();
        assert!(!text.contains("connected_at"), "{text}");
    }

    #[test]
    fn a_record_from_before_answers_counts_its_flags_as_wired_and_a_later_one_does_not() {
        let before = r#"{"claude":true,"agy":false,"agy_backups":[],"codex":null,"cursor":null}"#;
        let state = serde_json::from_str::<State>(before)
            .unwrap()
            .with_answers();
        assert_eq!(Harness::Claude.answer(&state), Some(Answer::Wired));
        assert_eq!(Harness::Agy.answer(&state), None);

        let after = r#"{"claude":true,"claude_plugin_gone":true,"agy":false,"agy_backups":[],"codex":null,"cursor":null,"answers_kept":true}"#;
        let state = serde_json::from_str::<State>(after).unwrap().with_answers();
        assert_eq!(Harness::Claude.answer(&state), None);
    }
}
