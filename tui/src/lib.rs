//! abstractcode — AbstractCode on AbstractTUI, speaking to AbstractGateway.
//!
//! The agent runs durably on the gateway; this crate is a reactive terminal
//! client: it starts runs, streams ledgers live, renders cycles/tools/
//! answers, resolves approval + ask-user waits, steers mid-run, and keeps a
//! durable session (server-side history replay).
//!
//! Layer map:
//! - [`config`]: connection and preference resolution — the login store and
//!   `prefs.json`.
//! - [`gateway`]: blocking HTTP client + SSE ledger streaming.
//! - [`protocol`]: pure extraction over ledger records (waits, tools, usage,
//!   flow output).
//! - [`transcript`]: the fold from records to transcript items, stats, and
//!   pending waits.
//! - [`store`]: the reactive signal store (UI thread owns all writes).
//! - [`runner`]: the worker thread owning every HTTP call and stream.
//! - [`ui`]: AbstractTUI views (chrome, transcript, modals).
//! - [`cli`], [`exec`]: argument parsing, doctor/login, headless one-shots.
//! - [`export`]: `/export` renderers (archival markdown + SFT JSONL).

pub mod account_prefs;
pub mod attention;
pub mod automation_email;
pub mod automations;
pub mod cli;
pub mod commands;
pub mod config;
pub mod conversations;
pub mod convo;
pub mod discovery;
pub mod docs_chat;
pub mod entities;
pub mod exec;
pub mod export;
pub mod gateway;
pub mod gateway_pointer;
pub mod identity;
pub mod live;
pub mod local_gateway;
pub mod mention;
pub mod password_prompt;
pub mod paths;
pub mod preview;
pub mod project_context;
pub mod protocol;
pub mod rail;
pub mod run_input;
pub mod runner;
mod runner_docs;
pub mod sandbox_line;
pub mod schedule_input;
pub mod signin;
pub mod speculation;
pub mod store;
pub mod streaming;
pub mod tool_modes;
pub mod tool_policy;
pub mod transcript;
pub mod ui;
pub mod voice;
pub mod voice_host;
pub mod workflow_picker;
pub mod workspace_files;
pub mod workspaces;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;

use abstracttui::prelude::*;

use crate::transcript::Item;

/// Full CLI entry: parse args, route subcommands, run the TUI. Returns the
/// process exit code.
pub fn run_cli(argv: &[String]) -> i32 {
    let args = match cli::parse(argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("abstractcode: {e}");
            eprintln!("{}", cli::usage());
            return 2;
        }
    };
    if args.show_help {
        println!("{}", cli::usage());
        return 0;
    }
    if args.show_version {
        println!("abstractcode {}", cli::VERSION);
        return 0;
    }
    if args.show_caps {
        println!(
            "{}",
            abstracttui::term::Capabilities::detect_env().summary()
        );
        return 0;
    }
    match args.subcommand.as_deref() {
        Some("login") => cli::login(&args),
        Some("logout") => cli::logout(&args),
        Some("doctor") => cli::doctor(&args),
        Some("exec") => exec::run(&args),
        _ => run_tui(&args),
    }
}

/// Boot-time render policy, extracted so a test can pin it (the
/// adversary's P2-4: the opt-in lived only inside `run_tui`, which no
/// headless test executes — deleting it was caught by nothing).
///
/// Auto-heal on focus regain (0.2.6, our 0299 ask 2): an externally
/// cleared screen (Cmd+K, `printf '\033c'`) fixes itself at the next
/// focus round-trip — this replaces the old ~5s chrome heartbeat
/// entirely. Ctrl+L / /redraw remain the explicit verbs; terminals
/// without DEC 1004 focus reporting (tmux without `focus-events on`)
/// only get those, which docs/troubleshooting.md says honestly.
fn apply_boot_render_policy() {
    abstracttui::app::set_redraw_on_focus_gained(true);
}

