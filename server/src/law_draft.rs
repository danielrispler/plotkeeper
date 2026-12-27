//! Law drafts for a part or an accepted map. Changes take the draft lock before the checkout-map writer lock.
use crate::{
    back_a_law,
    law_answer::{self, DraftLaw},
    map::{self, ReadFrom},
    map_draft::{self, Instead},
    map_review,
    records::{Notice, fnv1a, project_folder},
    run_cost::Figure,
    runner::{self, End, Ended, Kind, Limits, Request, Runner},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fmt::Write as _,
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
    // Its id is the writer's run.
    view: Fill,
    #[serde(default)]
    others: Vec<String>,
    #[serde(default)]
    batch: Option<String>,
    #[serde(default)]
    commit: Option<String>,
    #[serde(default)]
    pr_route: Option<bool>,
    map_hash: u64,
    // The run waited for: the writer while it is `view.id`, the reviewer with any other id, none once both are done.
    run: Option<String>,
    proposals: Vec<Law>,
}

impl StoredFill {
    fn covers(&self, part: &str) -> bool {
        self.view.part == part || self.others.iter().any(|p| p == part)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Delivery {
    id: String,
    // The fills whose laws these are; empty when they came from Keep.
    fills: Vec<String>,
    laws: Vec<Law>,
    // Saved before pushing, so recovery can report the count for the map actually pushed.
    attempted: Option<usize>,
    // Its last opening failed: a Keep's laws are undecided again, and the next Keep looks for a PR it may have opened.
    #[serde(default)]
    failed: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Draft {
    project: String,
    #[serde(default)]
    accepted: Option<PathBuf>,
    #[serde(default)]
    deliveries: Vec<Delivery>,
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
    /// The last accepted map's fill failed and no part was drafted since, so there is no law to decide.
    pub all_failed: bool,
    pub muted: Option<String>,
    pub muted_parts: BTreeMap<String, String>,
    pub estimate: Figure,
}

#[derive(Serialize, Deserialize)]
struct Accept {
    main: String,
    source: String,
    /// For a merged First map PR: the pending file its merge deletes, and the commit the map was read at.
    merged: Option<(PathBuf, String)>,
}

struct LawRun {
    request: Request,
    // Reviewers reuse the writer's exact facts, even if the checkout changes.
    writer_parts: Option<Vec<String>>,
}

pub struct LawDrafts {
    runner: Arc<Runner>,
    store: PathBuf,
    writing: Mutex<()>,
    opening: Mutex<()>,
    accepting: Mutex<()>,
    gh: Arc<map_draft::Gh>,
    pub(crate) changed: Notice,
    pub(crate) reviews: Arc<map_review::MapReviews>,
}

/// The same background step can fail to read, save or open a PR. Keep the cause
/// until it is logged. Commands still return the original reason to the caller.
struct DraftError {
    message: String,
    save: bool,
}

impl DraftError {
    fn log(self, context: &str) {
        let target = if self.save {
            crate::SAVE_TARGET
        } else {
            module_path!()
        };
        log::error!(target: target, "{context}: {}", self.message);
    }
}

impl From<String> for DraftError {
    fn from(message: String) -> Self {
        Self {
            message,
            save: false,
        }
    }
}

impl From<&str> for DraftError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl From<DraftError> for String {
    fn from(error: DraftError) -> Self {
        error.message
    }
}

impl LawDrafts {
    pub fn new(store: PathBuf, runner: &Arc<Runner>) -> Arc<Self> {
        Self::with_gh(store, runner, Arc::default())
    }

    pub(crate) fn with_gh(
        store: PathBuf,
        runner: &Arc<Runner>,
        gh: Arc<map_draft::Gh>,
    ) -> Arc<Self> {
        let reviews = map_review::MapReviews::new(
            map_review::Config {
                store: store.with_file_name("map-reviews"),
                gh: gh.configured_program(),
                ratify: store.with_file_name(crate::ratify::FILE),
            },
            runner,
        );
        let drafts = Arc::new(Self {
            reviews,
            gh,
            opening: Mutex::default(),
            accepting: Mutex::default(),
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
                why.log("law draft");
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
    fn save(&self, draft: &Draft) -> Result<(), DraftError> {
        serde_json::to_vec(draft)
            .map_err(io::Error::other)
            .and_then(|bytes| {
                fs::create_dir_all(&self.store)?;
                studio_workbench::write_atomic(&self.file(&draft.project), &bytes)
            })
            .map_err(|e| DraftError {
                message: e.to_string(),
                save: true,
            })
    }

    /// [`source`], refused on the default branch's map while no PR can open for its laws.
    fn open_source(&self, main: &str) -> Result<(String, Option<String>), String> {
        let found = source(main)?;
        let muted = found
            .1
            .as_ref()
            .and_then(|_| self.gh.muted(main, Instead::Laws));
        muted.map_or(Ok(found), Err)
    }

    pub fn view(&self, project: &str) -> Result<View, String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        // Saves replace the file atomically, so drawing never waits for a writer.
        let draft = self.read(&main)?;
        let mut muted_parts = BTreeMap::new();
        let muted = self
            .runner
            .require_sandbox(Kind::LawDraft)
            .map_err(str::to_owned)
            .and_then(|()| {
                let (text, commit) = self.open_source(&main)?;
                muted_parts = pending_parts(&main, &text, commit.as_deref())?;
                Ok(())
            })
            .err();
        let last = draft.accepted.as_deref().and_then(Path::file_name);
        let all_failed = last.is_some()
            && draft
                .fills
                .iter()
                .any(|f| f.batch.as_deref().map(OsStr::new) == last)
            && draft
                .fills
                .iter()
                .all(|f| matches!(f.view.state, State::Failed { .. }));
        Ok(View {
            all_failed,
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
            muted_parts,
            estimate: self.runner.costs().estimate(Kind::LawDraft, 1),
        })
    }

    pub fn start(self: &Arc<Self>, project: &str, part: &str) -> Result<(), String> {
        self.runner.require_sandbox(Kind::LawDraft)?;
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let (source, commit) = self.open_source(&main)?;
        let map = parse(&source)?;
        if !exists(&map, "parts", part) {
            if let Some(reason) = pending_parts(&main, &source, commit.as_deref())?.remove(part) {
                return Err(reason);
            }
            return Err(format!("The map has no part {part}"));
        }
        let guard = self.lock();
        let mut draft = self.read(&main)?;
        if let Some(delivery) = draft.deliveries.iter().find(|d| {
            draft
                .fills
                .iter()
                .any(|f| f.covers(part) && d.fills.contains(&f.view.id))
        }) {
            let id = delivery.id.clone();
            drop(guard);
            return self.deliver(&main, &id).map(drop).map_err(String::from);
        }
        if draft
            .fills
            .iter()
            .any(|f| f.covers(part) && matches!(f.view.state, State::Running))
        {
            return Err(format!("Draft laws is already running for {part}"));
        }
        let (requests, failure) = self.prepare_groups(
            &mut draft,
            &source,
            vec![vec![part.into()]],
            None,
            commit.as_deref(),
        )?;
        drop(guard);
        self.submit_runs(&main, &source, commit.as_deref(), requests, failure)?
            .map_or(Ok(()), Err)
    }

    // Only old versions created .accept journals. Finish the work already requested
    // before an upgrade, without starting a fill for a new save or a newly merged PR.
    fn consume_accept(self: &Arc<Self>, path: &Path) {
        let result = (|| -> Result<(), DraftError> {
            let _accepting = self
                .accepting
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let Accept {
                main,
                source,
                merged,
            } = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let snapshot = self.read(&main)?;
            let saved = snapshot.accepted.as_deref() == Some(path);
            let written = saved
                || merged
                    .as_ref()
                    .is_some_and(|(pending, _)| !pending.exists())
                || merged.is_none()
                    && fs::read_to_string(crate::personal_map::file(Path::new(&main)))
                        .ok()
                        .as_ref()
                        == Some(&source);
            // A merged map's laws have only a PR to arrive in.
            let muted = merged
                .as_ref()
                .filter(|_| written)
                .and_then(|_| self.gh.muted(&main, Instead::Laws));
            if let Some(why) = &muted {
                log::warn!("accepted map law draft: {why}");
            }
            if self.runner.require_sandbox(Kind::LawDraft).is_ok() && written && muted.is_none() {
                let batch = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or("Missing accepted map id")?;
                let map = parse(&source)?;
                let groups = if saved {
                    self.unsubmitted(&snapshot, batch)
                } else {
                    map_draft::writer_groups(Path::new(&main), &source, &map)?
                };
                let guard = self.lock();
                let mut draft = self.read(&main)?;
                let groups = if saved {
                    groups
                } else {
                    groups
                        .into_iter()
                        .filter_map(|mut parts| {
                            parts.retain(|p| {
                                !draft
                                    .fills
                                    .iter()
                                    .any(|f| f.covers(p) && matches!(f.view.state, State::Running))
                            });
                            (!parts.is_empty()).then_some(parts)
                        })
                        .collect()
                };
                draft.accepted = Some(path.into());
                let commit = merged.as_ref().map(|(_, commit)| commit.as_str());
                let (requests, failure) = self.prepare_groups(
                    &mut draft,
                    &source,
                    groups,
                    Some(batch.to_string()),
                    commit,
                )?;
                // A group whose run folder could not be made never ends: siblings done before a stop wait on it no more.
                let delivery = queue_batch(&mut draft, batch);
                if delivery.is_some() {
                    self.save(&draft)?;
                }
                drop(guard);
                if let Some(id) = delivery {
                    self.deliver_soon(&main, &id);
                }
                if let Some(why) = self.submit_runs(&main, &source, commit, requests, failure)? {
                    log::warn!("accepted map law draft: {why}");
                }
            }
            fs::remove_file(path).map_err(|e| e.to_string())?;
            self.changed.tell(&main);
            Ok(())
        })();
        if let Err(why) = result {
            why.log("accepted map law draft");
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

    fn prepare_groups(
        &self,
        draft: &mut Draft,
        source: &str,
        groups: Vec<Vec<String>>,
        mut batch: Option<String>,
        commit: Option<&str>,
    ) -> Result<(Vec<LawRun>, Option<String>), DraftError> {
        if !groups.is_empty()
            && draft.laws.is_empty()
            && !draft
                .fills
                .iter()
                .any(|f| matches!(f.view.state, State::Running))
        {
            draft.dropped = 0;
            draft.gone = 0;
        }
        let pr_route = batch.as_ref().and_then(|b| {
            draft
                .fills
                .iter()
                .filter(|f| f.batch.as_ref() == Some(b))
                .find_map(|f| f.pr_route)
        });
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
            let folder = self.runner.new_folder();
            let (id, run, state) = match folder {
                Ok(folder) => {
                    let id = map_draft::run_id(&folder).ok_or("The writer has no run id")?;
                    let subject = batch.get_or_insert_with(|| id.clone());
                    requests.push(LawRun {
                        writer_parts: Some(parts.clone()),
                        request: request(
                            &draft.project,
                            folder,
                            "",
                            subject,
                            u32::try_from(parts.len()).ok(),
                        )?,
                    });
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
                    commit: commit.map(str::to_owned),
                    pr_route,
                    map_hash: fnv1a(source),
                    run,
                    proposals: vec![],
                },
            );
        }
        self.save(draft)?;
        Ok((requests, failure))
    }

    fn submit_runs(
        self: &Arc<Self>,
        main: &str,
        source: &str,
        commit: Option<&str>,
        requests: Vec<LawRun>,
        mut failure: Option<String>,
    ) -> Result<Option<String>, DraftError> {
        for LawRun {
            mut request,
            writer_parts,
        } in requests
        {
            let id = map_draft::run_id(&request.folder).ok_or("The writer has no run id")?;
            let batch = request.subject.clone().ok_or("The run has no batch")?;
            let result = map_draft::fill(
                Path::new(main),
                commit.map_or(map_draft::Files::Checkout, map_draft::Files::At),
                &request.folder,
                source,
            )
            .and_then(|()| {
                if let Some(parts) = writer_parts {
                    let map = parse(source)?;
                    let prompt = if map_draft::attach_facts(
                        Path::new(main),
                        commit,
                        &request.folder,
                        source,
                        &parts,
                    )? {
                        law_answer::writer_prompt(&map, &parts)
                    } else {
                        law_answer::reading_prompt(&map, &parts)
                    };
                    request.prompt = runner::cleared(&prompt)?;
                }
                Ok(())
            })
            .and_then(|()| self.runner.join(&batch, request).map_err(|e| e.line));
            if let Err(why) = result {
                failure = Some(why.clone());
                self.fail_run(main, &id, why)?;
            }
        }
        self.changed.tell(main);
        Ok(failure)
    }

    fn fail_run(self: &Arc<Self>, main: &str, id: &str, why: String) -> Result<(), DraftError> {
        let guard = self.lock();
        let mut draft = self.read(main)?;
        let Some(fill) = draft
            .fills
            .iter_mut()
            .find(|f| f.run.as_deref() == Some(id))
        else {
            return Ok(());
        };
        fail(fill, why);
        let batch = fill.batch.clone();
        let delivery = batch.and_then(|batch| queue_batch(&mut draft, &batch));
        self.save(&draft)?;
        drop(guard);
        if let Some(id) = delivery {
            self.deliver_soon(main, &id);
        }
        self.changed.tell(main);
        Ok(())
    }

    fn settle(self: &Arc<Self>, end: &Ended) -> Result<(), DraftError> {
        let route = source(&end.project);
        let snapshot = self.read(&end.project)?;
        let writer_files = snapshot
            .fills
            .iter()
            .find(|f| f.view.id == end.id)
            .map(|f| map_draft::tracked(Path::new(&end.project), f.commit.as_deref()));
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
        let mut review = None;
        let result = match self.runner.outcome(&end.id) {
            Some(out) if !matches!(out.end, End::Done | End::Denied) => {
                Err(map_draft::ended(role, &out))
            }
            Some(out) => match writer_files {
                Some(files) => files
                    .and_then(|files| {
                        // A map that does not read now keeps the route its fill started with.
                        let committed =
                            route.map_or(draft.fills[at].commit.is_some(), |(_, c)| c.is_some());
                        let (folder, answer) = (&end.folder, &out.result);
                        self.written(&mut draft, at, folder, answer, committed, &files)
                    })
                    .map(|asked| review = asked),
                None => reviewed(&mut draft, at, &out.result),
            },
            None if end.end == End::Cancelled => Err(self
                .runner
                .not_started(&end.id)
                .unwrap_or_else(|| format!("The {role} was cancelled"))),
            None => Err(format!(
                "The {role} ended and its result is unavailable ({:?})",
                end.end
            )),
        };
        if let Err(why) = result {
            fail(&mut draft.fills[at], why);
        }
        let batch = draft.fills[at].batch.clone();
        let delivery = batch.and_then(|batch| queue_batch(&mut draft, &batch));
        self.save(&draft)?;
        drop(guard);
        if let Some((request, source)) = review
            && let Err(why) = self.submit_runs(&end.project, &source, None, vec![request], None)
        {
            log::warn!("law reviewer: {}", why.message);
        }
        if let Some(hold) = hold {
            drop(hold);
            if let Err(why) = self.runner.cancel(&end.id) {
                log::warn!("law draft: run {} was not dismissed: {why}", end.id);
            }
        }
        if let Some(id) = delivery {
            self.deliver_soon(&end.project, &id);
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
        committed: bool,
        files: &[String],
    ) -> Result<Option<(LawRun, String)>, String> {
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
        let (laws, dropped) = law_answer::check_answer(&map, files, answer)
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
            return Ok(None);
        }
        // A whole map has one route, even if the map is committed between writer answers.
        let committed = fill.pr_route.unwrap_or(committed);
        if let Some(batch) = fill.batch.clone() {
            for sibling in draft
                .fills
                .iter_mut()
                .filter(|f| f.batch.as_ref() == Some(&batch))
            {
                sibling.pr_route = Some(committed);
            }
        }
        let fill = &mut draft.fills[at];
        if committed {
            fill.run = None;
            return Ok(None);
        }
        let asked = fill
            .proposals
            .iter()
            .map(|l| (l.id.clone(), l.law.clone()))
            .collect::<Vec<_>>();
        let mut prompt = map_review::law_prompt(&asked);
        let reviewer = self.runner.new_folder()?;
        if map_draft::copy_facts(folder, &reviewer)? {
            prompt.push_str(map_draft::FACTS_REVIEWER);
        }
        let batch = fill.batch.clone().unwrap_or_else(|| fill.view.id.clone());
        fill.run = Some(map_draft::run_id(&reviewer).ok_or("The reviewer has no run id")?);
        let req = request(&draft.project, reviewer, &prompt, &batch, None)?;
        Ok(Some((
            LawRun {
                request: req,
                writer_parts: None,
            },
            source,
        )))
    }

    /// Delivers off this thread: a fetch, a push and `gh` hold neither a start nor the runner.
    fn deliver_soon(self: &Arc<Self>, main: &str, id: &str) {
        let (drafts, main, id) = (self.clone(), main.to_owned(), id.to_owned());
        std::thread::spawn(move || {
            if let Err(why) = drafts.deliver(&main, &id) {
                why.log("law draft");
            }
        });
    }

    fn one_opening(&self) -> MutexGuard<'_, ()> {
        self.opening.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn deliver(&self, main: &str, id: &str) -> Result<Option<map_draft::OpenedPr>, DraftError> {
        let _opening = self.one_opening();
        self.deliver_held(main, id)
    }

    /// [`LawDrafts::deliver`] for a caller that holds `opening`.
    fn deliver_held(
        &self,
        main: &str,
        id: &str,
    ) -> Result<Option<map_draft::OpenedPr>, DraftError> {
        let delivery = {
            let _guard = self.lock();
            self.read(main)?.deliveries.into_iter().find(|d| d.id == id)
        };
        let Some(delivery) = delivery else {
            return Ok(None);
        };
        let result = self.open(main, &delivery);
        self.change(main, |draft| {
            let state = match &result {
                Ok((pr, gone)) => {
                    delivered(draft, &delivery, *gone);
                    pr.as_ref().map_or(State::Ready, |pr| State::Opened {
                        number: pr.number,
                        url: pr.url.clone(),
                    })
                }
                Err(why) => {
                    for d in draft.deliveries.iter_mut().filter(|d| d.id == id) {
                        d.failed = true;
                    }
                    State::Failed {
                        why: why.message.clone(),
                    }
                }
            };
            for fill in &mut draft.fills {
                if delivery.fills.contains(&fill.view.id) {
                    fill.view.state = state.clone();
                }
            }
            Ok(())
        })?;
        if let Ok((Some(pr), _)) = &result {
            self.request_review(main, pr, &delivery);
        }
        result.map(|(pr, _)| pr)
    }

    /// A person pressed for it, so it is asked for with automatic briefs on too: left to the brief, turning them off before its turn
    /// would drop it. Keep the normal head guards, verdict reuse and paused queue. A review failure never reopens the PR.
    fn request_review(&self, main: &str, pr: &map_draft::OpenedPr, delivery: &Delivery) {
        let remote = format!("refs/remotes/origin/{}", branch(delivery));
        let repo = Path::new(main);
        let head = map::git(repo, &["rev-parse", "--verify", &remote]).or_else(|_| {
            // A single-branch clone doesn't track the pushed branch. Its commit is still local.
            let pull = format!("refs/pull/{}/head", pr.number);
            let listed = map::git(repo, &["ls-remote", "--exit-code", "origin", &pull])?;
            listed
                .split_once('\t')
                .filter(|(_, name)| *name == pull)
                .map(|(oid, _)| oid.to_owned())
                .ok_or_else(|| format!("missing {pull}"))
        });
        match head {
            Ok(head) => {
                self.reviews.request(main, pr.number, &head);
            }
            Err(why) => log::warn!("Law draft PR #{}: cannot find its head: {why}", pr.number),
        }
    }

    fn open(
        &self,
        main: &str,
        delivery: &Delivery,
    ) -> Result<(Option<map_draft::OpenedPr>, usize), DraftError> {
        let repo = Path::new(main);
        let reference = back_a_law::default_branch_now(repo)?;
        let mut gone = delivery.attempted.unwrap_or_default();
        if delivery.attempted.is_some()
            && let Some(pr) = self.earlier(main, &reference, delivery)?
        {
            return Ok((Some(pr), gone));
        }
        // open_draft returns the callback's error as a string. Keep its kind across that boundary.
        let mut save = false;
        let url = back_a_law::open_draft(
            &back_a_law::DraftPr {
                repo,
                data: &self.store,
                gh: self.gh.program(),
                reference: &reference,
                branch: &branch(delivery),
                title: "Add laws to the system map",
                message: "Drafted on trust by plotkeeper.",
            },
            |work, _| {
                let path = work.join(system_map::MAP_FILE);
                let mut map = parse(&map::readable(&crate::map_edits::checkout_text(&path)?)?)?;
                let reserved = delivery.laws.iter().map(|l| l.id.clone()).collect();
                let (added, missing) = add_laws(&mut map, &delivery.laws, &reserved)?;
                gone = missing;
                if added.is_empty() {
                    return Ok(None);
                }
                let text = map_draft::ordered(&map)?;
                let problems =
                    system_map::check_text(work, system_map::tracked_files(work)?, &text).problems;
                if !problems.is_empty() {
                    return Err(problems.join("\n"));
                }
                fs::write(path, text).map_err(|e| {
                    save = true;
                    e.to_string()
                })?;
                map::git(work, &["add", "--", system_map::MAP_FILE])?;
                self.change(main, |draft| {
                    draft
                        .deliveries
                        .iter_mut()
                        .find(|d| d.id == delivery.id)
                        .ok_or("The law draft is gone")?
                        .attempted = Some(gone);
                    Ok(())
                })
                .map_err(|error| {
                    save = error.save;
                    error.message
                })?;
                let mut body = String::from("These laws are on trust.\n");
                for law in added {
                    write!(
                        body,
                        "\n- {} — {} ({})",
                        code(&law.law.target),
                        code(&law.law.sentence),
                        law.law
                            .files
                            .iter()
                            .map(|f| code(f))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                    .expect("writing to a String");
                }
                Ok(Some(body))
            },
        )
        .map_err(|message| DraftError { message, save })?;
        Ok((url.as_deref().map(opened_pr).transpose()?, gone))
    }

    /// The PR an earlier opening of `delivery` left; else none, and the branch it pushed is gone (`back_a_law::earlier_pr`).
    fn earlier(
        &self,
        main: &str,
        reference: &str,
        delivery: &Delivery,
    ) -> Result<Option<map_draft::OpenedPr>, String> {
        let (repo, gh) = (Path::new(main), self.gh.program());
        back_a_law::earlier_pr(repo, gh, reference, &branch(delivery))?
            .as_deref()
            .map(opened_pr)
            .transpose()
    }

    fn change(
        &self,
        project: &str,
        apply: impl FnOnce(&mut Draft) -> Result<(), String>,
    ) -> Result<(), DraftError> {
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
            let (text, commit) = source(&draft.project)?;
            let map = parse(&text)?;
            let files = map_draft::tracked(Path::new(&draft.project), commit.as_deref())?;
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
        .map_err(String::from)
    }
    pub fn drop_law(&self, project: &str, id: &str) -> Result<(), String> {
        self.change(project, |draft| {
            let at = position(draft, id)?;
            draft.laws.remove(at);
            Ok(())
        })
        .map_err(String::from)
    }

    pub fn keep(
        &self,
        project: &str,
        id: Option<&str>,
    ) -> Result<Option<map_draft::OpenedPr>, String> {
        let main = studio_workbench::main_checkout(Path::new(project))?;
        if source(&main)?.1.is_none() {
            self.change(&main, |draft| keep_checkout(draft, id))?;
            return Ok(None);
        }
        let _opening = self.one_opening();
        let (earlier, proposed) = self.recover_keeps(&main)?;
        let delivery_id = {
            let _guard = self.lock();
            let mut draft = self.read(&main)?;
            let laws: Vec<_> = draft
                .laws
                .iter()
                .filter(|l| id.is_none_or(|id| l.id == id) && !proposed.contains(&l.id))
                .cloned()
                .collect();
            if laws.is_empty() {
                return match id {
                    Some(id) if earlier.is_none() => Err(format!("No undecided law {id}")),
                    _ => Ok(earlier),
                };
            }
            let id = format!("{:016x}", getrandom::u64().map_err(|e| e.to_string())?);
            draft.deliveries.push(Delivery {
                id: id.clone(),
                laws,
                fills: vec![],
                attempted: None,
                failed: false,
            });
            self.save(&draft)?;
            id
        };
        self.deliver_held(&main, &delivery_id).map_err(String::from)
    }

    /// Clears away the Keeps that stopped short. One whose PR did open, its reply lost, takes its laws out of the draft: the PR,
    /// and the ids it proposes. A law edited since stays undecided, so it never goes into a second PR unseen.
    fn recover_keeps(
        &self,
        main: &str,
    ) -> Result<(Option<map_draft::OpenedPr>, BTreeSet<String>), String> {
        let keeps: Vec<_> = {
            let _guard = self.lock();
            let deliveries = self.read(main)?.deliveries;
            deliveries
                .into_iter()
                .filter(|d| d.fills.is_empty())
                .collect()
        };
        let (mut opened, mut proposed) = (None, BTreeSet::new());
        for keep in keeps {
            let found = if keep.attempted.is_some() {
                let reference = back_a_law::default_branch_now(Path::new(main))?;
                self.earlier(main, &reference, &keep)?
            } else {
                None
            };
            self.change(main, |draft| {
                if found.is_some() {
                    delivered(draft, &keep, keep.attempted.unwrap_or_default());
                } else {
                    draft.deliveries.retain(|d| d.id != keep.id);
                }
                Ok(())
            })?;
            if let Some(pr) = &found {
                self.request_review(main, pr, &keep);
                proposed.extend(keep.laws.into_iter().map(|l| l.id));
                opened = found;
            }
        }
        Ok((opened, proposed))
    }

    pub fn pick_up(self: &Arc<Self>) {
        let (journals, files): (Vec<_>, Vec<_>) = fs::read_dir(&self.store)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .partition(|path| path.extension().is_some_and(|ext| ext == "accept"));
        let handed = |batch: &Option<String>| {
            let batch = batch.as_deref().map(OsStr::new);
            batch.is_some() && journals.iter().any(|journal| journal.file_name() == batch)
        };
        let mut waiting = Vec::new();
        for file in files {
            let Ok(bytes) = fs::read(file) else {
                continue;
            };
            let Ok(draft) = serde_json::from_slice::<Draft>(&bytes) else {
                continue;
            };
            for delivery in &draft.deliveries {
                // A failed Keep left its laws undecided: only a click opens their PR.
                if !(delivery.fills.is_empty() && delivery.failed) {
                    self.deliver_soon(&draft.project, &delivery.id);
                }
            }
            for fill in &draft.fills {
                let Some(run) = fill.run.clone() else {
                    continue;
                };
                if handed(&fill.batch) {
                    waiting.push((draft.project.clone(), run));
                } else {
                    self.reconcile(&draft.project, &run);
                }
            }
        }
        if journals.is_empty() {
            return;
        }
        // A handoff copies the repository for each group, so it does not hold the start. `waiting` was read before the page is
        // served: a fill the page saves but has not submitted yet is not in it, and so never reads as lost.
        let drafts = self.clone();
        std::thread::spawn(move || {
            for journal in journals {
                drafts.consume_accept(&journal);
            }
            for (project, run) in waiting {
                drafts.reconcile(&project, &run);
            }
        });
    }

    /// Settles `run` when it ended meanwhile, and fails its fill when the runner no longer knows it.
    fn reconcile(self: &Arc<Self>, project: &str, run: &str) {
        let result = match self.runner.saved_end(run) {
            Ok(None) => Ok(()),
            Ok(Some(end)) => self.settle(&end),
            Err(why) => self.fail_run(project, run, why),
        };
        if let Err(why) = result {
            why.log("law draft pickup");
        }
    }
}

fn branch(delivery: &Delivery) -> String {
    format!("law-draft/{}", delivery.id)
}

fn opened_pr(url: &str) -> Result<map_draft::OpenedPr, String> {
    back_a_law::pr_number(url)
        .map(|(number, url)| map_draft::OpenedPr { number, url })
        .ok_or_else(|| format!("gh did not say the PR's number: {url}"))
}

/// `text` as a Markdown code span, its fence longer than any run of backticks in it: GitHub reads no mention and no closing
/// word there.
fn code(text: &str) -> String {
    let text = text.replace(char::is_control, " ");
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let pad = if longest > 0 { " " } else { "" };
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// `delivery` is done, `gone` of its laws having lost their target: a Keep's laws leave the draft, but one edited since.
fn delivered(draft: &mut Draft, delivery: &Delivery, gone: usize) {
    if delivery.fills.is_empty() {
        draft.laws.retain(|l| {
            !delivery
                .laws
                .iter()
                .any(|kept| kept.id == l.id && kept.law.sentence == l.law.sentence)
        });
    }
    draft.deliveries.retain(|d| d.id != delivery.id);
    draft.gone += gone;
    draft.dropped += gone;
}

fn keep_checkout(draft: &mut Draft, id: Option<&str>) -> Result<(), String> {
    if let Some(id) = id {
        position(draft, id)?;
    }
    let guard = crate::map_edits::lock();
    let root = Path::new(&draft.project);
    let source = checkout(&draft.project)?;
    let path = (map::read_map(root).file).ok_or("The checkout map changed: keep again")?;
    let before = crate::map_edits::checkout_text(&path)?;
    if map::readable(&before)? != source {
        return Err("The checkout map changed: keep again".into());
    }
    let mut map = parse(&source)?;
    let laws = draft
        .laws
        .iter()
        .filter(|l| id.is_none_or(|id| id == l.id))
        .cloned()
        .collect::<Vec<_>>();
    let reserved = draft
        .laws
        .iter()
        .chain(draft.fills.iter().flat_map(|f| &f.proposals))
        .map(|l| l.id.clone())
        .collect();
    let (added, gone) = add_laws(&mut map, &laws, &reserved)?;
    draft.gone += gone;
    draft.dropped += gone;
    if !added.is_empty() {
        use std::io::Write;
        let text = map_draft::ordered(&map)?;
        let problems = system_map::check_text(root, map::checkout_files(root)?, &text).problems;
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let folder = path.parent().ok_or("The checkout has no folder")?;
        let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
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

fn queue_batch(draft: &mut Draft, id: &str) -> Option<String> {
    if draft
        .fills
        .iter()
        .any(|f| f.batch.as_deref() == Some(id) && f.run.is_some())
    {
        return None;
    }
    let mut laws = Vec::new();
    let mut fills = Vec::new();
    for fill in draft
        .fills
        .iter_mut()
        .filter(|f| f.batch.as_deref() == Some(id) && !matches!(f.view.state, State::Failed { .. }))
    {
        laws.append(&mut fill.proposals);
        fills.push(fill.view.id.clone());
    }
    if laws.is_empty() {
        return None;
    }
    let id = fills.first()?.clone();
    draft.deliveries.push(Delivery {
        id: id.clone(),
        laws,
        fills,
        attempted: None,
        failed: false,
    });
    Some(id)
}

fn add_laws<'a>(
    map: &mut Value,
    selected: &'a [Law],
    reserved: &BTreeSet<String>,
) -> Result<(Vec<&'a Law>, usize), String> {
    let mut added = Vec::new();
    let mut gone = 0;
    for law in selected {
        let (kind, on) = law
            .law
            .target
            .split_once(':')
            .ok_or("Invalid draft target")?;
        if !exists(map, if kind == "part" { "parts" } else { "links" }, on) {
            gone += 1;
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
        let taken = law_answer::ID_KEYS
            .iter()
            .any(|key| exists(map, key, &law.id));
        let kept_id = if taken {
            law_answer::law_id(map, on, &law.law.sentence, reserved)
        } else {
            law.id.clone()
        };
        let laws = map["laws"]
            .as_array_mut()
            .ok_or("The map has no laws array")?;
        laws.push(
            serde_json::json!({"id":kept_id,"on":on,"text":law.law.sentence,"backing":"trust"}),
        );
        added.push(law);
    }
    Ok((added, gone))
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
    let verdicts = map_review::read_answer(answer, &items)?;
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

fn pending_parts(
    main: &str,
    source: &str,
    commit: Option<&str>,
) -> Result<BTreeMap<String, String>, String> {
    let mut muted = BTreeMap::new();
    if let Some((Some(shown), _)) =
        commit.and_then(|commit| crate::map_edits::drawn(main, commit, source))
    {
        let committed = parse(source)?;
        let shown = parse(&shown)?;
        for part in shown["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["id"].as_str())
        {
            if !exists(&committed, "parts", part) {
                muted.insert(part.into(), "Open the pending edits’ PR first.".into());
            }
        }
    }
    Ok(muted)
}

fn source(main: &str) -> Result<(String, Option<String>), String> {
    let waiting =
        "Draft laws waits until First map’s PR merges or its map is saved in the checkout.";
    // Open, or merged and not yet followed: either way its map is about to take over.
    if map::pending_file(main)
        .and_then(|file| map::read_pending(&file))
        .is_some_and(|pending| !pending.closed)
    {
        return Err(waiting.into());
    }
    let read = map::read_map(Path::new(main));
    let commit = match read.from {
        Some(ReadFrom::DefaultBranch) => {
            Some(read.commit.ok_or("The default branch has no commit")?)
        }
        Some(ReadFrom::Checkout) => None,
        Some(ReadFrom::PendingPr) => return Err(waiting.into()),
        None => {
            return Err(read
                .note
                .unwrap_or_else(|| "There is no map to draft laws for.".into()));
        }
    };
    Ok((
        read.source
            .ok_or_else(|| read.note.unwrap_or_else(|| "The map does not read".into()))?,
        commit,
    ))
}

fn checkout(main: &str) -> Result<String, String> {
    let (text, commit) = source(main)?;
    if commit.is_some() {
        return Err("The map is now read from the default branch.".into());
    }
    Ok(text)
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
    prompt: &str,
    subject: &str,
    units: Option<u32>,
) -> Result<Request, String> {
    Ok(Request {
        kind: Kind::LawDraft,
        project: main.into(),
        folder,
        prompt: runner::cleared(prompt)?,
        limits: Limits::of(Kind::LawDraft),
        model: Kind::LawDraft.default_model().map(str::to_owned),
        units,
        update: false,
        subject: Some(subject.into()),
    })
}
fn position(draft: &Draft, id: &str) -> Result<usize, String> {
    if draft
        .deliveries
        .iter()
        .any(|d| d.fills.is_empty() && !d.failed && d.laws.iter().any(|l| l.id == id))
    {
        return Err("This law is being kept in a draft PR.".into());
    }
    draft
        .laws
        .iter()
        .position(|l| l.id == id)
        .ok_or_else(|| format!("No undecided law {id}"))
}
