//! Behaviour lines (spec #1019, "Behaviour lines"; ticket #1024): at Your turn one writer call says, per part the turns since `seen`
//! changed, what that part does differently now, and the store keeps each line with the last turn it covers. Through Turn writing's
//! interface: hook lines into a core, real temporary git repositories for the turns' trees, a real card store, a writer that records what
//! it was asked, and the shell's placement faked by folder (`Effects::part_groups`), as the server's map placement would group them.

use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use studio_core::{Output, StoredSession, Studio};
use studio_test_support::git;
use studio_understanding::{
    CallError, CardStore, CardWriter, Core, Effects, Fingerprints, PartGroup, PartLine,
    PartLinesRequest, SummarySetup, TurnPaths, TurnWriting, Written, fingerprint_changes,
    worktree_root,
};

/// The groups of each part-lines call, as `(part, paths, turns)`, and the hunks it was given, by path.
type Asked = Arc<Mutex<Vec<(Vec<(String, Vec<String>, Vec<usize>)>, Vec<String>)>>>;

/// A writer that keeps what each part-lines call was asked and answers one line per part. A call with the part `away` fails.
struct Recorded(Asked, During);

/// A step taken once, while the next part-lines call runs.
type During = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

impl CardWriter for Recorded {
    fn part_lines(
        &self,
        _setup: &SummarySetup,
        request: &PartLinesRequest,
    ) -> Result<Written, CallError> {
        let groups = (request.groups.iter())
            .map(|g| (g.part.clone(), g.paths.clone(), g.turns.clone()))
            .collect();
        let hunks = request.hunks.iter().map(|h| h.path.clone()).collect();
        self.0.lock().unwrap().push((groups, hunks));
        let step = self.1.lock().unwrap().take();
        if let Some(step) = step {
            step();
        }
        if request.groups.iter().any(|g| g.part == "away") {
            return Err("the writer is away".into());
        }
        let lines: Vec<Value> = (request.groups.iter())
            .map(|g| json!({ "part": g.part, "line": format!("{} does it differently now", g.part) }))
            .collect();
        Ok(json!({ "lines": lines }).to_string().into())
    }
}

/// The shell, its placement faked: a path's part is its first folder, and a file at the root has none.
struct Placed;

impl Effects for Placed {
    fn list(&self) {}
    fn name(&self, _: &str, _: &str) {}
    fn log(&self, _: String) {}

    fn part_groups(&self, changed: &[TurnPaths]) -> Vec<PartGroup> {
        let mut parts: BTreeMap<String, PartGroup> = BTreeMap::new();
        for turn in changed {
            for path in &turn.paths {
                let Some((part, _)) = path.split_once('/') else {
                    continue;
                };
                let group = parts.entry(part.into()).or_insert_with(|| PartGroup {
                    part: part.into(),
                    paths: Vec::new(),
                    turns: Vec::new(),
                });
                if !group.paths.contains(path) {
                    group.paths.push(path.clone());
                }
                if !group.turns.contains(&turn.turn) {
                    group.turns.push(turn.turn);
                }
            }
        }
        parts.into_values().collect()
    }
}

/// Session `s1` in one repository, its turns written through Turn writing.
struct Day {
    core: Core,
    fingerprints: HashMap<String, Fingerprints>,
    repo: PathBuf,
    at: u64,
    turns: usize,
    store: Arc<Mutex<CardStore>>,
    asked: Asked,
    during: During,
    writing: TurnWriting,
    /// Whether a turn's `Stop` carries the hook's end trees.
    end_trees: bool,
    /// The session while it is out of the core (`store_away`).
    stored: Option<StoredSession>,
    _dirs: [tempfile::TempDir; 2],
}

fn now_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis() as u64)
}

