//! Settings and keymap (danielrispler/Falinks#524): `settings.json` and `keymap.json` in the studio's data directory. The
//! page asks for their text at start, and the read loop sends it each time a file changes; the page parses them
//! (`ui/settings.ts`), so a broken file is reported there and the last good one stays in effect.

use jsonc_parser::{
    CollectOptions, ParseOptions, ast,
    common::{Range, Ranged},
    cst::{CstInputValue, CstObject, CstObjectProp, CstRootNode},
    parse_to_ast,
    tokens::Token,
};
use std::fmt::Write as _;
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use studio_understanding::{FoundWriter, WriterKind};

const NAMES: [&str; 2] = ["settings.json", "keymap.json"];

/// The two files' paths, in the order of `NAMES`; `None` with no home folder.
pub fn paths() -> Option<[PathBuf; 2]> {
    let dir = studio_hook::data_dir(&std::env::home_dir()?);
    Some(NAMES.map(|name| dir.join(name)))
}

/// Each file's text, null when it is missing.
pub fn settings_files() -> serde_json::Value {
    let [settings, keymap] = paths()
        .map(|p| p.map(|p| fs::read_to_string(p).ok()))
        .unwrap_or_default();
    serde_json::json!({ "settings": settings, "keymap": keymap })
}

/// Only what the page's parser reads (`ui/settings.ts`): comments and trailing commas, nothing else JSON5 allows.
fn jsonc() -> ParseOptions {
    ParseOptions {
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
        ..ParseOptions::default()
    }
}

/// `settings.json`'s text as an editable tree.
fn parsed(text: &str) -> Result<CstRootNode, String> {
    // An empty file is the defaults: an empty object.
    let source = if text.trim().is_empty() { "{}" } else { text };
    CstRootNode::parse(source, &jsonc()).map_err(unparsed)
}

fn unparsed(e: jsonc_parser::errors::ParseError) -> String {
    format!("settings.json could not be parsed: {e}")
}

/// The members of `object` named `name`, in order. A file can hold a key twice, and every JSON reader takes the last, so the last is the
/// one to read and to write.
fn named(object: &CstObject, name: &str) -> Vec<CstObjectProp> {
    let is = |prop: &CstObjectProp| prop.decoded_name().is_some_and(|found| found == name);
    object.properties().into_iter().filter(is).collect()
}

/// A value the page writes, for the tree.
fn input(value: &serde_json::Value) -> Result<CstInputValue, String> {
    match value {
        serde_json::Value::Bool(b) => Ok(CstInputValue::from(*b)),
        serde_json::Value::Number(n) => n
            .as_f64()
            .map(CstInputValue::from)
            .ok_or("a number out of range".to_string()),
        serde_json::Value::String(s) => Ok(CstInputValue::from(s.as_str())),
        serde_json::Value::Array(list) => {
            let list: Result<_, _> = list.iter().map(input).collect();
            Ok(CstInputValue::Array(list?))
        }
        other => Err(format!("a {other} is not a setting the page writes")),
    }
}

/// `text` with the setting at `path` set to `value`, or removed when `value` is none, as one minimal edit that leaves
/// every other byte alone. Refuses a text that does not parse.
fn edit_text(
    text: &str,
    path: &[String],
    value: Option<&serde_json::Value>,
) -> Result<String, String> {
    let (leaf, parents) = path.split_last().ok_or("no setting named")?;
    let value = value.map(input).transpose()?;
    let root = parsed(text)?;
    let mut object = root
        .object_value()
        .ok_or("settings.json is not an object")?;
    let mut walked = String::new();
    let step =
        |object: &CstObject, name: &str, walked: &str| -> Result<Option<CstObject>, String> {
            match (named(object, name).pop(), value.is_some()) {
                (None, true) => Ok(object.object_value_or_create(name)),
                (None, false) => Ok(None),
                (Some(prop), _) => prop
                    .object_value()
                    .map(Some)
                    .ok_or(format!("{walked}{name} is not an object")),
            }
        };
    for name in parents {
        match step(&object, name, &walked)? {
            Some(inner) => object = inner,
            // Nothing to reset under a parent that is not there.
            None => return Ok(text.to_string()),
        }
        // Writing to a `String` cannot fail.
        write!(walked, "{name}.").ok();
    }
    let mut held = named(&object, leaf);
    match (held.pop(), value) {
        (Some(prop), Some(value)) => prop.set_value(value),
        (Some(prop), None) => {
            prop.remove();
            held.into_iter().for_each(CstObjectProp::remove);
        }
        (None, Some(value)) => {
            object.append(leaf, value);
        }
        (None, None) => return Ok(text.to_string()),
    }
    Ok(root.to_string())
}

/// Where a write to `file` goes: the end of a chain of symbolic links (dotfiles keep `settings.json` as one), which may not
/// exist yet.
fn resolved(file: &Path) -> PathBuf {
    let mut at = file.to_path_buf();
    // A loop of links gives up after as many steps as the system follows.
    for _ in 0..40 {
        let Ok(to) = fs::read_link(&at) else { break };
        at = at.parent().unwrap_or(Path::new("")).join(to);
    }
    at
}