/// Launch-animation policy, extracted so a test can pin it (the
/// `apply_boot_render_policy` pattern): `--animation` SETS AND PERSISTS
/// the choice — the operator turns the animation off once, not once per
/// launch — and absent the flag, the saved preference stands, with
/// never-chosen reading as ON. The engine's boot gate (tty, `NO_COLOR`,
/// `TERM=dumb`, `ABSTRACTTUI_NO_SPLASH`, dumb caps) applies on top
/// inside `ui::splash::play_boot`, so it can only ever say no harder.
fn resolve_animation(prefs: &mut config::Prefs, flag: Option<bool>) -> bool {
    if let Some(on) = flag {
        prefs.animation = Some(on);
    }
    prefs.animation.unwrap_or(true)
}

/// How long the launch preflight may hold the start while the gateway
/// answers its ping.
// #[WARNING:TIMEOUT] Not a correctness bound: it only caps how long an
// unanswered preflight delays the start (a wedged gateway would otherwise
// hold a blank terminal for the client's 60 s read timeout). Past it the
// app starts as before, and the running app's own not-signed-in lane
// (`store.signed_out`) still catches a 401. A loopback gateway answers
// `/ping` in milliseconds.
const SIGNIN_PREFLIGHT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The launch preflight's verdict over one `/ping` answer: `Some(report)`
/// when the gateway refuses this client's credential (not signed in), else
/// `None` (signed in, or unreachable — the app starts and shows the orb).
pub(crate) fn signin_preflight_verdict(
    conn: &config::Connection,
    answer: &gateway::GwResult<serde_json::Value>,
) -> Option<String> {
    let e = answer.as_ref().err()?;
    if !signin::refuses_credential(e) {
        return None;
    }
    Some(signin::not_signed_in_report(
        &conn.base_url,
        e.status.unwrap_or_default(),
        &conn.token_source,
        conn.url_to_save.as_deref(),
        workspace_files::is_loopback_url(&conn.base_url),
        conn.local_note.as_deref(),
        &config::login_store_path().display().to_string(),
    ))
}

/// Ask the gateway whether this client is signed in BEFORE the full-screen
/// app opens: a refused credential ends the launch with the exact way to
/// sign in, printed where it stays readable (a phone over SSH included),
/// instead of an app that says "no workflow yet" and retries a 401.
fn signin_preflight(conn: &config::Connection) -> Option<String> {
    let client = gateway::GatewayClient::with_credential(&conn.base_url, conn.credential.clone());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(client.ping());
    });
    let answer = rx.recv_timeout(SIGNIN_PREFLIGHT_WAIT).ok()?;
    signin_preflight_verdict(conn, &answer)
}