impl Day {
    fn new() -> Day {
        let (code, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let repo = code.path().to_owned();
        git(&repo, &["init", "-q"]);
        fs::write(repo.join("lib.rs"), "fn a() {}\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "Start"]);
        let core: Core = Arc::new(Mutex::new(Studio::with_roots(worktree_root)));
        let store = Arc::new(Mutex::new(
            CardStore::open(data.path().join("cards.json")).unwrap(),
        ));
        let asked = Asked::default();
        let during = During::default();
        let writer = Arc::new(Recorded(asked.clone(), during.clone()));
        let writing = TurnWriting::stepped(core.clone(), store.clone(), writer, Arc::new(Placed));
        Day {
            core,
            fingerprints: HashMap::new(),
            repo,
            at: now_ms(),
            turns: 0,
            store,
            asked,
            during,
            writing,
            end_trees: true,
            stored: None,
            _dirs: [code, data],
        }
    }

    fn event(&mut self, name: &str, fields: Value) -> Vec<Output> {
        self.at = (self.at + 1).max(now_ms());
        let mut event = json!({"session_id": "s1", "hook_event_name": name, "cwd": self.repo,
            "studio_received_ms": self.at});
        let extra = fields.as_object().unwrap().clone();
        event.as_object_mut().unwrap().extend(extra);
        let line = event.to_string();
        let looks = self.core.lock().unwrap().fingerprint_folders(&line);
        let changes = fingerprint_changes(looks, &mut self.fingerprints);
        self.core.lock().unwrap().apply_with_changes(&line, changes)
    }

    fn trees(&self) -> Value {
        let (root, tree) = studio_hook::record_tree(&self.repo).expect("a tree");
        json!({ root: tree })
    }

    /// A turn that writes `files`, then its `Stop`; Your turn reaches Turn writing as the shell passes it, and its jobs run.
    fn turn(&mut self, files: &[&str]) {
        self.turn_queued(files);
        self.writing.run_queued();
    }

    /// [`Day::turn`], its jobs left queued, as they wait behind slow writer calls.
    fn turn_queued(&mut self, files: &[&str]) {
        self.turns += 1;
        let prompt_id = format!("p{}", self.turns);
        let start = self.trees();
        let prompt =
            json!({ "prompt": "Change it", "prompt_id": prompt_id, "studio_turn_start": start });
        let mut outputs = self.event("UserPromptSubmit", prompt);
        for path in files {
            let path = self.repo.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("let turn = {};\n", self.turns)).unwrap();
        }
        let end = if self.end_trees {
            self.trees()
        } else {
            json!({})
        };
        let stop = json!({ "last_assistant_message": "Done.", "prompt_id": prompt_id,
            "studio_turn_end": end });
        outputs.extend(self.event("Stop", stop));
        for output in outputs {
            if let Output::YourTurn { session_id } = output {
                self.writing.your_turn(session_id);
            }
        }
    }

    /// Daniel selects the session and sees it: its ended turns count as seen.
    fn see(&self) {
        let mut core = self.core.lock().unwrap();
        core.select("s1");
        core.see_session("s1");
    }

    /// Daniel opens (selects) the session, as the shell passes it to Turn writing, and its jobs run.
    fn open(&self) {
        self.open_queued();
        self.writing.run_queued();
    }

    /// [`Day::open`], its jobs left queued.
    fn open_queued(&self) {
        self.core.lock().unwrap().select("s1");
        self.writing.selected("s1");
    }

    /// The session leaves the core for a value, as when its file takes it: from memory, or from the viewing slot.
    fn store_away(&mut self) {
        let mut core = self.core.lock().unwrap();
        core.slot_comes_back("s1");
        self.stored = core.stored("s1");
        core.let_go(&["s1".into()]);
        core.select_none();
    }

    /// Daniel opens the stored session, in the viewing slot.
    fn open_stored(&self) {
        let stored = self.stored.clone().expect("stored");
        self.core.lock().unwrap().view_stored(stored);
        self.writing.selected("s1");
    }

    fn calls(&self) -> usize {
        self.asked.lock().unwrap().len()
    }

    fn lines(&self) -> Vec<PartLine> {
        self.store.lock().unwrap().part_lines("s1").to_vec()
    }
}

fn group(part: &str, paths: &[&str], turns: &[usize]) -> (String, Vec<String>, Vec<usize>) {
    let paths = paths.iter().map(|p| (*p).to_string()).collect();
    (part.into(), paths, turns.to_vec())
}

fn line(part: &str, turn: usize) -> PartLine {
    PartLine {
        part: part.into(),
        line: format!("{part} does it differently now"),
        turn,
    }
}

/// Each Your turn makes one call with the parts its new turns changed, their paths and turns, and the hunks rebuilt from the trees: the
/// turns since `seen` after the last one a stored line covers, so an unopened session's calls never resend a turn (#1019, F3). Each line
/// is kept per part with the last turn it covers, a part's newer line in place of its older; a part no new turn changed keeps its line,
/// and a Your turn whose new turns changed no part makes no call.
#[test]
fn at_your_turn_one_call_writes_a_line_per_part_its_new_turns_changed() {
    let mut day = Day::new();
    day.turn(&["core/a.rs"]);
    assert_eq!(day.calls(), 1, "the first Your turn");
    assert_eq!(day.lines(), [line("core", 0)]);
    day.see();

    day.turn(&["ui/x.ts", "core/b.rs"]);
    // Daniel does not look: the next Your turn covers only the turn after the lines' last.
    day.turn(&["ui/y.ts"]);
    let asked = day.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 3, "one call per Your turn");
    assert_eq!(
        asked[1].0,
        [
            group("core", &["core/b.rs"], &[1]),
            group("ui", &["ui/x.ts"], &[1])
        ]
    );
    assert_eq!(asked[2].0, [group("ui", &["ui/y.ts"], &[2])]);
    assert_eq!(asked[2].1, ["ui/y.ts"]);
    assert_eq!(day.lines(), [line("core", 1), line("ui", 2)]);