/// Saves `text` as `file` whole: written beside it and renamed over it, so a crash never leaves it cut short. A link is
/// written through to its target and stays a link.
fn save(file: &Path, text: &str) -> Result<(), String> {
    let target = resolved(file);
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = target.with_file_name(name);
    let written = fs::write(&temp, text)
        .and_then(|()| match fs::metadata(&target) {
            // The file keeps the mode it had.
            Ok(meta) => fs::set_permissions(&temp, meta.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| fs::rename(&temp, &target));
    if written.is_err() {
        // Best effort: the write's own error is the one returned.
        fs::remove_file(&temp).ok();
    }
    written.map_err(|e| e.to_string())
}

/// The write: edits `file`'s text as `edit_text` does and saves it, returning the new text. `expected` is the text the page last
/// read (none: no file); a file that differs now, such as one saved from an editor meanwhile, is refused and left as it
/// was, so the page can show the fresh text and Daniel try again. A missing file is created.
fn write_in(
    file: &Path,
    expected: Option<&str>,
    path: &[String],
    value: Option<&serde_json::Value>,
) -> Result<String, String> {
    rewrite_in(file, expected, |now| edit_text(now, path, value))
}

/// Saves what `edit` makes of `file`'s text, when that text is still the one the page last read (`expected`).
fn rewrite_in(
    file: &Path,
    expected: Option<&str>,
    edit: impl FnOnce(&str) -> Result<String, String>,
) -> Result<String, String> {
    let now = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    if now != expected.unwrap_or_default() {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        return Err(format!("{name} changed since the page read it: try again"));
    }
    let edited = edit(&now)?;
    if edited != now {
        save(file, &edited)?;
    }
    Ok(edited)
}

/// Held across `write_setting`'s read-compare-save.
static WRITING: Mutex<()> = Mutex::new(());

/// Sets the setting at `path`, such as `["terminal", "font_size"]`, to `value` in `settings.json`, or removes it when `value`
/// is none. `expected` is the text the page last read. Returns the new text,
/// or why the write was refused; the read loop's next pass sends the written file to every open page (`settings-files`).
pub fn write_setting(
    expected: Option<String>,
    path: Vec<String>,
    value: Option<serde_json::Value>,
) -> Result<String, String> {
    let [settings, _] = paths().ok_or("no home folder")?;
    // One write at a time, so two never interleave their read, compare and save.
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    write_in(&settings, expected.as_deref(), &path, value.as_ref())
}

/// Saves the writer the page's Test passed, with its model and effort (an empty effort: the key removed, the model's
/// default), in `settings.json`, under the one lock of the page's writes. `expected` is the text the page last read. Returns the new text.
pub fn save_writer(
    expected: Option<String>,
    writer: studio_understanding::WriterKind,
    model: &str,
    effort: &str,
) -> Result<String, String> {
    let [settings, _] = paths().ok_or("no home folder")?;
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    save_writer_in(&settings, expected.as_deref(), writer, model, effort)
}

fn save_writer_in(
    settings: &Path,
    expected: Option<&str>,
    writer: studio_understanding::WriterKind,
    model: &str,
    effort: &str,
) -> Result<String, String> {
    let key = |leaf: &str| vec!["summaries".to_string(), leaf.to_string()];
    let text = write_in(
        settings,
        expected,
        &key("writer"),
        // The serde name `summary_writer` reads back: Cursor's program is `agent`, its name `cursor`.
        Some(&serde_json::json!(writer)),
    )?;
    let text = write_in(
        settings,
        Some(&text),
        &key("model"),
        Some(&serde_json::json!(model)),
    )?;
    let effort = (!effort.is_empty()).then(|| serde_json::json!(effort));
    write_in(settings, Some(&text), &key("effort"), effort.as_ref())
}

/// Turns the page's explanations (spec #520, #522) on or off: `explanations` in `settings.json`, under the one lock of the page's
/// writes. `expected` is the text the page last read. Returns the new text.
pub fn save_explanations(expected: Option<String>, on: bool) -> Result<String, String> {
    let [settings, _] = paths().ok_or("no home folder")?;
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    save_explanations_in(&settings, expected.as_deref(), on)
}

fn save_explanations_in(
    settings: &Path,
    expected: Option<&str>,
    on: bool,
) -> Result<String, String> {
    write_in(
        settings,
        expected,
        &["explanations".to_string()],
        Some(&serde_json::json!(on)),
    )
}

/// Saves `openFilesIn` (spec #873, "Settings"): the editor Open in editor uses. `expected` is the text the page last read.
/// Returns the new text.
pub fn save_open_files_in(
    expected: Option<String>,
    value: crate::switchboard::OpenFilesIn,
) -> Result<String, String> {
    write_setting(
        expected,
        vec!["openFilesIn".to_string()],
        Some(serde_json::json!(value)),
    )
}

/// The editor `settings.json`'s `openFilesIn` names, read from the file on each call: `auto` when it is missing, broken or
/// names no editor plotkeeper knows.
pub fn open_files_in() -> crate::switchboard::OpenFilesIn {
    let text = paths().and_then(|[settings, _]| fs::read_to_string(settings).ok());
    open_files_in_in(&text.unwrap_or_default())
}

fn open_files_in_in(text: &str) -> crate::switchboard::OpenFilesIn {
    serde_json::from_str::<serde_json::Value>(&plain_json(text))
        .ok()
        .and_then(|json| serde_json::from_value(json["openFilesIn"].clone()).ok())
        .unwrap_or_default()
}

/// The card writer `settings.json` names, `summaries.writer`: `claude` unless the file says `agy`, or is missing or broken
/// (danielrispler/plotkeeper#325: the web server applies it at start, as the page's first save did in the app).
pub fn summary_writer() -> studio_understanding::WriterKind {
    let text = paths().and_then(|[settings, _]| fs::read_to_string(settings).ok());
    summary_writer_in(&text.unwrap_or_default())
}

fn summary_writer_in(text: &str) -> studio_understanding::WriterKind {
    named_writer(text).unwrap_or_default()
}

/// The OpenAI-compatible writer's base URL, `summaries.base_url` in `settings.json` (#367), read from the file on each call;
/// `None` when unset, empty or not a string: OpenAI's own.
pub fn openai_base_url() -> Option<String> {
    let text = paths().and_then(|[settings, _]| fs::read_to_string(settings).ok());
    base_url_in(&text.unwrap_or_default())
}

fn base_url_in(text: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).ok()?;
    let url = json["summaries"]["base_url"].as_str()?.trim();
    (!url.is_empty()).then(|| url.to_string())
}

/// Saves the OpenAI-compatible writer's base URL in `settings.json`, or removes it when none; `expected` is the text the
/// page last read. Returns the new text.
pub fn save_base_url(expected: Option<String>, url: Option<&str>) -> Result<String, String> {
    let path = vec!["summaries".to_string(), "base_url".to_string()];
    write_setting(expected, path, url.map(|url| serde_json::json!(url)))
}

/// Whether summaries are written at this start (spec #320, "The Test gate"): yes for a user who was configured before, or
/// once a writer passed Test; else no, until one does. Read at start, before the writer makes its folder.
///
/// Today a missing `summaries.writer` reads as Claude, so the key alone cannot tell who was configured: a user is, when
/// `settings.json` names `summaries.writer`, or when the data folder held the writer's folder (`card-writer`, which only a
/// start of plotkeeper or the app before it makes) at the first start of this version. That first look is kept in
/// `writer-gate.json`, so later starts, after the writer has made its folder, read the same answer.
pub fn summaries_open(data: &Path) -> bool {
    let gate = data.join(GATE);
    let open = match fs::read_to_string(&gate)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|json| json["open"].as_bool())
    {
        Some(open) => open,
        None => {
            let open = data
                .join(studio_understanding::WriterKind::Claude.folder())
                .is_dir();
            if let Err(e) = save(&gate, &serde_json::json!({ "open": open }).to_string()) {
                log::error!(target: crate::SAVE_TARGET, "save {GATE}: {e}");
            }
            open
        }
    };
    open || named_writer(&text_in(data)).is_some()
}

