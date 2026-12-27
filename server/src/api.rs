//! The page's commands over HTTP: `POST /api/<command>` with a JSON body of the command's arguments, in the camel case the page
//! writes them, answered with the command's reply as JSON. Each arm only forwards to the function of the command's name in this
//! crate, as the Tauri shell's handlers did (danielrispler/plotkeeper#325). A command the page no longer has, such as a terminal's,
//! is not here and answers as unknown.

use crate::{App, answer as server_answer, personal_map::Which, stop_rules};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::sync::Arc;
use studio_understanding::{FormAnswers, WriterKind};

/// Why a command did not answer.
#[derive(Debug)]
pub enum Failure {
    /// No such command.
    Unknown,
    /// An argument that is missing or of the wrong type.
    Bad(String),
    /// The command ran and refused, with its reason.
    Failed(String),
}

type Args = Map<String, Value>;

/// What the page reports about itself, which the state reads through the sink.
pub trait Page {
    /// The page says whether its tab is visible and focused.
    fn focus(&self, focused: bool);
}

/// `camelCase` as `snake_case`: the name a Rust argument has.
fn snake(key: &str) -> String {
    let mut out = String::new();
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn arg<T: DeserializeOwned>(args: &Args, key: &str) -> Result<T, Failure> {
    let value = args.get(key).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value).map_err(|e| Failure::Bad(format!("{key}: {e}")))
}

/// The writer a press named when it said who gets the text. A page from before there was a choice always meant Claude Code.
fn named_writer(named: Option<WriterKind>) -> WriterKind {
    named.unwrap_or_default()
}

/// All of a command's arguments as one value, for a command whose arguments are a wire type.
fn whole<T: DeserializeOwned>(args: &Args) -> Result<T, Failure> {
    serde_json::from_value(Value::Object(args.clone())).map_err(|e| Failure::Bad(e.to_string()))
}

/// The `project` of a command about the map on screen, refused when it shows another one by now than `which`, the one the page shows.
fn shown(project: String, which: Option<Which>) -> Result<String, Failure> {
    if let Some(which) = which {
        crate::personal_map::still_shows(&project, which).map_err(Failure::Failed)?;
    }
    Ok(project)
}

fn out<T: Serialize>(reply: T) -> Result<Value, Failure> {
    Ok(serde_json::to_value(reply).expect("a reply serializes"))
}

/// A command with no reply: it runs, and the page gets `null`.
macro_rules! done {
    ($run:expr) => {{
        $run;
        Ok(Value::Null)
    }};
}

fn res<T: Serialize>(reply: Result<T, String>) -> Result<Value, Failure> {
    out(reply.map_err(Failure::Failed)?)
}

