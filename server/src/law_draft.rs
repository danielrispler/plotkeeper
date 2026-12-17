//! Law drafts for a part or an accepted map. Changes take the draft lock before the checkout-map writer lock.
use crate::{
    law_answer::{self, DraftLaw},
    map::{self, ReadFrom},
    map_draft, map_review,
    records::{Notice, fnv1a, project_folder},
    run_cost::Figure,
    runner::{End, Ended, Kind, Limits, Request, Runner},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Law {
    pub id: String,
    #[serde(flatten)]
    pub law: DraftLaw,
    pub flag: Option<String>,
    pub why: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    Running,
    Ready,
    Failed { why: String },
    Opened { number: u64, url: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fill {
    pub id: String,
    pub part: String,
    #[serde(flatten)]
    pub state: State,
}

#[derive(Serialize, Deserialize)]
struct StoredFill {
    view: Fill,
    #[serde(default)]
    others: Vec<String>,
    #[serde(default)]
    batch: Option<String>,
    map_hash: u64,
    run: Option<String>,
    proposals: Vec<Law>,
}

impl StoredFill {
    fn covers(&self, part: &str) -> bool {
        self.view.part == part || self.others.iter().any(|p| p == part)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Draft {
    project: String,
    #[serde(default)]
    accepted: Option<PathBuf>,
    fills: Vec<StoredFill>,
    laws: Vec<Law>,
    dropped: usize,
    gone: usize,
}

#[derive(Debug, Serialize)]
pub struct View {
    pub fills: Vec<Fill>,
    pub laws: Vec<Law>,
    pub dropped: usize,
    pub gone: usize,
    pub muted: Option<String>,
    pub estimate: Figure,
}

pub struct LawDrafts {
    runner: Arc<Runner>,
    store: PathBuf,
    writing: Mutex<()>,
    pub(crate) changed: Notice,
}

impl LawDrafts {
    pub fn new(store: PathBuf, runner: &Arc<Runner>) -> Arc<Self> {
        let drafts = Arc::new(Self {
            runner: runner.clone(),
            store,
            writing: Mutex::default(),
            changed: Notice::default(),
        });
        let me = Arc::downgrade(&drafts);
        runner.on_end(move |end| {
            if end.kind == Kind::LawDraft
                && let Some(drafts) = me.upgrade()
                && let Err(why) = drafts.settle(&end)
            {
                log::error!("law draft: {why}");
            }
        });
        drafts
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, main: &str) -> PathBuf {
        project_folder(&self.store, main).with_extension("json")
    }

    fn read(&self, main: &str) -> Result<Draft, String> {
        match fs::read(self.file(main)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Draft {
                project: main.into(),
                ..Draft::default()
            }),
            Err(e) => Err(e.to_string()),
        }
    }
    fn save(&self, draft: &Draft) -> Result<(), String> {
        let bytes = serde_json::to_vec(draft).map_err(|e| e.to_string())?;
        fs::create_dir_all(&self.store)
            .and_then(|()| studio_workbench::write_atomic(&self.file(&draft.project), &bytes))
            .map_err(|e| e.to_string())
    }

    pub fn view(&self, project: &str) -> Result<View, String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let guard = self.lock();
        let draft = self.read(&main)?;
        drop(guard);
        let muted = self
            .runner
            .require_sandbox()
            .map_err(str::to_owned)
            .and_then(|()| checkout(&main).map(drop))
            .err();
        Ok(View {
            fills: draft
                .fills
                .into_iter()
                .flat_map(|f| {
                    let mut views = vec![f.view.clone()];
                    views.extend(f.others.into_iter().map(|part| Fill {
                        part,
                        ..f.view.clone()
                    }));
                    views
                })
                .collect(),
            laws: draft.laws,
            dropped: draft.dropped,
            gone: draft.gone,
            muted,
            estimate: self.runner.costs().estimate(Kind::LawDraft, 1),
        })
    }

    pub fn start(&self, project: &str, part: &str) -> Result<(), String> {
        self.runner.require_sandbox()?;
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let guard = self.lock();
        let source = checkout(&main)?;
        let map = parse(&source)?;
        if !exists(&map, "parts", part) {
            return Err(format!("The map has no part {part}"));
        }
        let mut draft = self.read(&main)?;
        if draft
            .fills
            .iter()
            .any(|f| f.covers(part) && matches!(f.view.state, State::Running))
        {
            return Err(format!("Draft laws is already running for {part}"));
        }
        let result = self.start_groups(&mut draft, &source, &map, vec![vec![part.into()]], None);
        drop(guard);
        self.changed.tell(&main);
        result?.map_or(Ok(()), Err)
    }

    pub(crate) fn prepare_accept(
        &self,
        main: &str,
        source: &str,
    ) -> Result<Option<PathBuf>, String> {
        if self.runner.require_sandbox().is_err() {
            return Ok(None);
        }
        // Journal before the checkout rename. Pickup checks its bytes, and the same atomic
        // draft save records both the journal id and its groups, so replay cannot fill twice.
        fs::create_dir_all(&self.store).map_err(|e| e.to_string())?;
        let mut journal = tempfile::Builder::new()
            .rand_bytes(16)
            .suffix(".accept")
            .tempfile_in(&self.store)
            .map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut journal, &(main, source)).map_err(|e| e.to_string())?;
        journal.as_file().sync_all().map_err(|e| e.to_string())?;
        Ok(Some(journal.keep().map_err(|e| e.to_string())?.1))
    }

    pub(crate) fn launch_accepted(self: &Arc<Self>, path: PathBuf) {
        let drafts = self.clone();
        std::thread::spawn(move || drafts.consume_accept(&path, false));
    }

    fn consume_accept(&self, path: &Path, recovering: bool) {
        let result = (|| -> Result<(), String> {
            let guard = self.lock();
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let (main, source): (String, String) =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let mut draft = self.read(&main)?;
            let saved = draft.accepted.as_deref() == Some(path);
            let written = saved
                || !recovering
                || fs::read_to_string(Path::new(&main).join(system_map::MAP_FILE))
                    .ok()
                    .as_ref()
                    == Some(&source);
            if self.runner.require_sandbox().is_ok() && written {
                let batch = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or("Missing accepted map id")?;
                let map = parse(&source)?;
                let groups = if saved {
                    self.unsubmitted(&draft, batch)
                } else {
                    map_draft::writer_groups(Path::new(&main), &source, &map, |part| {
                        !draft
                            .fills
                            .iter()
                            .any(|f| f.covers(part) && matches!(f.view.state, State::Running))
                    })?
                };
                draft.accepted = Some(path.into());
                self.start_groups(&mut draft, &source, &map, groups, Some(batch.to_string()))?;
            }
            fs::remove_file(path).map_err(|e| e.to_string())?;
            drop(guard);
            self.changed.tell(&main);
            Ok(())
        })();
        if let Err(why) = result {
            log::error!("accepted map law draft: {why}");
        }
    }

    fn unsubmitted(&self, draft: &Draft, batch: &str) -> Vec<Vec<String>> {
        let costs = self.runner.costs();
        draft
            .fills
            .iter()
            .filter(|f| {
                f.batch.as_deref() == Some(batch)
                    && f.run.as_ref() == Some(&f.view.id)
                    && self.runner.saved_end(&f.view.id).is_err()
                    && !costs.recorded(&f.view.id)
            })
            .map(|f| {
                std::iter::once(f.view.part.clone())
                    .chain(f.others.iter().cloned())
                    .collect()
            })
            .collect()
    }

    fn start_groups(
        &self,
        draft: &mut Draft,
        source: &str,
        map: &Value,
        groups: Vec<Vec<String>>,
        mut batch: Option<String>,
    ) -> Result<Option<String>, String> {
        let mut requests = Vec::new();
        let mut failure = None;
        for parts in groups {
            let replace_at = draft
                .fills
                .iter()
                .position(|fill| parts.contains(&fill.view.part));
            draft.fills.retain_mut(|fill| {
                fill.others.retain(|p| !parts.contains(p));
                if parts.contains(&fill.view.part) {
                    let Some(next) = fill.others.pop() else {
                        return false;
                    };
                    fill.view.part = next;
                }
                true
            });
            let folder = self.folder(&draft.project, source);
            let (id, run, state) = match folder {
                Ok(folder) => {
                    let id = map_draft::run_id(&folder).ok_or("The writer has no run id")?;
                    let subject = batch.get_or_insert_with(|| id.clone());
                    requests.push((
                        id.clone(),
                        request(
                            &draft.project,
                            folder,
                            law_answer::writer_prompt(map, &parts),
                            subject,
                            u32::try_from(parts.len()).ok(),
                        ),
                    ));
                    (id.clone(), Some(id), State::Running)
                }
                Err(why) => {
                    failure = Some(why.clone());
                    (parts[0].clone(), None, State::Failed { why })
                }
            };
            let mut parts = parts.into_iter();
            let at = replace_at
                .unwrap_or(draft.fills.len())
                .min(draft.fills.len());
            draft.fills.insert(
                at,
                StoredFill {
                    view: Fill {
                        id,
                        part: parts.next().unwrap(),
                        state,
                    },
                    others: parts.collect(),
                    batch: batch.clone(),
                    map_hash: fnv1a(source),
                    run,
                    proposals: vec![],
                },
            );
        }
        self.save(draft)?;
        if let Some(batch) = batch {
            // Joining separately lets a writer whose harness refuses preparation fail alone.
            for (id, request) in requests {
                if let Err(e) = self.runner.join(&batch, request) {
                    let fill = draft
                        .fills
                        .iter_mut()
                        .find(|f| f.run.as_ref() == Some(&id))
                        .unwrap();
                    fail(fill, e.line.clone());
                    failure = Some(e.line);
                    self.save(draft)?;
                }
            }
        }
        Ok(failure)
    }

    fn folder(&self, main: &str, source: &str) -> Result<PathBuf, String> {
        let folder = self.runner.new_folder()?;
        map_draft::fill(Path::new(main), map_draft::Files::Checkout, &folder, source)?;
        Ok(folder)
    }

    fn settle(&self, end: &Ended) -> Result<(), String> {
        let guard = self.lock();
        let mut draft = self.read(&end.project)?;
        let Some(at) = draft
            .fills
            .iter()
            .position(|f| f.run.as_deref() == Some(&end.id))
        else {
            return Ok(());
        };
        let hold = self.runner.hold(&end.id);
        let writer = end.id == draft.fills[at].view.id;
        let role = if writer { "writer" } else { "reviewer" };
        let result = match self.runner.outcome(&end.id) {
            Some(out) if !matches!(out.end, End::Done | End::Denied) => {
                Err(map_draft::ended(role, &out))
            }
            Some(out) => checkout(&end.project).and_then(|_| {
                if writer {
                    self.written(&mut draft, at, &end.folder, &out.result)
                } else {
                    reviewed(&mut draft, at, &out.result)
                }
            }),
            None if end.end == End::Cancelled => Err(format!("The {role} was cancelled")),
            None => Err(format!(
                "The {role} ended and its result is unavailable ({:?})",
                end.end
            )),
        };
        if let Err(why) = result {
            fail(&mut draft.fills[at], why);
        }
        self.save(&draft)?;
        drop(guard);
        if let Some(hold) = hold {
            drop(hold);
            if let Err(why) = self.runner.cancel(&end.id) {
                log::warn!("law draft: run {} was not dismissed: {why}", end.id);
            }
        }
        self.changed.tell(&end.project);
        Ok(())
    }

    fn written(
        &self,
        draft: &mut Draft,
        at: usize,
        folder: &Path,
        answer: &str,
    ) -> Result<(), String> {
        let source =
            fs::read_to_string(folder.join(system_map::MAP_FILE)).map_err(|e| e.to_string())?;
        let mut map = parse(&source)?;
        let waiting = draft
            .laws
            .iter()
            .chain(draft.fills.iter().flat_map(|f| &f.proposals));
        let mut earlier: BTreeSet<String> = waiting.clone().map(|law| law.id.clone()).collect();
        // Previous fills count as existing wording. The writer's cap applies to this answer.
        let existing = map["laws"]
            .as_array_mut()
            .ok_or("The map has no laws array")?;
        for law in waiting {
            let (_, target) = law
                .law
                .target
                .split_once(':')
                .ok_or("Invalid draft target")?;
            existing.push(serde_json::json!({"id":law.id,"on":target,"text":law.law.sentence,"backing":"trust"}));
        }
        let tracked = system_map::tracked_files(Path::new(&draft.project))?;
        let (laws, dropped) = law_answer::check_answer(&map, &tracked, answer)
            .ok_or("The writer gave no readable laws")?;
        draft.dropped += dropped;
        let fill = &mut draft.fills[at];
        for law in laws {
            let (kind, target) = law.target.split_once(':').unwrap();
            let scoped = match kind {
                "part" => fill.covers(target),
                "link" => map["links"].as_array().into_iter().flatten().any(|l| {
                    l["id"] == target
                        && l["from"].as_str().is_some_and(|p| fill.covers(p))
                        && l["kind"] == "import"
                }),
                _ => false,
            };
            if !scoped || !system_map::is_id(target) {
                draft.dropped += 1;
                continue;
            }
            let id = law_answer::law_id(&map, target, &law.sentence, &earlier);
            earlier.insert(id.clone());
            fill.proposals.push(Law {
                id,
                law,
                flag: None,
                why: None,
            });
        }
        if fill.proposals.is_empty() {
            fill.run = None;
            fill.view.state = State::Ready;
            return Ok(());
        }
        let asked = fill
            .proposals
            .iter()
            .map(|l| (l.id.clone(), l.law.clone()))
            .collect::<Vec<_>>();
        let prompt = map_review::law_prompt(&asked);
        let folder = self.folder(&draft.project, &source)?;
        let batch = fill.batch.clone().unwrap_or_else(|| fill.view.id.clone());
        fill.run = Some(map_draft::run_id(&folder).ok_or("The reviewer has no run id")?);
        let req = request(&draft.project, folder, prompt, &batch, None);
        self.save(draft)?;
        self.runner.join(&batch, req).map_err(|e| e.line)?;
        Ok(())
    }

    fn change(
        &self,
        project: &str,
        apply: impl FnOnce(&mut Draft) -> Result<(), String>,
    ) -> Result<(), String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let guard = self.lock();
        let mut draft = self.read(&main)?;
        apply(&mut draft)?;
        self.save(&draft)?;
        drop(guard);
        self.changed.tell(&main);
        Ok(())
    }
    pub fn edit(&self, project: &str, id: &str, sentence: &str) -> Result<(), String> {
        self.change(project, |draft| {
            let at = position(draft, id)?;
            let map = parse(&checkout(&draft.project)?)?;
            let files = system_map::tracked_files(Path::new(&draft.project))?;
            let others = draft
                .laws
                .iter()
                .chain(draft.fills.iter().flat_map(|f| &f.proposals))
                .filter(|l| l.id != id)
                .map(|l| l.law.clone())
                .collect::<Vec<_>>();
            draft.laws[at].law =
                law_answer::check_edit(&map, &files, &others, &draft.laws[at].law, sentence)
                    .ok_or("This sentence does not pass the law answer check")?;
            Ok(())
        })
    }
    pub fn drop_law(&self, project: &str, id: &str) -> Result<(), String> {
        self.change(project, |draft| {
            let at = position(draft, id)?;
            draft.laws.remove(at);
            Ok(())
        })
    }

    pub fn keep(&self, project: &str, id: Option<&str>) -> Result<(), String> {
        self.change(project, |draft| keep_checkout(draft, id))
    }

    pub fn pick_up(&self) {
        let (journals, files): (Vec<_>, Vec<_>) = fs::read_dir(&self.store)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .partition(|path| path.extension().is_some_and(|ext| ext == "accept"));
        // Finish any handoff before marking a saved group whose run is missing as lost.
        for journal in journals {
            self.consume_accept(&journal, true);
        }
        for file in files {
            let Ok(bytes) = fs::read(file) else {
                continue;
            };
            let Ok(draft) = serde_json::from_slice::<Draft>(&bytes) else {
                continue;
            };
            for id in draft.fills.iter().filter_map(|f| f.run.as_ref()) {
                let result = match self.runner.saved_end(id) {
                    Ok(None) => continue,
                    Ok(Some(end)) => self.settle(&end),
                    Err(why) => self.change(&draft.project, |stored| {
                        if let Some(fill) =
                            stored.fills.iter_mut().find(|f| f.run.as_ref() == Some(id))
                        {
                            fail(fill, why);
                        }
                        Ok(())
                    }),
                };
                if let Err(why) = result {
                    log::error!("law draft pickup: {why}");
                }
            }
        }
    }
}

fn keep_checkout(draft: &mut Draft, id: Option<&str>) -> Result<(), String> {
    if let Some(id) = id {
        position(draft, id)?;
    }
    let guard = crate::map_edits::lock();
    let root = Path::new(&draft.project);
    let path = root.join(system_map::MAP_FILE);
    let before = crate::map_edits::checkout_text(&path)?;
    let source = checkout(&draft.project)?;
    if map::readable(&before)? != source {
        return Err("The checkout map changed: keep again".into());
    }
    let mut map = parse(&source)?;
    let mut changed = false;
    let pending = draft
        .laws
        .iter()
        .chain(draft.fills.iter().flat_map(|f| &f.proposals))
        .map(|l| l.id.clone())
        .collect();
    for law in draft.laws.iter().filter(|l| id.is_none_or(|id| id == l.id)) {
        let (kind, on) = law
            .law
            .target
            .split_once(':')
            .ok_or("Invalid draft target")?;
        if !exists(&map, if kind == "part" { "parts" } else { "links" }, on) {
            draft.gone += 1;
            draft.dropped += 1;
            continue;
        }
        // A retry after the checkout was written but the draft could not be saved.
        if map["laws"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|l| l["on"] == on && l["text"] == law.law.sentence)
        {
            continue;
        }
        let taken = ["parts", "links", "actors", "zones", "flows", "laws"]
            .iter()
            .any(|key| exists(&map, key, &law.id));
        let kept_id = if taken {
            law_answer::law_id(&map, on, &law.law.sentence, &pending)
        } else {
            law.id.clone()
        };
        let laws = map["laws"]
            .as_array_mut()
            .ok_or("The map has no laws array")?;
        laws.push(
            serde_json::json!({"id":kept_id,"on":on,"text":law.law.sentence,"backing":"trust"}),
        );
        changed = true;
    }
    if changed {
        use std::io::Write;
        let text = map_draft::ordered(&map)?;
        let problems = system_map::check_text(root, map::checkout_files(root)?, &text).problems;
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let mut temp = tempfile::NamedTempFile::new_in(root).map_err(|e| e.to_string())?;
        temp.write_all(text.as_bytes())
            .and_then(|()| temp.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        if crate::map_edits::checkout_text(&path)? != before {
            return Err("The checkout map changed: keep again".into());
        }
        temp.persist(path).map_err(|e| e.to_string())?;
    }
    drop(guard);
    draft.laws.retain(|l| id.is_some_and(|id| id != l.id));
    Ok(())
}

fn fail(fill: &mut StoredFill, why: String) {
    fill.view.state = State::Failed { why };
    fill.run = None;
    fill.proposals.clear();
}

fn reviewed(draft: &mut Draft, at: usize, answer: &str) -> Result<(), String> {
    let fill = &mut draft.fills[at];
    let items: Vec<_> = fill
        .proposals
        .iter()
        .map(|l| map_review::ReviewItem {
            id: format!("law:{}/text", l.id),
            hash: String::new(),
            kind: Default::default(),
        })
        .collect();
    let verdicts = map_review::read_answer(answer, &items);
    if verdicts.is_empty() {
        return Err("The reviewer gave no readable verdict for any drafted law".into());
    }
    for (mut law, item) in fill.proposals.drain(..).zip(items) {
        let Some(verdict) = verdicts.iter().find(|v| v.id == item.id) else {
            draft.dropped += 1;
            continue;
        };
        if verdict.verdict != map_review::VERDICTS[0] {
            if verdict.why.is_empty() {
                draft.dropped += 1;
                continue;
            }
            law.flag = Some(verdict.verdict.clone());
            law.why = Some(verdict.why.clone());
        }
        draft.laws.push(law);
    }
    fill.run = None;
    fill.view.state = State::Ready;
    Ok(())
}

fn checkout(main: &str) -> Result<String, String> {
    let read = map::read_map(Path::new(main));
    if read.from != Some(ReadFrom::Checkout) {
        return Err("Draft laws needs a map read from the checkout.".into());
    }
    read.source.ok_or_else(|| {
        read.note
            .unwrap_or_else(|| "The checkout map does not read".into())
    })
}
fn parse(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}
fn exists(map: &Value, key: &str, id: &str) -> bool {
    map[key]
        .as_array()
        .into_iter()
        .flatten()
        .any(|e| e["id"] == id)
}
fn request(
    main: &str,
    folder: PathBuf,
    prompt: String,
    subject: &str,
    units: Option<u32>,
) -> Request {
    Request {
        kind: Kind::LawDraft,
        project: main.into(),
        folder,
        prompt,
        limits: Limits::of(Kind::LawDraft),
        model: Kind::LawDraft.default_model().map(str::to_owned),
        units,
        update: false,
        subject: Some(subject.into()),
    }
}
fn position(draft: &Draft, id: &str) -> Result<usize, String> {
    draft
        .laws
        .iter()
        .position(|l| l.id == id)
        .ok_or_else(|| format!("No undecided law {id}"))
}