/// The file that keeps whether summaries are written without a Test, beside the settings.
const GATE: &str = "writer-gate.json";

/// A writer passed Test: summaries are written from now on, at every start.
pub fn open_summaries(data: &Path) -> Result<(), String> {
    save(
        &data.join(GATE),
        &serde_json::json!({ "open": true }).to_string(),
    )
}

/// The writer `settings.json`'s text names in `summaries.writer`, if any.
fn named_writer(text: &str) -> Option<studio_understanding::WriterKind> {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).ok()?;
    serde_json::from_value(json["summaries"]["writer"].clone()).ok()
}

/// The text of the `settings.json` in the data folder `data`, empty when it cannot be read.
fn text_in(data: &Path) -> String {
    fs::read_to_string(data.join(NAMES[0])).unwrap_or_default()
}

/// What install and a first start without Claude Code say of the turn summaries (#1673): who gets their text, by the writer
/// `settings.json` names, else by the first program found on `path` that can write.
pub fn summaries_notice(home: &Path, path: Option<&OsStr>, windows: bool) -> String {
    let text = text_in(&studio_hook::data_dir(home));
    let named = named_writer(&text).filter(|kind| *kind != WriterKind::Claude);
    let writer = named.or_else(|| {
        let installed = |kind: WriterKind| {
            !kind.http() && crate::install::on_path(kind.program(), path).is_some()
        };
        WriterKind::ALL
            .into_iter()
            .find(|kind| FoundWriter::detect(*kind, windows, || installed(*kind)).found)
    });
    let when = match named {
        Some(_) => "",
        None => ", once a writer passes its Test in Settings,",
    };
    let to = match writer {
        Some(WriterKind::OpenAI) if base_url_in(&text).is_some() => "the address you set",
        Some(kind) => kind.provider(),
        None => "the provider of the writer you pick",
    };
    let by = writer.map_or(String::new(), |kind| format!(" (writer: {})", kind.name()));
    format!(
        "turn summaries{when} send your prompts, your agents' replies and parts of your diffs to {to}{by}"
    )
}

/// The brief backfill at start from `settings.json`: `briefBackfill.hours` (default 2), how far back a ready PR's head may have moved
/// for its brief to be written at start (danielrispler/plotkeeper#334); the default where the file leaves it out or gives something
/// else than a number. The key was `catchUp.hours` until "catch-up" came to mean the part catch-up (#391): the old key is still read
/// when the new one is absent.
pub fn brief_backfill() -> studio_core::CatchUp {
    let text = paths().and_then(|[settings, _]| fs::read_to_string(settings).ok());
    brief_backfill_in(&text.unwrap_or_default())
}

fn brief_backfill_in(text: &str) -> studio_core::CatchUp {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).unwrap_or_default();
    let mut backfill = studio_core::CatchUp::default();
    let hours = |key: &str| json[key]["hours"].as_f64().filter(|h| *h >= 0.0);
    if let Some(hours) = hours("briefBackfill").or_else(|| hours("catchUp")) {
        #[allow(
            clippy::cast_sign_loss,
            reason = "`hours` is at least 0 (the filter above), and a cast from `f64` saturates"
        )]
        let window_ms = (hours * 3_600_000.0) as u64;
        backfill.window_ms = window_ms;
    }
    backfill
}

/// A project's answer to "may its PRs be explained automatically?" (spec #1485, "Consent"), for the provider that would explain them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PrConsent {
    On,
    Off,
    /// Not asked yet.
    Ask,
    /// It said yes, and not to this provider: it is asked again (#1781).
    Again,
}

/// `project`'s answer for the program that writes explanations now. Read from the file on each call, so a saved or hand-made change
/// takes effect at once (#1206). A typo never sends code: a file that cannot be read or parsed is off, and so is a value that is not
/// understood.
pub fn pr_consent(project: &str) -> PrConsent {
    match paths().map(|[settings, _]| fs::read_to_string(settings)) {
        Some(Ok(text)) => pr_consent_in(&text, project, brief_choice_in(&text).writer),
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => PrConsent::Off,
        _ => PrConsent::Ask,
    }
}

/// Whether an explanation by `writer` may start by itself in `project`: it still writes them, and the project's yes names it. The two are
/// read from one text, so a write in hand never goes on after another provider was picked (#1781).
pub fn explains_alone(project: &str, writer: WriterKind) -> bool {
    settings_text().is_some_and(|text| {
        brief_choice_in(&text).writer == Some(writer)
            && pr_consent_in(&text, project, Some(writer)) == PrConsent::On
    })
}

/// Whether a Map text review may start by itself in `project`.
pub fn reviews_alone(project: &str) -> bool {
    settings_text().is_some_and(|text| reviews_alone_in(&text, project))
}

/// Its yes names the program that reviews, and nothing waits to be asked again: after a change of the explanations' writer nothing runs
/// by itself until the project's next yes (spec #1778, rule 4).
fn reviews_alone_in(text: &str, project: &str) -> bool {
    [brief_choice_in(text).writer, reviewer_in(text)]
        .into_iter()
        .all(|provider| pr_consent_in(text, project, provider) == PrConsent::On)
}

/// The program that checks a map's text: `backgroundRuns.harness`, when a background run can start on it.
pub fn reviewer() -> Option<WriterKind> {
    reviewer_in(&settings_text().unwrap_or_default())
}

fn reviewer_in(text: &str) -> Option<WriterKind> {
    run_provider(&run_settings_in(text, "").harness)
}

/// The provider `backgroundRuns.harness` names, when a background run can start on its program.
pub fn run_provider(harness: &str) -> Option<WriterKind> {
    provider_named(harness).filter(|kind| kind.runs())
}

/// The text of `settings.json`, if it can be read.
fn settings_text() -> Option<String> {
    paths().and_then(|[settings, _]| fs::read_to_string(settings).ok())
}

/// The provider `settings.json` calls `name`.
fn provider_named(name: &str) -> Option<WriterKind> {
    serde_json::from_value(name.into()).ok()
}

/// Who a yes from before a yes named anyone was given to: Claude Code alone could write then.
const UNNAMED_YES: WriterKind = WriterKind::Claude;

