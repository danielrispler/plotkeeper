//! The wire's agreement check (#246, #333) for the Map view's payload: `MapState`, the `UserState` the map's commands
//! return and a project header's `Mark`, written into `scripts/wire/server.ts` (`scripts/wire/samples.rs`). The values are
//! built whole, every status held once and every optional field filled once and left empty once, so a field added to
//! `MapState` fails to compile here until it has a sample; still, an optional field no sample fills is not checked.

#[path = "../../scripts/wire/samples.rs"]
mod samples;

use samples::{Sample, json, write};
use std::collections::BTreeMap;
use studio_server::{
    back_a_law::{LawPatch, PatchState, Proof},
    ci_laws::{self, Ci},
    fog::{
        ChapterRead, Entry, FileEntry, FogState, NextToRead, PrRead, Strength, Unread, UnreadCommit,
    },
    map::{
        LandedCheck, Layout, MapState, Mark, MarkWhy, PendingPr, ReadFrom, Status, UserState, View,
    },
    map_edits::PendingEdits,
    map_import::{Import, ImportState},
    micro_worlds::{Phase, View as WorldView, WorldsState},
    personal_map::{RootMap, Which},
    pr_briefs::BriefInfo,
    prs::Ready,
    ratify::Pending,
    run_cost::{Figure, PlanKind},
    runner::{End, Kind, RunState, RunView, Runs},
    settings::PrConsent,
    staleness::{Activity, Staleness, Touch},
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A cost figure (#1060): a share with the day its factor was measured, or dollars with none.
fn figure(text: &str, share: bool) -> Figure {
    Figure {
        text: text.into(),
        api: !share,
        measured: share.then(|| "2026-12-02".into()),
    }
}

fn outline() -> studio_server::part_catch_ups::Outline {
    studio_server::part_catch_ups::Outline {
        title: "Store writes go atomic".into(),
        steps: vec![
            studio_server::part_catch_ups::OutlineStep {
                k: "Where".into(),
                h: "The store keeps each project's map state".into(),
                law: None,
            },
            studio_server::part_catch_ups::OutlineStep {
                k: "Must stay true".into(),
                h: "A crash never leaves half a state file".into(),
                law: Some("atomic-writes".into()),
            },
        ],
    }
}

/// A part catch-up ready with its outline, one being written at its stage with the older one stored to read meanwhile and every other
/// field set, and a part whose one PR's chapter opens.
fn catch_ups() -> BTreeMap<String, studio_server::part_catch_ups::Offer> {
    BTreeMap::from([
        (
            "server".into(),
            studio_server::part_catch_ups::Offer::CatchUp {
                ready: true,
                writing: false,
                failed: false,
                refused: None,
                stage: None,
                outline: Some(outline()),
                older: None,
                muted: None,
            },
        ),
        (
            "hook".into(),
            studio_server::part_catch_ups::Offer::CatchUp {
                ready: false,
                writing: true,
                failed: false,
                refused: Some("Not sent: the secret check failed.".into()),
                stage: Some(studio_understanding::pr_brief_check::Stage::Fixing { claims: 2 }),
                outline: None,
                older: Some(studio_server::part_catch_ups::Older {
                    outline: outline(),
                    fog: vec![COMMIT.into()],
                }),
                muted: Some("Catch up needs Claude Code, which was not found.".into()),
            },
        ),
        (
            "core".into(),
            studio_server::part_catch_ups::Offer::Chapter {
                pr: 334,
                chapter: 1,
            },
        ),
    ])
}

/// Daniel's state with every field filled: positions, tiers, fog with a brief partly read, a saved view, and open zones with their spots.
fn user() -> UserState {
    let reads = BTreeMap::from([(
        334,
        PrRead {
            lit: vec![vec!["server".into(), "window".into()], vec!["core".into()]],
            chapters: BTreeMap::from([(
                0,
                ChapterRead {
                    head: COMMIT.into(),
                    at: 1_761_743_990_000,
                },
            )]),
        },
    )]);
    UserState {
        positions: BTreeMap::from([("server".into(), [-620.0, 190.5])]),
        widths: BTreeMap::from([("server".into(), 420.0)]),
        heights: BTreeMap::from([("server".into(), 120.0)]),
        tiers: BTreeMap::from([("core".into(), "core".into())]),
        fog: FogState {
            reviews_started: true,
            misted: true,
            first: Some(COMMIT.into()),
            processed: Some(COMMIT.into()),
            parts: BTreeMap::from([(
                "server".into(),
                vec![
                    Entry {
                        commit: COMMIT.into(),
                        strength: Strength::Thick,
                        pr: Some(334),
                        why: vec!["law wire-types-agree".into(), "paths".into()],
                        lines: 12,
                    },
                    Entry {
                        commit: COMMIT.into(),
                        strength: Strength::Thin,
                        pr: None,
                        why: Vec::new(),
                        lines: 0,
                    },
                ],
            )]),
            files: BTreeMap::from([(
                COMMIT.into(),
                FileEntry {
                    pr: Some(335),
                    paths: BTreeMap::from([("server/src/fog.rs".into(), 40)]),
                },
            )]),
            past_reads: BTreeMap::from([(COMMIT.into(), reads[&334].clone())]),
            reads,
        },
        view: Some(View {
            mode: studio_server::map::CameraMode::Fitted,
            scale: 0.75,
            x: -120.5,
            y: 40.0,
        }),
        staleness: Staleness {
            since: Some(1_761_743_990),
            parts: BTreeMap::from([(
                "server".into(),
                Touch {
                    at: 1_761_744_000,
                    kind: Activity::Refresher,
                },
            )]),
        },
        // An open zone and a part's spot inside a zone (spec #834).
        open: std::collections::BTreeSet::from(["srv".into()]),
        inside: BTreeMap::from([(
            "srv".into(),
            BTreeMap::from([("server".into(), [160.0, 86.0])]),
        )]),
    }
}

/// CI in each of its statuses, the broken one with every field filled.
fn cis() -> Vec<Ci> {
    use ci_laws::Status::*;
    let bare = |status| Ci {
        status,
        run_url: None,
        commit: None,
        earlier: false,
        parts: Vec::new(),
        laws: Vec::new(),
        tail: String::new(),
        note: None,
        at: None,
    };
    let broken = Ci {
        status: Broken,
        run_url: Some("https://github.com/o/r/actions/runs/1".into()),
        commit: Some(COMMIT.into()),
        earlier: true,
        parts: vec!["server".into()],
        laws: vec!["wire-types-agree".into()],
        tail: "FAIL wire\nSummary 1 failed".into(),
        note: None,
        at: Some("2026-11-24T10:00:00Z".into()),
    };
    let unknown = Ci {
        note: Some("gh is not installed".into()),
        ..bare(Unknown)
    };
    vec![
        unknown,
        bare(Passed),
        broken,
        bare(NotRun),
        bare(Unreadable),
    ]
}

/// A ready PR with a brief, and one without.
fn ready() -> Vec<Ready> {
    let brief = BriefInfo {
        stale: true,
        writing: false,
        chapters: vec!["The map's payload".into()],
        read: false,
        chapters_read: vec![0],
        asked: true,
        quiet: false,
        failed: true,
        refused: Some("Not sent: the secret check failed.".into()),
        note: Some("Rebased onto main, nothing new in the PR".into()),
        since: Some("What changed since you read".into()),
        since_chapters: vec!["The read".into(), "The fog".into()],
        short: true,
    };
    vec![
        Ready {
            number: 334,
            title: "PR briefs".into(),
            head: COMMIT.into(),
            branch: "issue-334-pr-briefs".into(),
            brief: Some(brief),
        },
        Ready {
            number: 336,
            title: "Ready for review tray".into(),
            head: COMMIT.into(),
            branch: "issue-336-tray".into(),
            brief: None,
        },
    ]
}

/// What the two misted parts have not caught up on: a per-part entry, and a file entry with the part's paths in it (#1372).
fn unread() -> BTreeMap<String, Unread> {
    let commit = |strength, pr, why: &str, paths: Vec<String>, lines| UnreadCommit {
        commit: COMMIT.into(),
        strength,
        pr,
        why: vec![why.into()],
        paths,
        lines,
    };
    BTreeMap::from([
        (
            "server".into(),
            Unread {
                commits: vec![commit(
                    Strength::Thick,
                    Some(334),
                    "law wire-types-agree",
                    Vec::new(),
                    12,
                )],
                lines: 12,
            },
        ),
        (
            "core".into(),
            Unread {
                commits: vec![commit(
                    Strength::Thin,
                    None,
                    "1 file",
                    vec!["core/src/lib.rs".into()],
                    3,
                )],
                lines: 3,
            },
        ),
    ])
}

/// A loaded map with two misted parts, what they have not caught up on, and Next to read (#1376).
fn misted() -> MapState {
    MapState {
        fog: BTreeMap::from([
            ("server".into(), Strength::Thick),
            ("core".into(), Strength::Thin),
        ]),
        unread: unread(),
        next: Some(NextToRead {
            part: "server".into(),
            why: "a law, link or flow changed here".into(),
        }),
        ..empty(Status::Loaded)
    }
}

/// The map left empty: no default branch, so nothing else is known.
fn empty(status: Status) -> MapState {
    MapState {
        project: "/repo".into(),
        main: "/repo".into(),
        status,
        source: None,
        from: None,
        file: None,
        personal: false,
        other_map: None,
        moved: false,
        root_map: None,
        import: None,
        ignored_by: None,
        backup: None,
        pending: None,
        problems: Vec::new(),
        history: None,
        reference: None,
        commit: None,
        note: None,
        user: UserState::default(),
        fog: BTreeMap::new(),
        unread: BTreeMap::new(),
        next: None,
        ci: None,
        ready: Vec::new(),
        pr_consent: PrConsent::Ask,
        reviews_alone: false,
        ratify: Vec::new(),
        runs: Runs::default(),
        catch_ups: BTreeMap::new(),
        stale: BTreeMap::new(),
        stale_why: BTreeMap::new(),
        pre_flight: None,
        micro_worlds: WorldsState::default(),
        law_patches: Vec::new(),
        law_estimate: None,
        edits: None,
        committed: None,
        new_files: Vec::new(),
        skipped_test_parts: Vec::new(),
        drifted: Vec::new(),
        not_verified: BTreeMap::new(),
        drift_flags: Vec::new(),
        landed_check: None,
    }
}

/// A micro-world in each phase: building over an older page, ready and out of date, and failed with its prompt.
fn worlds() -> WorldsState {
    let view = |phase, page, stale, failed: bool| WorldView {
        phase,
        page,
        stale,
        line: failed.then(|| "verify.mjs failed:\nFAIL no horizontal overflow @390/light".into()),
        prompt: failed.then(|| "In the repository at /repo, build a micro-world".into()),
        cost: (!failed).then(|| figure("$0.40 API price", false)),
    };
    WorldsState {
        on: true,
        worlds: BTreeMap::from([
            (
                "flow:turn".into(),
                view(Phase::Building, true, false, false),
            ),
            ("flow:look".into(), view(Phase::Ready, true, true, false)),
            (
                "figure:334:0:1".into(),
                view(Phase::Failed, false, false, true),
            ),
        ]),
        estimate: Some(figure("$0.32–$0.39 API price", false)),
    }
}

/// A back a law run's patch in each state: being proven, rejected, proven with its diff and proof, out of date, and opened
/// as a draft PR; and a new law's, started from a brief's Guard with a law (#401).
fn law_patches() -> Vec<LawPatch> {
    let patch = |id: &str, state, line: Option<&str>| LawPatch {
        id: id.into(),
        project: "/repo".into(),
        law: "core-order".into(),
        state,
        line: line.map(String::from),
        at: 1_761_743_990_000,
        diff: None,
        proof: None,
        pr: None,
        url: None,
        text: None,
        guards: None,
        cost: None,
    };
    vec![
        patch("19a2f-1", PatchState::Proving, None),
        patch(
            "19a2f-2",
            PatchState::Rejected,
            Some("The test patch touches src/a.rs"),
        ),
        LawPatch {
            diff: Some("diff --git a/tests/a.rs b/tests/a.rs\n".into()),
            proof: Some(Proof {
                test: "events_apply_in_order".into(),
                file: "core/tests/order.rs".into(),
                passed: "PASS [ 0.01s] studio-core::it order::events_apply_in_order".into(),
                failed: "FAIL [ 0.01s] studio-core::it order::events_apply_in_order".into(),
            }),
            cost: Some(figure("$0.30", false)),
            ..patch("19a2f-3", PatchState::Proven, None)
        },
        patch("19a2f-5", PatchState::OutOfDate, None),
        LawPatch {
            pr: Some(412),
            url: Some("https://github.com/someone/app/pull/412".into()),
            ..patch("19a2f-6", PatchState::Opened, None)
        },
        LawPatch {
            law: "core-keeps-order".into(),
            text: Some("Events apply in the order they were made.".into()),
            guards: Some(334),
            ..patch("19a2f-7", PatchState::Proving, None)
        },
    ]
}

/// The background runs paused, with a run in each state, of each kind and with each end, and runs that warn.
fn runs() -> Runs {
    let run = |state, kind, outcome: Option<End>| RunView {
        id: "19a2f-4d2-0".into(),
        kind,
        state,
        held: state == RunState::Queued,
        at: 1_761_743_990_000,
        outcome,
        line: outcome.map(|_| "Finished, but 1 tool call was denied".into()),
        warning: None,
        denials: outcome.map_or_else(Vec::new, |_| vec!["Bash: git push".into()]),
        prompt: outcome.map(|_| "Write a test that backs the law.".into()),
        cost: outcome.map(|_| figure("about 1% of the 5-hour window, under 1% of the week", true)),
        removed: outcome.map_or_else(Vec::new, |_| {
            vec![studio_understanding::Removed {
                kind: "GitHub token".into(),
                count: 2,
            }]
        }),
    };
    let ends = [
        End::Done,
        End::Denied,
        End::Failed,
        End::TimedOut,
        End::Died,
        End::SetupFailed,
        End::NotLoggedIn,
        End::RateLimited,
    ];
    let mut list = vec![
        run(RunState::Running, Kind::BackLaw, None),
        run(RunState::Queued, Kind::MicroWorld, None),
        run(RunState::Queued, Kind::MapReview, None),
        run(RunState::Running, Kind::FirstMap, None),
    ];
    list.extend(ends.map(|end| run(RunState::Ended, Kind::BackLaw, Some(end))));
    let warning = "The sandbox gate has not run on Claude Code 2.1.399 (last passed on 2.1.326).";
    list.extend(
        [(RunState::Queued, None), (RunState::Ended, Some(End::Done))].map(|(state, outcome)| {
            RunView {
                warning: Some(warning.into()),
                ..run(state, Kind::BackLaw, outcome)
            }
        }),
    );
    Runs {
        queued: 3,
        paused: Some("Claude hit its usage or rate limit".into()),
        runs: list,
        total: Some(figure("about 4% of the week", true)),
    }
}

fn drift_flags() -> Vec<studio_server::map_drift::DriftFlag> {
    vec![studio_server::map_drift::DriftFlag {
        part: "a".into(),
        item: "law:one/text".into(),
        name: "one".into(),
        summary: "Two writers can overlap".into(),
        changed: true,
    }]
}

/// A default-branch map drawn with its pending edits (#1099): one with a note and its PR open, then one whose edits were all dropped.
fn edited() -> Vec<Sample> {
    [(2, Some(12)), (0, None)]
        .into_iter()
        .map(|(count, pr)| {
            (
                "MapState",
                json(MapState {
                    source: Some("{ \"parts\": [] }".into()),
                    from: Some(ReadFrom::DefaultBranch),
                    edits: Some(PendingEdits {
                        count,
                        notes: vec!["Renaming a to Front end no longer applies: no part a".into()],
                        pr,
                        written: pr.is_none(),
                        committed: false,
                        kept: pr
                            .map(|_| {
                                "/data/first-map/_w_app.replaced-90ab12cd34ef5678-1.json".into()
                            })
                            .into_iter()
                            .collect(),
                    }),
                    committed: Some("{ \"parts\": [] }".into()),
                    // The free check's new files (#1102): a folder made a new part, and the root's own files left off.
                    skipped_test_parts: vec!["tests".into()],
                    new_files: vec![
                        system_map::FolderPlacement {
                            folder: "plugins/".into(),
                            files: vec!["plugins/p.ts".into()],
                            place: system_map::Place::New,
                            reason: "Code no part holds, so its own part".into(),
                            holds_parts: false,
                            copy: false,
                        },
                        system_map::FolderPlacement {
                            folder: String::new(),
                            files: vec!["notes.txt".into()],
                            place: system_map::Place::Off,
                            reason: "Config files at the root".into(),
                            holds_parts: true,
                            copy: false,
                        },
                    ],
                    // The free check's drifted parts (#1104).
                    drifted: vec!["a".into()],
                    not_verified: BTreeMap::from([("core".into(), "Shortened to fit".into())]),
                    drift_flags: drift_flags(),
                    // The check of what landed (#1685), running and failed.
                    landed_check: Some(match pr {
                        Some(_) => LandedCheck::Checking,
                        None => LandedCheck::Failed {
                            means: "The map works, and its mist is complete up to 923ca2d.".into(),
                            why: "This clone is shallow.".into(),
                            fix: "Run this in the project's folder, then try again.".into(),
                            command: Some("git fetch --unshallow".into()),
                        },
                    }),
                    ..empty(Status::Loaded)
                }),
            )
        })
        .collect()
}

fn wiring() -> [Sample; 2] {
    let refusal = "Windows could not start plotkeeper-answer.exe: Access is denied (os error 5)";
    [None, Some(refusal.into())].map(|blocked| {
        (
            "Wired",
            json(studio_server::Wired {
                wired: true,
                blocked,
                agents: vec![studio_server::install::ConnectedAgent {
                    id: "codex",
                    name: "Codex",
                    connected_at: 1_798_000_000_000,
                    next_step: studio_server::install::NextStep {
                        next: "Codex runs new hooks only after you trust them.",
                        step: true,
                        tried: true,
                    },
                }],
            }),
        )
    })
}

// @law: wire-types-agree
#[test]
#[allow(clippy::too_many_lines, reason = "a list of samples, one per shape")]
fn the_wire_samples_of_the_map_view_are_written_for_tsc() {
    let mut samples: Vec<Sample> = vec![
        ("MapState", json(empty(Status::None))),
        (
            "MapState",
            json(MapState {
                note: Some("system-map.json does not read: expected a value".into()),
                pr_consent: PrConsent::Off,
                reference: Some("origin/main".into()),
                commit: Some(COMMIT.into()),
                ..empty(Status::Unreadable)
            }),
        ),
    ];
    for ci in cis() {
        samples.push((
            "MapState",
            json(MapState {
                source: Some("{ \"parts\": [] }".into()),
                history: Some(studio_server::history::Version {
                    head: COMMIT.into(),
                    map_hash: "abc".into(),
                }),
                reference: Some("main".into()),
                commit: Some(COMMIT.into()),
                note: Some("origin/HEAD is not set, so this is the local main".into()),
                user: user(),
                ci: Some(ci),
                ready: ready(),
                pr_consent: PrConsent::On,
                ratify: vec![Pending {
                    pr: 306,
                    kind: "law".into(),
                    id: "shell-notice".into(),
                }],
                runs: runs(),
                catch_ups: catch_ups(),
                stale: BTreeMap::from([("core".into(), 2)]),
                stale_why: BTreeMap::from([(
                    "core".into(),
                    "6 weeks or more: not engaged since tracking began on 2026-10-01".into(),
                )]),
                pre_flight: Some(studio_understanding::pre_flight::PreFlight {
                    issue: Some(378),
                    title: "Studio: Spec: the modules".into(),
                    parts: vec!["core".into(), "server".into()],
                    predicted: true,
                    at: 1_761_743_990_000,
                }),
                micro_worlds: worlds(),
                law_patches: law_patches(),
                law_estimate: Some(figure("$0.32–$0.39 API price", false)),
                ..misted()
            }),
        ));
    }
    // A map waiting on its draft PR, then one whose PR closed, with Open a draft PR muted (#765).
    for (closed, pr_muted) in [
        (false, None),
        (
            true,
            Some("`gh` is not logged in: run `gh auth login`".into()),
        ),
    ] {
        samples.push((
            "MapState",
            json(MapState {
                source: Some("{ \"parts\": [] }".into()),
                from: Some(ReadFrom::PendingPr),
                pr_consent: PrConsent::Again,
                pending: Some(PendingPr {
                    number: 7,
                    closed,
                    path: "/repo/system-map.json".into(),
                    pr_muted,
                }),
                ..empty(Status::Loaded)
            }),
        ));
    }
    // A Personal map beside the team's, then the team's beside it.
    for (personal, other) in [(true, Which::Team), (false, Which::Mine)] {
        samples.push((
            "MapState",
            json(MapState {
                source: Some("{ \"parts\": [] }".into()),
                from: Some(ReadFrom::Checkout),
                personal,
                other_map: Some(other),
                ..empty(Status::Loaded)
            }),
        ));
    }
    // An earlier version's map moved, beside another one at the root; then a map found there alone.
    for (moved, root_map) in [(true, RootMap::Differs), (false, RootMap::Found)] {
        samples.push((
            "MapState",
            json(MapState {
                source: Some("{ \"parts\": [] }".into()),
                from: Some(ReadFrom::Checkout),
                personal: moved,
                moved,
                root_map: Some(root_map),
                ..empty(Status::Loaded)
            }),
        ));
    }
    // The map the user's own agent writes: awaited, then one that does not pass the check.
    for (state, problems) in [
        (ImportState::Waiting, vec![]),
        (
            ImportState::Problems,
            vec!["part app: paths: \"gone/\" matches no tracked file".into()],
        ),
    ] {
        samples.push((
            "MapState",
            json(MapState {
                import: Some(Import { state, problems }),
                ..empty(Status::None)
            }),
        ));
    }
    samples.extend(edited());
    let layout: Layout = serde_json::from_value(serde_json::json!({
        "positions": {"engine": [-80, -100]}, "inside": {"engine": {"server": [220, 90]}},
        "widths": {"server": 420, "core": null}, "heights": {"server": 120, "core": null}, "view": {"scale": 1.25, "x": -40, "y": 80}
    }))
    .unwrap();
    samples.extend(wiring());
    samples.push(("MapLayout", json(layout)));
    samples.push(("MapLayout", json(Layout::default())));
    samples.push(("UserMap", json(user())));
    samples.push(("UserMap", json(UserState::default())));
    samples.push((
        "ProjectMark",
        json(Mark {
            project: "/repo".into(),
            why: vec![MarkWhy::Broken, MarkWhy::Brief],
        }),
    ));
    samples.extend(history());
    samples.push((
        "UnfinishedDeletion",
        json(studio_server::erase::UnfinishedDeletion {
            id: "s1".into(),
            at: 1_793_265_004_210,
            left: vec!["the git refs of its turns in /w/app".into()],
            can_forget: true,
        }),
    ));
    samples.push((
        "EraseFacts",
        json(studio_server::erase::EraseFacts {
            retired_cards: true,
            unreadable: vec!["briefs.unreadable-1793265004210.json".into()],
        }),
    ));
    write(
        env!("CARGO_MANIFEST_DIR"),
        "server",
        &[
            "MapState",
            "UserMap",
            "MapLayout",
            "ProjectMark",
            "Wired",
            "HistoryCounts",
            "SessionHistory",
            "UnfinishedDeletion",
            "EraseFacts",
        ],
        &samples,
    );
}

/// A page of History (#1530): a row with every field filled, then one with none, and the counts alone, as the event sends them.
fn history() -> [Sample; 2] {
    use studio_server::{HistoryCounts, HistoryRow, SessionHistory};
    let counts = HistoryCounts {
        history: 2,
        hidden: 1,
    };
    let row = HistoryRow {
        id: "s1".into(),
        name: "Add a parser".into(),
        project: "/w".into(),
        folder: "/w/app".into(),
        branch: Some("main".into()),
        agent: "claude".into(),
        last_event_at: 1_793_265_004_210,
        turns: 3,
        hidden: false,
        in_history: true,
        ended: true,
        unreadable: false,
    };
    let bare = HistoryRow {
        branch: None,
        unreadable: true,
        ..row.clone()
    };
    let page = SessionHistory {
        rows: vec![row, bare],
        more: true,
        counts,
    };
    [
        ("HistoryCounts", json(counts)),
        ("SessionHistory", json(page)),
    ]
}

// @law: wire-types-agree
#[test]
fn the_wire_samples_of_the_writer_section_are_written_for_tsc() {
    use studio_server::{
        WriterTest, Writers,
        plan::Detected,
        pr_briefs::{BriefWriterRow, BriefWriters, Reviewer},
        run_cost::PlanKind,
        settings::Plan,
    };
    let codex = BriefWriterRow {
        kind: studio_understanding::WriterKind::Codex,
        name: "Codex",
        provider: "OpenAI",
        model: "gpt-6.2-sol".into(),
        effort: "medium".into(),
        found: false,
    };
    let writers =
        studio_server::writer_choices(true, &[], Some("http://localhost:11434/v1"), |_| true);
    let samples: Vec<Sample> = vec![
        (
            "Writers",
            json(Writers {
                writers,
                summaries_on: false,
                keys: vec![],
                base_url: Some("http://localhost:11434/v1".into()),
                key_store: "the Windows Credential Manager",
            }),
        ),
        (
            "BriefWriters",
            json(BriefWriters {
                by: Some(codex.clone()),
                needs: Some("Codex, which was not found.".into()),
                choices: vec![codex.clone()],
                reviewer: Some(Reviewer {
                    kind: studio_understanding::WriterKind::Claude,
                    name: "Claude Code",
                    provider: "Anthropic",
                }),
            }),
        ),
        (
            // The settings name a writer that writes none.
            "BriefWriters",
            json(BriefWriters {
                by: None,
                needs: None,
                choices: vec![],
                reviewer: None,
            }),
        ),
        (
            "WriterTest",
            json(WriterTest {
                outcome: "passed",
                line: "Passed: `agy` answered. Summaries are written with it.".into(),
                settings: Some("{ \"summaries\": { \"writer\": \"agy\" } }".into()),
            }),
        ),
        (
            "WriterTest",
            json(WriterTest {
                outcome: "not_logged_in",
                line: "`claude` is not logged in.".into(),
                settings: None,
            }),
        ),
        // Detect again's reply (#1061): a plan it wrote, and one it left.
        (
            "Detected",
            json(Detected {
                plan: Plan {
                    kind: PlanKind::Api,
                    confirmed: false,
                },
                line: "Found an API key.".into(),
                settings: Some(r#"{ "plan": { "kind": "api", "confirmed": false } }"#.into()),
            }),
        ),
        (
            "Detected",
            json(Detected {
                plan: Plan::default(),
                line: "/usage named no plan limits.".into(),
                settings: None,
            }),
        ),
    ];
    write(
        env!("CARGO_MANIFEST_DIR"),
        "server-writers",
        &["Writers", "WriterTest", "Detected"],
        &samples,
    );
}

/// A story with every field filled: an overview step and a chapter whose step carries a figure, a check, risks and cites.
#[allow(clippy::too_many_lines, reason = "one sample brief, written out whole")]
fn story() -> studio_understanding::pr_brief::Brief {
    use studio_understanding::pr_brief::*;
    let step = Step {
        k: "Now".into(),
        h: "The map's replies are sampled".into(),
        b: "Each reply has a sample `tsc` checks.".into(),
        on: vec!["server".into(), "window".into()],
        hops: vec![Hop("server-window".into(), true)],
        law: Some("wire-types-agree".into()),
        covered_by: Some("server/tests/wire.rs".into()),
        list: vec!["map_history".into()],
        risks: vec![RiskItem {
            part: "window".into(),
            trigger: "a field renamed".into(),
            check: "tsc -p scripts/wire".into(),
        }],
        fig: Some(Figure {
            kind: "before-after".into(),
            frame: Some("The replies".into()),
            items: vec![FigItem {
                label: "map_at".into(),
                tone: Some("good".into()),
                bad: Some(false),
            }],
            before: vec!["unsampled".into()],
            after: vec!["sampled".into()],
        }),
        check: Some(BriefCheck {
            kind: "pick".into(),
            q: "Which reply is sampled?".into(),
            opts: vec!["map_at".into(), "watch".into()],
            key: serde_json::json!(0),
            yes: "Right.".into(),
            no: "Not that one.".into(),
            flow: Some("look".into()),
            test: Some("the_wire_samples_of_the_replies_are_written_for_tsc".into()),
        }),
        cites: vec![Cite {
            from: "server/tests/wire.rs".into(),
            quote: "@law: wire-types-agree".into(),
        }],
        flags: vec!["not confirmed from the facts".into()],
    };
    // A step with every optional field left empty, one with an empty figure item and check, and one with neither.
    let bare = Step {
        fig: Some(Figure {
            items: vec![FigItem {
                label: "watch".into(),
                tone: None,
                bad: None,
            }],
            ..Figure::default()
        }),
        check: Some(BriefCheck::default()),
        ..Step::default()
    };
    let unset = Step {
        fig: None,
        check: None,
        ..bare.clone()
    };
    Brief {
        title: "The wire's replies".into(),
        overview: vec![step.clone()],
        chapters: vec![Chapter {
            behaviour: "The replies agree".into(),
            parts: vec!["server".into()],
            title: "Samples".into(),
            steps: vec![step, bare, unset],
            flags: vec!["one chapter".into()],
            gist: "Every reply has a sample.".into(),
            gist_flags: vec!["too long".into()],
        }],
        also: vec![Also {
            part: "core".into(),
            line: "Nothing changed in core.".into(),
            flags: Vec::new(),
        }],
        // Also touched's groups (#492): a file with every field, and one with only its path and lines.
        also_groups: vec![
            AlsoGroup {
                kind: AlsoKind::Tests,
                files: vec![TouchedFile {
                    path: "core/tests/order.rs".into(),
                    lines: 4,
                    part: Some("core".into()),
                    ignored: true,
                    laws: vec!["wire-types-agree".into()],
                }],
                lines: 4,
            },
            AlsoGroup {
                kind: AlsoKind::NoPart,
                files: vec![TouchedFile {
                    path: "loose.rs".into(),
                    lines: 2,
                    ..TouchedFile::default()
                }],
                lines: 2,
            },
        ],
        unseen: vec!["Cargo.lock".into()],
        decisions: vec![
            Decision {
                id: Some("d1".into()),
                text: "Bare JSON replies stay outside the law.".into(),
                flags: Vec::new(),
            },
            Decision {
                id: None,
                text: "A bare sentence from the writer.".into(),
                flags: vec!["no id yet".into()],
            },
        ],
        flags: vec!["a required part no chapter lights".into()],
    }
}

/// A stored brief with every field filled.
fn brief() -> studio_understanding::pr_brief::StoredBrief {
    use studio_understanding::pr_brief::*;
    StoredBrief {
        version: 3,
        pr: 334,
        head: COMMIT.into(),
        written_at: 1_761_743_990,
        stale: true,
        model: "claude-opus".into(),
        shape: Shape {
            chapters: true,
            required: vec!["server".into()],
            also: vec!["core".into()],
            overview: true,
            flows_changed: vec!["look".into()],
        },
        brief: story(),
        guard: Some(Guard {
            parts: vec!["server".into()],
        }),
        // The page reads it with the Partial facts chip (#491).
        partial_facts: PartialFacts {
            commit_only: Some(studio_understanding::pr_brief::CommitOnly::NoAccount),
            cut: Some(DiffCut {
                files_cut: vec!["ui/map.ts".into()],
                files_partial: vec!["server/src/map.rs".into()],
                bytes_sent: 65_536,
                bytes_cut: 20_480,
            }),
            claim_error: Some("the check timed out".into()),
            no_extractor: vec![".go".into()],
        },
        // Ratify joins it to an added link's row (#499).
        link_evidence: vec![LinkEvidence {
            link: "ui-server".into(),
            sites: vec![
                ImportSite {
                    file: "ui/map.ts".into(),
                    line: Some(12),
                },
                ImportSite {
                    file: "Cargo.toml".into(),
                    line: None,
                },
            ],
        }],
        // Ratify's head lists them (#641).
        map_problems: vec!["stray/s.ts: no part owns it".into()],
        loosenings: vec![Loosening {
            problem: "law \"order\" says check, but no test is tagged for it".into(),
            owners: vec![LooseningOwner {
                kind: "law".into(),
                id: "order".into(),
            }],
        }],
        // The tray says "map changed" (#644).
        short: true,
        removed: removed(),
    }
}

fn removed() -> Vec<studio_understanding::Removed> {
    vec![studio_understanding::Removed {
        kind: "GitHub token".into(),
        count: 2,
    }]
}

// @law: wire-types-agree
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one sample per reply, written out in one place"
)]
fn the_wire_samples_of_the_map_replies_are_written_for_tsc() {
    use studio_server::{
        back_a_law::{NewLaw, Opened as LawOpened, Started},
        ci_laws::Proof as TaggedTest,
        history::{At, Commit, Entry as HistoryEntry, File, Page, Placement, Stop, Version},
        map::{PlanFile, PlanFiles, PlanPlace},
        map_diff::Tag as MapTag,
        map_review::{Judged, ReviewState, ReviewView, StillTrueFlag},
        micro_worlds::Explored,
        part_catch_ups::Opened as CatchUpOpened,
        pr_briefs::{
            BriefView, ChangedFile, ExplainUsage, Opened as BriefOpened, PastGh, PastOffer,
            PastReason, PastStart, PastState, PrPanel, StaleBase, Waiting,
        },
        pr_to_try::PrToTry,
        pre_flight::OpenIssue,
        projects::Project,
        ratify::{
            Detail, Evidence, HeldDetail, LinkDetail, PartDetail, Row, SiteSnippet,
            Status as Ratified, Words, ZoneDetail,
        },
        stop_rules::Kind as StopKind,
    };
    use studio_understanding::part_catch_up::{Draft, FogEntry, StoredCatchUp, Summary};
    use studio_understanding::pr_brief_check::Stage;
    let fold = serde_json::json!({ "kind": "fold", "zone": "web" });
    let entry = |fogged, pr| HistoryEntry {
        pr,
        commit: COMMIT.into(),
        short: "0123456".into(),
        label: "#334 PR briefs".into(),
        fogged,
        placement: if fogged {
            Placement::Today
        } else {
            Placement::Own
        },
    };
    let commit = |url: Option<&str>| Commit {
        commit: COMMIT.into(),
        short: "0123456".into(),
        label: "#334 PR briefs".into(),
        url: url.map(String::from),
        files: vec![File {
            path: "server/src/map.rs".into(),
            diff: "@@ -1 +1 @@\n-a\n+b\n".into(),
        }],
    };
    let proof = |test: Option<&str>| TaggedTest {
        file: "server/tests/wire.rs".into(),
        line: 12,
        test: test.map(String::from),
        first: 12,
        snippet: "// @law: wire-types-agree\n#[test]\nfn f() {}".into(),
    };
    let row = |status, change: &str| Row {
        pr: 334,
        kind: "law".into(),
        id: "wire-types-agree".into(),
        text: "The window's types and the Rust wire types agree.".into(),
        change: change.into(),
        status,
        detail: None,
        evidence: None,
        mark: Some("law:wire-types-agree".into()),
    };
    let words = |before: Option<&str>, after: &str| Words {
        before: before.map(String::from),
        after: Some(after.into()),
    };
    let part_row = Row {
        kind: "part".into(),
        id: "server".into(),
        text: "Server".into(),
        detail: Some(Detail::Part(PartDetail {
            name: words(Some("Server"), "Server"),
            purpose: words(
                Some("Serves the page."),
                "Serves the page and keeps its state.",
            ),
            caption: words(Some("Serves the page"), "Serves the page"),
            zone: words(Some(""), "Server crate"),
            holds: vec![HeldDetail {
                name: "Fog".into(),
                text: words(None, "Greys a part a PR changed."),
                paths_added: vec!["server/src/fog.rs".into()],
                paths_removed: vec![],
            }],
            paths_added: vec!["server/src/".into()],
            paths_removed: vec!["src-tauri/".into()],
        })),
        ..row(Ratified::NotYet, "changed")
    };
    // A zone added (#838), which the Map diff marks by its plate.
    let zone_row = Row {
        kind: "zone".into(),
        id: "server-crate".into(),
        text: "Server crate".into(),
        detail: Some(Detail::Zone(ZoneDetail {
            name: Words {
                before: None,
                after: Some("Server crate".into()),
            },
            caption: Words {
                before: None,
                after: Some("The server's code".into()),
            },
            purpose: Words {
                before: None,
                after: Some("Serves the page and installs the hook.".into()),
            },
        })),
        mark: Some("zone:server-crate".into()),
        ..row(Ratified::NotYet, "added")
    };
    let link_row = Row {
        kind: "link".into(),
        id: "ui-server".into(),
        text: "ui to server".into(),
        detail: Some(Detail::Link(LinkDetail {
            kind: words(Some("import"), "http"),
            reason: words(Some(""), "The page calls the server over HTTP."),
            direction: Some(words(Some("server to ui"), "ui to server")),
        })),
        ..row(Ratified::NotYet, "changed")
    };
    let view = |expected| BriefView {
        brief: brief(),
        partial: true,
        expected,
        stale_base: None,
        since: None,
    };
    let kinds = [
        StopKind::Session,
        StopKind::MapOpen,
        StopKind::MapAction,
        StopKind::Scrub,
        StopKind::Proof,
        StopKind::Know,
        StopKind::BriefOffered,
        StopKind::BriefOpened,
        StopKind::ChapterDone,
        StopKind::CheckAnswered,
        StopKind::Ratify,
        StopKind::UnconfirmedSeen,
        StopKind::CatchUpOffered,
        StopKind::CatchUpOpened,
        StopKind::CatchUpDone,
        StopKind::ExplainBackGiven,
        StopKind::ExplainBackMarked,
        StopKind::RefresherEntered,
        StopKind::StaleEntered,
        StopKind::PreFlightRun,
        StopKind::MicroWorldOpened,
        StopKind::BackLawStarted,
        StopKind::GuardOffered,
        StopKind::GuardStarted,
    ];
    let catch_up = |summary: Option<Summary>| StoredCatchUp {
        version: 1,
        part: "server".into(),
        fog: vec![COMMIT.into()],
        written_at: 1_761_743_990,
        model: "claude-opus".into(),
        partial: true,
        brief: story(),
        removed: if summary.is_some() { removed() } else { vec![] },
        summary,
    };
    let fog_entry = |pr: Option<u64>| FogEntry {
        commit: COMMIT.into(),
        pr,
        title: "PR briefs".into(),
        ..FogEntry::default()
    };
    let draft = |stage, fixing| Draft {
        started: 1_761_743_990,
        stage,
        fixing,
        catch_up: catch_up(None),
    };
    let mut samples: Vec<Sample> = vec![
        ("HistoryEntry", json(entry(true, Some(334)))),
        ("HistoryEntry", json(entry(false, None))),
        ("HistoryPage", json(Page::default())),
        (
            "HistoryPage",
            json(Page {
                history: Some(Version {
                    head: COMMIT.into(),
                    map_hash: "abc".into(),
                }),
                entries: vec![entry(true, Some(334))],
                cursor: Some(2000),
                stop: Stop::Limit,
                reached: Some(1800000000),
            }),
        ),
        (
            "HistoricalMap",
            json(At {
                pr: Some(334),
                placement: Placement::Own,
                parts: vec!["a".into()],
                removed: 1,
                unowned: 2,
                commit: COMMIT.into(),
                short: "0123456".into(),
                label: "#334 PR briefs".into(),
                source: "{ \"parts\": [] }".into(),
            }),
        ),
        (
            "CommitFiles",
            json(commit(Some("https://github.com/o/r/commit/0123456"))),
        ),
        ("CommitFiles", json(commit(None))),
        (
            "PrDiffArgs",
            json(studio_server::map::PrDiffArgs {
                landed: None,
                project: "/repo".into(),
                number: 334,
                head: COMMIT.into(),
                title: "PR briefs".into(),
                parts: Some(vec!["server".into()]),
                paths: None,
                base: None,
            }),
        ),
        (
            "PrDiffArgs",
            json(studio_server::map::PrDiffArgs {
                landed: None,
                project: "/repo".into(),
                number: 334,
                head: COMMIT.into(),
                title: "PR briefs".into(),
                parts: None,
                paths: None,
                base: None,
            }),
        ),
        (
            "PrDiffArgs",
            json(studio_server::map::PrDiffArgs {
                landed: Some(COMMIT.into()),
                project: "/repo".into(),
                number: 334,
                head: COMMIT.into(),
                title: "PR briefs".into(),
                parts: None,
                paths: Some(vec!["docs/a.md".into()]),
                base: None,
            }),
        ),
        (
            "PrDiffArgs",
            json(studio_server::map::PrDiffArgs {
                landed: None,
                project: "/repo".into(),
                number: 334,
                head: COMMIT.into(),
                title: "PR briefs".into(),
                parts: Some(vec!["server".into()]),
                paths: None,
                base: Some(COMMIT.into()),
            }),
        ),
        ("Proof", json(proof(Some("the_wire_samples")))),
        ("Proof", json(proof(None))),
        (
            "BriefView",
            json(BriefView {
                // The stale-base line (#494): what main changed since the merge base.
                stale_base: Some(StaleBase {
                    laws: vec!["wire-types-agree".into()],
                    links: vec!["server-window".into()],
                    flows: vec!["turn-writing".into()],
                    paths: vec!["server".into()],
                    files: vec!["Cargo.toml".into(), "server/src/map.rs".into()],
                }),
                ..view(Some(studio_understanding::pre_flight::Expected {
                    expected: vec!["server".into()],
                    touched: vec!["server".into(), "window".into()],
                }))
            }),
        ),
        (
            "BriefView",
            json(BriefView {
                brief: studio_understanding::pr_brief::StoredBrief {
                    guard: None,
                    partial_facts: Default::default(),
                    link_evidence: Vec::new(),
                    removed: vec![],
                    ..brief()
                },
                ..view(None)
            }),
        ),
        (
            "BriefView",
            json(BriefView {
                // A "Since you read" story (#497): the head it runs from.
                since: Some(COMMIT.into()),
                ..view(None)
            }),
        ),
        (
            "PrPanel",
            // An open PR's panel (spec #957): its brief partly read, a two-chapter story since the read, the map changed, and a binary file.
            json(PrPanel {
                past: None,
                // Codex's, which tells no cost.
                usage: Some(ExplainUsage {
                    estimate: None,
                    median_ms: Some(42000),
                }),
                number: 334,
                title: "PR briefs".into(),
                branch: Some("issue-334-pr-briefs".into()),
                head: COMMIT.into(),
                merged: false,
                brief_head: Some(COMMIT.into()),
                chapters_read: vec![0],
                since_chapters: vec!["The read".into(), "The fog".into()],
                map_changes: Some(
                    "1 part added, 2 links added, and 1 change with no mark on the map.".into(),
                ),
                files: vec![
                    ChangedFile {
                        path: "server/src/map.rs".into(),
                        added: Some(12),
                        removed: Some(3),
                    },
                    ChangedFile {
                        path: "docs/studio/assets/map.png".into(),
                        added: None,
                        removed: None,
                    },
                ],
            }),
        ),
        (
            "PrPanel",
            // A merged PR's, with no brief stored and the map unchanged.
            json(PrPanel {
                past: Some(PastOffer {
                    state: PastState::Writing {
                        stage: Stage::Checking,
                    },
                    reason: None,
                    rewrite_with_gh: false,
                    estimate: Some(figure("$0.19–$0.34", false)),
                    median_ms: Some(42000),
                }),
                usage: None,
                number: 336,
                title: "Ready for review tray".into(),
                branch: None,
                head: COMMIT.into(),
                merged: true,
                brief_head: None,
                chapters_read: vec![],
                since_chapters: vec![],
                map_changes: None,
                files: vec![],
            }),
        ),
        (
            // A merged PR's story that plotkeeper stopped.
            "PastOffer",
            json(PastOffer {
                state: PastState::Failed { refused: Some("Codex 0.180.0 can't confirm that its tools are off, so nothing was sent. Update Codex, or pick another program.".into()) },
                reason: None,
                rewrite_with_gh: false,
                estimate: Some(figure("$0.19–$0.34", false)),
                median_ms: None,
            }),
        ),
        (
            "PastOffer",
            json(PastOffer {
                state: PastState::Failed { refused: None },
                reason: Some(PastReason::NoPart),
                rewrite_with_gh: false,
                estimate: Some(figure("$0.19–$0.34", false)),
                median_ms: None,
            }),
        ),
        (
            "AskAnswer",
            json(studio_server::AskAnswer {
                text: "It keeps the order.".into(),
                removed: removed(),
            }),
        ),
        (
            "AskAnswer",
            json(studio_server::AskAnswer {
                text: "It keeps the order.".into(),
                removed: vec![],
            }),
        ),
        (
            "WaitingBriefs",
            json(Waiting {
                project: "/repo".into(),
                numbers: vec![334, 336],
            }),
        ),
        ("PastGh", json(PastGh::Account)),
        (
            "PrToTry",
            json(PrToTry {
                number: 412,
                title: "Add team invites".into(),
                landed: COMMIT.into(),
                parts: 3,
            }),
        ),
        ("PastStart", json(PastStart::Started)),
        (
            "PastStart",
            json(PastStart::Refused {
                reason: PastReason::Moved,
            }),
        ),
        ("RatifyRow", json(row(Ratified::Ratified, "added"))),
        ("RatifyRow", json(row(Ratified::Accepted, "changed"))),
        ("RatifyRow", json(row(Ratified::Overturned, "removed"))),
        ("RatifyRow", json(row(Ratified::NotYet, ""))),
        ("RatifyRow", json(part_row)),
        ("RatifyRow", json(zone_row)),
        (
            "MapDiff",
            // A PR's Map diff (#640): an added part, an edited zone (#838), a removed line, an added law.
            json(studio_server::map_diff::MapDiff {
                pr: 334,
                base: COMMIT.into(),
                head: COMMIT.into(),
                source: "{ \"parts\": [] }".into(),
                parts: [
                    ("install".to_string(), MapTag::Added),
                    ("server".to_string(), MapTag::Edited),
                ]
                .into(),
                zones: [("server-crate".to_string(), MapTag::Edited)].into(),
                actors: Default::default(),
                lines: vec![studio_server::map_diff::LineTag {
                    ends: ["plugins".into(), "server".into()],
                    change: MapTag::Removed,
                }],
                laws: [("wire-types-agree".to_string(), MapTag::Added)].into(),
            }),
        ),
        ("RatifyRow", json(link_row)),
        (
            "RatifyRow",
            // An added link with the import sites its brief stored (#499).
            json(Row {
                kind: "link".into(),
                id: "ui-server".into(),
                text: "ui to server".into(),
                evidence: Some(Evidence {
                    head: COMMIT.into(),
                    sites: vec![
                        studio_understanding::pr_brief::ImportSite {
                            file: "ui/map.ts".into(),
                            line: Some(12),
                        },
                        studio_understanding::pr_brief::ImportSite {
                            file: "Cargo.toml".into(),
                            line: None,
                        },
                    ],
                }),
                ..row(Ratified::NotYet, "added")
            }),
        ),
        (
            "MapReview",
            // A done review with a flagged changed item and a flagged still-true one (#687).
            json(ReviewView {
                head: COMMIT.into(),
                state: ReviewState::Done,
                items: vec![Judged {
                    id: "part:server/purpose".into(),
                    verdict: "overreach".into(),
                    why: "Only some pages.".into(),
                    summary: Some("Only some pages are served.".into()),
                    cites: vec!["server/src/web.rs:12".into()],
                    flagged: true,
                }],
                checked: 1,
                flagged: 1,
                line: None,
                left_out: 0,
                still_true: vec![StillTrueFlag {
                    id: "held:server/2".into(),
                    verdict: "contradicted".into(),
                    why: "Runs start by themselves.".into(),
                    cites: vec!["server/src/runner.rs:40".into()],
                    name: "Background runs".into(),
                    text: "Sandboxed runs on your click.".into(),
                    ratify_id: "held:server/2@0123456789abcdef-fedcba9876543210".into(),
                    decided: false,
                }],
                changed: true,
                cost: Some(figure(
                    "about 1% of the 5-hour window, under 1% of the week",
                    true,
                )),
                estimate: Some(figure(
                    "up to about 2% of the 5-hour window, under 1% of the week",
                    true,
                )),
            }),
        ),
        (
            "MapReview",
            json(ReviewView {
                head: COMMIT.into(),
                state: ReviewState::Failed,
                items: vec![],
                checked: 0,
                flagged: 0,
                line: Some("The run ended at its time limit".into()),
                left_out: 1,
                still_true: vec![],
                changed: true,
                cost: None,
                estimate: None,
            }),
        ),
        (
            "SiteSnippet",
            json(SiteSnippet {
                file: "ui/map.ts".into(),
                line: Some(12),
                first: 8,
                lines: vec!["import { x } from \"./y.js\";".into()],
            }),
        ),
        (
            "SendGuard",
            json(studio_server::switchboard::SendGuard {
                passes: true,
                reason: None,
            }),
        ),
        (
            "SendGuard",
            json(studio_server::switchboard::SendGuard {
                passes: false,
                reason: Some("The agent is busy".into()),
            }),
        ),
        (
            "PlanFiles",
            json(PlanFiles {
                root: "/w/plotkeeper".into(),
                files: vec![
                    PlanFile {
                        path: "server/src/map.rs".into(),
                        relative: Some("server/src/map.rs".into()),
                        place: PlanPlace::Part,
                        part: Some("server".into()),
                        exists: true,
                        file: true,
                    },
                    PlanFile {
                        path: "../elsewhere.rs".into(),
                        relative: None,
                        place: PlanPlace::Outside,
                        part: None,
                        exists: false,
                        file: false,
                    },
                ],
            }),
        ),
        (
            "SiteSnippet",
            json(SiteSnippet {
                file: "Cargo.toml".into(),
                line: None,
                first: 1,
                lines: vec!["[package]".into()],
            }),
        ),
        (
            "BriefOpened",
            json(BriefOpened::Brief(Box::new(view(None)))),
        ),
        ("BriefOpened", json(BriefOpened::Writing { writing: true })),
        (
            "CatchUpOpened",
            json(CatchUpOpened::CatchUp(Box::new(catch_up(Some(Summary {
                line: "This catch-up summarises the main shifts of 4 fog entries".into(),
                entries: vec![fog_entry(Some(334)), fog_entry(None)],
            }))))),
        ),
        (
            "CatchUpOpened",
            json(CatchUpOpened::CatchUp(Box::new(catch_up(None)))),
        ),
        (
            "CatchUpOpened",
            json(CatchUpOpened::Writing {
                writing: true,
                fog: vec!["c1".into()],
                draft: None,
            }),
        ),
        (
            "CatchUpOpened",
            json(CatchUpOpened::Writing {
                writing: true,
                fog: vec!["c1".into()],
                draft: Some(Box::new(draft(Stage::Writing, vec![]))),
            }),
        ),
        (
            "CatchUpDraft",
            json(draft(Stage::Fixing { claims: 1 }, vec![3])),
        ),
        (
            "IssueTitle",
            json(studio_server::pre_flight::IssueTitle {
                title: "Studio: answer planning questions from the page".into(),
                url: "https://github.com/danielrispler/plotkeeper/issues/967".into(),
            }),
        ),
        (
            "OpenIssue",
            json(OpenIssue {
                number: 374,
                title: "Studio: the law wire-types-agree".into(),
            }),
        ),
        (
            "PreFlight",
            json(studio_understanding::pre_flight::PreFlight {
                issue: None,
                title: "Parts picked by hand".into(),
                parts: vec!["server".into()],
                predicted: false,
                at: 1_761_743_990_000,
            }),
        ),
        (
            "Explored",
            json(Explored {
                started: false,
                line: Some("A run is already going".into()),
                prompt: Some("In the repository at /repo, build a micro-world".into()),
            }),
        ),
        (
            "Explored",
            json(Explored {
                started: true,
                line: None,
                prompt: None,
            }),
        ),
        (
            "SavedProject",
            json(Project {
                path: "/repo".into(),
                gone: true,
                temporary: false,
            }),
        ),
        (
            "SavedDiffs",
            json(studio_server::saved_diffs::State {
                ask: true,
                found: true,
            }),
        ),
        (
            "BackLawStarted",
            json(Started::Run {
                id: "19a2f-1".into(),
            }),
        ),
        (
            "BackLawStarted",
            json(Started::Refused {
                line: "Claude hit its usage or rate limit".into(),
                prompt: "Write a test that backs the law.".into(),
            }),
        ),
        (
            "LawPatchOpened",
            json(LawOpened::Pr {
                number: 412,
                url: "https://github.com/someone/app/pull/412".into(),
            }),
        ),
        ("LawPatchOpened", json(LawOpened::OutOfDate)),
        (
            "NewLaw",
            json(NewLaw {
                id: "core-keeps-order".into(),
                on: "core".into(),
                text: "Events apply in the order they were made.".into(),
            }),
        ),
        ("About", json(studio_server::about())),
        ("LawDraft", json(law_draft())),
        ("MapDraft", json(map_draft())),
        ("MapDraft", json(map_update())),
        (
            "MapUpdateScope",
            json(studio_server::map_draft::UpdateScope {
                parts: vec![
                    studio_server::map_draft::ScopedPart {
                        id: "b".into(),
                        new: false,
                        not_verified: true,
                        files: 3,
                    },
                    studio_server::map_draft::ScopedPart {
                        id: "d".into(),
                        new: true,
                        not_verified: false,
                        files: 1,
                    },
                ],
                estimate: Some(figure("$0.20–$0.40 API price", false)),
                plan: PlanKind::Unknown,
                run_unavailable: Some(studio_server::runner::RUNS_NEED_A_SANDBOX),
                prompt: "Update system-map.json".into(),
                leftover: true,
            }),
        ),
        (
            "MapUpdateScope",
            json(studio_server::map_draft::UpdateScope {
                parts: Vec::new(),
                estimate: None,
                plan: PlanKind::Max,
                run_unavailable: None,
                prompt: String::new(),
                leftover: false,
            }),
        ),
        (
            "MapDraft",
            json(studio_server::map_draft::MapDraftView {
                ready: true,
                save: Some(studio_server::map_draft::Save::Saved {
                    exclude_failed: true,
                }),
                ms_per_part: Some(60000),
                cost: Some(figure("$0.70", false)),
                ..map_draft()
            }),
        ),
        (
            "MapPrOpened",
            json(studio_server::map_draft::OpenedPr {
                number: 7,
                url: "https://github.com/someone/app/pull/7".into(),
            }),
        ),
        (
            "MapAccepted",
            json(studio_server::map_draft::Accepted::Written {
                path: "/w/app/system-map.json".into(),
            }),
        ),
        (
            "MapAccepted",
            json(studio_server::map_draft::Accepted::Replace {
                path: "/w/app/system-map.json".into(),
                problem: "expected `,` or `}` at line 1 column 13".into(),
                seen: "00c0ffee00c0ffee".into(),
            }),
        ),
        ("MapScan", json(map_scan(None))),
        (
            "MapScan",
            json(map_scan(Some(studio_server::runner::RUNS_NEED_A_SANDBOX))),
        ),
        ("ScanEdit", fold.clone()),
        (
            "ScanEdit",
            serde_json::json!({ "kind": "off-files", "files": ["README.md"] }),
        ),
        (
            "ScanEdit",
            serde_json::json!({ "kind": "rename", "part": "app", "name": "Front end" }),
        ),
        (
            "ScanEdit",
            serde_json::json!({ "kind": "leave-off", "part": "app" }),
        ),
    ];
    samples.extend(rounds().into_iter().map(|round| ("Round", json(round))));
    samples.extend(kinds.map(|kind| ("StopKind", json(kind))));
    samples.extend(ruled_out().into_iter().map(|n| ("RuledOutNote", json(n))));
    samples.extend(
        session_calls()
            .into_iter()
            .map(|call| ("SessionCall", json(call))),
    );
    // The page's Back to one part, as the server reads it.
    let read = serde_json::from_value::<studio_server::map_scan::Edit>(fold);
    assert!(
        matches!(read, Ok(studio_server::map_scan::Edit::Fold { ref zone }) if zone == "web"),
        "{read:?}"
    );
    // The page's version is the package's, which the release bumps with npm's (#512).
    assert_eq!(
        json(studio_server::about())["version"],
        env!("CARGO_PKG_VERSION")
    );
    // A start's id is the same at every ask of it (#909), so a tab whose stream reopens tells a restart from a drop.
    let start = json(studio_server::about())["start"].clone();
    assert!(start.as_u64().is_some_and(|ms| ms > 0), "{start}");
    assert_eq!(json(studio_server::about())["start"], start);
    write(
        env!("CARGO_MANIFEST_DIR"),
        "server-replies",
        &[
            "About",
            "HistoryEntry",
            "HistoryPage",
            "HistoricalMap",
            "CommitFiles",
            "PrDiffArgs",
            "Proof",
            "BriefView",
            "PrPanel",
            "PastOffer",
            "AskAnswer",
            "PastGh",
            "PrToTry",
            "PastStart",
            "WaitingBriefs",
            "RatifyRow",
            "MapReview",
            "SiteSnippet",
            "PlanFiles",
            "SendGuard",
            "Round",
            "StopKind",
            "BriefOpened",
            "CatchUpOpened",
            "OpenIssue",
            "IssueTitle",
            "PreFlight",
            "Explored",
            "SavedProject",
            "SavedDiffs",
            "BackLawStarted",
            "LawPatchOpened",
            "NewLaw",
            "MapScan",
            "ScanEdit",
            "MapDraft",
            "LawDraft",
            "MapAccepted",
            "MapPrOpened",
            "SessionCall",
            "RuledOutNote",
        ],
        &samples,
    );
}

fn law_draft() -> studio_server::law_draft::View {
    use studio_server::{
        law_answer::DraftLaw,
        law_draft::{Fill, Law, State, View},
    };
    View {
        laws: vec![Law {
            id: "app-writes-once".into(),
            law: DraftLaw {
                target: "part:app".into(),
                sentence: "Writes once.".into(),
                files: vec!["app.rs".into()],
            },
            flag: Some("overreach".into()),
            why: Some("It can retry.".into()),
            drafted: None,
        }],
        fills: [
            State::Running,
            State::Ready,
            State::Failed {
                why: "Writer cancelled".into(),
            },
            State::Opened {
                number: 1,
                url: "https://example.org/pull/1".into(),
            },
        ]
        .into_iter()
        .enumerate()
        .map(|(i, state)| Fill {
            id: i.to_string(),
            part: "app".into(),
            state,
        })
        .collect(),
        dropped: 2,
        gone: 1,
        all_failed: false,
        muted: Some("Claude Code was not found.".into()),
        muted_parts: BTreeMap::from([("new".into(), "Open the pending edits’ PR first.".into())]),
        opens_pr: true,
        estimate: figure("$0.25", false),
    }
}

fn map_scan(run_unavailable: Option<&'static str>) -> studio_server::map_scan::MapScan {
    studio_server::map_scan::MapScan {
        ms_per_part: Some(60000),
        choices: studio_server::map_scan::Choices {
            placed: BTreeMap::from([("src/".into(), "app".into())]),
            own: vec![studio_server::map_scan::Edit::Split { part: "app".into() }],
        },
        fallback: false,
        map: r#"{"version":2,"parts":[],"links":[]}"#.into(),
        files: BTreeMap::from([("app".into(), 2)]),
        read_languages: vec!["TypeScript".into()],
        unread_languages: vec!["Ruby".into()],
        unrecognised: vec![system_map::Unrecognised {
            folder: "lib/".into(),
            extension: "xyz".into(),
            count: 42,
        }],
        run_unavailable,
        ignore_candidates: vec![system_map::IgnoreCandidate {
            path: "vendor/".into(),
            ticked: true,
        }],
        loose_files: vec!["src/index.ts".into()],
        loose_tests: vec!["tests/app.test.ts".into()],
        placements: vec![
            system_map::FolderPlacement {
                folder: "src/".into(),
                files: vec!["src/index.ts".into()],
                place: system_map::Place::New,
                reason: "Code beside src's parts, so its own part".into(),
                holds_parts: true,
                copy: false,
            },
            system_map::FolderPlacement {
                folder: "deps/".into(),
                files: vec![],
                place: system_map::Place::Keep,
                reason: "May be a copy: leave it out if it is".into(),
                holds_parts: true,
                copy: true,
            },
        ],
        splits: BTreeMap::from([("app".into(), vec!["src/app/core/".into()])]),
        dissolved: vec![studio_server::map_scan::Dissolved {
            name: "Web".into(),
            left: 1,
        }],
        estimate: Some(figure("$0.07–$0.10 API price", false)),
    }
}

/// Ruled-out notes, as `ruled_out` sends them (spec #1134): each kind of Daniel's side, an Agent said note, and every optional field
/// filled once and left empty once.
fn ruled_out() -> Vec<studio_understanding::RuledOutNote> {
    use studio_understanding::{RuledOutNote, Tag, You};
    let note = |tag, you| RuledOutNote {
        id: "1761743990000#1".into(),
        session: "c41d8e27".into(),
        turn: "1761743990000".into(),
        at: 1_761_743_990_000,
        tag,
        text: "Ruled out a hook sequence number: separate processes share no counter.".into(),
        quote: "separate processes share no counter".into(),
        source: "Q16".into(),
        you,
        agent_quote: Some("separate processes share no counter".into()),
        parts: vec!["core".into(), "server".into()],
        was: Some("Ruled out a sequence number: too slow.".into()),
        dismissed_at: Some(1_761_744_000_000),
    };
    let raw = || Some("Q16: b".into());
    vec![
        note(
            Tag::You,
            Some(You::Said {
                said: "No counter.".into(),
            }),
        ),
        note(
            Tag::You,
            Some(You::Picked {
                picked: "b".into(),
                round: "Q16".into(),
                raw: raw(),
            }),
        ),
        note(
            Tag::You,
            Some(You::Agreed {
                agreed: "Q10".into(),
                raw: raw(),
            }),
        ),
        note(
            Tag::You,
            Some(You::SentBack {
                sent_back: "No counter, please.".into(),
            }),
        ),
        RuledOutNote {
            source: "agent".into(),
            parts: vec!["core".into()],
            agent_quote: None,
            was: None,
            dismissed_at: None,
            ..note(Tag::Agent, None)
        },
        // A pick and an agreement with no raw reply.
        note(
            Tag::You,
            Some(You::Picked {
                picked: "b".into(),
                round: "Q16".into(),
                raw: None,
            }),
        ),
        note(
            Tag::You,
            Some(You::Agreed {
                agreed: "Q10".into(),
                raw: None,
            }),
        ),
    ]
}

/// A session's calls (spec #1085): one with every field filled, then one of each other kind with every optional field
/// left empty, so each of `ToolKind`'s shapes is checked.
fn session_calls() -> Vec<studio_server::SessionCall> {
    use studio_core::ToolKind;
    let filled = studio_server::SessionCall {
        call: "toolu_01".into(),
        tool: "Bash".into(),
        kind: ToolKind::Command,
        file: Some("/w/app/core/src/lib.rs".into()),
        command: Some("npm run check".into()),
        turn: Some(4),
        agent: Some("a1".into()),
        at: 1_793_265_004_210,
        duration_ms: Some(52),
        failed: true,
    };
    let kinds = [
        ToolKind::Other,
        ToolKind::Edit,
        ToolKind::Spawn,
        ToolKind::Skill(Some("tdd".into())),
        ToolKind::Skill(None),
        ToolKind::Question,
        ToolKind::Plan,
        ToolKind::External,
    ];
    let empty = kinds.into_iter().map(|kind| studio_server::SessionCall {
        call: "toolu_02".into(),
        tool: "Read".into(),
        kind,
        file: None,
        command: None,
        turn: None,
        agent: None,
        at: 1_793_265_004_262,
        duration_ms: None,
        failed: false,
    });
    std::iter::once(filled).chain(empty).collect()
}

/// A round's question with every field filled, the writer's words included (spec #998).
fn round_question() -> studio_understanding::RoundQuestion {
    use studio_understanding::{RoundOption, RoundQuestion};
    RoundQuestion {
        label: Some("Q6".into()),
        question: "Where do rounds live?".into(),
        context: "Rounds are kept per session.".into(),
        title: "Where rounds live".into(),
        kind: "technical".into(),
        dilemma: "Rounds must survive a restart without a second file.".into(),
        example: "plotkeeper restarts while Q6 waits.".into(),
        why: "One file already survives restarts.".into(),
        added: true,
        recommendation: Some("In the store, per session.".into()),
        recommended: Some(0),
        options: vec![RoundOption {
            name: "The store".into(),
            hint: "kept per session".into(),
            quote: "(a) in the store, per session".into(),
            outcome: "Q6 is still there after the restart.".into(),
        }],
        terminal: false,
        dropped: 0,
    }
}

/// Rounds, as `rounds` sends them (spec #967): one of each status, each kind of pick and answer source, every optional
/// field filled once and left empty once.
fn rounds() -> Vec<studio_understanding::Round> {
    use studio_understanding::{
        AnswerSource, FormAnswers, Pick, Round, RoundAnswer, RoundQuestion, RoundStatus,
    };
    let question = round_question();
    // Every optional field empty, the writer's words included.
    let bare = RoundQuestion {
        question: question.question.clone(),
        terminal: true,
        dropped: 1,
        ..RoundQuestion::default()
    };
    let picks = vec![
        Pick::Option { option: 0 },
        Pick::Own {
            text: "Mine, \"as is\".\nNo more.".into(),
        },
        Pick::Recommended,
        Pick::Skipped,
    ];
    let round = |status, answer, copied: Option<FormAnswers>| Round {
        session_id: "s1".into(),
        turn: "s1@1793261200000".into(),
        status,
        questions: vec![question.clone(), bare.clone()],
        accept_all: true,
        answer,
        copied: copied.as_ref().map(|_| "Q6: The store".into()),
        copied_form: copied,
        added_at: 1_793_261_200_100,
        joined: false,
    };
    let answer = |source, picks, raw: Option<&str>, note: Option<&str>| RoundAnswer {
        source,
        picks,
        raw: raw.map(Into::into),
        note: note.map(Into::into),
    };
    vec![
        round(RoundStatus::Extracting, None, None),
        round(
            RoundStatus::Failed {
                reason: "the round reply holds no JSON object".into(),
            },
            None,
            None,
        ),
        round(
            RoundStatus::Open,
            None,
            Some(FormAnswers {
                picks: picks.clone(),
                note: Some("Go.".into()),
            }),
        ),
        round(
            RoundStatus::Answered,
            Some(answer(AnswerSource::Form, picks.clone(), None, Some("Go."))),
            Some(FormAnswers {
                picks: picks.clone(),
                note: None,
            }),
        ),
        round(
            RoundStatus::Answered,
            Some(answer(AnswerSource::TerminalRules, picks, None, None)),
            None,
        ),
        round(
            RoundStatus::Closed,
            Some(answer(
                AnswerSource::TerminalRaw,
                Vec::new(),
                Some("Later."),
                None,
            )),
            None,
        ),
        Round {
            joined: true,
            ..round(RoundStatus::Closed, None, None)
        },
    ]
}

/// A Map draft with a group of each state, one failed with why and set aside, the zone group waiting, a flagged verdict with no
/// summary, a part the redraft round rewrote, a settled flag and an item left out.
fn map_draft() -> studio_server::map_draft::MapDraftView {
    use studio_server::map_draft::{GroupState, GroupView, MapDraftView, NotWritten, Rewritten};
    let group = |part: &str, state, why: Option<&str>, redraft| GroupView {
        run: (state == GroupState::Writing).then(|| "19a2f-4d2-0".into()),
        parts: vec![part.into()],
        zones: Vec::new(),
        state,
        why: why.map(Into::into),
        redraft,
        undone: redraft && state == GroupState::ReviewerFailed,
        estimate: matches!(state, GroupState::WriterFailed | GroupState::ReviewerFailed)
            .then(|| figure("$0.03–$0.05 API price", false)),
        // Update map's still-true check is a group being checked with no writer.
        check: part == "b",
    };
    MapDraftView {
        layout: Some(studio_server::map_draft::DraftLayout {
            positions: BTreeMap::from([("y".into(), [-205.0, 44.0])]),
            inside: BTreeMap::from([("y".into(), BTreeMap::from([("b".into(), [160.0, 100.0])]))]),
        }),
        save: None,
        ms_per_part: None,
        drift_flags: Vec::new(),
        map: r#"{"version":2,"parts":[],"links":[]}"#.into(),
        groups: vec![
            group("a", GroupState::Writing, None, false),
            group("b", GroupState::Checking, None, false),
            group("c", GroupState::Done, None, false),
            group(
                "d",
                GroupState::WriterFailed,
                Some("The writer's answer held no JSON"),
                false,
            ),
            group(
                "c",
                GroupState::ReviewerFailed,
                Some("The reviewer stopped at its time limit"),
                true,
            ),
            GroupView {
                run: None,
                parts: Vec::new(),
                zones: vec!["web".into()],
                state: GroupState::Waiting,
                why: None,
                redraft: false,
                undone: false,
                estimate: None,
                check: false,
            },
        ],
        verdicts: BTreeMap::from([(
            "c".into(),
            studio_server::map_review::Judged {
                id: "part:c/purpose".into(),
                verdict: "contradicted".into(),
                why: "It writes to stdout.".into(),
                summary: None,
                cites: vec!["c/log.ts:37".into()],
                flagged: true,
            },
        )]),
        rewritten: BTreeMap::from([(
            "a".into(),
            Rewritten {
                before: "Logs every request.".into(),
                why: "Only some requests are logged.".into(),
                summary: Some("Only some requests are logged.".into()),
            },
        )]),
        settled: vec!["c".into()],
        not_written: vec![NotWritten {
            what: "c: rotates its logs".into(),
            why: "No code shows it.".into(),
        }],
        loose: vec!["README.md".into()],
        ready: false,
        path: "/w/app/system-map.json".into(),
        cost: None,
        update: false,
        proposals: Vec::new(),
    }
}

/// An Update map run (#1105) with a drifted part's rewrite and a new part's first text, each to keep or undo.
fn map_update() -> studio_server::map_draft::MapDraftView {
    use studio_server::map_draft::{PartText, Rewrite};
    let text = |name: &str, purpose: &str, cites: Vec<String>| PartText {
        name: Some(name.into()),
        caption: Some(format!("Does {name}")),
        purpose: Some(purpose.into()),
        cites,
    };
    studio_server::map_draft::MapDraftView {
        update: true,
        layout: None,
        drift_flags: drift_flags(),
        loose: Vec::new(),
        rewritten: BTreeMap::new(),
        settled: Vec::new(),
        proposals: vec![
            Rewrite {
                part: "b".into(),
                new: false,
                text: text("B", "Serves b, again.", vec!["b/y.ts:1-4".into()]),
                before: text("B", "Serves b.", Vec::new()),
                why: Some("b no longer logs.".into()),
                summary: Some("b no longer logs".into()),
            },
            Rewrite {
                part: "d".into(),
                new: true,
                text: PartText {
                    name: Some("D".into()),
                    caption: None,
                    purpose: Some("Serves d.".into()),
                    cites: Vec::new(),
                },
                before: text("D", "Not yet described.", Vec::new()),
                why: None,
                summary: None,
            },
        ],
        ..map_draft()
    }
}

/// `name` as the page writes it: `agent_id` is `agentId`. `api::call` turns it back.
fn camel(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in name.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Each command `api::call` answers and the argument names its arm reads, from the source: an arm is a line opening with the command's
/// name at the arms' indent, and an argument is each `(a, "<name>")` in it. A command whose arguments are one wire type (`whole(a)`) has that type's field
/// names, from a value with every field filled.
fn command_arguments() -> Vec<(String, Vec<String>)> {
    let api = include_str!("../src/api.rs");
    let body = &api[api
        .find("match name {")
        .expect("api::call matches on the name")..];
    let whole: Vec<String> = match json(studio_server::map::PrDiffArgs {
        landed: Some(String::new()),
        project: String::new(),
        number: 0,
        head: String::new(),
        title: String::new(),
        parts: Some(Vec::new()),
        paths: Some(Vec::new()),
        base: Some(String::new()),
    }) {
        serde_json::Value::Object(fields) => fields.keys().cloned().collect(),
        _ => unreachable!("a struct serializes as an object"),
    };
    let mut commands: Vec<(String, Vec<String>)> = Vec::new();
    // The arms sit at one indent; a `match` inside an arm, such as `log`'s on the level, is deeper.
    let mut indent = None;
    for line in body.lines() {
        let trimmed = line.trim_start();
        let depth = line.len() - trimmed.len();
        if let Some(rest) = trimmed.strip_prefix('"')
            && let Some((name, after)) = rest.split_once('"')
            && after.trim_start().starts_with("=>")
            && *indent.get_or_insert(depth) == depth
        {
            commands.push((name.to_string(), Vec::new()));
        }
        let Some((command, names)) = commands.last_mut() else {
            continue;
        };
        if line.contains("whole(a)") {
            assert_eq!(
                command, "pr_diff",
                "a new command reads its arguments whole: give its type here"
            );
            names.extend(whole.iter().map(|name| camel(name)));
        }
        let mut rest = line;
        while let Some(at) = rest.find("(a, \"") {
            rest = &rest[at + 5..];
            let end = rest
                .find('"')
                .expect("an argument's name is a string literal");
            names.push(camel(&rest[..end]));
            rest = &rest[end..];
        }
    }
    for (_, names) in &mut commands {
        names.sort();
        names.dedup();
    }
    commands
}

// @law: wire-types-agree
/// The page's `Commands` (`ui/types.ts`) against the server's handlers (#554): `scripts/wire/server-args.ts` lists each command's
/// argument names as `api::call` reads them, and `tsc -p scripts/wire` fails when the page has a command the server lacks, lacks one it
/// has, or names a command's arguments otherwise. `register_folder` is a second plotkeeper's, never the page's, and `ruled_out_plan`
/// and `ruled_out_run` are `plotkeeper ruled-out`'s.
#[test]
fn the_command_arguments_are_written_for_tsc() {
    use std::fmt::Write;
    let commands = command_arguments();
    assert!(
        commands
            .iter()
            .any(|(c, names)| c == "subagent_log" && names == &["agentId", "offset", "session"]),
        "the reading found the arms: {commands:?}"
    );
    let mut ts = String::from(
        "// Written by `server/tests/wire.rs` (#554) from `server/src/api.rs`; `tsc -p scripts/wire` checks it.\n\
         import type { Args, Command } from \"../../ui/types.ts\";\n\n\
         // Each command the server answers, with the names of the arguments its handler reads.\ntype Server = {\n",
    );
    for (command, names) in &commands {
        let names = if names.is_empty() {
            "never".to_string()
        } else {
            names
                .iter()
                .map(|n| format!("\"{n}\""))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        writeln!(ts, "  {command}: {names};").expect("a String takes a write");
    }
    ts.push_str(
        "};\n\n\
         // The commands posted outside `invoke`: the transport's own, a second plotkeeper's `register_folder` (#756), and\n\
         // `plotkeeper ruled-out`'s plan and run (spec #1134).\n\
         type Own = \"log\" | \"page_focus\" | \"register_folder\" | \"ruled_out_plan\" | \"ruled_out_run\";\n\
         type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;\n\
         // A command with no arguments takes `Record<string, never>`, whose keys are any string.\n\
         type Names<T> = string extends keyof T ? never : keyof T;\n\
         export const commands: Same<Command, Exclude<keyof Server, Own>> = true;\n\
         export const names: { [C in Command]: C extends keyof Server ? Same<Names<Args<C>>, Server[C]> : false } = {\n",
    );
    for (command, _) in &commands {
        let own = [
            "log",
            "page_focus",
            "register_folder",
            "ruled_out_plan",
            "ruled_out_run",
        ];
        if !own.contains(&command.as_str()) {
            writeln!(ts, "  {command}: true,").expect("a String takes a write");
        }
    }
    ts.push_str("};\n");
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/wire/server-args.ts");
    std::fs::write(&path, ts).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}
