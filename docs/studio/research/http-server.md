# The page's HTTP server: tiny_http's stranded connection

> **Answer (final, 2026-12-20):** plotkeeper replaced tiny_http with **axum 0.8 on hyper 1's HTTP/1 server and a tokio runtime kept inside `server/src/web.rs`** (option 4b), on branch `http-hyper-transport`. Daniel weighed long-term reliability, maintenance and dependency trust above the smallest diff for a local tool with access to users' source code, and chose a mature, widely maintained stack over the one-maintainer fork this note first recommended. The rest of the server stays synchronous: commands run through `spawn_blocking`. The burst test that fails 19 of 20 on tiny_http passes 20 of 20; the release binary grows 1.6 % and startup about 6 ms.
> **Options, as weighed:** **(1) upstream plus a vendored one-line patch:** fixes the race, keeps the two unfixed CVEs and a dead upstream. **(2) `tiny_http_dh` 0.12.4:** fixes both, five Cargo lines, but trusts one three-month-old maintainer at a security boundary. **(3) `Connection: close`:** not possible through tiny_http's `Response`. **(4a) plain hyper:** a draft came to 439 lines against axum's 425, so axum saved a little of plotkeeper's own code. **(4b) axum: chosen.** **(4c) synchronous servers:** none fits.
> **Evidence:** the first round below (crate sources, `gh api`, scratch `cargo tree`), and the migration's own measurements and tests in "Decision and results" (built and run on the branch, 2026-12-20). **Unverified:** Windows port reuse at runtime beyond what `windows.yml` runs; the 13 px overlay-journey movement seen once on `main` plus the migration (see Results).

Research for Daniel's question of 20 December 2026: which fix for the stranded `/session-panel.js` request (journey snap timing out about 1 run in 3) is best long term, proportionate to plotkeeper's needs: one local browser, HTTP/1.1 on 127.0.0.1, a token, a cookie and a Host check, one event stream, and a synchronous, thread-based codebase.

## How this was read