/// The answer for `provider`, the one that would run; none: no program can, so a yes counts for nothing.
fn pr_consent_in(text: &str, project: &str, provider: Option<WriterKind>) -> PrConsent {
    // `None`: the key is missing. `Some(None)`: it is there and is not an object.
    let object = |of: &CstObject, name: &str| named(of, name).pop().map(|prop| prop.object_value());
    let Some(root) = parsed(text).ok().and_then(|root| root.object_value()) else {
        return PrConsent::Off;
    };
    let briefs = match object(&root, "prBriefs") {
        None => return PrConsent::Ask,
        Some(None) => return PrConsent::Off,
        Some(Some(briefs)) => briefs,
    };
    let mut answers: Vec<_> = match object(&briefs, "projects") {
        None => vec![],
        Some(None) => return PrConsent::Off,
        Some(Some(projects)) => (answers_of(&projects, project).iter())
            .map(said_yes_to)
            .collect(),
    };
    if answers.is_empty() {
        let auto = named(&briefs, "auto").pop();
        // Only a project's own answer can be a list.
        answers
            .extend(auto.map(|auto| said_yes_to(&auto).filter(|_| auto.array_value().is_none())));
    }
    if answers.is_empty() {
        return PrConsent::Ask;
    }
    // Of two keys that name the project's folder, an "off" wins, and a yes counts only for whom both name.
    let yeses: Option<Vec<_>> = answers.into_iter().collect();
    match (yeses, provider) {
        (Some(yeses), Some(provider)) if yeses.iter().all(|yes| yes.contains(&provider)) => {
            PrConsent::On
        }
        (Some(_), Some(_)) => PrConsent::Again,
        _ => PrConsent::Off,
    }
}

/// The providers an answer says yes to; none for a no and for a value that is not understood, a list with one name plotkeeper does not
/// know included.
fn said_yes_to(answer: &CstObjectProp) -> Option<Vec<WriterKind>> {
    let value = answer.value()?;
    if let Some(answer) = value.as_boolean_lit() {
        return answer.value().then(|| vec![UNNAMED_YES]);
    }
    let names = value.as_array()?.elements().into_iter();
    names
        .map(|name| provider_named(&name.as_string_lit()?.decoded_value().ok()?))
        .collect()
}

/// The members of `prBriefs.projects` that name `project`'s own folder, compared as `checks` is, but never one that holds it: a yes
/// must not spread to a neighbour. A hand edit can leave more than one, the very same key included.
fn answers_of(projects: &CstObject, project: &str) -> Vec<CstObjectProp> {
    use studio_core::paths::{inside, read};
    let project = read(project, false);
    let names_it = |prop: &CstObjectProp| {
        prop.decoded_name()
            .is_some_and(|folder| inside(&project, &read(&folder, false)) == Some(""))
    };
    projects.properties().into_iter().filter(names_it).collect()
}

/// Saves `project`'s own answer in `prBriefs.projects`, under the one lock of the page's writes. `yes`: the providers the page named,
/// none for a no. `reviewer`: who checks a map's text by itself here ([`reviewer`]), none when nothing can. `expected` is the text the page
/// last read. Returns the new text.
pub fn save_pr_briefs_auto(
    expected: Option<String>,
    project: &str,
    yes: Option<&[WriterKind]>,
    reviewer: Option<WriterKind>,
) -> Result<String, String> {
    let [settings, _] = paths().ok_or("no home folder")?;
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    save_pr_briefs_auto_in(&settings, expected.as_deref(), project, yes, reviewer)
}

fn save_pr_briefs_auto_in(
    settings: &Path,
    expected: Option<&str>,
    project: &str,
    yes: Option<&[WriterKind]>,
    reviewer: Option<WriterKind>,
) -> Result<String, String> {
    let value = |now: &str| match yes {
        Some(named) => {
            would_run(now, named, reviewer).map(|providers| serde_json::json!(providers))
        }
        None => Ok(false.into()),
    };
    // Said before "the file changed": that others would get the code is what the person has to know.
    value(&fs::read_to_string(settings).unwrap_or_default())?;
    rewrite_in(settings, expected, |now| {
        let value = value(now)?;
        let root = parsed(now)?;
        let held = root
            .object_value()
            .and_then(|root| named(&root, "prBriefs").pop()?.object_value())
            .and_then(|briefs| named(&briefs, "projects").pop()?.object_value())
            .map(|projects| answers_of(&projects, project))
            .unwrap_or_default();
        if held.is_empty() {
            let path = ["prBriefs", "projects", project].map(String::from);
            return edit_text(now, &path, Some(&value));
        }
        // Every key that names the folder: one left `false` would win over a new yes.
        for answer in held {
            answer.set_value(input(&value)?);
        }
        Ok(root.to_string())
    })
}

/// The providers whose programs would get code by themselves under `text`: the explanations' writer, and `reviewer`. Refused unless they
/// are the ones a yes `named`: it was given for those alone (#1781).
fn would_run(
    text: &str,
    named: &[WriterKind],
    reviewer: Option<WriterKind>,
) -> Result<Vec<WriterKind>, String> {
    let writer = brief_choice_in(text)
        .writer
        .ok_or("no program that can write explanations is picked")?;
    let mut now = vec![writer];
    now.extend(reviewer.filter(|reviewer| *reviewer != writer));
    if named.len() == now.len() && now.iter().all(|provider| named.contains(provider)) {
        return Ok(now);
    }
    let names = |of: &[WriterKind]| {
        let names: Vec<_> = of.iter().map(|provider| provider.agent()).collect();
        names.join(" and ")
    };
    let was = Some(names(named)).filter(|was| !was.is_empty());
    Err(format!(
        "it named {}, and now {} would get the code. Read who gets it, and answer again.",
        was.as_deref().unwrap_or("no program"),
        names(&now)
    ))
}

/// `text` with `provider` out of every project's yes, and with no `auto` that said yes to it, so each project is asked before it runs by
/// itself again. Every `false`, every value that is not understood and every comment stays.
fn ask_again(text: &str, provider: WriterKind) -> Result<String, String> {
    let mut text = text.to_string();
    let mut all_auto = false;
    // One edit at a time, each on a fresh reading, as an edit moves what comes after it.
    loop {
        let options = CollectOptions {
            tokens: true,
            ..CollectOptions::default()
        };
        let read = parse_to_ast(&text, &options, &jsonc()).map_err(unparsed)?;
        let tokens: Vec<(Range, bool)> = (read.tokens.iter().flatten())
            .map(|token| (token.range, token.token == Token::Comma))
            .collect();
        let briefs = read
            .value
            .and_then(|root| Some(last_member(&root, "prBriefs")?.value));
        let Some(briefs) = briefs else {
            return Ok(text);
        };
        let is_yes = |value: &ast::Value| {
            provider == UNNAMED_YES && value.as_boolean_lit().is_some_and(|yes| yes.value)
        };
        let auto = last_member(&briefs, "auto");
        // An earlier `auto`, which nothing read, goes with the last: it must not become the answer.
        all_auto |= auto.as_ref().is_some_and(|auto| is_yes(&auto.value));
        if let Some(auto) = auto.filter(|_| all_auto) {
            text = without(&text, auto.range, &tokens);
            continue;
        }
        let projects = last_member(&briefs, "projects").map(|projects| projects.value);
        let answers = projects.as_ref().and_then(|projects| projects.as_object());
        let mut answers = (answers.into_iter().flat_map(|answers| &answers.properties))
            .map(|answer| &answer.value);
        let edited = answers.find_map(|answer| {
            if is_yes(answer) {
                let Range { start, end } = answer.range();
                return Some(format!("{}[]{}", &text[..start], &text[end..]));
            }
            let named = answer.as_array()?.elements.iter().find(|name| {
                let name = name.as_string_lit();
                name.is_some_and(|name| provider_named(&name.value) == Some(provider))
            })?;
            Some(without(&text, named.range(), &tokens))
        });
        match edited {
            Some(edited) => text = edited,
            None => return Ok(text),
        }
    }
}