/// Runs command `name` over `args`; `page` takes what the page reports about itself.
#[allow(
    clippy::too_many_lines,
    reason = "one arm per page command: the dispatch reads as one table"
)]
pub fn call(app: &Arc<App>, page: &dyn Page, name: &str, args: Value) -> Result<Value, Failure> {
    let args: Args = match args {
        Value::Object(map) => map.into_iter().map(|(k, v)| (snake(&k), v)).collect(),
        Value::Null => Args::new(),
        _ => return Err(Failure::Bad("the arguments are not an object".into())),
    };
    let a = &args;
    let arc = app;
    let app = &**app;
    match name {
        "sessions" => Ok(crate::sessions(app)),
        "history" => out(crate::session_history(
            app,
            &arg::<String>(a, "query")?,
            arg(a, "view")?,
            arg::<Option<_>>(a, "before")?.as_ref(),
        )),
        "history_row" => out(crate::history_row(app, &arg::<String>(a, "id")?)),
        "select" => res(crate::select(arc, arg(a, "id")?)),
        "open" => out(crate::open(app, arg(a, "agent_id")?)),
        "selected" => out(crate::selected(app)),
        "subagent_log" => out(crate::subagent_log(
            app,
            arg(a, "session")?,
            arg(a, "agent_id")?,
            arg(a, "offset")?,
        )),
        "cards" => out(crate::cards(app)),
        "writer_notice" => out(app.writer_notice().clone()),
        "store_notice" => out(app.store_notice()),
        "wired" => out(crate::wired(app)),
        "about" => out(crate::about()),
        "ask" => res(crate::ask(
            app,
            arg(a, "session")?,
            arg(a, "item")?,
            arg(a, "question")?,
        )),
        "ask_anchor" => res(crate::ask_anchor(
            app,
            arg(a, "session")?,
            arg(a, "anchor")?,
            arg(a, "what")?,
            arg(a, "question")?,
        )),
        "ask_why_not" => res(crate::ask_why_not(
            app,
            arg(a, "session")?,
            arg(a, "turn")?,
            arg(a, "name")?,
        )),
        "rename" => res(crate::rename(arg(a, "id")?, arg(a, "name")?)),
        "delete_session" => res(crate::delete_session(app, arg(a, "id")?)),
        "unhide_session" => res(crate::unhide_session(app, arg(a, "id")?)),
        "erase_session" => res(crate::erase_session(app, &arg::<String>(a, "id")?)),
        "unfinished_deletions" => out(crate::unfinished_deletions(app)),
        "retry_deletion" => res(crate::retry_deletion(
            app,
            &arg::<String>(a, "id")?,
            arg(a, "at")?,
        )),
        "forget_deletion" => res(crate::forget_deletion(
            app,
            &arg::<String>(a, "id")?,
            arg(a, "at")?,
        )),
        "erase_facts" => res(crate::erase_facts(app, &arg::<String>(a, "id")?)),
        "clear_session" => res(crate::clear_session(
            arg(a, "id")?,
            arg(a, "last_event_at")?,
        )),
        "see_session" => done!(crate::see_session(app, arg(a, "id")?)),
        "mark_unseen" => done!(crate::mark_unseen(app, arg(a, "id")?)),
        "summary_settings" => done!(crate::summary_settings(
            app,
            arg(a, "model")?,
            arg(a, "effort")?,
            arg(a, "writer")?,
            arg(a, "on_open")?,
        )),
        "writers" => out(crate::writers(app)),
        "set_api_key" => res(crate::set_api_key(
            app,
            arg(a, "writer")?,
            arg(a, "key")?,
            arg(a, "base_url")?,
            arg(a, "expected")?,
        )),
        "remove_api_key" => res(crate::remove_api_key(
            app,
            arg(a, "writer")?,
            arg(a, "expected")?,
        )),
        "test_writer" => out(crate::test_writer(
            app,
            arg(a, "writer")?,
            arg(a, "model")?,
            arg(a, "effort")?,
            arg(a, "expected")?,
        )),
        "check_lists" => done!(crate::check_lists(app, arg(a, "lists")?)),
        "check_output" => res(crate::check_output(
            app,
            arg(a, "session")?,
            arg(a, "agent")?,
            arg(a, "call")?,
        )),
        "ask_facts" => res(crate::ask_facts(app, arg(a, "session")?, arg(a, "anchor")?)),
        "turn_file_hunk" => out(crate::turn_file_hunk(
            app,
            arg(a, "session")?,
            arg(a, "turn")?,
            arg(a, "root")?,
            arg(a, "path")?,
            arg(a, "from")?,
            arg(a, "all")?,
        )),
        "turn_summary" => res(crate::turn_summary(app, arg(a, "id")?)),
        "part_lines" => out(crate::part_lines::part_lines(app, &arg::<String>(a, "id")?)),
        "ruled_out" => out(crate::ruled_out::ruled_out(
            app,
            &arg::<String>(a, "project")?,
            &arg::<String>(a, "part")?,
        )),
        "ruled_out_dismiss" => res(crate::ruled_out::ruled_out_dismiss(
            app,
            &arg::<String>(a, "id")?,
            true,
        )),
        "ruled_out_restore" => res(crate::ruled_out::ruled_out_dismiss(
            app,
            &arg::<String>(a, "id")?,
            false,
        )),
        "ruled_out_plan" => res(crate::ruled_out::ruled_out_plan(
            app,
            &arg::<String>(a, "session")?,
            arg(a, "redo")?,
        )),
        "ruled_out_run" => res(crate::ruled_out::ruled_out_run(
            app,
            &arg::<String>(a, "session")?,
            arg(a, "redo")?,
        )),
        "turn_reply" => out(crate::turn_reply(app, arg(a, "id")?, arg(a, "index")?)),
        "session_calls" => out(crate::session_calls(app, arg(a, "id")?)),
        "agent_summary" => out(crate::agent_summary(app, arg(a, "agent_id")?)),
        "map_state" => res(crate::map_state(arc, arg(a, "project")?, arg(a, "fetch")?)),
        "map_week" => res(app.week.map_week(arg(a, "project")?, arg(a, "map")?)),
        "map_scan" => res(crate::map_scan::map_scan(
            &app.runner,
            &app.drafts,
            arg(a, "project")?,
        )),
        "map_scan_save" => res(crate::map_scan::map_scan_save(
            arg(a, "project")?,
            arg(a, "choices")?,
        )),
        "map_scan_edit" => res(crate::map_scan::map_scan_edit(
            &app.runner,
            &app.drafts,
            arg(a, "project")?,
            arg(a, "map")?,
            arg(a, "edit")?,
        )),
        "map_keep_text" => res(crate::map_drift::keep_text(
            &shown(arg(a, "project")?, arg(a, "which")?)?,
            &arg::<String>(a, "part")?,
        )),
        "map_edit" => res(crate::map_edits::map_edit(
            shown(arg(a, "project")?, arg(a, "which")?)?,
            arg(a, "edit")?,
        )),
        "map_edits_undo" => res(crate::map_edits::map_edits_undo(shown(
            arg(a, "project")?,
            arg(a, "which")?,
        )?)),
        "map_edits_discard" => res(crate::map_edits::map_edits_discard(shown(
            arg(a, "project")?,
            arg(a, "which")?,
        )?)),
        "map_edits_write" => res(crate::map_edits::map_edits_write(shown(
            arg(a, "project")?,
            arg(a, "which")?,
        )?)),
        "map_edits_pr" => res(crate::map_edits::map_edits_pr(
            &app.drafts,
            shown(arg(a, "project")?, arg(a, "which")?)?,
        )),
        "law_draft" => {
            let mut view = app
                .law_drafts
                .view(&arg::<String>(a, "project")?)
                .map_err(Failure::Failed)?;
            if view.muted.is_none() && !crate::map_scan::claude_found() {
                view.muted = Some("Claude Code was not found.".into());
            }
            out(view)
        }
        "law_draft_start" => res(app.law_drafts.start(
            &shown(arg(a, "project")?, arg(a, "which")?)?,
            &arg::<String>(a, "part")?,
        )),
        "law_draft_keep" => res(app.law_drafts.keep(
            &arg::<String>(a, "project")?,
            Some(&arg::<String>(a, "law")?),
        )),
        "law_draft_keep_all" => res(app
            .law_drafts
            .keep(&shown(arg(a, "project")?, arg(a, "which")?)?, None)),
        "law_draft_edit" => res(app.law_drafts.edit(
            &arg::<String>(a, "project")?,
            &arg::<String>(a, "law")?,
            &arg::<String>(a, "sentence")?,
        )),
        "law_draft_drop" => res(app
            .law_drafts
            .drop_law(&arg::<String>(a, "project")?, &arg::<String>(a, "law")?)),
        "map_draft" => out(app.drafts.view(&arg::<String>(a, "project")?)),
        "map_draft_start" => res(app.drafts.start(
            &arg::<String>(a, "project")?,
            arg(a, "skeleton")?,
            arg(a, "layout")?,
        )),
        "map_draft_retry" => res(app
            .drafts
            .retry(&arg::<String>(a, "project")?, arg(a, "group")?)),
        "map_draft_undo" => res(app
            .drafts
            .undo(&arg::<String>(a, "project")?, &arg::<String>(a, "part")?)),
        "map_draft_keep" => res(app
            .drafts
            .keep(&arg::<String>(a, "project")?, &arg::<String>(a, "part")?)),
        "map_draft_edit" => res(app.drafts.edit(
            &arg::<String>(a, "project")?,
            &arg::<String>(a, "part")?,
            crate::map_draft::Edit {
                name: arg(a, "name")?,
                caption: arg(a, "caption")?,
                purpose: arg(a, "purpose")?,
                tier: arg(a, "tier")?,
            },
        )),
        "map_draft_stop" => res(app.drafts.stop(&arg::<String>(a, "project")?)),
        "map_draft_discard" => res(app.drafts.discard(&arg::<String>(a, "project")?)),
        "map_draft_retry_save" => res(app.drafts.retry_save(&arg::<String>(a, "project")?)),
        "map_update_scope" => res(app
            .drafts
            .update_scope(&arg::<String>(a, "project")?, crate::map_scan::claude_found)),
        "map_update_start" => res(app
            .drafts
            .update_start(&shown(arg(a, "project")?, arg(a, "which")?)?)),
        "map_update_keep" => res(app
            .drafts
            .update_keep(&arg::<String>(a, "project")?, &arg::<String>(a, "part")?)),
        "map_update_undo" => res(app
            .drafts
            .update_undo(&arg::<String>(a, "project")?, &arg::<String>(a, "part")?)),
        "map_start_over" => res(app
            .drafts
            .start_over(&arg::<String>(a, "project")?, &arg::<String>(a, "source")?)),
        "map_restore" => res(app.drafts.restore_map(&arg::<String>(a, "project")?)),
        "map_show" => res(app
            .drafts
            .show(&arg::<String>(a, "project")?, arg(a, "which")?)),
        "map_moved_seen" => res(crate::personal_map::map_moved_seen(arg(a, "project")?)),
        "map_share" => res(app.drafts.share(
            &arg::<String>(a, "project")?,
            crate::map_setup::Ticked {
                agent: arg(a, "agent")?,
                ci: arg(a, "ci")?,
            },
        )),
        "map_share_pr" => res(app.drafts.share_pr(
            &arg::<String>(a, "project")?,
            crate::map_setup::Ticked {
                agent: arg(a, "agent")?,
                ci: arg(a, "ci")?,
            },
        )),
        "map_unshare" => res(app.drafts.unshare(&arg::<String>(a, "project")?)),
        "map_root_answer" => res(app
            .drafts
            .root_answer(&arg::<String>(a, "project")?, arg(a, "answer")?)),
        "map_import_start" => res(app
            .drafts
            .import_start(&arg::<String>(a, "project")?, arg(a, "update")?)),
        "map_setup_agents" => res(app.drafts.setup_agents(
            &arg::<String>(a, "project")?,
            crate::map_setup::Ticked {
                agent: arg(a, "agent")?,
                ci: arg(a, "ci")?,
            },
        )),
        "map_setup" => res(app.drafts.setup(&arg::<String>(a, "project")?)),
        "map_git" => res(crate::map_setup::git_state(&arg::<String>(a, "project")?)),
        "map_git_commit" => res(crate::map_setup::commit(&arg::<String>(a, "project")?)),
        "map_pending_write" => res(app.drafts.pending_write(
            &arg::<String>(a, "project")?,
            arg::<Option<String>>(a, "replace")?.as_deref(),
        )),
        "map_pending_pr" => res(app.drafts.pending_pr(&arg::<String>(a, "project")?)),
        "map_pending_discard" => res(app.drafts.pending_discard(&arg::<String>(a, "project")?)),
        "map_know" => res(crate::map::map_know(
            shown(arg(a, "project")?, arg(a, "which")?)?,
            arg(a, "part")?,
            arg(a, "commits")?,
        )),
        "map_refresher" => res(crate::map::map_refresher(
            arg(a, "project")?,
            arg(a, "part")?,
        )),
        "map_history" => res(crate::map::map_history(
            arg(a, "project")?,
            arg(a, "part")?,
            arg(a, "cursor")?,
        )),
        "map_at" => res(crate::map::map_at(arg(a, "project")?, arg(a, "commit")?)),
        "map_commit" => res(crate::map::map_commit(
            arg(a, "project")?,
            arg(a, "commit")?,
        )),
        "pr_diff" => res(crate::map::pr_diff(whole(a)?)),
        "pr_brief" => res(crate::pr_briefs::pr_brief(
            arc,
            arg(a, "project")?,
            arg(a, "number")?,
            arg::<Option<bool>>(a, "full")?.unwrap_or(false),
            arg::<Option<bool>>(a, "press")?
                .unwrap_or(false)
                .then_some(named_writer(arg(a, "writer")?)),
        )),
        "pr_brief_stored" => res(crate::pr_briefs::pr_brief_stored(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "landed")?,
        )),
        "write_past_story" => res(crate::pr_briefs::write_past_story(
            arc,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "landed")?,
            named_writer(arg(a, "writer")?),
        )),
        "past_story_gh" => res(app.briefs.past_story_gh(arg(a, "project")?)),
        "pr_panel" => res(crate::pr_briefs::pr_panel(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "landed")?,
        )),
        "pr_to_try" => res(crate::pr_to_try::pr_to_try(app, arg(a, "project")?)),
        "brief_since_done" => res(crate::pr_briefs::brief_since_done(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "head")?,
        )),
        "brief_chapter_done" => res(crate::pr_briefs::brief_chapter_done(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "chapter")?,
            arg(a, "head")?,
            arg(a, "landed")?,
            arg(a, "written_at")?,
        )),
        "part_catch_up" => res(crate::part_catch_ups::part_catch_up(
            arc,
            shown(arg(a, "project")?, arg(a, "which")?)?,
            arg(a, "part")?,
            arg::<Option<bool>>(a, "older")?.unwrap_or(false),
            named_writer(arg(a, "writer")?),
        )),
        "part_catch_up_done" => res(crate::part_catch_ups::part_catch_up_done(
            app,
            arg(a, "project")?,
            arg(a, "which")?,
            arg(a, "part")?,
            arg(a, "fog")?,
        )),
        "pre_flight_issues" => res(crate::pre_flight::pre_flight_issues(arg(a, "project")?)),
        "pre_flight_predict" => res(crate::pre_flight::pre_flight_predict(
            arc,
            shown(arg(a, "project")?, arg(a, "which")?)?,
            arg(a, "issue")?,
            arg(a, "text")?,
            named_writer(arg(a, "writer")?),
        )),
        "pre_flight_pick" => res(crate::pre_flight::pre_flight_pick(
            app,
            arg(a, "project")?,
            arg(a, "parts")?,
        )),
        "pre_flight_clear" => res(crate::pre_flight::pre_flight_clear(app, arg(a, "project")?)),
        "briefs_waiting" => out(crate::pr_briefs::briefs_waiting(app, arg(a, "project")?)),
        "pr_ratify" => res(crate::ratify::pr_ratify(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "landed")?,
        )),
        "pr_map_review" => res(crate::map_review::pr_map_review(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
        )),
        "map_review_start" => res(crate::map_review::map_review_start(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
        )),
        "pr_map_diff" => res(crate::ratify::pr_map_diff(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "landed")?,
        )),
        "ratify_set" => res(crate::ratify::ratify_set(
            arg(a, "project")?,
            arg(a, "pr")?,
            arg(a, "kind")?,
            arg(a, "id")?,
            arg(a, "state")?,
            arg(a, "text")?,
        )),
        "ratify_site" => res(crate::ratify::ratify_site(
            arg(a, "project")?,
            arg(a, "head")?,
            arg(a, "file")?,
            arg(a, "line")?,
        )),
        "failed_check_name" => out(crate::ci_laws::failed_check_name(
            arg(a, "tail")?,
            arg(a, "suite")?,
            arg(a, "worktree")?,
        )),
        "map_marks" => res(crate::map_marks(app, arg(a, "projects")?)),
        "map_proof" => out(crate::map::map_proof(arg(a, "project")?, arg(a, "law")?)),
        "map_save_layout" => res(crate::map::save_layout(
            &crate::map::state_file().map_err(Failure::Failed)?,
            &arg::<String>(a, "project")?,
            arg(a, "layout")?,
        )),
        "map_save_positions" => res(crate::map::map_save_positions(
            arg(a, "project")?,
            arg(a, "positions")?,
        )),
        "map_save_view" => res(crate::map::map_save_view(
            arg(a, "project")?,
            arg(a, "view")?,
        )),
        "map_set_open" => res(crate::map::map_set_open(
            arg(a, "project")?,
            arg(a, "zone")?,
            arg(a, "open")?,
        )),
        "map_save_inside" => res(crate::map::map_save_inside(
            arg(a, "project")?,
            arg(a, "inside")?,
        )),
        "map_set_tier" => res(crate::map::map_set_tier(
            arg(a, "project")?,
            arg(a, "part")?,
            arg(a, "tier")?,
        )),
        "map_place" => res(crate::map::map_place(
            arg(a, "project")?,
            arg(a, "groups")?,
            arg(a, "map")?,
        )),
        "plan_files" => res(crate::map::plan_files(
            app,
            &arg::<String>(a, "session")?,
            arg(a, "paths")?,
        )),
        "micro_world_explore" => res(crate::micro_worlds::micro_world_explore(
            app,
            shown(arg(a, "project")?, arg(a, "which")?)?,
            arg(a, "subject")?,
        )),
        "micro_world_page" => res(crate::micro_worlds::micro_world_page(
            app,
            arg(a, "project")?,
            arg(a, "key")?,
        )),
        "run_cancel" => res(app.runner.cancel(&arg::<String>(a, "id")?)),
        "runs_resume" => done!(app.runner.resume()),
        "back_a_law" => res(app.laws.start_for(
            &shown(arg(a, "project")?, arg(a, "which")?)?,
            &arg::<String>(a, "law")?,
            arg(a, "guards")?,
        )),
        "new_law" => res(app.laws.start_new(
            &arg::<String>(a, "project")?,
            &arg(a, "law")?,
            arg(a, "guards")?,
        )),
        "guard_draft" => res(crate::pr_briefs::guard_draft(
            app,
            arg(a, "project")?,
            arg(a, "number")?,
            arg(a, "landed")?,
            named_writer(arg(a, "writer")?),
        )),
        "law_patch_open" => res(app
            .laws
            .open_pr(&arg::<String>(a, "project")?, &arg::<String>(a, "id")?)),
        "law_patch_discard" => res(app
            .laws
            .discard(&arg::<String>(a, "project")?, &arg::<String>(a, "id")?)),
        "stop_log" => res(stop_rules::stop_log(
            arg(a, "kind")?,
            arg(a, "project")?,
            arg(a, "day")?,
            arg(a, "pr")?,
            arg(a, "ms")?,
        )),
        "story_bar" => res(crate::story_bar::story_bar(
            arg(a, "kind")?,
            arg(a, "project")?,
            arg(a, "day")?,
            arg(a, "about")?,
            crate::story_bar::Given {
                line: arg(a, "line")?,
                mark: arg(a, "mark")?,
            },
        )),
        "watch" => res(server_answer::watch(arg(a, "session")?, &app.watching)),
        "alive" => done!(server_answer::alive(&app.watching)),
        "answer" => res(server_answer::answer(
            &app.core(),
            server_answer::Reply {
                session: arg(a, "session")?,
                nonce: arg(a, "nonce")?,
                answers: arg(a, "answers")?,
                decision: arg(a, "decision")?,
                mode: arg(a, "mode")?,
                message: arg(a, "message")?,
            },
        )),
        "projects" => out(app.projects.list()),
        "register_folder" => res(crate::register_folder(app, &arg::<String>(a, "folder")?)),
        "remove_project" => res(app
            .projects
            .remove(&arg::<String>(a, "path")?, studio_understanding::millis())),
        "saved_diffs" => res(crate::saved_diffs::saved_diffs(
            app,
            &arg::<String>(a, "project")?,
        )),
        "delete_saved_diffs" => res(crate::saved_diffs::delete_saved_diffs(
            app,
            &arg::<String>(a, "project")?,
        )),
        "keep_saved_diffs" => res(crate::saved_diffs::keep_saved_diffs(
            app,
            &arg::<String>(a, "project")?,
        )),
        "settings_files" => out(crate::settings::settings_files()),
        "set_explanations" => res(crate::settings::save_explanations(
            arg(a, "expected")?,
            arg(a, "on")?,
        )),
        "jump" => res(crate::switchboard::jump(app, arg(a, "session")?)),
        "send_guard" => res(crate::switchboard::send_guard(app, arg(a, "session")?)),
        "send" => res(crate::switchboard::send(
            app,
            arg(a, "session")?,
            &arg::<String>(a, "text")?,
        )),
        "issue_title" => res(crate::pre_flight::issue_title(
            app,
            arg(a, "project")?,
            arg(a, "issue")?,
        )),
        "rounds" => out(crate::rounds(app, &arg::<String>(a, "session")?)),
        "round_reply" => res(crate::round_reply(
            app,
            &arg::<String>(a, "session")?,
            &arg::<String>(a, "turn")?,
            &FormAnswers {
                picks: arg(a, "picks")?,
                note: arg(a, "note")?,
            },
        )),
        "round_follow_up" => res(crate::round_follow_up(
            app,
            &arg::<String>(a, "session")?,
            &arg::<String>(a, "turn")?,
            arg(a, "question")?,
        )),
        "round_copied" => res(crate::round_copied(
            app,
            &arg::<String>(a, "session")?,
            &arg::<String>(a, "turn")?,
            &FormAnswers {
                picks: arg(a, "picks")?,
                note: arg(a, "note")?,
            },
        )),
        "round_send" => res(crate::round_send(
            app,
            arg(a, "session")?,
            &arg::<String>(a, "turn")?,
            &FormAnswers {
                picks: arg(a, "picks")?,
                note: arg(a, "note")?,
            },
        )),
        "open_in_editor" => res(crate::switchboard::open_in_editor(
            app,
            &arg::<String>(a, "project")?,
            arg(a, "root")?,
            arg(a, "head")?,
            &arg::<String>(a, "path")?,
            arg(a, "line")?,
        )),
        "brief_writers" => out(crate::pr_briefs::brief_writers(app)),
        "set_brief_writer" => res(crate::settings::save_brief_writer(
            arg(a, "expected")?,
            arg(a, "writer")?,
            &arg::<String>(a, "model")?,
        )),
        "set_pr_briefs_auto" => res(crate::pr_briefs::set_pr_briefs_auto(
            app,
            &arg::<String>(a, "project")?,
            arg(a, "expected")?,
            arg(a, "on")?,
            // A page from before a yes named anyone meant Claude Code, as a press of it does.
            &arg::<Option<Vec<WriterKind>>>(a, "named")?
                .unwrap_or_else(|| vec![named_writer(None)]),
        )),
        "set_open_files_in" => res(crate::settings::save_open_files_in(
            arg(a, "expected")?,
            arg(a, "value")?,
        )),
        "set_plan" => res(crate::settings::save_plan(
            arg(a, "expected")?,
            arg(a, "kind")?,
        )),
        "detect_plan" => out(app.plan.detect_again()),
        "refresh_landed_tasks" => done!(crate::refresh_landed_tasks(arc)),
        "page_focus" => {
            page.focus(arg(a, "focused")?);
            out(())
        }
        "log" => {
            let line: String = arg(a, "line")?;
            match arg::<String>(a, "level")?.as_str() {
                "error" => log::error!(target: crate::PAGE_TARGET, "page: {line}"),
                _ => log::warn!(target: crate::PAGE_TARGET, "page: {line}"),
            }
            out(())
        }
        _ => Err(Failure::Unknown),
    }
}