/// `--resume`: the session of the gateway's most recently updated root run
/// — the same listing, and the same order, as the `/sessions` board (one
/// session pool for every client).
fn newest_gateway_session(conn: &config::Connection) -> Result<String, String> {
    let client = gateway::GatewayClient::with_credential(&conn.base_url, conn.credential.clone());
    let page = client.list_recent_runs(20).map_err(|e| {
        format!(
            "the gateway's sessions could not be read ({})",
            e.compact_reason()
        )
    })?;
    // The board's own fold (newest first), so AbstractNote's background
    // work is never the session `--resume` reopens.
    let items = page
        .get("items")
        .and_then(serde_json::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    runner::fold_session_rows(items)
        .into_iter()
        .next()
        .map(|row| row.id)
        .ok_or_else(|| "the gateway holds no conversation to resume yet".to_string())
}

fn run_tui(args: &cli::Args) -> i32 {
    // Host audio (speak replies, dictate): which Python runs AbstractVoice.
    voice_host::configure(args.voice_python.clone());
    let conn = config::resolve_connection(args.gateway.as_deref(), args.token.as_deref());
    if let Some(report) = signin_preflight(&conn) {
        eprintln!("{report}");
        return 1;
    }
    if !abstracttui::term::have_tty() {
        eprintln!("abstractcode: needs an interactive terminal (use `exec` for headless runs)");
        return 2;
    }

    // Theme: flag > env (engine convention) > saved pref.
    let mut prefs = config::Prefs::load();
    let start_theme = args
        .theme
        .clone()
        .or_else(|| std::env::var("ABSTRACTTUI_THEME").ok())
        .or_else(|| prefs.theme.clone());
    if let Some(id) = start_theme {
        if !abstracttui::app::set_theme_by_id(&id) {
            eprintln!("abstractcode: unknown theme {id:?} — using the default");
        }
    }

    // Launch animation. Resolved (and persisted) BEFORE the session
    // write below, which is the save that carries it to disk.
    let animation = resolve_animation(&mut prefs, args.animation);

    let gateway_label = conn
        .base_url
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/')
        .to_string();

    // Session: explicit `--session` > `--resume` (the gateway's NEWEST
    // session) > a FRESH mint. Launch starts a NEW conversation by default
    // (operator ruling 2026-07-26); continuity is always an explicit act —
    // the flags here or the in-app `/sessions` board. Which sessions exist,
    // and which is newest, is the GATEWAY's answer alone: this client keeps
    // no session list and no "last session" of its own (operator ruling
    // 2026-10-10: "zero local recent list; everything must go through the
    // gateway").
    let session_id = match (&args.session, args.resume) {
        (Some(id), _) => id.clone(),
        (None, true) => match newest_gateway_session(&conn) {
            Ok(id) => id,
            Err(why) => {
                eprintln!("abstractcode: --resume: {why}");
                return 1;
            }
        },
        (None, false) => config::mint_session_id(),
    };
    let _ = prefs.save();

    // Workflow preference: flag > saved (resolution happens against the
    // live catalog inside the runner).
    // `(None, None)` = the gateway default (`--workflow default`, the saved
    // `@default` sentinel, or a fresh install).
    let (pref_bundle, pref_flow) = match args.workflow.as_deref() {
        Some(raw) => cli::workflow_ref_preference(raw),
        None => prefs.workflow_preference(),
    };

    // The launch root candidate (`--workspace`, else the cwd). Whether it is
    // SENT is decided per run (`ui::effective_workspace_root`): the
    // gateway's same-machine verdict when known, else a loopback URL, and
    // the stored `send_local_workspace` preference over both.
    let cwd = std::env::current_dir()
        .ok()
        .map(|p| p.display().to_string());
    let (workspace_root, workspace_explicit) = workspace_files::launch_workspace_candidate(
        args.no_workspace,
        args.workspace.as_deref(),
        cwd.as_deref(),
    );
    let send_local_pref = prefs.send_local_workspace();
    // Once per session, at boot: the folder is withheld.
    let workspace_note = (workspace_root.is_some()
        && !workspace_files::sends_local_workspace(
            send_local_pref,
            workspace_explicit,
            &conn.base_url,
            None,
        ))
    .then(|| workspace_files::REMOTE_WORKSPACE_NOTICE.to_string());
    let workspace_mode = args
        .workspace_mode
        .clone()
        .or_else(|| prefs.workspace_mode.clone());

    let show_details_pref = prefs.show_details;
    let provider = args
        .provider
        .clone()
        .or_else(|| prefs.provider.clone())
        .unwrap_or_default();
    let model = args
        .model
        .clone()
        .or_else(|| prefs.model.clone())
        .unwrap_or_default();
    // Reasoning effort: flag > pair-coupled pref (a persisted effort
    // applies only under the provider/model it was saved with — a
    // route change resets it, the first-citizen coupling rule).
    let reasoning = args
        .reasoning
        .clone()
        .unwrap_or_else(|| config::coupled_reasoning(&prefs, &provider, &model));
    // Operator-declared context window (CTX-0): flag (session-scoped) >
    // persisted /context declaration. 0 = undeclared (honest absolute
    // ctx display; no `_limits` on the wire).
    let context_window = if args.max_tokens > 0 {
        args.max_tokens
    } else {
        prefs.context_window
    };
    let max_iterations = args.max_iterations;
    // Persisted `/iterations` declaration; 0 = ask for nothing. Read here
    // beside the window because `prefs` is moved into the UiCtx below.
    let prefs_max_iterations = prefs.max_iterations;
    let args_replay_turns = args.replay_turns;

    let client = gateway::GatewayClient::with_credential(&conn.base_url, conn.credential.clone());
    let attach_session = session_id.clone();

    let mut app = App::new(Size::new(120, 36));
    // Engine screen-text selection (0.2.0, the feature filed as 0270):
    // left-drag paints a selection over the rendered text, release (or
    // Enter/c/Ctrl+C) copies via OSC 52, Esc/click clears. Always on —
    // since abstracttui 0.2.8 (our first-app/0285) the selection layer
    // claims a gesture only once it DRAGS, so plain clicks pass through
    // to buttons everywhere, modals included; this boot enable is the
    // ONLY writer (the open_modal/close_modal suspend toggles the app
    // carried while 0285 was open are deleted). Native terminal
    // selection stays one Shift/Option drag away (the engine's
    // troubleshooting doc has the matrix).
    abstracttui::app::selection::selection().set_enabled(true);
    apply_boot_render_policy();
    let overlays = app.overlays();
    let quitter = app.quitter();
    // Ctrl+L must survive an OPEN MODAL (HDR-2a): see
    // `ui::register_global_actions` for the routing rationale.
    ui::register_global_actions(&app.actions());
    // The actions handle rides into root() for the Ctrl+C clear-or-quit
    // registration (needs the composer state, which exists only there).
    let actions = app.actions();
    let (tx, rx) = mpsc::channel::<runner::Cmd>();
    let shutdown_tx = tx.clone();
    let mut rx_slot = Some(rx);

    // Queue quit-echo mirror: the queue lives in memory only, so quitting
    // discards it — the quit line lists every prompt that was not sent
    // (the open conversation's queue and the ones stashed by switches),
    // where the user can still read and copy them (post-teardown stderr).
    // Mirrored continuously because signals die with the app's reactive
    // root and cannot be read after run() returns.
    let queue_echo: Rc<RefCell<ui::quit::UnsentPrompts>> = Rc::new(RefCell::new(Vec::new()));
    let queue_echo_ui = queue_echo.clone();
    // Quit-outcome echo (quit-modal design §3.6): the run/quit state at
    // teardown, mirrored continuously (signals die with the reactive
    // root). `None` = quit was silent (idle) — no line.
    let quit_echo: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let quit_echo_ui = quit_echo.clone();
    // The conversation open at quit (it can change in-session: /sessions,
    // `n`), mirrored for the post-teardown resume line.
    let session_echo: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let session_echo_ui = session_echo.clone();

    let pointer_warning = conn.warning.clone();
    // Who the sign-in in use says this is, shown until `/me` answers.
    let launch_identity = store::AccountIdentity::from_sign_in(&conn.token_source);
    let mount_result = app.mount(move |cx| {
        let store = store::Store::create(cx);
        cx.provide_context(store);
        store.account.set(launch_identity.clone());
        if let Some(w) = pointer_warning.clone() {
            store.notify(w);
        }
        ui::quit::mirror_unsent_prompts(cx, store, queue_echo_ui);
        cx.effect(move || {
            let state = store.quit_state.get();
            let phase = store.phase.get();
            let run_id = store.run_id.get();
            // The ack-quit path posts its own line: a Delivering state
            // that the sequencer resolved with quitter.quit() means the
            // verb was CONFIRMED — mirror the acked wording. The
            // sequencer clears verb_ack on match, so "Delivering at
            // teardown with no ack" reads as not-confirmed (quit-anyway).
            *quit_echo_ui.borrow_mut() = ui::quit::quit_echo_line(&state, phase, &run_id);
        });
        ui::quit::mirror_session_id(cx, store, session_echo_ui);
        store.session_id.set(session_id.clone());
        store.provider.set(provider.clone());
        store.model.set(model.clone());
        store.reasoning.set(reasoning.clone());
        store.speculation.set(
            args.mtp
                .as_deref()
                .and_then(|v| speculation::parse(v).ok())
                .unwrap_or_else(|| prefs.speculation.clone()),
        );
        // Stream replies: `--stream` seeds this session; the saved
        // `/stream` choice otherwise.
        store
            .stream_replies
            .set(args.stream.unwrap_or(prefs.stream_replies));
        // Verifier-before-conclude: `--review`/`--no-review` seeds the
        // session; `/review` retunes it. The default is ON (see
        // `cli::DEFAULT_REVIEW_MODE`).
        store
            .review_mode
            .set(args.review.unwrap_or(cli::DEFAULT_REVIEW_MODE));
        store.review_rounds.set(args.review_rounds);
        store.context_window.set(context_window);
        // Iteration budget: an explicit `--max-iterations` wins for this
        // session; otherwise the persisted `/iterations` value; otherwise 0
        // = ask for nothing and take the server's own. The flag does NOT
        // rewrite prefs — a one-off launch override must not become a
        // standing declaration.
        store.max_iterations.set(if args.max_iterations_explicit {
            args.max_iterations
        } else {
            prefs_max_iterations
        });
        if let Some(details) = show_details_pref {
            store.show_details.set(details);
        }
        // Persisted skill selection (global; the /skills picker).
        store.selected_skills.set(prefs.skills.clone());
        // Entity roster: last-good cache loads instantly ('@' completion +
        // /entities work offline); one async refresh follows below.
        let (cached_roster, roster_as_of) = entities::load_cached_roster();
        store.entities.set(cached_roster);
        store.entities_as_of.set(roster_as_of);
        // Tools-modal config is STICKY PER SESSION (operator ask): the ONE
        // slot authority (`ui::seed_tool_pref_signals`) seeds the signals;
        // camera-default-off arms via the pending flag and fires when the
        // inventory loads (the tools-load effect — no ctx exists yet here).
        let _fresh = ui::seed_tool_pref_signals(store, &prefs, &session_id);
        // `--permissions` / `--require-approval` apply to the interactive
        // session too (they are "for this invocation"), over the saved slot.
        ui::apply_launch_tool_flags(store, args.permissions.as_deref(), &args.require_approval);
        // Live workspace scope (seeded from flags/prefs; /workspace edits).
        // The signal is the ONE authority — UiCtx carries no copy.
        store.workspace_mode.set(workspace_mode.unwrap_or_default());
        store.send_local_workspace.set(send_local_pref);
        store.workspace_explicit.set(workspace_explicit);
        store.workspace_candidate.set(workspace_root.clone());
        store.workspace_allowed.set(prefs.workspace_allowed.clone());

        let wake = abstracttui::reactive::wake_handle();
        let rx = rx_slot.take().expect("mount runs once");
        let ui_client = client.clone();
        runner::spawn(
            client.clone(),
            wake,
            store,
            tx.clone(),
            rx,
            // `--workflow default` is the gateway default, not a named
            // workflow that could mismatch.
            args.workflow
                .clone()
                .filter(|w| !cli::is_gateway_default_ref(w)),
        );

        // Boot sequence: probe, load the catalog (+ saved workflow), and
        // reattach to a live run of this session if one exists.
        let _ = tx.send(runner::Cmd::Probe);
        let _ = tx.send(runner::Cmd::LoadCatalog {
            preferred_bundle: pref_bundle.clone(),
            preferred_flow: pref_flow.clone(),
        });
        let _ = tx.send(runner::Cmd::LoadTools);
        let _ = tx.send(runner::Cmd::LoadSkills);
        // MCP registry at boot: populate the grouped Tools menu and idle
        // summary before the registry panel is first opened.
        let _ = tx.send(runner::Cmd::LoadMcp);
        // Capability contracts at boot: `/resources` is GATED on them
        // (host_state contract absent = the modal says so honestly).
        // One cheap GET; a transient failure self-heals at the gesture.
        let _ = tx.send(runner::Cmd::LoadCapabilities);
        let _ = tx.send(runner::Cmd::LoadAccount);
        let _ = tx.send(runner::Cmd::LoadEntities);
        let _ = tx.send(runner::Cmd::ProbeAttach {
            session_id: attach_session.clone(),
            replay_turns: args_replay_turns,
        });

        // No "session … · durable memory lives on the gateway" notice
        // (operator ask 2026-10-10): the session id is the header's right
        // cluster already, and a notice repeating chrome is clutter.
        if let Some(note) = workspace_note.clone() {
            store
                .fold
                .update(|f| f.push_item(Item::Info { text: note }));
        }

        let ctx = ui::UiCtx {
            tx,
            client: ui_client.clone(),
            overlays: overlays.clone(),
            quitter: quitter.clone(),
            prefs: Rc::new(RefCell::new(prefs)),
            workspace_root,
            max_iterations,
            max_iterations_explicit: args.max_iterations_explicit,
            no_project_context: args.no_project_context,
            no_prompt_cache: args.no_prompt_cache,
            replay_turns: args_replay_turns,
            gateway_label,
            modal: Rc::new(RefCell::new(None)),
            modal_epoch: cx.signal(0u64),
            dismissed_wait: Rc::new(RefCell::new(None)),
            wait_modal_for: Rc::new(RefCell::new(None)),
        };
        // No goal and no queue at boot: a session's goal is its live goal
        // run on the gateway (the reattach probe derives it), and the
        // queue lives in memory only.
        ui::root(cx, store, ctx, &actions)
    });
    if let Err(e) = mount_result {
        eprintln!("abstractcode: mount failed: {e:?}");
        return 1;
    }
    // The boot animation, between mount and run: mounting has already
    // handed the probe/catalog/tools/entities fetches to the worker
    // thread, so the ~1.9s identity plays while they land instead of
    // being added to the time before first paint. Any key skips it; a
    // non-tty, NO_COLOR, TERM=dumb, ABSTRACTTUI_NO_SPLASH or
    // `--animation off` skips it silently (a launch animation that
    // prints an explanation is worse than no launch animation).
    let _ = ui::splash::play_boot(animation);
    // Initial focus comes from the composer's `.autofocus()` (0.2.0 fires
    // it correctly inside dyn regenerations too — no focus bookkeeping).
    let outcome = app.run();
    // Stop the worker + any live streams before leaving (the process would
    // reap them anyway; being explicit keeps shutdown race-free).
    let _ = shutdown_tx.send(runner::Cmd::Shutdown);
    voice_host::shutdown();
    // The queue lives in memory only: list what was NOT sent, whole, so
    // nothing queued is lost silently.
    for line in ui::quit::unsent_prompt_lines(&queue_echo.borrow()) {
        eprintln!("{line}");
    }
    // Quit-outcome honesty (quit-modal design §3.6; audit P1: the
    // mirror existed but was never READ — a successful pause-then-quit
    // exited with no confirmation at all). One line, post-teardown,
    // where the user can still read it.
    if let Some(line) = quit_echo.borrow().as_ref() {
        eprintln!("abstractcode: {line}");
    }
    let code = match outcome {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("abstractcode: {e:?}");
            1
        }
    };
    // Last, so it is the line under the prompt: how to come back.
    if let Some(line) = ui::quit::resume_line(&session_echo.borrow(), args.gateway.as_deref()) {
        eprintln!("abstractcode: {line}");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::resolve_animation;
    use crate::config::Prefs;

    /// A one-shot local HTTP server answering every request with `body`,
    /// and the request line it received.
    fn fake_gateway(body: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let _ = tx.send(line);
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (url, rx)
    }

    fn conn(url: &str) -> crate::config::Connection {
        crate::config::Connection {
            base_url: url.to_string(),
            credential: None,
            token_source: crate::config::TokenSource::None,
            local_note: None,
            warning: None,
            url_to_save: None,
        }
    }

    /// `--resume` asks the GATEWAY for its newest session (the board's
    /// own listing): the first root run that carries a session id.
    #[test]
    fn resume_reopens_the_gateways_newest_session() {
        let (url, rx) = fake_gateway(
            r#"{"items":[{"run_id":"r0","session_id":""},{"run_id":"r1","session_id":"acode-newest"},{"run_id":"r2","session_id":"acode-older"}],"has_more":false}"#,
        );
        assert_eq!(
            super::newest_gateway_session(&conn(&url)).as_deref(),
            Ok("acode-newest")
        );
        let line = rx.recv().unwrap();
        assert!(
            line.contains("/runs?")
                && line.contains("root_only=true")
                && line.contains("session_kind=chat,discussion"),
            "{line}"
        );
    }

    /// No session on the gateway, or no gateway: `--resume` says so — it
    /// never falls back to anything this client remembers.
    #[test]
    fn resume_says_why_when_the_gateway_has_nothing() {
        let (url, _rx) = fake_gateway(r#"{"items":[],"has_more":false}"#);
        let err = super::newest_gateway_session(&conn(&url)).unwrap_err();
        assert!(err.contains("no conversation to resume"), "{err}");
        let err = super::newest_gateway_session(&conn("http://127.0.0.1:1")).unwrap_err();
        assert!(err.contains("could not be read"), "{err}");
    }

    /// The flag decides AND sticks; without it the saved preference
    /// decides; never-chosen is ON. (The seam this pins is the one that
    /// would otherwise fail silently: a launch flag that changes this
    /// run but forgets to persist looks identical at launch and wrong on
    /// the next one.)
    #[test]
    fn animation_flag_sets_persists_and_defaults_on() {
        let mut fresh = Prefs::default();
        assert!(
            resolve_animation(&mut fresh, None),
            "never chosen reads as on"
        );
        assert_eq!(fresh.animation, None, "no flag writes no preference");

        let mut off = Prefs::default();
        assert!(!resolve_animation(&mut off, Some(false)));
        assert_eq!(off.animation, Some(false), "--animation off is PERSISTED");
        // Next launch, no flag: the saved choice still governs.
        assert!(!resolve_animation(&mut off, None));
        // And it is reversible from the same surface.
        assert!(resolve_animation(&mut off, Some(true)));
        assert_eq!(off.animation, Some(true));
    }

    /// The focus-gained auto-heal opt-in is load-bearing boot policy
    /// (it REPLACED the deleted ~5s chrome heartbeat): pin that the
    /// boot policy actually sets the engine flag, so removing the call
    /// can never ship silently. Thread-local state — asserted in the
    /// same thread that applies it.
    #[test]
    fn boot_render_policy_opts_into_focus_gained_redraw() {
        assert!(
            !abstracttui::app::redraw_on_focus_gained(),
            "engine default is OFF (the opt-in below is what ships it)"
        );
        super::apply_boot_render_policy();
        assert!(
            abstracttui::app::redraw_on_focus_gained(),
            "boot policy enables the focus-gained auto-heal"
        );
        // Restore the thread-local (the engine suites' discipline):
        // harmless today — each test runs on a fresh thread — but a
        // future same-thread sibling asserting the default must not
        // inherit an ordering dependency.
        abstracttui::app::set_redraw_on_focus_gained(false);
    }
}

pub mod assistant_context;

pub mod companion;