/// The member of `of` named `name` that is read: the last, as [`named`] has it.
fn last_member<'a>(of: &ast::Value<'a>, name: &str) -> Option<ast::ObjectProp<'a>> {
    let mut members = of.as_object()?.properties.iter().rev();
    members.find(|prop| prop.name.as_str() == name).cloned()
}

/// `text` without the member or element at `node`, its comma and the line it leaves empty. The tree's own `remove` takes the comments
/// beside it too. `tokens`: each token's place, and whether it is a comma.
fn without(text: &str, node: Range, tokens: &[(Range, bool)]) -> String {
    let blank = |c: char| c == ' ' || c == '\t';
    let after = tokens.iter().find(|(at, _)| at.start >= node.end);
    let before = tokens.iter().rfind(|(at, _)| at.end <= node.start);
    let comma =
        |token: Option<&(Range, bool)>| token.filter(|(_, comma)| *comma).map(|(at, _)| *at);
    let (mut head, mut tail) = (text[..node.start].to_string(), text[node.end..].to_string());
    if let Some(comma) = comma(after) {
        tail.remove(comma.start - node.end);
        tail = tail.trim_start_matches(blank).to_string();
    } else if let Some(comma) = comma(before) {
        head.remove(comma.start);
        head.truncate(head.trim_end_matches(blank).len());
    }
    let line = head.rfind('\n').map(|at| at + 1);
    let rest = tail.find('\n').map(|at| at + 1);
    if let (Some(line), Some(rest)) = (line, rest)
        && format!("{}{}", &head[line..], &tail[..rest])
            .trim()
            .is_empty()
    {
        head.truncate(line);
        tail.drain(..rest);
    }
    head + &tail
}

/// Who writes PR explanations and part catch-ups, and pre-flight and Guard's sentence with them: `prBriefs.writer`, `.model` and
/// `.effort` (#334, #1774).
#[derive(Clone, Debug, PartialEq)]
pub struct BriefChoice {
    /// `None`: the file names a writer that writes none, or that plotkeeper does not know. Nothing is written then, by any other.
    pub writer: Option<WriterKind>,
    pub model: String,
    /// Empty: the model's own. For Claude it is the writer's and the retry's; the claim check runs at `claude`'s own.
    pub effort: String,
}

/// The choice, read from the file on each call, so a saved change counts from the next write.
pub fn brief_choice() -> BriefChoice {
    let text = paths().and_then(|[settings, _]| fs::read_to_string(settings).ok());
    brief_choice_in(&text.unwrap_or_default())
}

fn brief_choice_in(text: &str) -> BriefChoice {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).unwrap_or_default();
    let briefs = &json["prBriefs"];
    let writer = match &briefs["writer"] {
        serde_json::Value::Null => Some(WriterKind::Claude),
        named => serde_json::from_value(named.clone()).ok(),
    }
    .filter(|kind: &WriterKind| !kind.brief_models().is_empty());
    let kind = writer.unwrap_or_default();
    let models = kind.brief_models();
    let model = match briefs["model"].as_str().map(str::trim) {
        Some(model) if !model.is_empty() => model,
        _ => models[0].model,
    };
    let effort = match briefs["effort"].as_str().map(str::trim) {
        // Another writer has the one effort its trial ran at (#1675).
        _ if kind != WriterKind::Claude => models[0].effort,
        Some("default") => "",
        Some(effort) if kind.efforts().contains(&effort) => effort,
        // Claude's `low` was measured for every model of it (#450, `docs/studio/behaviour/pr-briefs.md`).
        _ => models[0].effort,
    };
    BriefChoice {
        writer,
        model: model.to_string(),
        effort: effort.to_string(),
    }
}

/// Saves who writes PR explanations, one of `WriterKind::brief_models`, with its effort; another one than now has each project asked again
/// (`ask_again`). `expected` is the text the page last read.
/// Returns the new text.
pub fn save_brief_writer(
    expected: Option<String>,
    writer: WriterKind,
    model: &str,
) -> Result<String, String> {
    let [settings, _] = paths().ok_or("no home folder")?;
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    save_brief_writer_in(&settings, expected.as_deref(), writer, model)
}

fn save_brief_writer_in(
    settings: &Path,
    expected: Option<&str>,
    writer: WriterKind,
    model: &str,
) -> Result<String, String> {
    let picked = writer.brief_models().iter().find(|m| m.model == model);
    let picked = picked.ok_or_else(|| {
        format!(
            "{} does not write PR explanations with the model {model:?}",
            writer.agent()
        )
    })?;
    // One write, so no reader finds a writer with another's model, or with a yes it had before.
    rewrite_in(settings, expected, |now| {
        let answers = if brief_choice_in(now).writer == Some(writer) {
            now.to_string()
        } else {
            ask_again(now, writer)?
        };
        [
            ("writer", serde_json::json!(writer)),
            ("model", picked.model.into()),
            ("effort", picked.effort.into()),
        ]
        .into_iter()
        .try_fold(answers, |text, (leaf, value)| {
            edit_text(&text, &["prBriefs", leaf].map(String::from), Some(&value))
        })
    })
}

/// What a background run reads from `settings.json` (spec danielrispler/plotkeeper#378): the harness and model of
/// `backgroundRuns`, and the project's `checks` and `setup`.
#[derive(Debug, Default, PartialEq)]
pub struct RunSettings {
    /// `backgroundRuns.harness`: `claude` unless the file names another.
    pub harness: String,
    /// `backgroundRuns.model`; none: the harness's own default.
    pub model: Option<String>,
    /// The project's `checks` entry; empty: it has none.
    pub checks: Vec<String>,
    /// The project's `setup` command, run before the agent starts.
    pub setup: Option<String>,
}