    day.turn(&[]);
    assert_eq!(day.calls(), 3, "a Your turn whose new turn changed no part");
    assert_eq!(day.lines(), [line("core", 1), line("ui", 2)]);
}

/// #1019 (D4): with summaries written on open, the lines are written when Daniel opens the session, not at Your turn; otherwise at Your
/// turn, and opening writes none. Opening again with nothing new makes no call.
#[test]
fn with_summaries_on_open_the_lines_are_written_when_daniel_opens_the_session() {
    // (what, summaries written on open, calls after the Your turn, calls after the opening)
    let rows = [("at Your turn", false, 1, 1), ("on open", true, 0, 1)];
    for (what, on_open, at_your_turn, at_open) in rows {
        let mut day = Day::new();
        let setup = day.writing.setup();
        day.writing.settings(setup, on_open);
        day.turn(&["core/a.rs"]);
        assert_eq!(day.calls(), at_your_turn, "{what}: at Your turn");
        day.open();
        assert_eq!(day.calls(), at_open, "{what}: at the opening");
        assert_eq!(day.lines(), [line("core", 0)], "{what}");
        day.open();
        assert_eq!(day.calls(), at_open, "{what}: opened again, nothing new");
    }
}

/// A job reads the lines stored when it runs, not when it is queued: two Your turns, or two openings while summaries are written on open,
/// queued before the first job stores its lines, send each turn once (#1019's outside review).
#[test]
fn jobs_queued_before_the_first_stores_its_lines_send_each_turn_once() {
    // (what, summaries written on open, each call's groups)
    let rows = [
        (
            "two Your turns",
            false,
            vec![
                vec![group("core", &["core/a.rs"], &[0])],
                vec![group("ui", &["ui/x.ts"], &[1])],
            ],
        ),
        (
            "two openings",
            true,
            vec![vec![
                group("core", &["core/a.rs"], &[0]),
                group("ui", &["ui/x.ts"], &[1]),
            ]],
        ),
    ];
    for (what, on_open, want) in rows {
        let mut day = Day::new();
        let setup = day.writing.setup();
        day.writing.settings(setup, on_open);
        day.turn_queued(&["core/a.rs"]);
        day.turn_queued(&["ui/x.ts"]);
        if on_open {
            day.open_queued();
            day.open_queued();
        }
        day.writing.run_queued();
        let asked: Vec<_> = (day.asked.lock().unwrap().iter())
            .map(|(groups, _)| groups.clone())
            .collect();
        assert_eq!(asked, want, "{what}");
        assert_eq!(day.lines(), [line("core", 0), line("ui", 1)], "{what}");
    }
}

