//! Law drafts for a part or an accepted map. Changes take the draft lock before the checkout-map writer lock.
use crate::{
    back_a_law,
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
    collections::{BTreeMap, BTreeSet},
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
    fills: Vec<String>,
    laws: Vec<Law>,
    // Saved before pushing, so recovery can report the count for the map actually pushed.
    attempted: Option<usize>,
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
    pub muted: Option<String>,
    pub muted_parts: BTreeMap<String, String>,
    pub estimate: Figure,
}

#[derive(Serialize, Deserialize)]
struct Accept(String, String, #[serde(default)] Option<(PathBuf, String)>);

pub struct LawDrafts {
    runner: Arc<Runner>,
    store: PathBuf,
    writing: Mutex<()>,
    opening: Mutex<()>,
    accepting: Mutex<()>,
    gh: Option<PathBuf>,
    pub(crate) changed: Notice,
}

type DeliverLawPr<'a> = dyn FnMut(&str, &str) -> Result<(), String> + 'a;

impl LawDrafts {
    pub fn new(store: PathBuf, runner: &Arc<Runner>) -> Arc<Self> {
        Self::with_gh(store, runner, None)
    }

    pub(crate) fn with_gh(store: PathBuf, runner: &Arc<Runner>, gh: Option<PathBuf>) -> Arc<Self> {
        let drafts = Arc::new(Self {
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
                && let Err(why) = drafts.settle(&end, &mut drafts.deliver_now())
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
        // Saves replace the file atomically, so drawing never waits for a writer.
        let draft = self.read(&main)?;
        let mut muted_parts = BTreeMap::new();
        let muted = self
            .runner
            .require_sandbox()
            .map_err(str::to_owned)
            .and_then(|()| {
                let (text, commit) = source(&main)?;
                muted_parts = pending_parts(&main, &text, commit.as_deref())?;
                Ok(())
            })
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
            muted_parts,
            estimate: self.runner.costs().estimate(Kind::LawDraft, 1),
        })
    }

    pub fn start(&self, project: &str, part: &str) -> Result<(), String> {
        self.runner.require_sandbox()?;
        let main = studio_workbench::main_checkout(Path::new(project))?;
        let (source, commit) = source(&main)?;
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
            return self.deliver(&main, &id).map(drop);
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
            &map,
            vec![vec![part.into()]],
            None,
            commit.as_deref(),
        )?;
        drop(guard);
        self.submit_runs(
            &main,
            &source,
            commit.as_deref(),
            requests,
            failure,
            &mut self.deliver_now(),
        )?
        .map_or(Ok(()), Err)
    }

    pub(crate) fn prepare_accept(
        &self,
        main: &str,
        source: &str,
        merged: Option<(PathBuf, String)>,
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
        serde_json::to_writer(&mut journal, &Accept(main.into(), source.into(), merged))
            .map_err(|e| e.to_string())?;
        journal.as_file().sync_all().map_err(|e| e.to_string())?;
        Ok(Some(journal.keep().map_err(|e| e.to_string())?.1))
    }

    pub(crate) fn launch_accepted(self: &Arc<Self>, path: PathBuf) {
        let drafts = self.clone();
        std::thread::spawn(move || drafts.consume_accept(&path, false, &mut drafts.deliver_now()));
    }

    fn consume_accept(&self, path: &Path, recovering: bool, deliver: &mut DeliverLawPr) {
        let result = (|| -> Result<(), String> {
            let _accepting = self
                .accepting
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let Accept(main, source, merged) =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let snapshot = self.read(&main)?;
            let saved = snapshot.accepted.as_deref() == Some(path);
            let written = saved
                || !recovering
                || merged
                    .as_ref()
                    .is_some_and(|(pending, _)| !pending.exists())
                || merged.is_none()
                    && fs::read_to_string(Path::new(&main).join(system_map::MAP_FILE))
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
                    self.unsubmitted(&snapshot, batch)
                } else {
                    map_draft::writer_groups(Path::new(&main), &source, &map, |_| true)?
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
                    &map,
                    groups,
                    Some(batch.to_string()),
                    commit,
                )?;
                drop(guard);
                if let Some(why) =
                    self.submit_runs(&main, &source, commit, requests, failure, deliver)?
                {
                    log::warn!("accepted map law draft: {why}");
                }
            }
            fs::remove_file(path).map_err(|e| e.to_string())?;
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

    fn prepare_groups(
        &self,
        draft: &mut Draft,
        source: &str,
        map: &Value,
        groups: Vec<Vec<String>>,
        mut batch: Option<String>,
        commit: Option<&str>,
    ) -> Result<(Vec<Request>, Option<String>), String> {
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
                    requests.push(request(
                        &draft.project,
                        folder,
                        law_answer::writer_prompt(map, &parts),
                        subject,
                        u32::try_from(parts.len()).ok(),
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
        &self,
        main: &str,
        source: &str,
        commit: Option<&str>,
        requests: Vec<Request>,
        mut failure: Option<String>,
        deliver: &mut DeliverLawPr,
    ) -> Result<Option<String>, String> {
        for request in requests {
            let id = map_draft::run_id(&request.folder).ok_or("The writer has no run id")?;
            let batch = request.subject.clone().ok_or("The run has no batch")?;
            let result = map_draft::fill(
                Path::new(main),
                commit.map_or(map_draft::Files::Checkout, map_draft::Files::At),
                &request.folder,
                source,
            )
            .and_then(|()| self.runner.join(&batch, request).map_err(|e| e.line));
            if let Err(why) = result {
                failure = Some(why.clone());
                self.fail_run(main, &id, why, deliver)?;
            }
        }
        self.changed.tell(main);
        Ok(failure)
    }

    fn fail_run(
        &self,
        main: &str,
        id: &str,
        why: String,
        deliver: &mut DeliverLawPr,
    ) -> Result<(), String> {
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
            deliver(main, &id)?;
        }
        self.changed.tell(main);
        Ok(())
    }

    fn settle(&self, end: &Ended, deliver: &mut DeliverLawPr) -> Result<(), String> {
        let route = source(&end.project);
        let snapshot = self.read(&end.project)?;
        let writer_files = snapshot
            .fills
            .iter()
            .find(|f| f.view.id == end.id)
            .map(|f| tracked(Path::new(&end.project), f.commit.as_deref()));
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
            Some(out) => route.and_then(|(_, commit)| {
                if let Some(files) = writer_files {
                    review = self.written(
                        &mut draft,
                        at,
                        &end.folder,
                        &out.result,
                        commit.is_some(),
                        &files?,
                    )?;
                    Ok(())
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
        let batch = draft.fills[at].batch.clone();
        let delivery = batch.and_then(|batch| queue_batch(&mut draft, &batch));
        self.save(&draft)?;
        drop(guard);
        if let Some((request, source)) = review
            && let Err(why) =
                self.submit_runs(&end.project, &source, None, vec![request], None, deliver)
        {
            log::warn!("law reviewer: {why}");
        }
        if let Some(hold) = hold {
            drop(hold);
            if let Err(why) = self.runner.cancel(&end.id) {
                log::warn!("law draft: run {} was not dismissed: {why}", end.id);
            }
        }
        if let Some(id) = delivery {
            deliver(&end.project, &id)?;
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
    ) -> Result<Option<(Request, String)>, String> {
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
        let prompt = map_review::law_prompt(&asked);
        let folder = self.runner.new_folder()?;
        let batch = fill.batch.clone().unwrap_or_else(|| fill.view.id.clone());
        fill.run = Some(map_draft::run_id(&folder).ok_or("The reviewer has no run id")?);
        let req = request(&draft.project, folder, prompt, &batch, None);
        Ok(Some((req, source)))
    }

    fn deliver_now(&self) -> impl FnMut(&str, &str) -> Result<(), String> {
        |project, id| self.deliver(project, id).map(drop)
    }

    fn deliver(&self, main: &str, id: &str) -> Result<Option<map_draft::OpenedPr>, String> {
        let _opening = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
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
                    if delivery.fills.is_empty() {
                        draft
                            .laws
                            .retain(|l| !delivery.laws.iter().any(|kept| kept.id == l.id));
                    }
                    draft.deliveries.retain(|d| d.id != id);
                    draft.gone += gone;
                    draft.dropped += gone;
                    pr.as_ref().map_or(State::Ready, |pr| State::Opened {
                        number: pr.number,
                        url: pr.url.clone(),
                    })
                }
                Err(why) => State::Failed { why: why.clone() },
            };
            for fill in &mut draft.fills {
                if delivery.fills.contains(&fill.view.id) {
                    fill.view.state = state.clone();
                }
            }
            Ok(())
        })?;
        result.map(|(pr, _)| pr)
    }

    fn open(
        &self,
        main: &str,
        delivery: &Delivery,
    ) -> Result<(Option<map_draft::OpenedPr>, usize), String> {
        let repo = Path::new(main);
        let reference = back_a_law::default_branch_now(repo)?;
        let branch = format!("law-draft/{}", delivery.id);
        let gh = self
            .gh
            .clone()
            .unwrap_or_else(|| studio_workbench::gh_path().into());
        let mut gone = delivery.attempted.unwrap_or_default();
        let earlier = if delivery.attempted.is_some() {
            back_a_law::earlier_pr(repo, gh.clone(), &reference, &branch)?
        } else {
            None
        };
        let url = if earlier.is_some() {
            earlier
        } else {
            back_a_law::open_draft(
                &back_a_law::DraftPr {
                    repo,
                    data: &self.store,
                    gh,
                    reference: &reference,
                    branch: &branch,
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
                        system_map::check_text(work, system_map::tracked_files(work)?, &text)
                            .problems;
                    if !problems.is_empty() {
                        return Err(problems.join("\n"));
                    }
                    fs::write(path, text).map_err(|e| e.to_string())?;
                    map::git(work, &["add", "--", system_map::MAP_FILE])?;
                    self.change(main, |draft| {
                        draft
                            .deliveries
                            .iter_mut()
                            .find(|d| d.id == delivery.id)
                            .ok_or("The law draft is gone")?
                            .attempted = Some(gone);
                        Ok(())
                    })?;
                    let mut body = String::from("These laws are on trust.\n");
                    for law in added {
                        write!(
                            body,
                            "\n- {} — {} ({})",
                            law.law.target,
                            law.law.sentence,
                            law.law.files.join(", ")
                        )
                        .expect("writing to a String");
                    }
                    Ok(Some(body))
                },
            )?
        };
        let pr = url
            .map(|url| {
                back_a_law::pr_number(&url)
                    .map(|(number, url)| map_draft::OpenedPr { number, url })
                    .ok_or_else(|| format!("gh did not say the PR's number: {url}"))
            })
            .transpose()?;
        Ok((pr, gone))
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
        let guard = self.lock();
        let mut draft = self.read(&main)?;
        let laws: Vec<_> = draft
            .laws
            .iter()
            .filter(|l| id.is_none_or(|id| l.id == id))
            .cloned()
            .collect();
        if laws.is_empty() {
            if let Some(id) = id {
                return Err(format!("No undecided law {id}"));
            }
            return Ok(None);
        }
        let delivery_id = if let Some(earlier) =
            draft.deliveries.iter().find(|d| d.fills.is_empty())
        {
            if !earlier
                .laws
                .iter()
                .map(|l| &l.id)
                .eq(laws.iter().map(|l| &l.id))
            {
                return Err("Finish opening the PR for the previously selected laws first.".into());
            }
            earlier.id.clone()
        } else {
            let id = format!("{:016x}", getrandom::u64().map_err(|e| e.to_string())?);
            draft.deliveries.push(Delivery {
                id: id.clone(),
                laws,
                fills: vec![],
                attempted: None,
            });
            self.save(&draft)?;
            id
        };
        drop(guard);
        self.deliver(&main, &delivery_id)
    }

    pub fn pick_up(self: &Arc<Self>) {
        fn defer(
            pending: &mut BTreeSet<(String, String)>,
        ) -> impl FnMut(&str, &str) -> Result<(), String> {
            |project, id| {
                pending.insert((project.to_owned(), id.to_owned()));
                Ok(())
            }
        }
        let mut pending = BTreeSet::new();
        let (journals, files): (Vec<_>, Vec<_>) = fs::read_dir(&self.store)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .partition(|path| path.extension().is_some_and(|ext| ext == "accept"));
        // Finish any handoff before marking a saved group whose run is missing as lost.
        for journal in journals {
            self.consume_accept(&journal, true, &mut defer(&mut pending));
        }
        for file in files {
            let Ok(bytes) = fs::read(file) else {
                continue;
            };
            let Ok(draft) = serde_json::from_slice::<Draft>(&bytes) else {
                continue;
            };
            for delivery in &draft.deliveries {
                pending.insert((draft.project.clone(), delivery.id.clone()));
            }
            for id in draft.fills.iter().filter_map(|f| f.run.as_ref()) {
                let result = match self.runner.saved_end(id) {
                    Ok(None) => continue,
                    Ok(Some(end)) => self.settle(&end, &mut defer(&mut pending)),
                    Err(why) => self.fail_run(&draft.project, id, why, &mut defer(&mut pending)),
                };
                if let Err(why) = result {
                    log::error!("law draft pickup: {why}");
                }
            }
        }
        if !pending.is_empty() {
            let drafts = self.clone();
            std::thread::spawn(move || {
                for (project, id) in pending {
                    if let Err(why) = drafts.deliver(&project, &id) {
                        log::error!("law draft pickup: {why}");
                    }
                }
            });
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
        let taken = ["parts", "links", "actors", "zones", "flows", "laws"]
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

fn tracked(root: &Path, commit: Option<&str>) -> Result<Vec<String>, String> {
    match commit {
        Some(commit) => Ok(
            map::git(root, &["ls-tree", "-r", "--name-only", "-z", commit])?
                .split_terminator('\0')
                .map(str::to_owned)
                .collect(),
        ),
        None => system_map::tracked_files(root),
    }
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
    if map::pending_file(main).is_some_and(|file| file.is_file()) {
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
    if draft
        .deliveries
        .iter()
        .any(|d| d.fills.is_empty() && d.laws.iter().any(|l| l.id == id))
    {
        return Err("This law is being kept in a draft PR.".into());
    }
    draft
        .laws
        .iter()
        .position(|l| l.id == id)
        .ok_or_else(|| format!("No undecided law {id}"))
}