/// The run settings for `project` in `settings.json`'s `text`. `checks` and `setup` are per project folder, the longest
/// folder that is the project's or holds it winning, as a session's check list is picked (`studio_core`'s `CheckLists`);
/// there is no default list here. A file that does not parse reads as an empty one.
pub fn run_settings_in(text: &str, project: &str) -> RunSettings {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).unwrap_or_default();
    let word = |value: &serde_json::Value| {
        let word = value.as_str()?.trim();
        (!word.is_empty()).then(|| word.to_string())
    };
    // The entry of the longest folder that holds the project.
    let entry = |key: &str| {
        let folders = json[key].as_object()?;
        folders
            .iter()
            .filter_map(|(folder, value)| {
                let folder = studio_core::paths::read(folder, false);
                studio_core::paths::inside(project, &folder).map(|_| (folder.len(), value))
            })
            .max_by_key(|(length, _)| *length)
            .map(|(_, value)| value)
    };
    let checks = entry("checks").and_then(|list| list.as_array());
    RunSettings {
        harness: word(&json["backgroundRuns"]["harness"]).unwrap_or_else(|| "claude".into()),
        model: word(&json["backgroundRuns"]["model"]),
        checks: checks.map_or_else(Vec::new, |list| list.iter().filter_map(word).collect()),
        setup: entry("setup").and_then(word),
    }
}

/// The plan run cost's figures are turned into (spec #1056, "The plan"): `settings.json`'s `plan`, whose `confirmed` says Daniel
/// confirmed or picked it rather than detection guessing it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub kind: crate::run_cost::PlanKind,
    #[serde(default)]
    pub confirmed: bool,
}

/// `plan` in `settings.json`'s `text`: unknown and not confirmed when it is unset or malformed, as the page reports it
/// (`ui/settings.ts`).
pub fn plan_in(text: &str) -> Plan {
    read_plan(text).unwrap_or_default()
}

/// `plan` in `settings.json`'s `text`: unknown and not confirmed when it is unset; none when it is set but malformed, which is
/// Daniel's to fix, so detection leaves it.
pub fn read_plan(text: &str) -> Option<Plan> {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).unwrap_or_default();
    json.get("plan").map_or(Some(Plan::default()), |plan| {
        serde_json::from_value(plan.clone()).ok()
    })
}

/// Saves Daniel's plan (spec #1056, "The plan"): Change writes his pick, Confirm the detected kind, each as `plan` with
/// `confirmed: true`, which detection never writes over. `expected` is the text the page last read. Returns the new text.
pub fn save_plan(
    expected: Option<String>,
    kind: crate::run_cost::PlanKind,
) -> Result<String, String> {
    let [settings, _] = paths().ok_or("no home folder")?;
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    write_plan(&settings, expected.as_deref(), kind, true)
}

/// `plan` as `{ kind, confirmed }`, one key at a time, as `edit_text` writes only plain values.
fn write_plan(
    settings: &Path,
    expected: Option<&str>,
    kind: crate::run_cost::PlanKind,
    confirmed: bool,
) -> Result<String, String> {
    let key = |leaf: &str| vec!["plan".to_string(), leaf.to_string()];
    let text = write_in(
        settings,
        expected,
        &key("kind"),
        Some(&serde_json::json!(kind)),
    )?;
    write_in(
        settings,
        Some(&text),
        &key("confirmed"),
        Some(&serde_json::json!(confirmed)),
    )
}

/// Detection's write (`plan.rs`): the plan it found, as `plan` with `confirmed: false`, in the `settings.json` at `settings`,
/// under the one lock of the page's writes. Never over a confirmed or malformed plan, and nothing when the file already names
/// what it found: then none. Otherwise the new text.
pub fn detected_plan_in(
    settings: &Path,
    kind: crate::run_cost::PlanKind,
) -> Result<Option<String>, String> {
    let _one_at_a_time = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let text = match fs::read_to_string(settings) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let Some(plan) = read_plan(&text) else {
        return Ok(None);
    };
    if plan.confirmed || plan.kind == kind {
        return Ok(None);
    }
    write_plan(settings, Some(&text), kind, false).map(Some)
}

/// `microWorlds.dshVisual` in `settings.json`'s `text`: the folder that holds dsh-visual's `build.py` and `verify.mjs`, which
/// a micro-world's host check runs (#399), a leading `~/` read as `home`. None when it is unset, empty or not a string: then
/// "Explore this" offers only the prompt to copy.
pub fn micro_worlds_dsh_visual_in(text: &str, home: &Path) -> Option<PathBuf> {
    let json: serde_json::Value = serde_json::from_str(&plain_json(text)).unwrap_or_default();
    let folder = json["microWorlds"]["dshVisual"].as_str()?.trim();
    match folder.strip_prefix("~/") {
        Some(rest) => Some(home.join(rest)),
        None => (!folder.is_empty()).then(|| PathBuf::from(folder)),
    }
}