/// A stored session that Daniel leaves before its job runs is not in the core then: nothing is written, and its next opening sends the
/// turns that job was for, although he has seen them since (spec #1521).
#[test]
fn a_stored_session_left_before_its_job_runs_gets_its_lines_when_it_opens_again() {
    let mut day = Day::new();
    let setup = day.writing.setup();
    day.writing.settings(setup, true);
    day.turn(&["core/a.rs"]);
    day.store_away();
    day.open_stored();
    day.core.lock().unwrap().see_session("s1").unwrap();
    day.store_away();
    day.writing.run_queued();
    assert_eq!((day.calls(), day.lines()), (0, vec![]), "it is nowhere");
    day.open_stored();
    day.writing.run_queued();
    assert_eq!((day.calls(), day.lines()), (1, vec![line("core", 0)]));
    day.open_stored();
    day.writing.run_queued();
    assert_eq!(day.calls(), 1, "nothing is left to send");
}

/// Two jobs that were queued before he left, the second from a later turn, are owed from the first one's turn. The next opening sends
/// the turns once, and they are owed no more, also when the writer failed: he has seen them.
#[test]
fn a_stored_session_left_before_two_jobs_run_is_owed_the_turns_of_both() {
    let mut day = Day::new();
    let setup = day.writing.setup();
    day.writing.settings(setup, true);
    day.turn(&["away/a.rs"]);
    day.turn(&["away/b.rs"]);
    day.store_away();
    day.open_stored();
    let change = |act: fn(&mut Studio)| act(&mut day.core.lock().unwrap());
    change(|core| drop(core.see_session("s1")));
    change(|core| drop(core.mark_unseen("s1")));
    day.open_queued();
    change(|core| drop(core.see_session("s1")));
    day.store_away();
    day.writing.run_queued();
    assert_eq!(day.calls(), 0, "it is nowhere");
    for opening in ["the next", "a later one"] {
        day.open_stored();
        day.writing.run_queued();
        let asked = day.asked.lock().unwrap().clone();
        let groups: Vec<_> = asked.into_iter().map(|(groups, _)| groups).collect();
        let both = group("away", &["away/a.rs", "away/b.rs"], &[0, 1]);
        assert_eq!(groups, [vec![both]], "{opening}");
    }
}

/// A stored session that he leaves while its job reads its turns gets no line from the part of them that was read, and its lines at
/// its next opening.
#[test]
fn a_stored_session_left_while_its_turns_are_read_gets_its_lines_when_it_opens_again() {
    let mut day = Day::new();
    let setup = day.writing.setup();
    day.writing.settings(setup, true);
    day.turn(&["core/a.rs"]);
    day.store_away();
    day.open_stored();
    day.core.lock().unwrap().see_session("s1").unwrap();
    day.store_away();
    let seen = day.stored.clone().expect("stored");
    day.core.lock().unwrap().view_stored(seen);
    // The job finds the session, then waits for the store before it reads the turns.
    let store = day.store.lock().unwrap();
    std::thread::scope(|threads| {
        threads.spawn(|| day.writing.run_queued());
        std::thread::sleep(std::time::Duration::from_millis(200));
        day.core.lock().unwrap().select_none();
        drop(store);
    });
    assert_eq!((day.calls(), day.lines()), (0, vec![]), "it left");
    day.open_stored();
    day.writing.run_queued();
    assert_eq!((day.calls(), day.lines()), (1, vec![line("core", 0)]));
}