- **This repo** at `4beceb26b` (`issue-1360-one-canvas`). The Codex change was read with `git diff` in `.claude/worktrees/issue-1363-one-canvas` (HEAD `57d0d6d5e`, uncommitted). Nothing in either checkout was changed apart from adding this note.
- **Crate sources** in `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`: `tiny_http-0.12.0`, `tiny_http_dh-0.12.4` (`diff -ru` of `src/` and `Cargo.toml`), and `tiny_http_fork-0.12.18` briefly.
- **GitHub** through `gh api`, read on 2026-12-20: tiny-http/tiny-http (commits, releases, PRs, issues #287, #288, #289, #291, #292, #295), dheijl/tiny-http-dh (commits, contributors, README), ibraheemdev/astra, tomaka/rouille, the GitHub Advisory Database and rustsec/advisory-db.
- **crates.io API**, read on 2026-12-20, for versions, dates, downloads, `rust_version` and dependencies.
- **Dependency counts:** four scratch crates in the session scratchpad (`tiny_http`, `tiny_http_dh`, hyper with `server,http1` plus `hyper-util`, `http-body-util` and tokio `rt,net,macros`, and axum 0.8 with `default-features = false, features = ["http1","tokio"]` plus tokio), each `cargo tree -e normal --target aarch64-apple-darwin`, compared with this repo's `Cargo.lock` (139 packages). Its own `CARGO_HOME`, so the user's cargo cache was not written.

## How plotkeeper uses tiny_http

- One production user: `server/src/web.rs` (379 lines) imports `Header, Method, Request, Response, Server` (`web.rs:28`). It binds `Server::http(("127.0.0.1", port))` (`web.rs:115`), and runs its own thread per request (`web.rs:127-131`), so plotkeeper's handlers never block tiny_http's workers. **Verified.**
- Response headers are constants or the server's own token (`web.rs:226`, `:273-282`, `:335-338`); no header value comes from a request. The event stream writes its own head, `Connection: close` included, through `request.into_writer()` (`web.rs:354-355`). **Verified.**
- The Host, Origin and cookie checks are plotkeeper's own code (`web.rs:247-252`, `:288-292`), and `server/tests/web.rs` tests them with raw TCP requests (`request()` at `:95`; tests at `:143`, `:223`, `:254`, `:195`, `:494`). So they test the behaviour, not tiny_http's API, and would carry over to any server. **Verified.**
- Test fakes use tiny_http too: `test-support/src/mock_api.rs` (4 mentions), `understanding/tests/http_writer.rs` (7), `server/tests/api_key.rs` (3), `server/tests/e2e_session/mod.rs` (4). They are dev-only and need not move with the production server. **Verified** (grep).
- No tokio, hyper, mio, `http` or `bytes` in `Cargo.lock`. **Verified.**

## The race, in 0.12.0

- The accept loop hands each new connection to `TaskPool::spawn` (`tiny_http-0.12.0/src/lib.rs:323`). For plain HTTP the task loops `for rq in client` for the connection's whole life (`lib.rs:333-335`), so a keep-alive connection holds a worker until the browser closes it. There is no idle timeout on the server side (no `set_read_timeout` in `src/`; grep). **Verified.**
- `spawn` starts a thread only when `waiting_tasks == 0`; otherwise it queues the task and calls `notify_one` (`src/util/task_pool.rs:72-76`). A woken worker stays counted as waiting until it takes the lock again, so two connections that arrive together can both be queued for the same idle worker; the second waits until some other connection closes. **Verified** in code; the same analysis is upstream issue #295 (https://github.com/tiny-http/tiny-http/issues/295, 2026-12-14, read 2026-12-20) and PRs #291 and #292.
- Others hit it the same way: a CEF desktop app's fonts (#291), 64 keep-alive connections on Linux, failing 13 of 20 runs before the fix and 100 of 100 passing after (#292, closed as a duplicate of #291), and `wasm-bindgen-test-runner` (#295). User reports, **verified** as written, not reproduced.

## Does `Connection: close` work in 0.12.0?

- **Not through `Response`.** `Response::add_header`, which `with_header` uses, silently drops `Connection`, `Trailer`, `Transfer-Encoding` and `Upgrade` (`tiny_http-0.12.0/src/response.rs:257-264`). `raw_print` adds `Connection` only for an upgrade (`response.rs:364-374`). **Verified.**
- **The server ends a connection only on the request's say-so.** `ClientConnection::next` sets `no_more_requests` when the request's `Connection` contains `close` or `upgrade`, or for HTTP/1.0 without keep-alive (`src/client.rs:242-258`), and stops at the next call (`client.rs:182-184`). Nothing looks at the response's headers. A browser's `Connection: keep-alive` simply falls through to `_ => ()` (`client.rs:259`), so it does not override anything, as there is nothing on the response side to override. **Verified.**
- **By hand it would partly work.** A response written through `into_writer()` with `Connection: close` (as the event stream does) tells the browser to drop the connection (RFC 9112 §9.6, https://www.rfc-editor.org/rfc/rfc9112#section-9.6, read 2026-12-20); its close makes the worker's read fail and end the loop (`client.rs:223`). Doing that for every static file means writing HTTP by hand in `web.rs` and a new TCP connection per module. Workers would free faster, so stranded tasks would wait less, but a burst can still queue two connections for one worker. Judgement: a mitigation, not a fix. Upstream PR #282 also reports that dropping an `into_writer()` writer does not always close the connection (https://github.com/tiny-http/tiny-http/pull/282, read 2026-12-20; unverified here).

## Upstream tiny_http

- **Last commit on `master`:** `e2215636a`, 2023-05-16 (merge of #241). **Last release:** 0.12.0, 2022-10-06. The repo's last push was 2024-08-14. 80 open issues. **Verified** (`gh api repos/tiny-http/tiny-http`, `/commits`, `/releases`, 2026-12-20).
- **Unreleased on `master` since 0.12.0:** two merges, optional `log` (#230) and the `ssl-native-tls` feature with MSRV 1.57 (#241). Neither touches the pool. **Verified.**
- **The pool fix is open, unmerged:** #291 (2026-10-24, open), #292 (closed as its duplicate), issue #295 (2026-12-14, open). No comment on any of them, or on #287, #288, #289, comes from a member or owner: every commenter's `author_association` is `NONE`. **Verified.**
- **Security:**
  - RUSTSEC-2020-0031 / CVE-2020-35884 / GHSA-7v2r-wxmg-mgvc, request smuggling, patched in 0.8.0, does not affect 0.12.0 (https://github.com/rustsec/advisory-db/blob/main/crates/tiny_http/RUSTSEC-2020-0031.md, read 2026-12-20). **Verified.**
  - CVE-2026-66752 (request smuggling through unparsed `Transfer-Encoding` values) and CVE-2026-66753 (header injection through CR and LF in header values) were reported as upstream issues #287 and #288 (2026-07-29, open, unanswered). Neither appears in RustSec or the GitHub Advisory Database for `tiny_http` (only the 2020 advisory is listed, `gh api advisories?ecosystem=rust&affects=tiny_http`, 2026-12-20). **Verified.** That they affect 0.12.0 is the reporters' claim and the fork's (its fix comments cite them); I did not reproduce them.
  - Their effect on plotkeeper is small, a judgement: smuggling needs a proxy in front that frames requests differently, and plotkeeper has none on 127.0.0.1. Header injection needs a header value built from untrusted input, and plotkeeper builds none (see above).

## The fork, `tiny_http_dh`

- **Who and why:** Danny Heijl (dheijl), forked 2026-09-07, "maintained fork of the original tiny-http, which is no longer actively maintained" (README, https://github.com/dheijl/tiny-http-dh, read 2026-12-20). 30 commits by dheijl, 0 stars, last push 2026-12-01. Four releases, 0.12.1 to 0.12.4, 2026-09-20 to 2026-11-12, all published by dheijl; 13,781 recent downloads (crates.io, 2026-12-20). Several entries in its changelog say "with the help of Claude" (`tiny_http_dh-0.12.4/CHANGELOG.md`). **Verified.**
- **What differs from 0.12.0** (`diff -ru`), **verified**:
  - `task_pool.rs`: #291's fix, a new thread when `waiting_tasks <= queue.len()`, with a deterministic test (`a_burst_of_blocking_jobs_does_not_reserve_an_idle_worker_twice`). Plus a bounded pool: `min_threads` 4, `max_threads` 64, `max_queue` 256 by default; past both bounds, `spawn` refuses the connection. A shutdown flag, so idle threads exit on drop.
  - `request.rs`: refuses a `Transfer-Encoding` that is not exactly `chunked`, and a request with both `Transfer-Encoding` and `Content-Length`, with 400 (CVE-2026-66752).
  - `common.rs`: refuses ASCII control bytes in header names and values (CVE-2026-66753). `HeaderField::from_bytes`'s error type changed; plotkeeper does not call it (grep).
  - `client.rs`: no panic when the peer's address is gone (upstream PR #285). Cherry-picked PRs #284, #290 (bounded drain of unread bodies), #293 (TLS handshake off the accept thread, TLS only).
  - Edition 2024, `rust-version = "1.98.1"`; `log` now optional, on by default. The same runtime dependencies (`ascii`, `chunked_transfer`, `httpdate`, `log`): the scratch tree has 5 dependencies for each crate.
- **MSRV:** 1.98.1 against this repo's `channel = "1.99.0"` (`rust-toolchain.toml:2`), so it builds here. It does tie plotkeeper's toolchain floor to a recent stable. **Verified.**
- **The Codex change:** a workspace dependency `tiny_http = { package = "tiny_http_dh", version = "0.12.4" }`, so every `use tiny_http::…` stays as it is; three crates switch to `tiny_http.workspace = true`; `Cargo.lock` swaps the one package; one test opens 12 connections together and asserts each gets `200` within 3 s while all stay open; one `system-map.json` caption. **Verified** (diff). That the test is red on 0.12.0 and green on the fork is **unverified**.
- **The other fork,** `tiny_http_fork` 0.12.18 (codeberg 4neko, announced in upstream issue #289), restructured the pool (no `src/util/task_pool.rs`) and is much less used (265 recent downloads). Not evaluated further.
- **Risk, a judgement:** one maintainer, three months old, LLM-assisted changes. Mitigated by the size of plotkeeper's use (one server, constant headers, one local client), by plotkeeper's own HTTP-level tests, and by the cheap exits: the fork is API-compatible with 0.12.0, so going back to option 1 or on to option 4 starts from the same place.

## Replacing tiny_http

| Option | New crates (vs `Cargo.lock`) | State | Fit |
|---|---|---|---|
| hyper 1, `server,http1`, + `hyper-util`, `http-body-util`, tokio `rt,net` | 14: atomic-waker, bytes, futures-core, http, http-body, http-body-util, httparse, hyper, hyper-util, mio, pin-project-lite, socket2, tokio, tokio-macros | 1.13.1, 2026-12-07 | Correct and maintained; needs an async shell |
| axum 0.8, `http1,tokio` only | 26: the above plus axum, axum-core, futures-task, futures-util, matchit, mime, slab, sync_wrapper, tower, tower-layer, tower-service | 0.8.9, 2026-04-14 | Routing and extractors plotkeeper does not need |
| astra 0.4 | wraps hyper 1 and mio, so at least hyper's set | 0.4.0, 2024-11-07; last commit 2025-01-12 | Sync API over hyper, but quiet for nearly two years |
| rouille 3.6 | depends on `tiny_http ^0.12.0` | 3.6.2, 2023-04-24 | Inherits this exact bug |
| may_minihttp 0.1 | runs on the `may` coroutine runtime | 0.1.11, 2024-09-22 | A runtime of its own, quiet; not considered further |

Sources: `cargo tree` in the scratch crates; crates.io API and `gh api` for dates (2026-12-20). **Verified.**

- **What a hyper move means here** (judgement): one tokio current-thread runtime on the server's thread, serving with `hyper::server::conn::http1`. Each handler keeps its synchronous code behind `spawn_blocking` (or the existing thread per request with a oneshot reply), and the event stream becomes a body fed from the bus's `mpsc` receiver. The auth checks move as they are, since they read only method, path, Host, Origin and Cookie. About 1 to 2 days with review, mostly `web.rs`; the four test fakes can stay on tiny_http (or the fork), as they never ship. Regression risk is moderate and mostly in the event stream and keepalives; `server/tests/web.rs` covers the security checks at the TCP level.
- **Binary size, startup, distribution:** not measured. tokio with only `rt,net` and hyper's http1 server are modest, but they are the largest single addition this workspace would make to its dependency tree. Local-only operation is unaffected by any option: each binds `127.0.0.1` the same way. Startup is a thread or runtime spawn in every option; I expect no visible difference (unverified).

## First-round recommendation (superseded)

The first round recommended the fork (option 2), with hyper as the fallback if it went quiet. Daniel overruled the weighting: dependency trust and maintenance matter more than diff size for a local tool that reads users' source code, and pre-launch is the cheap time to move. The argument and numbers above stand as the record of that choice.

## Decision and results

Measured on `http-hyper-transport` (the migration `eb81a9df0`, review fixes `48ac9fb67`), 2026-12-20, on Daniel's Mac.

| | tiny_http 0.12.0 | axum + hyper |
|---|---:|---:|
| `server/src/web.rs` | 379 lines | 425 lines (+ the review fixes) |
| `Cargo.lock` packages | 143 | 167 |
| Production tree, unique packages | 86 | 107 |
| Release `plotkeeper` binary | 20,044,320 B | 20,370,608 B (+1.63 %) |
| Startup to first page, median of 5, binaries alternated | 97.4 ms | 103.6 ms |
| Burst test (12 connections at once, all kept open) | 1 of 20 pass | 20 of 20 |

- **New production crates (24):** atomic-waker, axum, axum-core, bytes, futures-core, futures-task, futures-util, http, http-body, http-body-util, httparse, hyper, hyper-util, matchit, mime, mio, pin-project-lite, slab, socket2, sync_wrapper, tokio, tower, tower-layer, tower-service. Gone: tiny_http, ascii, chunked_transfer. tiny_http stays for the four test fakes only. tokio features: `rt`, `net`, `sync`, `time`; axum without default features.
- **Shutdown:** `Web::stop` ends the event stream and idle keep-alive connections and returns in about 105 ms with a command still running; the port is free at once and no bridge thread is left. A command still running finishes on its own; production calls `stop` only at exit (`server/src/bin/plotkeeper.rs:382`), so it dies with the process.
- **Reviews:** a Claude correctness pass and a read-only Codex review (Gemini's quota was under its floor). Fixed: absolute-form request targets and duplicate Host headers now get 400, an `Expect` other than `100-continue` gets 417 (as tiny_http refused them), and hyper's 30 s header-read timeout got its timer. Left as they were, all inherited or bounded: an unbounded queue for a tab that stops reading the stream, the blocking pool's 512-thread cap (a browser opens about 6 connections), a reset after the 400 for bodies over 8 MB, a 1 s pause after any accept error, and a closing tab's stream clearing a newer tab's focus.
- **Behaviour differences:** the event stream is sent with `Transfer-Encoding: chunked` and gains `Date`; `Server: tiny-http` is gone. Status codes, bodies, CSP, `Location` and `Set-Cookie` match on the probed requests.
- **Journey (overlay scrollbars):** on `main` with tiny_http the journey timed out at its first step 2 of 10 runs (the race). With the migration: `main` passed 10 of 10 on the final head, and the #1360 integration branch passed 15 of 15 (and 5 of 5 classic). Before the review fixes, one `main` run in 9 saw a plate move 13 px at the scan-to-build step; it did not recur on the final head or with #1360's shared canvas. Its cause is not established.
- **Windows:** `windows.yml` (x64 and arm64, runtime tests) passed before the review fixes (run 50632715875) and on the final code (run 50635038905).