/// Zed's format as plain JSON: comments and trailing commas outside strings dropped, as
/// `ui/settings.ts`'s `parseJsonc` does.
fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|&c| c != '\n').is_some() {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            '}' | ']' => {
                // `out` holds no comments, so a comma that ends it is a trailing one.
                if let Some(before) = out.trim_end().strip_suffix(',') {
                    out.truncate(before.len());
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Where the API-key writers' keys are kept (spec #320, "API-key writers"): the OS's own store under plotkeeper's own
/// entries, one per writer (the macOS Keychain, the Secret Service on Linux, #510, or the Windows Credential Manager, #1210),
/// or memory in a test. Never another tool's config or the environment. A key goes in and is read back by the writer; the page only ever learns whether one is set.
pub trait ApiKeys: Send + Sync {
    /// Writer `kind`'s key, when one is set.
    fn get(&self, kind: WriterKind) -> Option<String>;
    /// Saves `key` as writer `kind`'s, replacing the one set.
    fn set(&self, kind: WriterKind, key: &str) -> Result<(), String>;
    /// Removes writer `kind`'s key; none set is no error.
    fn remove(&self, kind: WriterKind) -> Result<(), String>;
    /// The store's name as the page says it, such as "the macOS Keychain"; never a key.
    fn store(&self) -> &'static str;
}

/// The Keychain entries: service `plotkeeper`, account `anthropic-api-key` or `openai-api-key`, through the `security`
/// program, which only ever touches these entries.
pub struct Keychain {
    program: PathBuf,
    /// How long one `security` call may take.
    deadline: std::time::Duration,
}

const SERVICE: &str = "plotkeeper";

/// Writer `kind`'s Keychain account: `anthropic-api-key` or `openai-api-key`.
fn account(kind: WriterKind) -> String {
    format!("{}-api-key", kind.program())
}

impl Default for Keychain {
    fn default() -> Self {
        Self::with_program("/usr/bin/security".into())
    }
}

impl Keychain {
    /// The Keychain through `program` in place of `security`, for a test, which must not touch the real Keychain.
    pub fn with_program(program: PathBuf) -> Self {
        Self::with_program_and_deadline(program, std::time::Duration::from_secs(10))
    }

    /// [`with_program`](Self::with_program) with each call cut off at `deadline`, for a test.
    pub fn with_program_and_deadline(program: PathBuf, deadline: std::time::Duration) -> Self {
        Self { program, deadline }
    }

    /// Runs `program` with `args`, `stdin` written whole, through the one process runner, so a call that does not
    /// answer by the deadline, as a locked Keychain waiting on a prompt no one sees, is killed (#915).
    fn run(&self, args: &[&str], stdin: Option<&str>) -> Result<std::process::Output, String> {
        use studio_workbench::run::{RunError, run_until, run_until_with_input};
        let mut command = std::process::Command::new(&self.program);
        command.args(args);
        let ran = match stdin {
            Some(stdin) => run_until_with_input(&mut command, stdin.as_bytes(), self.deadline),
            None => run_until(&mut command, self.deadline),
        };
        match ran {
            // A non-zero exit is the caller's to read, as `security` says "not found" with one.
            Ok(out) | Err(RunError::Failed(out)) => Ok(out),
            Err(RunError::TimedOut(deadline)) => Err(format!(
                "the Keychain did not answer in {} s",
                deadline.as_secs()
            )),
            Err(RunError::Start(e)) => Err(format!("the Keychain could not be reached: {e}")),
        }
    }
}

/// What a save says of a key that is not one ([`plain_key`]).
const NOT_A_KEY: &str = "That is not an API key: it is printable characters with no space.";

/// Whether `key` looks like an API key: printable ASCII with no space, so it is one word on `security -i`'s line.
fn plain_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 512 && key.chars().all(|c| c.is_ascii_graphic())
}

/// `key` as one word of a `security -i` line: in double quotes, its `"` and `\` each after a backslash, which
/// `security` takes as the next character as it is (`split_line`, Apple's `SecurityTool/macOS/security.c`).
fn quoted(key: &str) -> String {
    let mut word = String::from('"');
    for c in key.chars() {
        if c == '"' || c == '\\' {
            word.push('\\');
        }
        word.push(c);
    }
    word.push('"');
    word
}

impl ApiKeys for Keychain {
    fn get(&self, kind: WriterKind) -> Option<String> {
        let account = account(kind);
        let out = self
            .run(
                &["find-generic-password", "-s", SERVICE, "-a", &account, "-w"],
                None,
            )
            .ok()
            .filter(|out| out.status.success())?;
        let key = String::from_utf8(out.stdout).ok()?.trim().to_string();
        (!key.is_empty()).then_some(key)
    }

    fn set(&self, kind: WriterKind, key: &str) -> Result<(), String> {
        if !plain_key(key) {
            return Err(NOT_A_KEY.into());
        }
        // In interactive mode the key goes on standard input, so it never shows in the process list.
        let account = account(kind);
        let command = format!(
            "add-generic-password -U -s {SERVICE} -a {account} -w {}\n",
            quoted(key)
        );
        let out = self.run(&["-i"], Some(&command))?;
        if out.status.success() && self.get(kind).as_deref() == Some(key) {
            Ok(())
        } else {
            Err("The Keychain did not save the key.".into())
        }
    }

    fn remove(&self, kind: WriterKind) -> Result<(), String> {
        let account = account(kind);
        self.run(
            &["delete-generic-password", "-s", SERVICE, "-a", &account],
            None,
        )?;
        match self.get(kind) {
            None => Ok(()),
            Some(_) => Err("The Keychain did not remove the key.".into()),
        }
    }

    fn store(&self) -> &'static str {
        "the macOS Keychain"
    }
}

/// The Secret Service entries on Linux (#510, "API keys"): the same service and accounts as the Keychain's, through
/// `secret-tool` (libsecret) found on the PATH, which only ever touches these entries. There is no fallback: with no
/// `secret-tool` or no Secret Service running, a save is refused with what to install, and no key is read. A call that
/// does not answer by its deadline, 10 s, is killed, so a locked keyring never holds up the server's start.
pub struct SecretTool {
    /// How long one `secret-tool` call may take.
    deadline: std::time::Duration,
}

impl Default for SecretTool {
    fn default() -> Self {
        Self::with_deadline(std::time::Duration::from_secs(10))
    }
}

impl SecretTool {
    /// The Secret Service with each `secret-tool` call cut off at `deadline`, for a test.
    pub fn with_deadline(deadline: std::time::Duration) -> Self {
        Self { deadline }
    }
}

const NO_SECRET_TOOL: &str = "secret-tool is not installed; install libsecret-tools.";
const NO_SECRET_STORE: &str =
    "No secret store on this machine; install a keyring and libsecret-tools, or pick a CLI writer.";
/// What a timed-out `secret-tool` call says, with the action to try again: "save" or "remove".
fn keyring_silent(again: &str) -> String {
    format!(
        "The keyring did not answer; it may be locked and waiting to be unlocked. Unlock it, then {again} again."
    )
}

/// Whether `secret-tool`'s error says no Secret Service is reachable: no session bus to reach it on, or a bus with no
/// store on it (GLib's and D-Bus's own words, which `secret-tool` prints after its name).
fn no_secret_store(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "org.freedesktop.secrets",
        "d-bus",
        "dbus",
        "message bus",
        "could not connect",
    ]
    .iter()
    .any(|marker| error.contains(marker))
}