/// The session is deleted for good once its lines are owed, while they are asked for, or while their job looks for it: nothing is owed
/// any more. One that comes back under its id, whose turn he has seen, has none to send.
#[test]
fn a_session_deleted_for_good_is_owed_no_behaviour_lines() {
    for when in ["owed", "asked for", "looked for"] {
        let mut day = Day::new();
        let setup = day.writing.setup();
        day.writing.settings(setup, true);
        day.turn(&["core/a.rs"]);
        day.core.lock().unwrap().select("s1");
        let ids = BTreeSet::from(["s1".to_string()]);
        let at = day.at;
        let delete = |core: &mut Studio, store: &mut CardStore| {
            let erasure = studio_core::Erasure {
                ids: ids.clone(),
                at,
            };
            core.erase(&erasure);
            store.forget(&ids, &BTreeSet::new()).unwrap();
            day.writing.forget(&ids);
        };
        // Time for the other thread to come to the lock that is held.
        let wait = || std::thread::sleep(std::time::Duration::from_millis(200));
        std::thread::scope(|threads| match when {
            "owed" => {
                day.writing.selected("s1");
                day.core.lock().unwrap().let_go(&["s1".into()]);
                day.writing.run_queued();
                delete(
                    &mut day.core.lock().unwrap(),
                    &mut day.store.lock().unwrap(),
                );
            }
            "asked for" => {
                let mut store = day.store.lock().unwrap();
                threads.spawn(|| day.writing.selected("s1"));
                wait();
                delete(&mut day.core.lock().unwrap(), &mut store);
            }
            _ => {
                day.writing.selected("s1");
                let mut core = day.core.lock().unwrap();
                threads.spawn(|| day.writing.run_queued());
                wait();
                delete(&mut core, &mut day.store.lock().unwrap());
            }
        });
        day.writing.run_queued();
        assert_eq!(day.calls(), 0, "{when}");

        day.turn(&["ui/b.rs"]);
        day.see();
        day.open();
        assert_eq!(day.calls(), 0, "{when}: the resumed one's turn is seen");
    }
}

/// Spec #1521, "Late results": a session deleted for good while its lines are written, or while their job waits, gets
/// none.
#[test]
fn a_session_deleted_for_good_gets_no_behaviour_lines() {
    for while_writing in [true, false] {
        let mut day = Day::new();
        day.turn_queued(&["core/a.rs"]);
        let store = day.store.clone();
        let forget = move || {
            let ids = BTreeSet::from(["s1".to_string()]);
            store
                .lock()
                .unwrap()
                .forget(&ids, &BTreeSet::new())
                .unwrap();
        };
        if while_writing {
            *day.during.lock().unwrap() = Some(Box::new(forget));
        } else {
            forget();
        }
        day.writing.run_queued();
        assert_eq!(day.lines(), vec![], "while writing: {while_writing}");
        let calls = usize::from(while_writing);
        assert_eq!(day.calls(), calls, "none is asked for once it is gone");
    }
}

/// A case of `no_call_when_summaries_are_off_or_no_part_changed`.
struct NoCall {
    case: &'static str,
    files: &'static [&'static str],
    end_trees: bool,
    summaries_off: bool,
}

#[test]
fn no_call_when_summaries_are_off_or_no_part_changed() {
    let rows = [
        NoCall {
            case: "summaries off",
            files: &["core/a.rs"],
            end_trees: true,
            summaries_off: true,
        },
        NoCall {
            case: "no trees",
            files: &["core/a.rs"],
            end_trees: false,
            summaries_off: false,
        },
        NoCall {
            case: "no changed part: a file no part owns",
            files: &["notes.md"],
            end_trees: true,
            summaries_off: false,
        },
        NoCall {
            case: "no changed file",
            files: &[],
            end_trees: true,
            summaries_off: false,
        },
    ];
    for row in rows {
        let mut day = Day::new();
        day.end_trees = row.end_trees;
        day.writing.summaries_on(!row.summaries_off);
        day.turn(row.files);
        day.open();
        assert_eq!(day.calls(), 0, "{}: writer calls", row.case);
        assert_eq!(day.lines(), [], "{}: stored", row.case);
    }
}