impl SecretTool {
    /// Runs `secret-tool <action> [--label=…] service plotkeeper account <account>`, `stdin` written whole, then closed,
    /// through the one process runner: one that exits without reading its input is still heard, and one that does not
    /// answer by the deadline, as a locked keyring waiting on an unlock prompt no one sees, is killed. Its error, which
    /// never holds the key, is read only to tell a missing store from another failure.
    fn run(
        &self,
        action: &str,
        kind: WriterKind,
        stdin: Option<&str>,
    ) -> Result<std::process::Output, String> {
        use studio_workbench::run::{RunError, run_until, run_until_with_input};
        let account = account(kind);
        let label = format!("--label=plotkeeper {account}");
        let mut command = std::process::Command::new("secret-tool");
        command.arg(action);
        if action == "store" {
            command.arg(&label);
        }
        command.args(["service", SERVICE, "account", &account]);
        let ran = match stdin {
            Some(stdin) => run_until_with_input(&mut command, stdin.as_bytes(), self.deadline),
            None => run_until(&mut command, self.deadline),
        };
        let out = match ran {
            Ok(out) | Err(RunError::Failed(out)) => out,
            Err(RunError::Start(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(NO_SECRET_TOOL.into());
            }
            Err(RunError::Start(e)) => {
                return Err(format!("the Secret Service could not be reached: {e}"));
            }
            Err(RunError::TimedOut(_)) => {
                return Err(keyring_silent(if action == "clear" {
                    "remove"
                } else {
                    "save"
                }));
            }
        };
        if !out.status.success() && no_secret_store(&String::from_utf8_lossy(&out.stderr)) {
            return Err(NO_SECRET_STORE.into());
        }
        Ok(out)
    }
}

impl ApiKeys for SecretTool {
    fn get(&self, kind: WriterKind) -> Option<String> {
        let out = (self.run("lookup", kind, None).ok()).filter(|out| out.status.success())?;
        let key = String::from_utf8(out.stdout).ok()?.trim().to_string();
        (!key.is_empty()).then_some(key)
    }

    fn set(&self, kind: WriterKind, key: &str) -> Result<(), String> {
        if !plain_key(key) {
            return Err(NOT_A_KEY.into());
        }
        // The key goes on standard input, read whole as the secret, so it never shows in the process list.
        let out = self.run("store", kind, Some(key))?;
        if out.status.success() && self.get(kind).as_deref() == Some(key) {
            Ok(())
        } else {
            Err("The Secret Service did not save the key; check that your keyring is unlocked, then save again.".into())
        }
    }

    fn remove(&self, kind: WriterKind) -> Result<(), String> {
        self.run("clear", kind, None)?;
        match self.get(kind) {
            None => Ok(()),
            Some(_) => Err("The Secret Service did not remove the key.".into()),
        }
    }

    fn store(&self) -> &'static str {
        "the Secret Service"
    }
}

/// The Windows Credential Manager's entries (#1210): one generic credential per writer, `plotkeeper/anthropic-api-key` and
/// `plotkeeper/openai-api-key`, kept on this machine and not roamed, through Windows' own functions. It only ever touches
/// the entries under its prefix.
#[cfg(windows)]
pub struct CredentialManager {
    prefix: String,
}

#[cfg(windows)]
impl Default for CredentialManager {
    fn default() -> Self {
        Self::with_prefix(&format!("{SERVICE}/"))
    }
}

#[cfg(windows)]
impl CredentialManager {
    /// The Credential Manager with its entries under `prefix`, for a test, which must not touch plotkeeper's own.
    pub fn with_prefix(prefix: &str) -> Self {
        Self {
            prefix: prefix.into(),
        }
    }

    /// Writer `kind`'s entry's name, as Windows takes it: UTF-16, NUL-terminated.
    fn target(&self, kind: WriterKind) -> Vec<u16> {
        crate::open_url::wide(&format!("{}{}", self.prefix, account(kind)))
    }
}

#[cfg(windows)]
impl ApiKeys for CredentialManager {
    fn get(&self, kind: WriterKind) -> Option<String> {
        use windows_sys::Win32::Security::Credentials::{
            CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
        };
        let target = self.target(kind);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `target` is NUL-terminated UTF-16 that outlives the call, and `found` is written only on success.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
            return None;
        }
        // SAFETY: the call succeeded, so `found` points at a credential that lives until `CredFree`, and its blob, when not
        // null, at `CredentialBlobSize` bytes; they are copied before it is freed, once.
        let blob = unsafe {
            let credential = &*found;
            let blob = if credential.CredentialBlob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                )
                .to_vec()
            };
            CredFree(found.cast());
            blob
        };
        String::from_utf8(blob).ok().filter(|key| plain_key(key))
    }

    fn set(&self, kind: WriterKind, key: &str) -> Result<(), String> {
        use windows_sys::Win32::Security::Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
        };
        if !plain_key(key) {
            return Err(NOT_A_KEY.into());
        }
        let mut target = self.target(kind);
        let mut blob = key.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: `target` is NUL-terminated UTF-16 and `blob` holds `CredentialBlobSize` bytes; both outlive the call,
        // which only reads them. Every other pointer is null, which a generic credential allows.
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err(format!(
                "The Windows Credential Manager did not save the key: {}",
                std::io::Error::last_os_error()
            ));
        }
        if self.get(kind).as_deref() == Some(key) {
            Ok(())
        } else {
            Err("The Windows Credential Manager did not save the key.".into())
        }
    }

    fn remove(&self, kind: WriterKind) -> Result<(), String> {
        use windows_sys::Win32::{
            Foundation::ERROR_NOT_FOUND,
            Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW},
        };
        let target = self.target(kind);
        // SAFETY: `target` is NUL-terminated UTF-16 that outlives the call.
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_NOT_FOUND.cast_signed()) {
            return Ok(());
        }
        Err(format!(
            "The Windows Credential Manager did not remove the key: {error}"
        ))
    }

    fn store(&self) -> &'static str {
        "the Windows Credential Manager"
    }
}

/// The OS's own key store, which the server is given at start: the Keychain on macOS, the Secret Service on Linux, and
/// the Credential Manager on Windows.
pub fn os_keys() -> std::sync::Arc<dyn ApiKeys> {
    #[cfg(target_os = "macos")]
    let keys = std::sync::Arc::new(Keychain::default());
    #[cfg(target_os = "linux")]
    let keys = std::sync::Arc::new(SecretTool::default());
    #[cfg(windows)]
    let keys = std::sync::Arc::new(CredentialManager::default());
    keys
}

/// Keys kept in memory: a test's, and the server's until it is given the OS's store at start (`os_keys`).
#[derive(Default)]
pub struct MemoryKeys(Mutex<std::collections::HashMap<WriterKind, String>>);

impl ApiKeys for MemoryKeys {
    fn get(&self, kind: WriterKind) -> Option<String> {
        self.0.lock().unwrap().get(&kind).cloned()
    }

    fn set(&self, kind: WriterKind, key: &str) -> Result<(), String> {
        if !plain_key(key) {
            return Err(NOT_A_KEY.into());
        }
        self.0.lock().unwrap().insert(kind, key.into());
        Ok(())
    }

    fn remove(&self, kind: WriterKind) -> Result<(), String> {
        self.0.lock().unwrap().remove(&kind);
        Ok(())
    }

    fn store(&self) -> &'static str {
        "memory"
    }
}

#[cfg(test)]
mod tests;
