//! The worker: owns the gateway client, run streams, and every HTTP call.
//!
//! Threading contract (the engine rule): the UI thread owns all signals;
//! this module's threads never touch them directly — they post closures
//! through `WakeHandle`, and those closures run on the UI thread. Commands
//! flow the other way through an mpsc channel. Stale-stream protection:
//! posted record closures re-check `fold.is_following(run_id)` before
//! applying, so streams from an abandoned run can never contaminate a new
//! one.
//!
//! Live-data lane decision (0.2.0 evaluation, deliberate): the engine's
//! `channel_source`/`bounded_source` bind homogeneous DATA streams to a
//! `Signal<Vec<T>>` with overflow policies. Ledger records are not that:
//! they are ordered STATE DELTAS folded into `Fold` (a dropped record is
//! a lost tool result or a lost wait — `DropOldest`/`Coalesce` would be
//! silent corruption, and an unbounded `channel_source` accumulates into
//! a Vec nobody reads). `wake.post` of fold closures IS the sanctioned
//! transport for this shape, and 0.2.0's waker dedup already coalesces
//! bursts into one wake. What we did adopt from the wave: panic
//! surfacing on every worker thread (`catch_unwind` + a posted error —
//! `reactive::spawn_worker` itself binds the CURRENT thread's runtime,
//! so it cannot be called from the runner thread; this is its manual
//! twin over the runner's already-UI-bound handle).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use abstracttui::reactive::{Backoff, WakeHandle};
use serde_json::Value;

use crate::discovery::{
    agent_workflow_ids_from_bundles, agent_workflows_from_bundles, context_estimate_line,
    contracts_from_capabilities, default_text_route, host_state_from_response, mcp_from_response,
    models_from_provider_models, providers_from_discovery, skills_from_response,
    tools_from_discovery, workflows_with_interface, GOAL_INTERFACE_V1,
};
use crate::gateway::{GatewayClient, GwError};
use crate::run_input::{build_input_data, StartOpts};
use crate::store::{
    CacheInfo, Conn, HostContracts, HostState, ImageEntry, Phase, SessionIndex, SessionTotals,
    Store, Workflow,
};
use crate::transcript::{FoldEffect, Item, PendingWait};

/// Inline-render ceiling for fetched artifacts (images and offloaded
/// answers; exec's synchronous answer fetch reuses it).
pub const ARTIFACT_MAX_BYTES: usize = 8 * 1024 * 1024;
/// Default prior-turn replay depth at boot (`--replay-turns` overrides).
/// A cap exists because each turn costs one history-bundle fetch carrying
/// the run tree's COMPLETE ledgers — deep sessions get the newest N in full
/// detail; older turns stay one `--replay-turns` bump away.
/// Boot replays the LAST BLOC only (laurent's ruling, 2026-07-25:
/// "we only load the last bloc when loading a session... should a user
/// request previous history, we could stream rapidly that previous
/// history"). Single-turn bundles measure 10-15 MB on tool-heavy work,
/// so a 20-turn boot fetch was up to ~300 MB of HTTP before first
/// paint; older turns stream on demand (/history). `--replay-turns`
/// stays the bloc-size knob.
pub const REHYDRATE_DEFAULT_TURNS: usize = 5;

/// The transcript stub naming older not-yet-streamed turns — one
/// shared prefix so the /history prepend can find and replace it
/// (never a second drifting copy).
pub const OLDER_TURNS_STUB_PREFIX: &str = "(earlier history: ";

/// Consecutive status-less failures the idle PROBE tolerates before the
/// orb flips `Conn::Down` (~2 probe ticks ≈ a minute of silence). One
/// timed-out ping against a busy gateway is not gone-evidence — the
/// operator's false-"unreachable" report (2026-07-23) came from exactly
/// such single blips flipping the orb while `/api/health` answered in
/// ~1ms between them.
pub(crate) const PROBE_DOWN_AFTER: u32 = 2;
/// Same tolerance for a run's stream thread (stream connect + REST
/// fallback polls all count): three status-less failures in a row before
/// Down. A genuinely stopped gateway never waits for the threshold —
/// connect-refused is `is_gone()` and flips immediately.
pub(crate) const STREAM_DOWN_AFTER: u32 = 3;

/// The ONE policy for flipping the connection orb Down. Evidence-based:
/// connect-level failures (refused/DNS — `GwError::is_gone`) mean nobody
/// is there, flip now; status-less soft failures (timeouts, resets) flip
/// only after `threshold` consecutive occurrences (a busy gateway is not
/// a gone gateway); an HTTP answer of ANY code proves reachability and
/// never flips (the doctor's own reachability rule, `cli.rs`). This
/// replaces both the flip-on-first-error behavior and the fragile
/// `msg.contains("unreachable")` substring match (which our own Display
/// minted for every status-less error — and which an HTTP 500 detail
/// containing the word would also have tripped).
pub(crate) fn marks_gateway_down(
    e: &GwError,
    consecutive_soft_failures: u32,
    threshold: u32,
) -> bool {
    e.is_gone() || (e.status.is_none() && consecutive_soft_failures >= threshold)
}

/// Probe-driven catalog self-heal (the F1 lesson under the evidence-based
/// Down policy): with soft failures no longer flipping the orb, the UI's
/// Down→Ok reload edge cannot be the only recovery path — a boot whose
/// catalog load timed out against a busy gateway (or was refused by a
/// then-broken auth config fixed server-side later) would otherwise sit
/// with an empty catalog and a green orb forever. Fires only when a load
/// was ATTEMPTED and never succeeded; replays the last preference.
pub(crate) fn heal_catalog_if_missing(
    tx: &Sender<Cmd>,
    attempted: bool,
    loaded: bool,
    preference: &(Option<String>, Option<String>),
) {
    if attempted && !loaded {
        let _ = tx.send(Cmd::LoadCatalog {
            preferred_bundle: preference.0.clone(),
            preferred_flow: preference.1.clone(),
        });
        let _ = tx.send(Cmd::LoadTools);
    }
}

/// Human note when a catalog REFRESH changes the entrypoint set. The
/// /workflow picker is a static shell (labels computed at open), so an
/// operator looking at a stale-open picker must be TOLD the list moved —
/// silent refreshes were how a launch-time snapshot masqueraded as the
/// live catalog (operator incident 2026-07-25). Boot loads (prev empty)
/// stay silent; an unchanged refresh stays silent.
pub(crate) fn catalog_change_note(prev: &[Workflow], next: &[Workflow]) -> Option<String> {
    if prev.is_empty() {
        return None;
    }
    let keys = |ws: &[Workflow]| -> std::collections::HashSet<(String, String)> {
        ws.iter()
            .map(|w| (w.bundle_id.clone(), w.flow_id.clone()))
            .collect()
    };
    let prev_keys = keys(prev);
    let next_keys = keys(next);
    let added = next_keys.difference(&prev_keys).count();
    let removed = prev_keys.difference(&next_keys).count();
    if added == 0 && removed == 0 {
        return None;
    }
    let mut parts = Vec::new();
    if added > 0 {
        parts.push(format!("{added} new"));
    }
    if removed > 0 {
        parts.push(format!("{removed} removed"));
    }
    // An OPEN /workflow picker renders the change live (reactive rows);
    // this note serves the far more common no-picker-open moment.
    Some(format!(
        "workflow catalog changed ({}) — /workflow lists the fresh set",
        parts.join(", ")
    ))
}

/// Debug is test-surface: harnesses assert on drained commands
/// (`panic!("wrong command: {other:?}")` in gateway::entities tests).
#[derive(Debug)]
pub enum Cmd {
    Probe,
    LoadCatalog {
        preferred_bundle: Option<String>,
        preferred_flow: Option<String>,
    },
    LoadTools,
    LoadAccount,
    AssistantAsk {
        scope: crate::docs_chat::ChatScope,
        session: String,
        operation: u64,
        question: String,
        corpus: Option<String>,
        context: String,
    },
    /// Load the gateway skill shelf (for `/skills`).
    LoadSkills,
    /// Load the gateway MCP server registry (for `/mcp`).
    LoadMcp,
    /// Probe prompt-cache capability for a provider/model route. Empty
    /// strings mean "the effective default route" (resolved from the
    /// gateway's capability defaults first).
    LoadCacheInfo {
        provider: String,
        model: String,
    },
    Start {
        prompt: String,
        flow_id: String,
        bundle_id: String,
        session_id: String,
        /// Boxed: StartOpts carries vectors (tools/skills/attachments) and
        /// would dominate the enum's size (clippy large-variant).
        opts: Box<StartOpts>,
        /// Pending attachments snapshotted at submit (paths + any refs
        /// cached from a prior failed start). Uploaded HERE on the worker
        /// thread — upload failure blocks the start and keeps custody
        /// with the UI (chips stay). Only the explicit plain-prompt path
        /// fills this; goal/queue-drain starts send empty.
        attachments: Vec<crate::store::PendingAttachment>,
        /// Gateway attachment cap SNAPSHOTTED ON THE UI THREAD at
        /// submit (0 = unknown → the client safety ceiling applies).
        /// Signals are UI-thread-stamped — a `max_attachment_bytes`
        /// read inside the worker's upload loop PANICS the runner
        /// (verify-pass NEW-1, probe-confirmed), so the value must
        /// ride the command.
        attachment_cap: u64,
    },
    /// Probe the session for a live run and attach to it if one exists —
    /// after REHYDRATING the session's prior turns from their run ledgers
    /// (quit/crash must come back to the same transcript).
    ProbeAttach {
        session_id: String,
        /// How many prior turns to replay in full detail (0 = none).
        replay_turns: usize,
    },
    /// `/history` — stream a PREVIOUS bloc of session turns and prepend
    /// them to the transcript (laurent's ruling: last bloc at boot,
    /// older history rapidly on request). `before` = created_at of the
    /// oldest already-restored turn (the store's history cursor).
    LoadHistory {
        session_id: String,
        before: String,
        count: usize,
    },
    /// `/sessions` discovery: one `/runs` listing, grouped by
    /// `session_id` into [`crate::store::SessionRow`]s. At the gesture
    /// (open + `r`), never polled.
    LoadSessions {
        limit: u32,
    },
    /// `/status` server-truth probe: one `get_run`, result posted into
    /// `store.run_status_probe` (review P2-5 — client phase vs gateway
    /// status divergence, inspectable on demand).
    ProbeRunStatus {
        run_id: String,
    },
    /// Picker stage 3: probe one model's reasoning capability (async —
    /// the modal renders live rows from `store.reasoning_probe`).
    ProbeModelReasoning {
        provider: String,
        model: String,
    },
    ProbeModelExecution {
        provider: String,
        model: String,
    },
    /// Pause the active run tree durably (gateway `pause` command).
    Pause {
        run_id: String,
    },
    /// Resume a PAUSED run tree (distinct from answering a wait).
    ResumePaused {
        run_id: String,
    },
    /// Ask the agent to CONCLUDE now — the gateway `conclude` command.
    /// Between pause (freeze) and cancel (throw away), this is how a turn
    /// ends well: the loop stops reasoning at its next boundary and answers
    /// from what it already has. Server-side verb, so an operator can send
    /// it from this TUI, AbstractObserver, the console or a chat bridge and
    /// the run behaves identically.
    Conclude {
        run_id: String,
        note: String,
    },
    Follow {
        root_run_id: String,
        run_id: String,
    },
    Resume {
        run_id: String,
        wait_key: String,
        payload: Value,
        approved: Option<bool>,
        restore: Box<PendingWait>,
    },
    Steer {
        run_id: String,
        text: String,
    },
    Cancel {
        run_id: String,
    },
    FetchImage {
        run_id: String,
        artifact_id: String,
    },
    /// Fetch an OFFLOADED final answer (outputs >256 KB persist as
    /// `{"$artifact": id}` — the runtime's ledger offloader) and swap the
    /// placeholder card for the real words. The turn already concluded;
    /// a failed fetch labels the card honestly.
    FetchAnswer {
        run_id: String,
        artifact_id: String,
    },
    /// Load a LOCAL file's preview body (`/attach preview`, `p` in the
    /// attachment manager). Read + decode happen on a dedicated thread,
    /// never on this loop: a 100 MP JPEG decode behind a live Start
    /// would be a visible stall. `seq` is the staleness guard — the
    /// result applies only while it still names the open preview.
    LoadPreview {
        seq: u64,
        path: String,
    },
    /// `/files` (§W): fetch the run's workspace facts (once per run) and
    /// the listing of `dir` into `store.files`.
    LoadWorkspaceFiles {
        run_id: String,
        dir: String,
        with_info: bool,
    },
    /// `/files` Enter on a file: fetch (at most the preview's cap of) its
    /// bytes from the gateway and decode on a worker thread into
    /// `store.preview` — same modal and staleness guard as `LoadPreview`.
    LoadWorkspacePreview {
        seq: u64,
        run_id: String,
        path: String,
        name: String,
        size: Option<u64>,
    },
    /// A click on a picture in the transcript: fetch that artifact again
    /// from the gateway and decode it at the PREVIEW ceiling into
    /// `store.preview` (the in-feed bitmap is cut down for a 14-row
    /// block; a window as large as the terminal wants more pixels). Same
    /// modal and staleness guard as `LoadPreview`.
    LoadArtifactPreview {
        seq: u64,
        run_id: String,
        artifact_id: String,
        name: String,
    },
    /// The answer landed: stop following helper subruns (wrapper bundles can
    /// keep status-watcher subflows polling long after the agent finished).
    StopFollows,
    /// Fetch `/discovery/capabilities` once (boot; `/resources` re-sends
    /// while the store still holds None) — fills `store.host_contracts`,
    /// the gate for the whole `/resources` surface.
    LoadCapabilities,
    /// Fetch `/host/state` (SLOW by contract): modal open + explicit
    /// refresh only — no polling lane exists for it on purpose.
    LoadHostState,
    /// Unload one resident model (admin). HTTP 409 `model_locked` is a
    /// refusal, not an error: the notice offers force/unlock.
    UnloadModel {
        provider: String,
        model: String,
        force: bool,
    },
    /// Lock a model resident (admin).
    LockModel {
        provider: String,
        model: String,
    },
    /// Release a residency lock (admin).
    UnlockModel {
        provider: String,
        model: String,
    },
    /// Probe `/models/context_estimate` for one route; the answer lands
    /// in `store.host_estimate` for the `/resources` inline result line.
    EstimateContext {
        provider: String,
        model: String,
        context_length: Option<u64>,
    },
    /// Start the `/gpu` meter poller (its OWN thread — `gateway::gpu`;
    /// the command exists because the client lives on this loop).
    GpuEnable,
    /// Stop the `/gpu` meter poller (generation bump; stale posts no-op).
    GpuDisable,
    // -- entity collaboration lane (threads spawned per command; the
    // -- runner loop is never blocked behind a slow entity read) ----------
    /// Refresh the entity roster (async; last-good roster stays cached).
    LoadEntities,
    /// Load one entity's identity card (async, cached in the store).
    LoadEntityCard {
        name: String,
    },
    /// Open (or adopt via structured 409 → `GET /visit`) a visit.
    EntityOpen {
        name: String,
    },
    /// Send one visit turn on its own thread (600s read; recovery loop on
    /// timeout). Stale results are dropped by the convo/run/epoch guard.
    EntityTurn {
        name: String,
        run_id: String,
        epoch: u64,
        text: String,
    },
    /// One FLOW-BRAIN turn (summon-per-prompt of the entity-chat flow):
    /// summon → poll to terminal → guarded fold. No run identity at send
    /// time — the epoch is the staleness guard (`convo::guard_flow`).
    EntityFlowTurn {
        name: String,
        session_id: String,
        epoch: u64,
        text: String,
    },
    /// Close a visit with closed_by=operator (+ reflection render).
    EntityClose {
        name: String,
        run_id: String,
        epoch: u64,
        reason: String,
    },
    /// Leave a task in the entity's durable task inbox (works asleep).
    EntityTask {
        name: String,
        title: String,
    },
    /// Ensure the ONE conversation poller thread is running.
    PollConvos,
    /// `@entity` mentions of one message (2026-11-08): one
    /// `POST /sessions/{session_id}/mentions` per call, in order, each
    /// after the previous answered (`gateway::mentions`). Sent AFTER the
    /// person's own turn on this channel, so the start (or steer) has
    /// reached the gateway before the first mention does.
    Mentions {
        session_id: String,
        /// The message as typed, chips spelled `@name`.
        text: String,
        /// The composer's raw draft (chips as markers): what a 503 puts
        /// back into the composer (with only the unsent chips left chips).
        draft: String,
        /// Every chip of `draft` in text order (`mention::chips`).
        chips: Vec<crate::mention::MentionCall>,
        /// The same words started an agent turn just before this command
        /// (`Cmd::Start`): each call names that turn as `repeat_of`, so
        /// clients show the words once. False for a steer or a refused
        /// start.
        repeat_turn: bool,
        /// A resend of a stopped chain: the turn its words repeat, as
        /// first sent (wins over `repeat_turn`; no Start went out).
        repeat_of: Option<String>,
        /// A resend of a stopped chain: the key its calls were first sent
        /// with (their `mention_id`s, so the gateway answers each once).
        /// None for a new message: the runner takes
        /// `mention::message_key(repeat_of)`.
        message: Option<String>,
        calls: Vec<crate::mention::MentionCall>,
    },
    /// `/automations` lane: every action runs on its own thread
    /// (`gateway::automations`), results land in `store.automations`.
    Automations(crate::gateway::automations::AutoCmd),
    /// Settings rail + conversations board lane (`gateway::rail`, R7.3).
    Rail(crate::gateway::rail::RailCmd),
    /// Workspace choosers lane (`gateway::workspaces`, R14.4).
    Workspaces(crate::gateway::workspaces::WsCmd),
    /// The account's default workflow (`gateway::preferences`, R17.1).
    AccountPrefs(crate::gateway::preferences::PrefCmd),
    /// The ambient automation attention read (`gateway::automations`,
    /// R17.1): the list + the definitions whose revision changed.
    AutomationAttention {
        known: Vec<(String, u64)>,
    },
    /// Follow the person's event stream (backlog 1047); a newer one
    /// retires the older follower.
    FollowEvents,
    Shutdown,
}

fn workspace_preflight_note(policy_response: &Value, opts: &StartOpts) -> Option<String> {
    let policy = policy_response.get("policy").unwrap_or(policy_response);
    if policy.get("target").and_then(Value::as_str).unwrap_or("") != "server" {
        return None;
    }
    let overrides = policy
        .get("client_workspace_scope_overrides")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mounts: Vec<String> = policy
        .get("mounts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(Value::as_str))
                .filter(|name| !name.trim().is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let requested_mode = opts
        .workspace_mode
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty());
    let requested_scope = opts
        .workspace_root
        .as_deref()
        .is_some_and(|r| !r.trim().is_empty())
        || requested_mode.is_some()
        || opts.workspace_allowed.iter().any(|p| !p.trim().is_empty());
    let all_except_allowed = policy
        .get("allowed_access_modes")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.iter().any(|m| m.as_str() == Some("all_except_ignored")));

    let base = if mounts.is_empty() {
        "gateway default workspace only".to_string()
    } else {
        format!(
            "gateway default workspace + extra allowed workspaces [{}]",
            mounts.join(", ")
        )
    };
    if overrides {
        let scope_part = if requested_scope {
            "this run may use its requested client workspace scope"
        } else {
            "gateway will honor client-declared workspace scope when a run requests it"
        };
        let grants = if mounts.is_empty() {
            String::new()
        } else {
            format!(" Extra allowed workspaces: {}.", mounts.join(", "))
        };
        Some(format!(
            "workspace access policy: launch-folder trust ON — {scope_part}.{grants}"
        ))
    } else {
        let mut note = format!("workspace access policy: launch-folder trust OFF — {base}");
        if requested_mode == Some("all_except_ignored") && !all_except_allowed {
            note.push_str("; requested access mode `all_except_ignored` is unavailable here");
        } else if requested_scope {
            note.push_str("; this run cannot widen its scope from the client side");
        }
        Some(note)
    }
}

/// Should the preflight note be PRINTED for this run? The policy is a
/// property of the gateway + this run's declared scope, not of the
/// prompt: re-stating it above every single message was pure noise (the
/// header already carries the live access mode). It is announced on the
/// first run of a session, and again only when the sentence itself
/// CHANGES — a policy that flips mid-session is news and must not be
/// swallowed by the dedup. `last` is the runner-thread memo, updated in
/// place when the note earns its line.
/// Record the gateway's same-machine verdict. When it CHANGES whether this
/// folder is sent (auto preference, no explicit root), say so once.
pub(crate) fn learn_same_machine(store: &Store, same: bool) {
    let before = store.gateway_same_machine.get_untracked();
    if before == Some(same) {
        return;
    }
    store.gateway_same_machine.set(Some(same));
    if before.is_none()
        && store.send_local_workspace.get_untracked()
            == crate::workspace_files::SendLocalWorkspace::Auto
        && !store.workspace_explicit.get_untracked()
    {
        store.notify(same_machine_notice(
            same,
            store.workspace_candidate.get_untracked().as_deref(),
        ));
    }
}

/// The one-line same-machine notice — truthful about WHICH folder, if
/// any, the next turn sends (E2E N2: with `--no-workspace` it used to say
/// "your folder is sent"). A launch folder missing on disk is still sent
/// as named (the send rule does not change), and the notice says it is
/// missing rather than implying a working folder.
pub fn same_machine_notice(same: bool, candidate: Option<&str>) -> String {
    match (same, candidate) {
        (_, None) => format!(
            "the gateway reports it runs on {} — no folder is sent as the workspace (--no-workspace); the agent works in a gateway-side session folder",
            if same { "this machine" } else { "another machine" }
        ),
        (true, Some(p)) if !std::path::Path::new(p).is_dir() => format!(
            "the gateway reports it runs on this machine, but the launch folder {p} does not exist here — it is still sent as named; pass --workspace <folder> to name an existing one"
        ),
        (true, Some(p)) => format!(
            "the gateway reports it runs on this machine — {p} is sent as the workspace from the next turn"
        ),
        (false, Some(_)) => {
            "the gateway reports it runs on another machine — your folder is not sent as the workspace".into()
        }
    }
}

fn announce_workspace_note(
    last: &mut Option<(String, String)>,
    session_id: &str,
    note: &str,
) -> bool {
    if last
        .as_ref()
        .is_some_and(|(sid, prev)| sid == session_id && prev == note)
    {
        return false;
    }
    *last = Some((session_id.to_string(), note.to_string()));
    true
}

/// Queue the FETCH effects a REHYDRATION fold produced (offloaded-answer
/// and image fetches for restored placeholders). `FollowRun` is ignored
/// BY CONTRACT here: rehydration decides stream membership itself from
/// the bundle's ledger set — only the live stream path (`
/// apply_stream_records`) turns `FollowRun` into `Cmd::Follow`. This
/// block was spelled verbatim at both rehydration sites (probe + attach).
fn send_fetch_effects(tx: &Sender<Cmd>, effects: Vec<FoldEffect>) {
    for fx in effects {
        match fx {
            FoldEffect::FetchImage {
                run_id,
                artifact_id,
            } => {
                let _ = tx.send(Cmd::FetchImage {
                    run_id,
                    artifact_id,
                });
            }
            FoldEffect::FetchAnswer {
                run_id,
                artifact_id,
            } => {
                let _ = tx.send(Cmd::FetchAnswer {
                    run_id,
                    artifact_id,
                });
            }
            FoldEffect::FollowRun(_) => {}
        }
    }
}

struct Runner {
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    tx: Sender<Cmd>,
    /// Stop flags for every live stream thread (flipped on new run/quit);
    /// the bool marks the root stream, which outlives `StopFollows`.
    stream_stops: Vec<(bool, Arc<AtomicBool>)>,
    /// Catalog-declared agent workflow ids (lane-1 fold contract,
    /// `Fold::set_agent_workflows`): parsed at catalog load and RETAINED
    /// here because rehydration builds fresh Folds worker-side — they
    /// need the declaration too, and the runner thread must never read
    /// UI-thread signals to recover it. Empty until the catalog loads
    /// (the fold degrades gracefully — structural id contract still binds).
    agent_workflow_ids: Vec<String>,
    /// Catalog-declared GOAL workflow ids (`abstractcode.goal.v1`, the
    /// run-facing form): the attach probe recognises a session's live
    /// goal run by them. Retained here for the same reason as
    /// `agent_workflow_ids` (no UI-signal reads on this thread).
    goal_workflow_ids: Vec<String>,
    /// Consecutive status-less probe/catalog failures (the `Conn::Down`
    /// persistence evidence — see `marks_gateway_down`). Reset by any
    /// successful gateway answer on this thread, HTTP errors included.
    soft_failures: u32,
    /// Catalog self-heal state (the F1 lesson under the new Down policy):
    /// with soft failures no longer flipping the orb, the UI's Down→Ok
    /// edge can't be the only reload trigger — a boot whose catalog load
    /// timed out against a busy gateway would sit with an EMPTY catalog
    /// and a green orb forever. The probe re-issues the load whenever the
    /// gateway answers while a previously ATTEMPTED load never succeeded,
    /// replaying the last requested workflow preference.
    catalog_attempted: bool,
    catalog_loaded: bool,
    catalog_preference: (Option<String>, Option<String>),
    /// The raw `--workflow` string, when the operator gave one on the COMMAND
    /// LINE. `None` for a prefs-driven selection — only an explicit request
    /// earns a mismatch refusal (a saved preference degrading to the default
    /// is the interactive contract).
    requested_workflow: Option<String>,
    /// `(session_id, note)` of the last workspace preflight note actually
    /// printed — the dedup memo for `announce_workspace_note`.
    last_workspace_note: Option<(String, String)>,
    /// The boot "workspace: gateway-managed" notice was posted (once).
    workspace_notice_posted: bool,
    /// The gateway's same-machine verdict was asked for (once).
    same_machine_probed: bool,
    /// `(session_id, run_id)` of the last `Cmd::Start` that started a run;
    /// None while a start is in flight or after one failed. A message's
    /// `@entity` mentions name it as `repeat_of`.
    last_start: Option<(String, String)>,
    /// One `@entity` mention chain at a time per session.
    mention_lanes: crate::gateway::mentions::MentionLanes,
}

/// The key of a message's mention calls (each call's `mention_id`): a
/// resend's own (as first sent), else `mention::message_key(repeat_of)`.
fn mention_message(message: Option<String>, repeat_of: Option<&str>) -> String {
    message
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| crate::mention::message_key(repeat_of))
}

/// The `repeat_of` of a message's mention calls: the run its words just
/// started in this session, when they started one.
fn repeat_of_turn(
    last_start: &Option<(String, String)>,
    session_id: &str,
    repeat_turn: bool,
) -> Option<String> {
    last_start
        .as_ref()
        .filter(|(session, _)| repeat_turn && session == session_id)
        .map(|(_, run_id)| run_id.clone())
}

pub fn spawn(
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    tx: Sender<Cmd>,
    rx: Receiver<Cmd>,
    requested_workflow: Option<String>,
) -> std::thread::JoinHandle<()> {
    let panic_wake = wake.clone();
    std::thread::Builder::new()
        .name("gateway-runner".into())
        .spawn(move || {
            // Panic surfacing (the 0.2.0 worker discipline): a dead
            // command loop must say so on screen, never freeze silently.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let mut runner = Runner {
                    client,
                    wake,
                    store,
                    tx,
                    stream_stops: Vec::new(),
                    agent_workflow_ids: Vec::new(),
                    goal_workflow_ids: Vec::new(),
                    soft_failures: 0,
                    catalog_attempted: false,
                    catalog_loaded: false,
                    catalog_preference: (None, None),
                    requested_workflow,
                    last_workspace_note: None,
                    workspace_notice_posted: false,
                    same_machine_probed: false,
                    last_start: None,
                    mention_lanes: Default::default(),
                };
                while let Ok(cmd) = rx.recv() {
                    if matches!(cmd, Cmd::Shutdown) {
                        runner.stop_streams();
                        crate::gateway::entities::stop_poller();
                        crate::gateway::gpu::stop();
                        break;
                    }
                    runner.handle(cmd);
                }
            }));
            if let Err(payload) = result {
                let msg = panic_text(payload.as_ref());
                panic_wake.post(move || apply_worker_death(&store, &msg));
            }
        })
        .expect("spawn gateway-runner thread")
}

/// UI-thread application of a dead gateway worker (the runner loop
/// panicked): error card + notice + honest phase — and the history
/// lanes' in-flight flags reset. A panic mid `ProbeAttach`/`LoadHistory`
/// otherwise left `restoring`/`history_loading` armed forever: the idle
/// strip kept claiming "restoring…"/"streaming earlier history…",
/// `/history` and the scroll-top auto-loader died silently on the
/// in-flight guard, and the stub stayed frozen on "streaming N of M…".
/// Extracted (the `apply_start_binding` pattern) so the reset is
/// testable without panicking a live runner thread.
pub(crate) fn apply_worker_death(store: &Store, msg: &str) {
    store.fold.update(|f| {
        f.push_item(Item::Error {
            text: format!("gateway worker died: {msg} — restart the app to reconnect"),
        })
    });
    store.notify("gateway worker died — restart the app");
    // Degrade honestly: no command loop means no pause/
    // cancel/steer can be delivered — a spinner claiming
    // otherwise would lie (adversary finding 10). The run
    // itself continues durably server-side.
    store.phase.set(Phase::Idle);
    // History lanes tell the truth too: nothing can ever flip these
    // back once the command loop is gone.
    store.restoring.set(false);
    store.restore_progress.set(None);
    // Nothing can retry once the command loop is gone, so a "retrying
    // when the gateway answers" notice would be a forever-lie.
    store.restore_failed.set(None);
    if store.history_loading.get_untracked() {
        store.history_loading.set(false);
        let older = store.older_turns.get_untracked();
        store.fold.update(|f| restore_history_stub(f, older));
    }
}

/// How many sessions' prompts the board fetches (one request each).
/// Sized to a screenful plus a scroll's worth: enough that what you
/// look at is labeled, small enough that opening `/sessions` against a
/// gateway with hundreds of sessions is not a request storm.
const SESSION_PROMPT_MAX: usize = 40;
/// Prompts land in batches this size, so the board fills progressively
/// rather than after the last fetch.
const SESSION_PROMPT_BATCH: usize = 8;

/// Fold `/runs` summaries into one row per session, newest first.
///
/// PURE over the gateway's own JSON so it is testable without a
/// gateway, and so the state rule lives in one readable place: a
/// session is as LIVE as its liveliest run — waiting outranks running
/// outranks failed — because that is the order in which a session
/// wants a human. (There is no Paused rung: the listing hardcodes
/// `paused: false`, so it could never be derived. See `SessionState`.) A run whose status the gateway did
/// not report contributes nothing rather than a guess.
pub(crate) fn fold_session_rows(items: &[Value]) -> Vec<crate::store::SessionRow> {
    use crate::store::{SessionRow, SessionState};
    // AbstractNote's background work is not a conversation: a session
    // whose ROOT turn (the oldest listed — the listing is newest-first,
    // so the last row seen) runs an `abstractnote` workflow is left out
    // (`conversations::is_notes_run`).
    let mut root_is_notes: std::collections::HashMap<&str, bool> = std::collections::HashMap::new();
    for run in items {
        if let Some(sid) = run.get("session_id").and_then(Value::as_str) {
            root_is_notes.insert(sid.trim(), crate::conversations::is_notes_run(run));
        }
    }
    let mut out: Vec<SessionRow> = Vec::new();
    for run in items {
        if run
            .get("session_id")
            .and_then(Value::as_str)
            .and_then(|sid| root_is_notes.get(sid.trim()))
            == Some(&true)
        {
            continue;
        }
        let sid = run
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if sid.is_empty() {
            continue; // a run with no session is not a session row
        }
        // `paused` is deliberately NOT read: the listing hardcodes it
        // false (see `SessionState`'s note), so a Paused branch would
        // be a dead arm whose absent-input case silently passes.
        let state = match run.get("status").and_then(Value::as_str).unwrap_or("") {
            "waiting" => SessionState::Waiting,
            "running" => SessionState::Running,
            "failed" | "cancelled" => SessionState::Failed,
            "completed" => SessionState::Done,
            // An unreported or unrecognized status is NOT a verdict —
            // rendering it as "done" told the operator that a live
            // session had finished (adversarial review, D3).
            _ => SessionState::Unknown,
        };
        // `updated_at`, not `created_at`: the gateway PAGES by
        // `updated_at DESC` (`storage/base.py:54` and both stores), so
        // sorting by creation put a session touched a minute ago BELOW
        // one created today and long dead (adversarial review, D7).
        let at = run
            .get("updated_at")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| run.get("created_at").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let run_id = run
            .get("run_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let tools = run.get("tool_calls").and_then(Value::as_u64);
        match out.iter_mut().find(|r| r.id == sid) {
            Some(row) => {
                row.turns += 1;
                row.tools = row.tools.zip(tools).map(|(a, b)| a + b);
                if state.rank() < row.state.rank() {
                    row.state = state;
                }
                if at > row.last_at {
                    row.last_at = at;
                }
                // The listing is newest-first, so the LAST run seen for
                // a session is its oldest — its first turn, whose
                // prompt is the session's opening words.
                if !run_id.is_empty() {
                    row.first_run = run_id;
                }
            }
            None => out.push(SessionRow {
                id: sid,
                state,
                last_at: at,
                turns: 1,
                first_run: run_id,
                prompt: None,
                tools,
            }),
        }
    }
    // Newest first by the SAME field the gateway paged on, so the
    // board's order matches the page's membership.
    out.sort_by(|a, b| b.last_at.cmp(&a.last_at));
    out
}

/// A restore failed: record it as an EPHEMERAL condition.
///
/// Extracted so the choice itself is testable (the `apply_worker_death`
/// pattern): what matters is not only the text but that the fold is NOT
/// touched. The previous shape pushed an `Item::Error`, which made a
/// transient fault a permanent transcript entry that outlived the
/// reconnection fixing it. If this helper ever stops being called, the
/// `dead_code` lint says so — which is exactly how the last silent
/// mis-wiring in this file was caught.
/// Takes the ERROR, not a string: the URL-free choice belongs here,
/// not at the call site. Handed a `String`, a caller could pass
/// `GwError`'s Display — which carries the request URL — and nothing
/// would catch it (measured: that sabotage survived a green suite).
pub(crate) fn apply_restore_failure(store: &Store, e: &crate::gateway::GwError) {
    store.restore_failed.set(Some(e.compact_reason()));
    // A refused credential is not a transient fault: the strip says "not
    // signed in" (signed_out wins over this notice), and the restore is
    // retried by the self-heal edge once a probe is accepted again.
    if crate::signin::refuses_credential(e) {
        store.signed_out.set_if_changed(Some(e.compact_reason()));
    }
}

/// Best-effort extraction of a panic payload's message.
pub(crate) fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

impl Runner {
    fn stop_streams(&mut self) {
        for (_, stop) in self.stream_stops.drain(..) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn stop_follow_streams(&mut self) {
        self.stream_stops.retain(|(is_root, stop)| {
            if !is_root {
                stop.store(true, Ordering::Relaxed);
            }
            *is_root
        });
    }

    fn post(&self, f: impl FnOnce() + Send + 'static) {
        self.wake.post(f);
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Shutdown => unreachable!("handled by the loop"),
            Cmd::Probe => self.probe(),
            Cmd::LoadCatalog {
                preferred_bundle,
                preferred_flow,
            } => self.load_catalog(preferred_bundle, preferred_flow),
            Cmd::LoadTools => self.load_tools(),
            Cmd::LoadAccount => self.load_account(),
            Cmd::AssistantAsk {
                scope,
                session,
                operation,
                question,
                corpus,
                context,
            } => crate::runner_docs::ask(
                self.client.clone(),
                self.wake.clone(),
                scope.chat(self.store),
                session,
                operation,
                question,
                crate::docs_chat::QuestionReference {
                    corpus,
                    conversation: context,
                },
            ),
            Cmd::LoadSkills => self.load_skills(),
            Cmd::LoadMcp => self.load_mcp(),
            Cmd::LoadCacheInfo { provider, model } => self.load_cache_info(provider, model),
            Cmd::Start {
                prompt,
                flow_id,
                bundle_id,
                session_id,
                opts,
                attachments,
                attachment_cap,
            } => self.start_run(
                prompt,
                flow_id,
                bundle_id,
                session_id,
                *opts,
                attachments,
                attachment_cap,
            ),
            Cmd::ProbeAttach {
                session_id,
                replay_turns,
            } => self.probe_attach(&session_id, replay_turns),
            Cmd::LoadHistory {
                session_id,
                before,
                count,
            } => self.load_history(&session_id, &before, count),
            Cmd::LoadSessions { limit } => {
                spawn_load_sessions(self.client.clone(), self.wake.clone(), self.store, limit)
            }
            Cmd::ProbeRunStatus { run_id } => self.probe_run_status(run_id),
            Cmd::ProbeModelReasoning { provider, model } => {
                self.probe_model_reasoning(provider, model)
            }
            Cmd::ProbeModelExecution { provider, model } => {
                let payload = self
                    .client
                    .model_capabilities(&provider, &model)
                    .unwrap_or_else(|error| serde_json::json!({"error": error.to_string()}));
                let store = self.store;
                self.post(move || store.execution_probe.set(Some((provider, model, payload))));
            }
            Cmd::Pause { run_id } => self.pause(run_id),
            Cmd::Conclude { run_id, note } => self.conclude(run_id, note),
            Cmd::ResumePaused { run_id } => self.resume_paused(run_id),
            Cmd::Follow {
                root_run_id,
                run_id,
            } => self.spawn_stream(root_run_id, run_id, false),
            Cmd::Resume {
                run_id,
                wait_key,
                payload,
                approved,
                restore,
            } => self.resume(run_id, wait_key, payload, approved, *restore),
            Cmd::Steer { run_id, text } => self.steer(run_id, text),
            Cmd::Cancel { run_id } => self.cancel(run_id),
            Cmd::FetchImage {
                run_id,
                artifact_id,
            } => self.fetch_image(run_id, artifact_id),
            Cmd::FetchAnswer {
                run_id,
                artifact_id,
            } => self.fetch_answer(run_id, artifact_id),
            Cmd::LoadPreview { seq, path } => self.load_preview(seq, path),
            Cmd::LoadWorkspaceFiles {
                run_id,
                dir,
                with_info,
            } => self.load_workspace_files(run_id, dir, with_info),
            Cmd::LoadWorkspacePreview {
                seq,
                run_id,
                path,
                name,
                size,
            } => self.load_workspace_preview(seq, run_id, path, name, size),
            Cmd::LoadArtifactPreview {
                seq,
                run_id,
                artifact_id,
                name,
            } => self.load_artifact_preview(seq, run_id, artifact_id, name),
            Cmd::LoadCapabilities => self.load_capabilities(),
            Cmd::LoadHostState => self.load_host_state(),
            Cmd::UnloadModel {
                provider,
                model,
                force,
            } => self.unload_model(provider, model, force),
            Cmd::LockModel { provider, model } => self.lock_model(provider, model, true),
            Cmd::UnlockModel { provider, model } => self.lock_model(provider, model, false),
            Cmd::EstimateContext {
                provider,
                model,
                context_length,
            } => self.estimate_context(provider, model, context_length),
            Cmd::StopFollows => self.stop_follow_streams(),
            // GPU meter lane: the poller runs on its own thread (a
            // metrics read must never starve Probe/Start on this loop).
            Cmd::GpuEnable => {
                crate::gateway::gpu::start(self.client.clone(), self.wake.clone(), self.store);
            }
            Cmd::GpuDisable => crate::gateway::gpu::stop(),
            // Entity lane: every handler spawns its own thread inside
            // gateway::entities (a 30-600s entity read must never starve
            // Probe/Start behind it on this loop).
            Cmd::Rail(cmd) => {
                crate::gateway::rail::spawn(&self.client, self.wake.clone(), self.store, cmd)
            }
            Cmd::Workspaces(cmd) => {
                crate::gateway::workspaces::spawn(&self.client, self.wake.clone(), self.store, cmd)
            }
            Cmd::AccountPrefs(cmd) => {
                crate::gateway::preferences::spawn(&self.client, self.wake.clone(), self.store, cmd)
            }
            Cmd::FollowEvents => {
                crate::gateway::me_events::spawn_follower(
                    &self.client,
                    self.wake.clone(),
                    self.store,
                );
            }
            Cmd::AutomationAttention { known } => {
                crate::gateway::automations::spawn_attention(
                    &self.client,
                    self.wake.clone(),
                    self.store,
                    known,
                );
            }
            Cmd::Automations(cmd) => {
                crate::gateway::automations::spawn(
                    &self.client,
                    self.wake.clone(),
                    self.store,
                    cmd,
                );
            }
            Cmd::LoadEntities => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_load_entities(
                    client,
                    self.wake.clone(),
                    self.store,
                );
            }
            Cmd::LoadEntityCard { name } => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_load_card(
                    client,
                    self.wake.clone(),
                    self.store,
                    name,
                );
            }
            Cmd::EntityOpen { name } => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_open(
                    client,
                    self.wake.clone(),
                    self.store,
                    self.tx.clone(),
                    name,
                );
            }
            Cmd::EntityTurn {
                name,
                run_id,
                epoch,
                text,
            } => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_turn(
                    client,
                    self.wake.clone(),
                    self.store,
                    self.tx.clone(),
                    name,
                    run_id,
                    epoch,
                    text,
                );
            }
            Cmd::EntityFlowTurn {
                name,
                session_id,
                epoch,
                text,
            } => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_flow_turn(
                    client,
                    self.wake.clone(),
                    self.store,
                    self.tx.clone(),
                    name,
                    session_id,
                    epoch,
                    text,
                );
            }
            Cmd::EntityClose {
                name,
                run_id,
                epoch,
                reason,
            } => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_close(
                    client,
                    self.wake.clone(),
                    self.store,
                    name,
                    run_id,
                    epoch,
                    reason,
                );
            }
            Cmd::EntityTask { name, title } => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::spawn_task(
                    client,
                    self.wake.clone(),
                    self.store,
                    name,
                    title,
                );
            }
            Cmd::Mentions {
                session_id,
                text,
                draft,
                chips,
                repeat_turn,
                repeat_of,
                message,
                calls,
            } => {
                // The Start these words made ran just before on this
                // thread (commands are handled in order): its run id, when
                // it started in this session. A resend names its own.
                let repeat_of = repeat_of
                    .or_else(|| repeat_of_turn(&self.last_start, &session_id, repeat_turn));
                let message = mention_message(message, repeat_of.as_deref());
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::mentions::spawn_mentions(
                    client,
                    self.wake.clone(),
                    self.store,
                    &self.mention_lanes,
                    crate::gateway::mentions::MentionMessage {
                        session_id,
                        text,
                        draft,
                        chips,
                        repeat_of,
                        message,
                        calls,
                    },
                );
            }
            Cmd::PollConvos => {
                let client = crate::gateway::entities::client_for(&self.client);
                crate::gateway::entities::ensure_poller(client, self.wake.clone(), self.store);
            }
        }
    }

    fn probe(&mut self) {
        let store = self.store;
        match self.client.ping() {
            Ok(_) => {
                self.soft_failures = 0;
                self.post(move || {
                    store.conn.set_if_changed(Conn::Ok);
                    store.signed_out.set_if_changed(None);
                });
                self.heal_catalog_if_missing();
            }
            // Reachable, but the credential is refused: NOT SIGNED IN.
            // No catalog heal — re-sending loads a 401 already refused
            // is a retry loop no retry can fix (`signin` module doc).
            Err(e) if crate::signin::refuses_credential(&e) => {
                self.soft_failures = 0;
                let reason = e.compact_reason();
                self.post(move || {
                    store.conn.set_if_changed(Conn::Ok);
                    store.signed_out.set_if_changed(Some(reason));
                });
            }
            // An HTTP answer — any code — proves the gateway is REACHABLE
            // (the doctor's own rule): the orb claims connectivity, never
            // request health. Auth/server errors surface loudly on their
            // own lanes (catalog/tools toasts, stream refusals).
            Err(e) if e.status.is_some() => {
                self.soft_failures = 0;
                self.post(move || {
                    store.conn.set_if_changed(Conn::Ok);
                });
                self.heal_catalog_if_missing();
            }
            Err(e) => {
                self.soft_failures = self.soft_failures.saturating_add(1);
                if marks_gateway_down(&e, self.soft_failures, PROBE_DOWN_AFTER) {
                    let gone = e.is_gone();
                    let msg = e.to_string();
                    self.post(move || {
                        store.conn.set_if_changed(Conn::Down(msg, gone));
                    });
                }
                // else: one status-less blip (a timed-out ping against a
                // busy gateway) is not gone-evidence — keep the last state.
            }
        }
    }

    /// Re-issue the catalog/tools loads when the gateway answers but an
    /// ATTEMPTED catalog load never succeeded (see the field doc: soft
    /// failures no longer flip the orb, so the UI's Down→Ok self-heal
    /// cannot be the only reload path). Bounded: stops the moment a load
    /// succeeds; never fires before the boot's own load ran.
    fn heal_catalog_if_missing(&mut self) {
        heal_catalog_if_missing(
            &self.tx,
            self.catalog_attempted,
            self.catalog_loaded,
            &self.catalog_preference,
        );
    }

    fn load_catalog(&mut self, preferred_bundle: Option<String>, preferred_flow: Option<String>) {
        let store = self.store;
        // Heal bookkeeping (see `heal_catalog_if_missing`): remember the
        // requested preference so a probe-driven retry replays it.
        self.catalog_attempted = true;
        self.catalog_preference = (preferred_bundle.clone(), preferred_flow.clone());
        match self.client.list_bundles() {
            Ok(v) => {
                let workflows = agent_workflows_from_bundles(&v);
                // Goal catalog (disjoint interface): `/goal` lights up when
                // a goal bundle appears; zero entries = the honest dark
                // notice at dispatch (the bundle is flow-seat-owned).
                let goal_workflows = workflows_with_interface(&v, GOAL_INTERFACE_V1);
                // Lane-1 fold contract (`Fold::set_agent_workflows`): the
                // catalog's agent-interface entrypoint `workflow_id`s (the
                // run-facing `{bundle}@{version}:{flow}` form that spawn
                // records cite as `sub_workflow_id`). Declared into the
                // live fold below AND retained on the runner for the
                // fresh Folds rehydration builds worker-side.
                let agent_ids = agent_workflow_ids_from_bundles(&v);
                self.agent_workflow_ids = agent_ids.clone();
                self.goal_workflow_ids =
                    crate::discovery::workflow_ids_with_interface(&v, GOAL_INTERFACE_V1);
                // §D: the gateway's default for our interface, from the
                // `/bundles` envelope. No client fallback chain exists any
                // more — `None` here with no preference means "ask".
                let gateway_default = crate::discovery::served_default_workflow(
                    &v,
                    crate::discovery::AGENT_INTERFACE_V1,
                );
                let chosen = crate::discovery::choose_workflow(
                    &workflows,
                    preferred_bundle.as_deref(),
                    preferred_flow.as_deref(),
                    gateway_default.as_ref(),
                );
                // A saved explicit pick that no longer resolves degraded to
                // the gateway default: say so (the CLI lane's refusal is
                // `substitution` below).
                let stale_pref = match (&preferred_bundle, &chosen) {
                    (Some(b), Some(c)) if c.gateway_default && self.requested_workflow.is_none() => {
                        Some(format!(
                            "saved workflow '{}' is not on this gateway any more — using the gateway default ({})",
                            match &preferred_flow {
                                Some(f) => format!("{b}:{f}"),
                                None => b.clone(),
                            },
                            c.versioned_label()
                        ))
                    }
                    _ => None,
                };
                let default_reason = crate::discovery::served_default_unavailable_reason(
                    &v,
                    crate::discovery::AGENT_INTERFACE_V1,
                );
                let no_workflow = chosen.is_none().then(|| {
                    crate::discovery::no_default_workflow_message(workflows.len(), &default_reason)
                });
                // A workflow requested on the COMMAND LINE that resolved to
                // something else must say so. `choose_workflow` degrades to
                // basic-agent by design for the PREFS lane (a stale saved
                // preference falling back to the default is the interactive
                // contract), but headless `exec` refuses outright for an
                // explicit `--workflow`, and this lane used to accept the
                // substitution in silence — the operator asked for one agent
                // and watched a different one work, with only the header
                // wordmark as a tell. Deterministic orchestration needs the
                // mismatch stated.
                // BOOT LOAD ONLY. `/workflow` re-issues LoadCatalog with the
                // SAVED PREFS, not the CLI flag, so evaluating the flag again
                // on every picker open posted a false "not found" card for an
                // installed workflow, repeatedly, while `store.workflow` was
                // left untouched anyway.
                let first_load = !self.catalog_loaded;
                let substitution = self
                    .requested_workflow
                    .as_deref()
                    .filter(|_| first_load)
                    .and_then(|raw| {
                        // Nothing resolved at all still refuses by name
                        // (an empty workflow matches no request).
                        let none = crate::store::Workflow::default();
                        let c = chosen.as_ref().unwrap_or(&none);
                        let catalog = crate::discovery::all_entrypoints_from_bundles(&v);
                        crate::exec::explicit_workflow_mismatch_diagnosed(
                            raw, c, &workflows, &catalog,
                        )
                    });
                self.soft_failures = 0;
                self.catalog_loaded = true;
                self.post(move || {
                    if let Some(w) = chosen {
                        // Never clobber a user selection made while loading —
                        // but a "gateway default" selection FOLLOWS the
                        // gateway: a refresh re-resolves what it points at.
                        let (unset, following_default) = store
                            .workflow
                            .with(|cur| (cur.flow_id.is_empty(), cur.gateway_default));
                        if unset {
                            store.workflow.set(w);
                        } else if following_default {
                            if let Some(d) = gateway_default.clone() {
                                store.workflow.set_if_changed(d);
                            }
                        }
                    }
                    store.gateway_default_workflow.set(gateway_default);
                    store.gateway_default_reason.set(default_reason);
                    store.gateway_default_loaded.set(true);
                    if let Some(msg) = stale_pref {
                        store.notify(msg.clone());
                        store
                            .fold
                            .update(|f| f.push_item(crate::transcript::Item::Info { text: msg }));
                    }
                    // Loud: no default served and nothing picked. Boot only
                    // (a picker-driven refresh must not repeat the card).
                    if let Some(msg) = no_workflow.filter(|_| first_load && substitution.is_none())
                    {
                        store.notify("no agent workflow selected — /workflow");
                        store
                            .fold
                            .update(|f| f.push_item(crate::transcript::Item::Error { text: msg }));
                    }
                    // A refresh that changes the set says so (the open
                    // /workflow picker is a snapshot; see catalog_change_note).
                    if let Some(note) = store
                        .workflows
                        .with_untracked(|prev| catalog_change_note(prev, &workflows))
                    {
                        store.notify(note);
                    }
                    // Loud, and in the transcript rather than a toast that
                    // scrolls away: this changes WHAT RAN.
                    if let Some(msg) = substitution {
                        store.notify("requested workflow not available — see transcript");
                        store
                            .fold
                            .update(|f| f.push_item(crate::transcript::Item::Error { text: msg }));
                    }
                    store.workflows.set(workflows);
                    store.goal_workflows.set(goal_workflows);
                    store.fold.update(|f| f.set_agent_workflows(agent_ids));
                    store.conn.set_if_changed(Conn::Ok);
                });
            }
            Err(e) => {
                // The toast names the failed LOAD honestly (Display words
                // the evidence class); the orb flips only on gone-evidence
                // — a slow bundles read against a busy gateway used to
                // brand the whole app "unreachable".
                let gone = e.is_gone();
                let msg = e.to_string();
                let refused = crate::signin::refuses_credential(&e).then(|| e.compact_reason());
                self.post(move || {
                    if gone {
                        store.conn.set_if_changed(Conn::Down(msg.clone(), true));
                    }
                    // Not signed in: the status strip says so, with the
                    // way to sign in; a "catalog load failed" toast would
                    // only repeat it less usefully.
                    if let Some(reason) = refused {
                        store.signed_out.set_if_changed(Some(reason));
                        return;
                    }
                    store.notify(format!("catalog load failed: {msg}"));
                });
            }
        }
        // Providers/models power the /model picker; failure is non-fatal.
        if let Ok(v) = self.client.discovery_providers(true) {
            let providers = providers_from_discovery(&v);
            // Provider-endpoint profiles can come back with models:[] from
            // the bulk route (fixed gateway-side 2026-07-22; the per-provider
            // route always served them). Backfill through the gateway's own
            // per-provider route — REUSED, never re-derived — bounded so a
            // wall of dead endpoints cannot stall the boot sequence.
            let empty: Vec<String> = providers
                .iter()
                .filter(|p| p.models.is_empty())
                .map(|p| p.name.clone())
                .take(6)
                .collect();
            self.post(move || store.providers.set(providers));
            for name in empty {
                if let Ok(mv) = self.client.provider_models(&name) {
                    let models = models_from_provider_models(&mv);
                    if models.is_empty() {
                        continue;
                    }
                    let n = name.clone();
                    self.post(move || {
                        store.providers.update(|list| {
                            if let Some(p) = list.iter_mut().find(|p| p.name == n) {
                                p.models = models;
                            }
                        });
                    });
                }
            }
        }
        // What "gateway defaults" resolves to (the console's text route) —
        // display honesty for the header + /cache. Failure is non-fatal.
        if let Ok(v) = self.client.capability_defaults() {
            if let Some((provider, model)) = default_text_route(&v) {
                let (p, m) = (provider.clone(), model.clone());
                self.post(move || store.default_route.set((p, m)));
                // Probe cache capability for the default route so `/cache`
                // answers immediately (a route override re-probes).
                let _ = self.tx.send(Cmd::LoadCacheInfo { provider, model });
            }
        }
        // Workspace honesty: when the gateway clamps client workspace scopes
        // (the default posture), files land in a gateway-managed workspace,
        // not the launch directory — say so up front instead of letting the
        // first tool result surprise the user.
        if let Ok(v) = self.client.workspace_policy() {
            // Attachment size cap (client pre-check; 0 stays "unknown" —
            // the server 413 remains the authority).
            let cap = v
                .get("policy")
                .and_then(|p| p.get("max_attachment_bytes"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if cap > 0 {
                self.post(move || store.max_attachment_bytes.set(cap));
            }
            let overrides = v
                .get("policy")
                .and_then(|p| p.get("client_workspace_scope_overrides"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            // Boot only: `/workflow` re-runs this load, and repeating the
            // same notice on every picker open buried the transcript.
            if !overrides && !self.workspace_notice_posted {
                self.workspace_notice_posted = true;
                self.post(move || {
                    store.fold.update(|f| {
                        f.push_item(Item::Info {
                            text: "workspace: gateway-managed — files land in the gateway's workspace (details: /help)".into(),
                        })
                    });
                });
            }
        }
    }

    fn load_tools(&self) {
        let store = self.store;
        match self.client.discovery_tools() {
            Ok(v) => {
                let tools = tools_from_discovery(&v);
                self.post(move || {
                    store.tools.set(tools);
                    store.tools_error.set(String::new());
                });
            }
            Err(e) => {
                let msg = e.to_string();
                self.post(move || {
                    store.tools_error.set(msg.clone());
                    store.notify(format!("tool discovery failed: {msg}"));
                });
            }
        }
    }

    fn load_skills(&self) {
        let store = self.store;
        match self.client.skills() {
            Ok(v) => {
                let skills = skills_from_response(&v);
                let shelf = crate::discovery::skill_shelf_from_response(&v);
                self.post(move || {
                    store.skills_catalog.set(skills);
                    store.skills_shelf.set(Some(shelf));
                    store.skills_error.set(String::new());
                });
            }
            Err(e) => {
                let msg = e.to_string();
                self.post(move || store.skills_error.set(msg));
            }
        }
    }

    fn load_mcp(&self) {
        let store = self.store;
        match self.client.mcp_servers() {
            Ok(v) => {
                let (servers, note) = mcp_from_response(&v);
                let info = crate::entities::mcp_registry_info(&v);
                self.post(move || {
                    store.mcp_servers.set(servers);
                    store.mcp_note.set(note);
                    store.mcp_info.set(info);
                });
            }
            Err(e) => {
                let msg = e.to_string();
                self.post(move || store.mcp_note.set(format!("discovery failed: {msg}")));
            }
        }
    }

    /// `/discovery/capabilities` → `store.host_contracts` (the `/resources`
    /// gate). A 404 is a VERDICT (old gateway: contracts known-absent, the
    /// modal says "not supported"); a transient failure leaves `None`
    /// (still probing) — `/resources` re-sends this command on open while
    /// the store holds None, so a boot-time blip self-heals at the gesture.
    fn load_capabilities(&self) {
        let store = self.store;
        match self.client.discovery_capabilities() {
            Ok(v) => {
                let contracts = contracts_from_capabilities(&v);
                self.post(move || store.host_contracts.set(Some(contracts)));
            }
            Err(e) if e.status == Some(404) => {
                self.post(move || store.host_contracts.set(Some(HostContracts::default())));
            }
            Err(_) => {} // still unknown — never a fabricated verdict
        }
    }

    fn load_account(&self) {
        let store = self.store;
        let client = self.client.clone();
        let wake = self.wake.clone();
        spawn_host_thread("account-identity", wake.clone(), store, move || {
            let account = match client.account_identity() {
                Ok(v) => crate::store::AccountIdentity::from_response(&v),
                Err(e) => crate::store::AccountIdentity {
                    error: e.to_string(),
                    ..Default::default()
                },
            };
            wake.post(move || store.account.set(account));
        });
    }

    /// `/host/state` (modal open + `r` only) — OFF-LOOP: see
    /// [`spawn_load_host_state`].
    fn load_host_state(&self) {
        spawn_load_host_state(self.client.clone(), self.wake.clone(), self.store);
    }

    /// `POST /models/unload` — OFF-LOOP: see [`spawn_unload_model`].
    fn unload_model(&self, provider: String, model: String, force: bool) {
        spawn_unload_model(
            self.client.clone(),
            self.wake.clone(),
            self.store,
            provider,
            model,
            force,
        );
    }

    /// `POST /models/lock` / `/models/unlock` — OFF-LOOP: see
    /// [`spawn_lock_model`].
    fn lock_model(&self, provider: String, model: String, lock: bool) {
        spawn_lock_model(
            self.client.clone(),
            self.wake.clone(),
            self.store,
            provider,
            model,
            lock,
        );
    }

    /// `GET /models/context_estimate` — OFF-LOOP: see
    /// [`spawn_estimate_context`].
    fn estimate_context(&self, provider: String, model: String, context_length: Option<u64>) {
        spawn_estimate_context(
            self.client.clone(),
            self.wake.clone(),
            self.store,
            provider,
            model,
            context_length,
        );
    }

    fn load_cache_info(&self, provider: String, model: String) {
        let store = self.store;
        // The default route substitutes only when there is NO override at
        // all. A provider-only override ("ollama · provider default model")
        // must probe THAT provider — substituting the gateway default here
        // paired one route's verdict with another route's label (adversary
        // finding 5).
        let (provider, model) = if provider.is_empty() && model.is_empty() {
            match self
                .client
                .capability_defaults()
                .ok()
                .and_then(|v| default_text_route(&v))
            {
                Some(route) => route,
                None => return, // no override and no default route: nothing to probe
            }
        } else {
            (provider, model)
        };
        match self.client.prompt_cache_capabilities(&provider, &model) {
            Ok(v) => {
                let caps = v.get("capabilities").unwrap_or(&Value::Null);
                let info = CacheInfo {
                    provider,
                    model,
                    supported: caps
                        .get("supported")
                        .and_then(Value::as_bool)
                        .or_else(|| v.get("supported").and_then(Value::as_bool))
                        .unwrap_or(false),
                    mode: caps
                        .get("mode")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                };
                self.post(move || store.cache.set(Some(info)));
            }
            Err(_) => {
                // Honest unknown: leave/clear the probe rather than invent.
                self.post(move || store.cache.set(None));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_run(
        &mut self,
        prompt: String,
        flow_id: String,
        bundle_id: String,
        session_id: String,
        mut opts: StartOpts,
        mut attachments: Vec<crate::store::PendingAttachment>,
        attachment_cap: u64,
    ) {
        self.stop_streams();
        self.last_start = None;
        let store = self.store;
        if let Ok(v) = self.client.workspace_policy() {
            if let Some(note) = workspace_preflight_note(&v, &opts) {
                if announce_workspace_note(&mut self.last_workspace_note, &session_id, &note) {
                    self.post(move || {
                        store
                            .fold
                            .update(|f| f.push_item(Item::Info { text: note }))
                    });
                }
            }
        }
        // Upload pending attachments BEFORE the run exists (design §4.3:
        // custody stays with the UI until the run starts). Reuse refs
        // cached from a prior failed start of the SAME session — retry
        // never mints duplicate artifacts. ANY failure blocks the start:
        // silently sending without what the user attached is the lie.
        if !attachments.is_empty() {
            for item in attachments.iter_mut() {
                let cached = item
                    .uploaded
                    .as_ref()
                    .is_some_and(|(sid, _)| *sid == session_id);
                if cached {
                    continue;
                }
                item.uploaded = None; // a foreign-session ref is unusable
                                      // The Starting window names its work (visibility review
                                      // P1-3): a multi-second upload was a dead state — the
                                      // spinner moved, nothing else did. Cleared implicitly:
                                      // begin_run wipes activity when the run starts, and the
                                      // failure path replaces the strip via phase Idle.
                {
                    let label = format!(
                        "uploading {} ({})…",
                        item.name,
                        crate::paths::human_size(item.size)
                    );
                    self.post(move || store.fold.update(|f| f.activity = label));
                }
                // Stat-before-read belt: the attach-time pre-check saw
                // the file as it WAS — one grown past the cap (or the
                // safety ceiling when the cap is unknown) since then
                // must not buffer whole on this thread first. The cap
                // rode the command (UI-thread snapshot): reading the
                // signal HERE panics the worker (thread stamp — the
                // verify-pass NEW-1 P0).
                let ceiling = if attachment_cap > 0 {
                    attachment_cap
                } else {
                    crate::ui::attachments::CLIENT_SAFETY_CEILING_BYTES
                };
                let missing = || {
                    format!(
                        "{} no longer exists — remove it (/attach) or restore the file",
                        item.name
                    )
                };
                let outcome = std::fs::metadata(&item.path)
                    .map_err(|_| missing())
                    .and_then(|m| {
                        if m.len() > ceiling {
                            Err(format!(
                                "attachment upload refused: {} is now {} — over the {} limit — attachments kept; fix and resend",
                                item.name,
                                crate::paths::human_size(m.len()),
                                crate::paths::human_size(ceiling)
                            ))
                        } else {
                            std::fs::read(&item.path).map_err(|_| missing())
                        }
                    })
                    .and_then(|bytes| {
                        self.client
                            .upload_attachment(&session_id, &item.name, &bytes)
                            .map_err(|e| {
                                // Display form, NOT compact_reason: the
                                // gateway's 413 detail ("Attachment too
                                // large (N bytes > M bytes)") is the
                                // documented contract, and this card is
                                // user-facing only — Item::Error never
                                // folds into chat_messages, so the
                                // URL-in-label model-safety rule does
                                // not apply here.
                                format!(
                                    "attachment upload failed: {} — {e} — attachments kept; fix and resend",
                                    item.name
                                )
                            })
                    });
                match outcome {
                    Ok(r) => item.uploaded = Some((session_id.clone(), r)),
                    Err(msg) => {
                        // Cache successful siblings back (by path — the
                        // user may have edited chips mid-flight), revert
                        // the phase, keep custody. SESSION-GUARDED like
                        // both terminal siblings (apply_start_binding /
                        // apply_start_failure): uploads can hold this
                        // thread ~30s/file — a /new + fresh submit in
                        // that window must not eat the OLD failure's
                        // error card or have its Starting phase flipped
                        // back to Idle (double-start window; the
                        // stale-closure currency rule, 2026-07-21).
                        let done = attachments.clone();
                        let started_session = session_id.clone();
                        self.post(move || {
                            if store.session_id.with_untracked(|s| *s != started_session) {
                                store.notify(format!(
                                    "an attachment upload from the previous session failed late: {msg}"
                                ));
                                return;
                            }
                            merge_cached_refs(&store, &done);
                            store.phase.set(crate::store::Phase::Idle);
                            store.fold.update(|f| {
                                // The "uploading …" activity dies with the
                                // attempt — it would otherwise resurface in
                                // the NEXT submit's Starting window
                                // (begin_run clears activity only once the
                                // run actually starts).
                                f.activity.clear();
                                f.push_item(Item::Error { text: msg.clone() })
                            });
                        });
                        return;
                    }
                }
            }
            opts.attachments = attachments
                .iter()
                .filter_map(|a| a.uploaded.as_ref().map(|(_, r)| r.clone()))
                .collect();
        }
        let input = build_input_data(&prompt, &opts);
        let bundle = if bundle_id.trim().is_empty() {
            None
        } else {
            Some(bundle_id.as_str())
        };
        // The message mentioned entities: they answer for themselves, and the
        // agent may say nothing (no "without a readable final answer" line).
        let entities_answer = crate::mention::names_an_entity(&opts.mentions);
        match self
            .client
            .start_run(&flow_id, bundle, Some(&session_id), input, &opts.mentions)
        {
            Ok(started) if !started.agent_addressed => {
                // The chips named entities and not the agent (`agent:
                // "not_addressed"`): no agent run started. `turn_id` is the
                // person's turn the gateway recorded, which the mentions name
                // as `repeat_of`; nothing streams, nothing is bound.
                self.last_start = Some((session_id.clone(), started.turn().to_string()));
                let tx = self.tx.clone();
                let started_session = session_id.clone();
                let sent = attachments.clone();
                self.post(move || {
                    let current = store.session_id.with_untracked(|s| s == &started_session);
                    apply_unaddressed_start(&store, &started_session);
                    if current && !sent.is_empty() {
                        clear_sent_attachments(&store, &tx, &sent);
                    }
                });
            }
            Ok(started) => {
                let run_id = started.run_id;
                self.last_start = Some((session_id.clone(), run_id.clone()));
                let rid = run_id.clone();
                let tx = self.tx.clone();
                let started_session = session_id.clone();
                let sent = attachments.clone();
                // What the gateway says it ran (§D `resolved_workflow`)
                // reaches the HEADER through the workflow update below; no
                // transcript notice repeats it (operator ask 2026-10-10).
                let resolved = started.resolved;
                let sent_default = flow_id == crate::discovery::GATEWAY_DEFAULT_SENTINEL;
                let note_session = session_id.clone();
                self.post(move || {
                    if store.session_id.with_untracked(|s| *s == note_session) {
                        if let Some(r) = resolved.as_ref().filter(|_| sent_default) {
                            // The selection stays "gateway default"; only its
                            // displayed target follows the gateway's answer.
                            store.workflow.update(|w| {
                                if w.gateway_default {
                                    let desc = std::mem::take(&mut w.description);
                                    *w = r.to_workflow(true);
                                    w.description = desc;
                                }
                            });
                        }
                    }
                });
                self.post(move || {
                    // Session gate for BOTH halves: a mismatch means the
                    // binding cancels the late run — the 📎 line must
                    // not land in the NEW session's transcript for a
                    // turn that never happened there (the boundary
                    // discard already emptied its pending list).
                    let current = store.session_id.with_untracked(|s| s == &started_session);
                    apply_start_binding(&store, &tx, &rid, &started_session, entities_answer);
                    // Custody transfers: the sent batch leaves the pending
                    // list (chips added mid-flight survive) and the 📎
                    // line records what rode this turn.
                    if current && !sent.is_empty() {
                        clear_sent_attachments(&store, &tx, &sent);
                    }
                });
                // The gateway's same-machine verdict, once per process: the
                // first run's workspace answer says whether this terminal is
                // on the gateway's machine, which decides whether the NEXT
                // turns send this folder (`ui::effective_workspace_root`).
                // A gateway without the route keeps the loopback-URL rule.
                if !self.same_machine_probed {
                    self.same_machine_probed = true;
                    if let Ok(v) = self.client.run_workspace(&run_id) {
                        if let Ok(i) = crate::workspace_files::workspace_info_from(&v) {
                            let same = i.caller_is_this_machine;
                            self.post(move || learn_same_machine(&store, same));
                        }
                    }
                }
                // The stream spawns regardless (the runner cannot see the
                // UI-thread session check): a mismatch-cancelled run's
                // records drop at the fold's root guard, and the next
                // start's stop_streams reaps the thread.
                self.spawn_stream(run_id.clone(), run_id, true);
            }
            Err(e) => {
                // Classification decided HERE where the typed error lives —
                // the UI-thread half must never re-derive it from message
                // text (the old `contains("unreachable")` substring).
                let gone = e.is_gone();
                let msg = e.to_string();
                let started_session = session_id.clone();
                let done = attachments.clone();
                self.post(move || {
                    // Keep custody; cache any refs minted before the start
                    // failed so the retry reuses them (no duplicates).
                    merge_cached_refs(&store, &done);
                    apply_start_failure(&store, &msg, gone, &started_session);
                });
            }
        }
    }

    fn probe_attach(&mut self, session_id: &str, replay_turns: usize) {
        // The fold below needs the catalog (its agent and goal workflow ids:
        // without them a live goal run reattaches as a plain run). The boot
        // loads it first on this thread; when that load failed, try once
        // more here rather than fold blind.
        if self.catalog_attempted && !self.catalog_loaded {
            let (bundle, flow) = self.catalog_preference.clone();
            self.load_catalog(bundle, flow);
        }
        let store = self.store;
        // EVERY post in this probe is SESSION-GUARDED (adversarial
        // review 2026-08-28, F). The probe is a wide window — up to ~21
        // HTTP fetches, seconds — and a `/sessions` pick DURING it
        // starts a second probe while this one is still running. The
        // fold-swap post below has always carried this guard; the
        // restoring/progress posts did not, so probe A's counters
        // landed on session B's loading screen ("restored 4 of 9" for a
        // restore that had not started — a fabricated number in the one
        // surface whose contract is never to fabricate), and A's clear
        // handed the pane back to the splash's "describe a task below"
        // over a session whose history was still in flight: verbatim
        // the lie `ui::loading` exists to end.
        let probed = session_id.to_string();
        // `session_id` is UI-thread-stamped and `switch_session` writes
        // the NEW id before sending the next ProbeAttach, so a stale
        // probe always observes a mismatch here.
        macro_rules! post_for_session {
            ($body:expr) => {{
                let probed = probed.clone();
                self.post(move || {
                    if store.session_id.with_untracked(|s| *s != probed) {
                        return;
                    }
                    #[allow(clippy::redundant_closure_call)]
                    ($body)();
                });
            }};
        }
        // The idle strip says what this window is doing — the whole
        // probe is up to ~21 HTTP fetches, and "no runs yet" during it
        // was a lie about a session with history in flight (visibility
        // review P2-7). Cleared on EVERY exit path below.
        post_for_session!(|| {
            store.restoring.set(true);
            store.restore_progress.set(None);
            // This probe IS the retry: drop any prior failure notice
            // so it cannot outlive the attempt that supersedes it.
            store.restore_failed.set(None);
        });
        // One RAII-ish guard: every `return` clears it via this closure.
        let clear_restoring = {
            let wake = self.wake.clone();
            let probed = probed.clone();
            move || {
                wake.post(move || {
                    if store.session_id.with_untracked(|s| *s != probed) {
                        return;
                    }
                    store.restoring.set(false);
                    store.restore_progress.set(None);
                })
            }
        };
        // List WIDE (the list endpoint is light — run summaries only):
        // the boot fetches full bundles for the newest BLOC only, but
        // the count of older turns must be KNOWN and NAMED (audit: the
        // old `list_limit = replay_turns` silently clipped older turns
        // out of existence — an adjacent silent-loss lane).
        let list_limit = 200u32;
        let v = match self.client.list_runs(session_id, list_limit) {
            Ok(v) => v,
            Err(e) => {
                clear_restoring();
                // A silent return here resumed the session EMPTY with no
                // hint that history exists (adversary P1-4): say so —
                // but as an EPHEMERAL condition, not a transcript card.
                //
                // A restore failure is almost always the gateway being
                // briefly unreachable, and this client reconnects on
                // its own; a permanent `Item::Error` outlived the
                // reconnection that fixed it and told the operator to
                // re-select by hand (operator, 2026-08-31). It also
                // rendered `GwError`'s Display — which carries the
                // request URL — where `compact_reason()` is the
                // URL-free form built for text that is shown.
                self.post(move || apply_restore_failure(&store, &e));
                return;
            }
        };
        let mut items = v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // Chronological: the gateway lists newest-first.
        items.sort_by(|a, b| {
            let ka = a.get("created_at").and_then(Value::as_str).unwrap_or("");
            let kb = b.get("created_at").and_then(Value::as_str).unwrap_or("");
            ka.cmp(kb)
        });

        // The LIVE run (if any) is excluded from rehydration — attaching
        // replays its whole tree anyway. Paused runs count as live
        // (resumable).
        let live_run_id = items
            .iter()
            .rev()
            .find(|r| {
                matches!(
                    r.get("status").and_then(Value::as_str).unwrap_or(""),
                    "running" | "waiting"
                )
            })
            .and_then(|r| r.get("run_id").and_then(Value::as_str))
            .map(str::to_string);

        // Rehydrate PRIOR turns in FULL DETAIL: fold each run tree's
        // bundled ledgers through the SAME fold the live stream uses, so a
        // restart renders exactly what the live session rendered (cycles,
        // tool cards, answers — the details toggle governs display). Built
        // worker-side into a fresh Fold, swapped in with one post — which
        // REPLACES the store fold, so catalog state must be re-declared
        // here or the swap would wipe it (and the restored ledgers need
        // the declaration DURING folding for answer-source recognition).
        let mut fold = crate::transcript::Fold::new();
        fold.set_agent_workflows(self.agent_workflow_ids.iter().cloned());
        let mut effects: Vec<FoldEffect> = Vec::new();
        let mut replayed = 0usize;
        let mut failed_restores = 0usize;
        // THE LAST BLOC (laurent's ruling): full-detail bundles for the
        // NEWEST `replay_turns` prior turns only; older turns are named
        // in a stub and stream on demand (/history). `items` is
        // chronological ASC, so the bloc is the TAIL.
        let prior: Vec<&Value> = items
            .iter()
            .filter(|r| {
                let rid = r.get("run_id").and_then(Value::as_str).unwrap_or("");
                !rid.is_empty() && Some(rid.to_string()) != live_run_id
            })
            .collect();
        let bloc_start = prior.len().saturating_sub(replay_turns);
        let older_count = bloc_start;
        // The history cursor: created_at of the oldest turn the bloc
        // restores — /history streams turns strictly BEFORE it.
        let history_cursor = prior
            .get(bloc_start)
            .and_then(|r| r.get("created_at").and_then(Value::as_str))
            .map(str::to_string);
        if older_count > 0 {
            fold.push_item(Item::Info {
                text: history_stub_text(older_count),
            });
        }
        // The loading screen's denominator, posted BEFORE the first
        // bundle fetch: the bar turns determinate for the whole fetch
        // window instead of sweeping through it (`ui::loading`).
        let bloc_total = if replay_turns > 0 {
            prior.len() - bloc_start
        } else {
            0
        };
        post_for_session!(move || store.restore_progress.set(Some((0, bloc_total))));
        let mut fetched = 0usize;
        if replay_turns > 0 {
            // `@entity` mention turns first (small run reads): their
            // `repeat_of` orders the bloc before any bundle is fetched.
            let bloc: Vec<&Value> = prior.iter().skip(bloc_start).copied().collect();
            let snaps = mention_snapshots(&self.client, &bloc);
            for run in restored_order(bloc, &snaps) {
                let rid = run.get("run_id").and_then(Value::as_str).unwrap_or("");
                match self.client.history_bundle(rid, false, 0) {
                    Ok(bundle) => {
                        let failed = matches!(
                            run.get("status").and_then(Value::as_str).unwrap_or(""),
                            "failed" | "cancelled"
                        );
                        let from = fold.items.len();
                        let unaddressed = agent_not_addressed(Some(run));
                        if rehydrate_turn_into(
                            &mut fold,
                            rid,
                            &bundle,
                            failed,
                            unaddressed,
                            &mut effects,
                        ) {
                            replayed += 1;
                        }
                        restore_mention_reply(&mut fold, run, &snaps, from);
                    }
                    Err(e) => {
                        // A silently skipped turn left an unmarked hole
                        // mid-transcript (adversary P1-4): mark it — WITH
                        // THE CAUSE (replay-integrity audit: the 10 MiB
                        // reader-cap error was in hand here and thrown
                        // away; the operator saw a cause-less marker and
                        // could not know his biggest turns were being
                        // deterministically dropped). Error item: stays
                        // visible in the clean view, never folds into
                        // chat_messages.
                        fold.push_item(Item::Error {
                            text: format!(
                                "one prior turn could not be restored — run {}: {e}",
                                &rid[..rid.len().min(8)]
                            ),
                        });
                        failed_restores += 1;
                    }
                }
                // Both arms count: a failed fetch advances the bar too
                // (its error is carded above) — a bar that sticks below
                // its own denominator reads as a hang, not a failure.
                fetched += 1;
                let done = fetched;
                post_for_session!(move || store.restore_progress.set(Some((done, bloc_total))));
            }
        }
        if replayed > 0 || failed_restores > 0 {
            // The summary counts HONESTLY (audit: failure markers used
            // to count as "replayed" — "replayed 9" over 7 real turns).
            let failures = if failed_restores > 0 {
                format!(" ({failed_restores} could not be restored — errors above name the cause)")
            } else {
                String::new()
            };
            fold.push_item(Item::Info {
                text: format!(
                    "replayed {replayed} prior turn(s) in full detail from the gateway{failures}"
                ),
            });
            let session = fold.session;
            let probed_session = session_id.to_string();
            let cursor = history_cursor.clone();
            self.post(move || {
                // Session guard (adversary P1-2): the probe is a wide
                // window (up to ~21 HTTP fetches); a session switch or
                // /new mid-probe must not receive the OLD session's
                // restored history/totals — same rule as
                // apply_start_binding's late-start guard.
                if store.session_id.with_untracked(|s| *s != probed_session) {
                    return;
                }
                store.fold.update(|f| {
                    // Prepend the restored history to whatever the boot
                    // already rendered (the session info line).
                    let mut restored = fold;
                    restored.items.append(&mut f.items);
                    *f = restored;
                });
                store.totals.set(SessionTotals {
                    input_tokens: session.input_tokens,
                    output_tokens: session.output_tokens,
                    total_tokens: session.total_tokens,
                    runs: session.runs,
                });
                store.history_cursor.set(cursor.clone());
                store.older_turns.set(older_count);
            });
            // Images and offloaded answers from prior turns re-render/
            // re-fetch through the normal paths (the fetch resolves the
            // restored placeholder after the fold swap posts — same UI
            // wake queue, so ordering holds).
            send_fetch_effects(&self.tx, effects);
        }

        clear_restoring();
        if let Some(run_id) = live_run_id {
            let paused = items.iter().any(|r| {
                r.get("run_id").and_then(Value::as_str) == Some(run_id.as_str())
                    && r.get("paused").and_then(Value::as_bool).unwrap_or(false)
            });
            // Back-date the elapsed clock to the run's REAL start: the
            // attach used to anchor at Instant::now(), so a reattached
            // 2-hour run displayed "3s" — elapsed-since-attach, not
            // elapsed-since-start (bug (e) diagnosis, 2026-07-22).
            let started_at = items
                .iter()
                .find(|r| r.get("run_id").and_then(Value::as_str) == Some(run_id.as_str()))
                .and_then(|r| r.get("created_at").and_then(Value::as_str))
                .and_then(crate::protocol::parse_rfc3339_utc)
                .and_then(|st| std::time::SystemTime::now().duration_since(st).ok())
                .and_then(|dur| std::time::Instant::now().checked_sub(dur));
            let rid = run_id.clone();
            self.post(move || {
                store.paused.set_if_changed(paused);
                store.notify(format!(
                    "reattaching to live run {}",
                    &rid[..rid.len().min(8)]
                ));
            });
            let goal = self.derive_session_goal(&items, &run_id, session_id);
            self.attach(run_id, started_at, session_id.to_string(), goal);
        }
    }

    /// The session's goal, from the gateway (operator ruling 2026-10-10:
    /// the goal belongs to the session and is the same from every
    /// client). A goal IS its run: when the session's live run is a goal
    /// workflow (`abstractcode.goal.v1` in the catalog), its text is the
    /// run's `input_data.goal` — the goal contract's own input. A goal run
    /// whose record carries no goal text still binds by run identity (the
    /// fold's goal mode and `/goal stop` need only that) and says so.
    /// Returns whether the live run IS a goal run.
    fn derive_session_goal(&self, items: &[Value], live_run_id: &str, session_id: &str) -> bool {
        let workflow_id = items
            .iter()
            .find(|r| r.get("run_id").and_then(Value::as_str) == Some(live_run_id))
            .and_then(|r| r.get("workflow_id").and_then(Value::as_str))
            .unwrap_or("");
        if !self.goal_workflow_ids.iter().any(|g| g == workflow_id) {
            return false;
        }
        let text = self.client.input_data(live_run_id).map(|v| {
            v.get("input_data")
                .and_then(|i| i.get("goal"))
                .and_then(Value::as_str)
                .map(|t| t.trim().to_string())
                .unwrap_or_default()
        });
        let store = self.store;
        let probed = session_id.to_string();
        let run_id = live_run_id.to_string();
        self.post(move || {
            if store.session_id.with_untracked(|s| *s != probed) {
                return;
            }
            let short = run_id[..run_id.len().min(8)].to_string();
            let text = match text {
                Ok(t) if !t.is_empty() => t,
                Ok(_) => {
                    store.notify(format!(
                        "goal run {short} carries no goal text on the gateway (input_data.goal) — /goal stop cancels it"
                    ));
                    String::new()
                }
                Err(e) => {
                    store.notify(format!(
                        "goal run {short}: its goal text could not be read ({}) — /goal stop cancels it",
                        e.compact_reason()
                    ));
                    String::new()
                }
            };
            store.goal.set(Some(crate::store::GoalState { text, run_id }));
        });
        true
    }

    /// `/history` — stream the PREVIOUS bloc (laurent's ruling): fetch
    /// full bundles for the newest `count` turns strictly BEFORE the
    /// cursor, fold them into a scratch fold, and PREPEND its items to
    /// the live transcript (fold run-state untouched — items only).
    /// The stub line is replaced with the updated older-count (or
    /// removed at zero); failures are cause-named Error items, same as
    /// the boot bloc.
    fn load_history(&mut self, session_id: &str, before: &str, count: usize) {
        let store = self.store;
        let v = match self.client.list_runs(session_id, 200) {
            Ok(v) => v,
            Err(e) => {
                let msg = e.to_string();
                let probed = session_id.to_string();
                self.post(move || apply_history_list_failure(&store, &probed, &msg));
                return;
            }
        };
        let mut items = v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        items.sort_by(|a, b| {
            let ka = a.get("created_at").and_then(Value::as_str).unwrap_or("");
            let kb = b.get("created_at").and_then(Value::as_str).unwrap_or("");
            ka.cmp(kb)
        });
        // Turns strictly BEFORE the cursor (ISO strings compare
        // lexicographically — the WAIT_UNTIL house rule).
        let older: Vec<&Value> = items
            .iter()
            .filter(|r| {
                r.get("created_at")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c < before)
            })
            .collect();
        if older.is_empty() {
            let probed = session_id.to_string();
            self.post(move || apply_history_none_older(&store, &probed));
            return;
        }
        let bloc_start = older.len().saturating_sub(count.max(1));
        let remaining = bloc_start;
        let new_cursor = older
            .get(bloc_start)
            .and_then(|r| r.get("created_at").and_then(Value::as_str))
            .map(str::to_string);
        let mut scratch = crate::transcript::Fold::new();
        scratch.set_agent_workflows(self.agent_workflow_ids.iter().cloned());
        let mut effects: Vec<FoldEffect> = Vec::new();
        let mut streamed = 0usize;
        let mut failed = 0usize;
        let bloc: Vec<&Value> = older.iter().skip(bloc_start).copied().collect();
        let snaps = mention_snapshots(&self.client, &bloc);
        for run in restored_order(bloc, &snaps) {
            let rid = run.get("run_id").and_then(Value::as_str).unwrap_or("");
            if rid.is_empty() {
                continue;
            }
            match self.client.history_bundle(rid, false, 0) {
                Ok(bundle) => {
                    let run_failed = matches!(
                        run.get("status").and_then(Value::as_str).unwrap_or(""),
                        "failed" | "cancelled"
                    );
                    let from = scratch.items.len();
                    let unaddressed = agent_not_addressed(Some(run));
                    if rehydrate_turn_into(
                        &mut scratch,
                        rid,
                        &bundle,
                        run_failed,
                        unaddressed,
                        &mut effects,
                    ) {
                        streamed += 1;
                    }
                    restore_mention_reply(&mut scratch, run, &snaps, from);
                }
                Err(e) => {
                    scratch.push_item(Item::Error {
                        text: format!(
                            "one earlier turn could not be restored — run {}: {e}",
                            &rid[..rid.len().min(8)]
                        ),
                    });
                    failed += 1;
                }
            }
        }
        let probed_session = session_id.to_string();
        let scratch_session = scratch.session;
        self.post(move || {
            if store.session_id.with_untracked(|s| *s != probed_session) {
                return; // stale (session switched mid-stream)
            }
            store
                .fold
                .update(|f| prepend_history_items(f, scratch.items, remaining));
            // Session totals grow by the streamed turns' spend.
            store.totals.update(|t| {
                t.input_tokens += scratch_session.input_tokens;
                t.output_tokens += scratch_session.output_tokens;
                t.total_tokens += scratch_session.total_tokens;
                t.runs += scratch_session.runs;
            });
            store.history_cursor.set(new_cursor.clone());
            store.older_turns.set(remaining);
            store.history_loading.set(false);
            let fail_note = if failed > 0 {
                format!(" ({failed} could not be restored — errors name the cause)")
            } else {
                String::new()
            };
            store.notify(format!(
                "streamed {streamed} earlier turn(s){fail_note} — {remaining} more on the gateway"
            ));
        });
        send_fetch_effects(&self.tx, effects);
    }

    /// Capability probe for the reasoning picker stage: one GET, result
    /// posted as a `ReasoningProbe` (supported=None on any failure —
    /// the picker OFFERS with a caveat, never fabricates a lock from a
    /// failed probe; contract-v1 three-state coupling).
    fn probe_model_reasoning(&self, provider: String, model: String) {
        let store = self.store;
        let probe = match self.client.model_capabilities(&provider, &model) {
            Ok(v) => {
                // Tolerant shape: the route serves the registry dict
                // (possibly nested under "capabilities").
                let caps = v.get("capabilities").unwrap_or(&v);
                let supported = caps.get("thinking_support").and_then(Value::as_bool);
                let levels: Vec<String> = caps
                    .get("reasoning_levels")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let source = caps
                    .get("capability_source")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                crate::store::ReasoningProbe {
                    provider,
                    model,
                    supported,
                    levels,
                    source,
                }
            }
            Err(_) => crate::store::ReasoningProbe {
                provider,
                model,
                supported: None,
                levels: Vec::new(),
                source: String::new(),
            },
        };
        self.post(move || store.reasoning_probe.set(Some(probe)));
    }

    fn probe_run_status(&self, run_id: String) {
        let store = self.store;
        let line = match self.client.get_run(&run_id) {
            Ok(v) => {
                let status = v.get("status").and_then(Value::as_str).unwrap_or("?");
                let paused = v.get("paused").and_then(Value::as_bool).unwrap_or(false);
                let node = v.get("current_node").and_then(Value::as_str).unwrap_or("");
                let mut s = status.to_string();
                if paused {
                    s.push_str(" (paused)");
                }
                if !node.is_empty() {
                    s.push_str(&format!(" · node {node}"));
                }
                s
            }
            Err(e) => format!("probe failed: {}", e.compact_reason()),
        };
        self.post(move || store.run_status_probe.set(Some((run_id, line))));
    }

    fn pause(&self, run_id: String) {
        send_verb_blocking(
            &self.client,
            &self.wake,
            self.store,
            crate::store::QuitVerb::Pause,
            run_id,
            &crate::gateway::mint_command_id(),
        );
    }

    fn resume_paused(&self, run_id: String) {
        let store = self.store;
        match self.client.resume_paused(&run_id) {
            Ok(_) => self.post(move || {
                store.paused.set(false);
                store.notify("run resumed");
            }),
            Err(e) => {
                let msg = e.to_string();
                self.post(move || store.notify(format!("resume failed: {msg}")));
            }
        }
    }

    fn attach(
        &mut self,
        run_id: String,
        started_at: Option<std::time::Instant>,
        probed_session: String,
        goal: bool,
    ) {
        self.stop_streams();
        let store = self.store;
        // BACKLOG-FIRST (adversary P1-3): replay the live run's already-
        // written history through the same chronological fold terminal
        // turns use, then stream from the bundle's cursors. Streaming
        // everything from 0 replayed per-run in follow order (the
        // misorder class) and — worse — a conclusion inside the root's
        // backlog fired StopFollows against follower streams still
        // posting THEIR backlogs, dropping most of a wrapper turn's
        // detail (measured 85-97% on the real coder tree).
        if let Ok(bundle) = self.client.history_bundle(&run_id, false, 0) {
            let mut backlog = crate::transcript::Fold::new();
            backlog.set_agent_workflows(self.agent_workflow_ids.iter().cloned());
            // This fold REPLACES the store's: a goal run's must be in goal
            // mode from its first record (an iteration's answer is not the
            // run's conclusion) — `wire_goal` set the flag on the fold
            // being replaced, and does not re-run for a fold swap.
            backlog.finish_on_root_only = goal;
            let mut effects: Vec<FoldEffect> = Vec::new();
            let report = rehydrate_live_backlog_into(&mut backlog, &run_id, &bundle, &mut effects);
            let backlog_finished = backlog.finished;
            let rid = run_id.clone();
            self.post(move || {
                // Session guard (adversary P1-2, same rule as the probe
                // swap and apply_start_binding): a session switch between
                // the probe and this post must not flip the NEW session
                // to Running on the OLD session's run. The streams
                // spawned below still start, but with the swap skipped
                // the fold follows nothing of theirs — every record
                // drops at is_following and the threads die at terminal.
                if store.session_id.with_untracked(|s| *s != probed_session) {
                    return;
                }
                store.run_id.set(rid.clone());
                // A backlog that already carries the conclusion (waiting
                // wrapper roots park long after the agent answered — the
                // standing basic-agent state) reattaches IDLE with the
                // answer on screen; a genuinely mid-turn run reattaches
                // Running.
                store.phase.set(if backlog_finished {
                    Phase::Idle
                } else {
                    Phase::Running
                });
                let anchor = started_at.unwrap_or_else(std::time::Instant::now);
                store.run_started.set(Some(anchor));
                store.elapsed_secs.set(anchor.elapsed().as_secs());
                store.fold.update(|f| {
                    // Same splice as the probe swap: prior turns + boot
                    // items stay ABOVE the live turn's backlog.
                    let mut restored = backlog;
                    let mut items = std::mem::take(&mut f.items);
                    items.append(&mut restored.items);
                    restored.items = items;
                    *f = restored;
                });
            });
            send_fetch_effects(&self.tx, effects);
            // Streams resume AFTER the bundle: the root and every ledger
            // the bundle carried start at their cursors; tree members the
            // records declared but whose ledger entry the bundle lacked
            // (spawned moments before the fetch) start at 0 — their
            // discovering record was consumed by the backlog fold, so no
            // live record will re-announce them.
            let in_bundle: std::collections::HashSet<String> =
                report.cursors.iter().map(|(k, _)| k.clone()).collect();
            for (rid, cursor) in &report.cursors {
                self.spawn_stream_at(run_id.clone(), rid.clone(), rid == &run_id, *cursor);
            }
            if !in_bundle.contains(&run_id) {
                self.spawn_stream_at(run_id.clone(), run_id.clone(), true, 0);
            }
            for sub in report.discovered {
                if !in_bundle.contains(&sub) {
                    self.spawn_stream_at(run_id.clone(), sub, false, 0);
                }
            }
            return;
        }
        // FALLBACK (bundle fetch failed): the pre-backlog behavior — the
        // prompt from input_data, everything streamed from 0. Mis-ordered
        // for deep trees but never silent.
        let prompt = self
            .client
            .input_data(&run_id)
            .ok()
            .and_then(|v| {
                ["input_data", ""]
                    .iter()
                    .find_map(|k| {
                        let node = if k.is_empty() { Some(&v) } else { v.get(*k) };
                        node.and_then(|n| n.get("prompt")).and_then(Value::as_str)
                    })
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let rid = run_id.clone();
        self.post(move || {
            if store.session_id.with_untracked(|s| *s != probed_session) {
                return;
            }
            store.run_id.set(rid.clone());
            store.phase.set(Phase::Running);
            // Honest elapsed on reattach: anchor at the run's gateway
            // created_at when known (back-dated Instant), else now. The
            // seconds counter also resets immediately — the ticker only
            // corrects it on its next 120ms tick, and a stale value from
            // a previous run must never flash.
            let anchor = started_at.unwrap_or_else(std::time::Instant::now);
            store.run_started.set(Some(anchor));
            store.elapsed_secs.set(anchor.elapsed().as_secs());
            store.fold.update(|f| {
                f.begin_run(&rid);
                if !prompt.trim().is_empty() {
                    f.push_item(Item::user(prompt.trim().to_string()));
                }
            });
        });
        self.spawn_stream(run_id.clone(), run_id, true);
    }

    fn resume(
        &self,
        run_id: String,
        wait_key: String,
        payload: Value,
        approved: Option<bool>,
        restore: PendingWait,
    ) {
        let store = self.store;
        match self.client.resume(&run_id, &wait_key, payload) {
            Ok(_) => {
                let wk = wait_key.clone();
                let rid = run_id.clone();
                let step_id = restore.step_id.clone();
                self.post(move || {
                    store.fold.update(|f| {
                        // Guard: a slow resume outcome from a PREVIOUS run
                        // must not touch the current run's wait state.
                        if !f.is_following(&rid) {
                            return;
                        }
                        f.wait_answered(&wk, &step_id);
                        if let Some(approved) = approved {
                            f.mark_wait_tools(approved);
                        }
                    });
                });
            }
            Err(e) => {
                let msg = e.to_string();
                self.post(move || {
                    store.notify(format!("resume failed: {msg}"));
                    store.fold.update(|f| {
                        // Restore the prompt: the run is still waiting
                        // server-side (reopen_wait itself refuses runs the
                        // fold no longer follows).
                        f.reopen_wait(restore.clone());
                    });
                });
            }
        }
    }

    /// `/conclude` is a pure surface: the verb, the wording the model reads,
    /// and the turn's resulting verdict are all authored server-side. This
    /// posts the command and reports what the gateway said.
    fn conclude(&self, run_id: String, note: String) {
        let store = self.store;
        let payload = if note.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::json!({ "note": note.trim() })
        };
        match self.client.submit_command(&run_id, "conclude", payload) {
            Ok(_) => self.post(move || {
                store.notify("conclude requested — the agent will answer with what it has");
            }),
            Err(e) => {
                let msg = e.to_string();
                self.post(move || {
                    store.notify(format!("conclude failed: {msg}"));
                });
            }
        }
    }

    fn steer(&self, run_id: String, text: String) {
        let store = self.store;
        // ONE same-id retry lives in the client (`submit_command_retried`):
        // a keep-alive socket the gateway had already closed cost an
        // operator a long steer on 2026-08-20, because ureq does not
        // retry a POST with a body and this lane had no policy of its own.
        let (outcome, ambiguous) = self.client.steer(&run_id, &text);
        if let Err(e) = outcome {
            let msg = e.to_string();
            self.post(move || {
                store.notify(format!("steer failed: {msg}"));
                store.fold.update(|f| {
                    // Ambiguity is stated, never guessed away: when the
                    // request may have left, "not delivered" would be a
                    // claim we cannot make.
                    let lead = if ambiguous {
                        "steer may not have been delivered (the gateway never confirmed it; \
                         it may still land)"
                    } else {
                        "steer not delivered"
                    };
                    f.push_item(Item::Error {
                        // The words RIDE the card: the composer was
                        // cleared on submit, so without this the operator
                        // retypes a paragraph they already wrote.
                        text: format!("{lead}: {msg}\n\n— your steer —\n{text}"),
                    })
                });
                // …and back into the composer when it is empty, so the
                // fix is one Enter away. A draft typed since always wins.
                store.steer_restore.set(Some(text.clone()));
            });
        }
    }

    fn cancel(&self, run_id: String) {
        send_verb_blocking(
            &self.client,
            &self.wake,
            self.store,
            crate::store::QuitVerb::Cancel,
            run_id,
            &crate::gateway::mint_command_id(),
        );
    }

    fn fetch_image(&self, run_id: String, artifact_id: String) {
        let store = self.store;
        let aid = artifact_id.clone();
        // UPSERT by artifact id, never push (`Store::upsert_image` — one
        // authority, unit-tested there): session revisits re-request the
        // same artifacts (the fold's seen_images resets), and append-only
        // entries both leaked bitmaps and let a transient error entry
        // permanently shadow a later successful fetch (`image_for`
        // returns the first match) — adversary finding 7, 2026-07-22.
        let upsert = move |entry: ImageEntry| store.upsert_image(entry);
        match self
            .client
            .artifact_bytes(&run_id, &artifact_id, ARTIFACT_MAX_BYTES)
        {
            Ok((bytes, _content_type)) => match abstracttui::gfx::decode_image(&bytes) {
                Ok(bitmap) => {
                    // F3: downscale HERE, on the worker thread — the
                    // transcript renders a ≤14-row mosaic, and retaining
                    // a full 4096² decode (~67 MB RGBA) forever bought
                    // nothing but memory.
                    let bitmap = Arc::new(downscale_for_transcript(bitmap));
                    self.post(move || {
                        upsert(ImageEntry {
                            artifact_id: aid,
                            bitmap: Some(bitmap),
                            error: String::new(),
                        })
                    });
                }
                Err(e) => {
                    let msg = format!("image decode failed: {e}");
                    self.post(move || {
                        upsert(ImageEntry {
                            artifact_id: aid,
                            bitmap: None,
                            error: msg,
                        })
                    });
                }
            },
            Err(e) => {
                let msg = format!("image fetch failed: {e}");
                self.post(move || {
                    upsert(ImageEntry {
                        artifact_id: aid,
                        bitmap: None,
                        error: msg,
                    })
                });
            }
        }
    }

    /// Load one local file's preview on its OWN thread (`crate::preview`
    /// is the pure half). Off this loop by construction: the decode is
    /// CPU work measured in hundreds of milliseconds for a phone photo,
    /// and the command loop also carries Start/Probe.
    /// `/files` (§W). Posts are guarded by `(run_id, dir)`: a quick folder
    /// change must not let the slower answer overwrite the newer view.
    /// Failures land VERBATIM (`GwError` Display — status + route), so a
    /// gateway without these routes says 404 on screen, not "empty".
    fn load_workspace_files(&self, run_id: String, dir: String, with_info: bool) {
        let store = self.store;
        let client = self.client.clone();
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("workspace-files".into())
            .spawn(move || {
                use crate::store::Fetch;
                if with_info {
                    let info = match client.run_workspace(&run_id) {
                        Ok(v) => match crate::workspace_files::workspace_info_from(&v) {
                            Ok(i) => Fetch::Ready(i),
                            Err(e) => Fetch::Failed(e),
                        },
                        Err(e) => Fetch::Failed(e.to_string()),
                    };
                    let rid = run_id.clone();
                    wake.post(move || {
                        if let Fetch::Ready(i) = &info {
                            learn_same_machine(&store, i.caller_is_this_machine);
                        }
                        store.files.update(|f| {
                            if f.run_id == rid {
                                f.info = info;
                            }
                        })
                    });
                }
                let listing = match client.run_workspace_files(&run_id, &dir) {
                    Ok(v) => match crate::workspace_files::workspace_listing_from(&v) {
                        Ok(l) => Fetch::Ready(l),
                        Err(e) => Fetch::Failed(e),
                    },
                    Err(e) => Fetch::Failed(e.to_string()),
                };
                wake.post(move || {
                    store.files.update(|f| {
                        if f.run_id == run_id && f.dir == dir {
                            f.listing = listing;
                        }
                    })
                });
            });
        if spawned.is_err() {
            self.post(move || {
                store.files.update(|f| {
                    f.listing = crate::store::Fetch::Failed(
                        "the client could not start the workspace loader".into(),
                    )
                })
            });
        }
    }

    /// `/files` preview: bytes from the gateway, decoded by
    /// `preview::load_bytes`. The fetch size is decided up front
    /// (`preview::remote_fetch_limit`) and every cut is LABELLED by the
    /// body — a remote preview is never silently shortened.
    fn load_workspace_preview(
        &self,
        seq: u64,
        run_id: String,
        path: String,
        name: String,
        size: Option<u64>,
    ) {
        let store = self.store;
        let client = self.client.clone();
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("workspace-preview".into())
            .spawn(move || {
                let limit = crate::preview::remote_fetch_limit(&name, size);
                let body = match client.run_workspace_content(&run_id, &path, size, limit) {
                    Ok((bytes, ct)) => {
                        // Unknown size + a full read = the file may be
                        // longer than what arrived: say at least one more
                        // byte exists so the body labels the cut.
                        let total = size.unwrap_or(if bytes.len() as u64 >= limit {
                            limit + 1
                        } else {
                            bytes.len() as u64
                        });
                        crate::preview::load_bytes(&bytes, &ct, &name, total)
                    }
                    Err(e) => crate::preview::PreviewBody::Unavailable {
                        reason: format!("could not fetch this file from the gateway: {e}"),
                    },
                };
                wake.post(move || apply_preview(&store, seq, body));
            });
        if spawned.is_err() {
            self.post(move || {
                apply_preview(
                    &store,
                    seq,
                    crate::preview::PreviewBody::Unavailable {
                        reason: "the client could not start the preview loader".into(),
                    },
                )
            });
        }
    }

    /// A transcript picture, opened in the preview modal: the whole
    /// artifact from the gateway, decoded by `preview::load_bytes`. On its
    /// own thread, like every preview load — the fetch can take seconds
    /// and this loop also carries Start/Cancel. The byte count is known
    /// only once the bytes arrived, so it lands WITH the body.
    fn load_artifact_preview(&self, seq: u64, run_id: String, artifact_id: String, name: String) {
        let store = self.store;
        let client = self.client.clone();
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("artifact-preview".into())
            .spawn(move || {
                let limit = crate::preview::IMAGE_DECODE_MAX_BYTES as usize;
                let (size, body) = match client.artifact_bytes(&run_id, &artifact_id, limit) {
                    Ok((bytes, ct)) => {
                        let total = bytes.len() as u64;
                        (
                            Some(total),
                            crate::preview::load_bytes(&bytes, &ct, &name, total),
                        )
                    }
                    Err(e) => (
                        None,
                        crate::preview::PreviewBody::Unavailable {
                            reason: format!("could not fetch this picture from the gateway: {e}"),
                        },
                    ),
                };
                wake.post(move || apply_fetched_preview(&store, seq, size, body));
            });
        if spawned.is_err() {
            self.post(move || {
                apply_preview(
                    &store,
                    seq,
                    crate::preview::PreviewBody::Unavailable {
                        reason: "the client could not start the preview loader".into(),
                    },
                )
            });
        }
    }

    fn load_preview(&self, seq: u64, path: String) {
        let store = self.store;
        let wake = self.wake.clone();
        let spawned = std::thread::Builder::new()
            .name("attachment-preview".into())
            .spawn(move || {
                let body = crate::preview::load(&path);
                wake.post(move || apply_preview(&store, seq, body));
            });
        if spawned.is_err() {
            // Thread exhaustion: say so in the modal instead of leaving
            // "loading…" spinning forever (the fetch_answer precedent).
            self.post(move || {
                apply_preview(
                    &store,
                    seq,
                    crate::preview::PreviewBody::Unavailable {
                        reason: "the client could not start the preview loader".into(),
                    },
                )
            });
        }
    }

    /// Fetch an offloaded final answer's artifact content and swap the
    /// placeholder card (`Fold::resolve_offloaded_answer`). Content-
    /// addressed by artifact id — no run/session staleness guard needed:
    /// the placeholder is transcript history, and a no-match is a no-op.
    ///
    /// Runs on its OWN thread with a bounded jittered retry (Lane B fix,
    /// 2026-07-23): the one-shot fetch on this command loop lost the
    /// answer FOREVER to a single transport reset in a gateway-bounce
    /// window — while the client was authenticated and the artifact
    /// stayed on the gateway. Retries cover transient classes only
    /// (status-less transport, 408/429/5xx); a hard 4xx will not heal by
    /// waiting. Failure text is `compact_reason()` — URL-free by
    /// contract, because the label travels into `context.messages`.
    fn fetch_answer(&self, run_id: String, artifact_id: String) {
        let store = self.store;
        let client = self.client.clone();
        let wake = self.wake.clone();
        let aid_for_spawn_failure = artifact_id.clone();
        let spawned = std::thread::Builder::new()
            .name("answer-fetch".into())
            .spawn(move || {
                let outcome = fetch_answer_with_retry(&client, &run_id, &artifact_id);
                let aid = artifact_id.clone();
                wake.post(move || {
                    store
                        .fold
                        .update(|f| f.resolve_offloaded_answer(&aid, outcome));
                });
            });
        if spawned.is_err() {
            // Thread spawn failure (fd/thread exhaustion): label the card
            // honestly instead of leaving the placeholder forever.
            self.post(move || {
                store.fold.update(|f| {
                    f.resolve_offloaded_answer(
                        &aid_for_spawn_failure,
                        Err("the client could not start the fetch".to_string()),
                    )
                });
            });
        }
    }
}

/// Fetch an offloaded answer's artifact with a bounded jittered retry —
/// shared by the TUI runner (own thread) and headless exec (synchronous).
/// Transient classes retry (status-less transport, 408/429/5xx — the
/// gateway-bounce window that lost the 2026-07-23 answer); hard 4xx fails
/// fast (a 404 will not heal by waiting). The Err carries
/// `GwError::compact_reason()` — URL-FREE by contract, because failure
/// text lands in transcript cards that replay into `context.messages`.
pub(crate) fn fetch_answer_with_retry(
    client: &GatewayClient,
    run_id: &str,
    artifact_id: &str,
) -> Result<String, String> {
    let mut backoff = Backoff::default();
    let mut outcome: Result<String, String> = Err("not attempted".to_string());
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(backoff.next_delay());
        }
        match client.artifact_bytes(run_id, artifact_id, ARTIFACT_MAX_BYTES) {
            Ok((bytes, content_type)) => {
                outcome = crate::protocol::answer_text_from_artifact(&bytes, &content_type)
                    .ok_or_else(|| "the artifact carries no readable answer text".to_string());
                break;
            }
            Err(e) => {
                let transient = e.status.is_none()
                    || matches!(e.status, Some(408) | Some(429) | Some(500..=599));
                outcome = Err(e.compact_reason());
                if !transient {
                    break;
                }
            }
        }
    }
    outcome
}

impl Runner {
    /// Spawn a stream thread for one run of the active tree.
    fn spawn_stream(&mut self, root_run_id: String, run_id: String, is_root: bool) {
        self.spawn_stream_at(root_run_id, run_id, is_root, 0);
    }

    /// Spawn a follow stream starting AFTER `start_cursor` records — the
    /// live-attach seam (adversary P1-3): a reattach replays the already-
    /// written backlog through the chronological fold and streams only
    /// what comes after it. Live follows (Cmd::Follow) and fresh starts
    /// keep cursor 0.
    fn spawn_stream_at(
        &mut self,
        root_run_id: String,
        run_id: String,
        is_root: bool,
        start_cursor: u64,
    ) {
        let stop = Arc::new(AtomicBool::new(false));
        self.stream_stops.push((is_root, stop.clone()));
        let client = self.client.clone();
        let wake = self.wake.clone();
        let store = self.store;
        let tx = self.tx.clone();
        let name = format!("ledger-{}", &run_id[..run_id.len().min(8)]);
        let panic_wake = wake.clone();
        let panic_run = run_id.clone();
        let _ = std::thread::Builder::new().name(name).spawn(move || {
            // Panic surfacing: a dead ledger stream is a stuck-looking
            // run — say so instead of freezing silently.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                stream_run(
                    client,
                    wake,
                    store,
                    tx,
                    root_run_id,
                    run_id,
                    is_root,
                    stop,
                    start_cursor,
                );
            }));
            if let Err(payload) = result {
                let msg = panic_text(payload.as_ref());
                let short = panic_run[..panic_run.len().min(8)].to_string();
                panic_wake.post(move || {
                    // User-facing wording: the run's LIVE STREAM died
                    // (the thread name keeps the ledger spelling for
                    // ops/panic traces).
                    store.notify(format!("live stream for run {short} died: {msg}"));
                });
            }
        });
    }
}

/// UI-thread half of a successful start: bind the new run to the store —
/// UNLESS the session changed while the start's HTTP round trip was in
/// flight (`/new` or `/sessions` raced it; cycle-3 audit, cell (f)). A run
/// started FOR session A must never bind into session B's fresh view (the
/// old behavior streamed the orphan run's transcript into the new session
/// and captured its composer): it is cancelled durably instead, and no
/// signal moves. Extracted for unit tests (the closure runs via wake.post).
///
/// `entities_answer`: the start carried `mentions` (the message mentioned
/// entities): the new turn is marked so an agent that says nothing ends it
/// with no "without a readable final answer" line
/// (`Fold::entities_answer_this_turn`).
pub(crate) fn apply_start_binding(
    store: &Store,
    tx: &Sender<Cmd>,
    run_id: &str,
    started_session: &str,
    entities_answer: bool,
) {
    if store.session_id.with_untracked(|s| s != started_session) {
        let _ = tx.send(Cmd::Cancel {
            run_id: run_id.to_string(),
        });
        store.notify("a run from the previous session started late — cancelled");
        return;
    }
    store.run_id.set(run_id.to_string());
    store.phase.set(Phase::Running);
    store.run_started.set(Some(std::time::Instant::now()));
    store.elapsed_secs.set(0);
    store.paused.set_if_changed(false);
    store.gateway_paused.set_if_changed(false);
    store.fold.update(|f| {
        f.begin_run(run_id);
        if entities_answer {
            f.entities_answer_this_turn();
        }
    });
    store.conn.set_if_changed(Conn::Ok);
}

/// UI-thread half of a start whose message named entities and not the
/// agent (`agent: "not_addressed"`, operator 2026-11-10): the gateway
/// recorded the person's turn and started no agent run. The words already
/// show (`send_start`); the phase leaves Starting for Idle at once (no
/// spinner, no run to bind, so no "without a readable final answer" line)
/// and the entities' answers follow through the mention lane. The turn is
/// done for the queue, as a completed run is. Session-guarded like
/// `apply_start_binding`: an answer for the previous session changes
/// nothing in this one.
pub fn apply_unaddressed_start(store: &Store, started_session: &str) {
    if store.session_id.with_untracked(|s| s != started_session) {
        return;
    }
    // Outcome BEFORE phase (the queue-drain ordering contract).
    store.last_outcome.set(crate::store::RunOutcome::Success);
    store.run_started.set(None);
    store.phase.set(Phase::Idle);
    store.conn.set_if_changed(Conn::Ok);
}

/// UI-thread half of a failed start. A failed START is a failed run for
/// the queue lane: pause instead of burning the rest of the queue against
/// a refusing gateway (plan: item popped + paused, no retry loop). Outcome
/// BEFORE phase — the phase flush runs the drain effect synchronously
/// (ordering contract, see `stream_run`). Session-guarded like the success
/// half: a stale failure from the PREVIOUS session must not pause the NEW
/// session's queue or error-card its fresh transcript.
///
/// `gateway_gone` is the runner-side `GwError::is_gone()` classification —
/// this half must never re-derive it from message text: the old
/// `msg.contains("unreachable")` matched OUR OWN Display wording for every
/// status-less error (read timeouts against a busy gateway included), and
/// would also have matched an HTTP 500 whose gateway-served detail merely
/// contained the word (e.g. a proxied "provider endpoint unreachable").
pub(crate) fn apply_start_failure(
    store: &Store,
    msg: &str,
    gateway_gone: bool,
    started_session: &str,
) {
    if store.session_id.with_untracked(|s| s != started_session) {
        store.notify(format!(
            "a start from the previous session failed late: {msg}"
        ));
        return;
    }
    store.last_outcome.set(crate::store::RunOutcome::Failed);
    store.phase.set(Phase::Idle);
    store.fold.update(|f| {
        f.push_item(Item::Error {
            text: format!("run start failed: {msg}"),
        })
    });
    if gateway_gone {
        // Only gone-evidence reaches this branch (see the caller's
        // classification) — the flag is `true` by construction.
        store.conn.set_if_changed(Conn::Down(msg.to_string(), true));
    }
}

/// `/history` prepend (items-only): the live fold's RUN STATE (root,
/// waits, inflight clocks) belongs to the present and is never touched
/// by history. The old stub (ours by prefix) is replaced with the
/// updated remaining-count — or dropped at zero. Pure over the fold so
/// the bloc mechanics are unit-testable without a gateway.
pub fn prepend_history_items(
    f: &mut crate::transcript::Fold,
    scratch_items: Vec<Item>,
    remaining: usize,
) {
    let mut new_items = scratch_items;
    if let Some(pos) = f
        .items
        .iter()
        .position(|i| matches!(i, Item::Info { text } if text.starts_with(OLDER_TURNS_STUB_PREFIX)))
    {
        f.items.remove(pos);
    }
    if remaining > 0 {
        new_items.insert(
            0,
            Item::Info {
                text: history_stub_text(remaining),
            },
        );
    }
    new_items.append(&mut f.items);
    f.items = new_items;
}

/// Canonical stub text for `older` remaining turns — ONE producer for
/// the boot probe, the prepend rewrite, and the failure restore (the
/// dispatch-time "streaming…" rewrite is the only other writer and is
/// always replaced by one of these).
pub fn history_stub_text(older: usize) -> String {
    format!(
        "{OLDER_TURNS_STUB_PREFIX}{older} earlier turn(s) in this session — keep scrolling up to load them)"
    )
}

/// Failure restore: put the canonical text back on a stub the dispatch
/// rewrote to "streaming…" (a retryable list failure must not leave a
/// frozen progress claim).
pub fn restore_history_stub(f: &mut crate::transcript::Fold, older: usize) {
    if older == 0 {
        return;
    }
    if let Some(Item::Info { text }) = f
        .items
        .iter_mut()
        .find(|i| matches!(i, Item::Info { text } if text.starts_with(OLDER_TURNS_STUB_PREFIX)))
    {
        *text = history_stub_text(older);
    }
}

/// UI-thread application of a `/history` LIST failure (retryable): the
/// loading flag drops and the stub returns to its canonical (still
/// true) text — a stub frozen on "streaming…" would lie forever.
/// SESSION-GUARDED like the success post: a switch/`/new` already reset
/// the history lanes, and this failure describes the OLD session — a
/// late post must not notify about (or touch a stub in) a session the
/// load never described.
pub(crate) fn apply_history_list_failure(store: &Store, probed_session: &str, msg: &str) {
    if store.session_id.with_untracked(|s| *s != probed_session) {
        return;
    }
    store.notify(format!("history list failed: {msg}"));
    store.history_loading.set(false);
    let older = store.older_turns.get_untracked();
    store.fold.update(|f| restore_history_stub(f, older));
}

/// UI-thread application of "nothing older on the gateway" (list
/// drift): the stub promised older turns the gateway does not have —
/// remove it rather than leave a claim nothing can satisfy.
/// SESSION-GUARDED (same rule as the failure post above): a stale
/// none-older landing after a session switch used to zero the NEW
/// session's `older_turns` and strip its freshly-restored stub.
pub(crate) fn apply_history_none_older(store: &Store, probed_session: &str) {
    if store.session_id.with_untracked(|s| *s != probed_session) {
        return;
    }
    store.older_turns.set(0);
    store.history_loading.set(false);
    store.fold.update(|f| {
        f.items.retain(|i| {
            !matches!(i, Item::Info { text }
                if text.starts_with(OLDER_TURNS_STUB_PREFIX))
        });
    });
    store.notify("no earlier history on the gateway for this session");
}

/// THE one pause/cancel send authority (quit-delivery plan v2): one
/// bounded HTTP submit with a CALLER-MINTED command_id (the durable
/// store's dedup key — a same-id retry is exactly-once safe, runtime
/// receipt c5541), one same-id retry on TRANSIENT transport errors,
/// then the structured `VerbAck` + toasts posted to the UI thread.
/// Callers: the worker's Cmd::Pause/Cancel handlers (slash commands),
/// and the quit modal's dedicated `quit-verb-send` thread — which
/// exists because this call must never queue behind the worker's
/// sequential loop at quit time (an in-flight artifact fetch could
/// hold it for minutes against a healthy gateway).
pub fn send_verb_blocking(
    client: &GatewayClient,
    wake: &WakeHandle,
    store: Store,
    verb: crate::store::QuitVerb,
    run_id: String,
    command_id: &str,
) {
    let typ = match verb {
        crate::store::QuitVerb::Pause => "pause",
        crate::store::QuitVerb::Cancel => "cancel",
    };
    // ONE retry policy for every command lane, owned by the client
    // (`submit_command_retried`): same id (the store's dedup key makes it
    // exactly-once), one attempt on a guaranteed-fresh connection, and a
    // STICKY ambiguity flag. This lane used to carry its own copy of the
    // policy — which is exactly why the steer lane had none and lost an
    // operator's guidance to a reset socket on 2026-08-20.
    //
    // AMBIGUOUS = the request may have LEFT and only the response was
    // lost (timeout / body-level transport). Unreachable (connect never
    // made) and HTTP statuses (the server spoke) are unambiguous. Any
    // ambiguous attempt makes a final failure NON-definitive — the
    // command may have landed (adversary D2: a blanket "will NOT land"
    // overclaimed exactly there).
    let (outcome, saw_ambiguous) =
        client.submit_command_retried(command_id, &run_id, typ, serde_json::json!({}));
    match outcome {
        Ok(_) => wake.post(move || {
            match verb {
                crate::store::QuitVerb::Pause => {
                    store.paused.set(true);
                    // "Accepted", not "paused": application lands at
                    // the runner's next poll + step boundary (server
                    // audit — an in-flight LLM call finishes first,
                    // its result ledgered for resume).
                    store.notify(
                        "pause accepted — the run holds at its next step boundary (durable; /resume continues it)",
                    );
                }
                crate::store::QuitVerb::Cancel => store.notify("cancel requested"),
            }
            // Structured ack for the quit sequencer (design §3.2):
            // toast text is never matched.
            store.verb_ack.set(Some(crate::store::VerbAck {
                verb,
                run_id: run_id.clone(),
                ok: true,
                definitive: true,
                error: String::new(),
            }));
        }),
        Err(e) => {
            let msg = e.to_string();
            let definitive = !saw_ambiguous;
            wake.post(move || {
                store.notify(format!("{typ} failed: {msg}"));
                store.verb_ack.set(Some(crate::store::VerbAck {
                    verb,
                    run_id: run_id.clone(),
                    ok: false,
                    definitive,
                    error: msg.clone(),
                }));
            });
        }
    }
}

/// Cache uploaded refs back into the LIVE pending list, merged BY PATH —
/// the user may have removed/added chips while the worker uploaded, so a
/// wholesale replace would clobber their edits. Only the `uploaded` slot
/// transfers; a chip removed mid-flight stays removed (its artifact is
/// already minted server-side — session uploads are permanent — but it
/// rides no run unless re-attached).
pub fn merge_cached_refs(store: &Store, done: &[crate::store::PendingAttachment]) {
    store.pending_attachments.update(|live| {
        for item in live.iter_mut() {
            if item.uploaded.is_none() {
                if let Some(d) = done
                    .iter()
                    .find(|d| d.path == item.path && d.uploaded.is_some())
                {
                    item.uploaded = d.uploaded.clone();
                }
            }
        }
    });
}

/// Custody transfer on a STARTED run: the sent batch leaves the pending
/// list (by path — chips attached mid-flight survive) and a 📎 Info line
/// lands after the user card recording what rode this turn. `Info` never
/// folds into `chat_messages`, so the line can never leak into
/// client-carried context.
pub fn clear_sent_attachments(
    store: &Store,
    tx: &Sender<Cmd>,
    sent: &[crate::store::PendingAttachment],
) {
    store.pending_attachments.update(|live| {
        live.retain(|a| !sent.iter().any(|s| s.path == a.path));
    });
    // The drop-undo slot dies with the send: a Ctrl+O after the chips
    // rode a run would remove nothing and inject stale path text while
    // claiming "drop undone" (P1-2, probe-confirmed) — the attachment
    // is permanent server-side, so there is nothing left to undo.
    store.paste_undo.set(None);
    let line = sent
        .iter()
        .map(|a| format!("{} ({})", a.name, crate::paths::human_size(a.size)))
        .collect::<Vec<_>>()
        .join(" · ");
    store.fold.update(|f| {
        f.push_item(Item::Info {
            text: format!("📎 {line}"),
        });
        // IMAGE attachments echo as a mosaic preview (the attachments
        // design's v2 echo, completed on the operator's ask): the ref
        // carries the artifact + its owning session-memory run, so the
        // normal FetchImage lane renders exactly what was attached.
        for a in sent {
            if let Some((_, r)) = a.uploaded.as_ref() {
                if let Some((run_id, artifact_id)) = image_attachment_ref(r) {
                    f.push_item(Item::Image {
                        run_id: run_id.clone(),
                        artifact_id: artifact_id.clone(),
                        label: format!("{ATTACHED_IMAGE_LABEL}{}", a.name),
                    });
                    let _ = tx.send(Cmd::FetchImage {
                        run_id,
                        artifact_id,
                    });
                }
            }
        }
    });
}

/// What leads the transcript title of a picture the person attached, in
/// front of its file name. The preview window drops it again
/// (`ui::transcript_view`): inside a picture window it says nothing, and
/// its 16 columns are the ones a long file name needs.
pub(crate) const ATTACHED_IMAGE_LABEL: &str = "attached image: ";

/// (owning run id, artifact id) when this upload ref is an IMAGE —
/// modality first (the server's own classification), content_type
/// prefix as the fallback for older gateways.
pub(crate) fn image_attachment_ref(r: &Value) -> Option<(String, String)> {
    let is_image = r
        .get("modality")
        .and_then(Value::as_str)
        .map(|m| m == "image")
        .unwrap_or_else(|| {
            r.get("content_type")
                .and_then(Value::as_str)
                .is_some_and(|c| c.starts_with("image/"))
        });
    if !is_image {
        return None;
    }
    let artifact_id = r.get("$artifact").and_then(Value::as_str)?.to_string();
    let run_id = r.get("run_id").and_then(Value::as_str)?.to_string();
    Some((run_id, artifact_id))
}

/// The honest overlay rendered when the turn concludes from a SUBRUN's
/// records while the wrapper ROOT run has not reached a terminal status.
///
/// Thin-client doctrine (maintainer, 2026-07-23): the composer release is
/// a CLIENT decision layered over server truth — the gateway's root run
/// often stays `waiting` long after the agent answered (basic-agent
/// 0.0.2/0.0.3 park forever on a status poller; 44 live waiting roots at
/// the audit). The client must never imply the root completed; this line
/// names the divergence exactly once, right where the turn concludes.
/// (See docs/design/thin-client-conformance.md, class ii.)
///
/// Since 2026-10-10 the transcript no longer carries this sentence
/// (operator ask: two rows per turn for a fact nobody acts on): the fact
/// rides `Fold::root_open_at_conclusion` and renders as the discreet
/// `ui::chrome::ROOT_OPEN_MARKER` on the bottom chrome line, explained in
/// `/help`. Consequence, accepted: `/export` no longer records it (export
/// still renders this exact text as a "Runtime wrapper note" section if a
/// fold carries it, which none built by this client now does).
pub const SUBRUN_CONCLUSION_NOTE: &str =
    "turn concluded — the wrapper root run stays open on the gateway and finalizes server-side";

/// UI-thread half of one posted stream batch: fold the records, dispatch
/// fold effects, sync totals, and conclude the turn when the batch
/// finished it. Extracted from `stream_run`'s post closure for unit tests
/// (the `apply_start_binding` precedent — closures run via `wake.post`).
///
/// Stale-stream guard: the fold update early-returns for records from an
/// abandoned run — and then NOTHING else may touch signals either.
/// (Review finding: totals.set ran unconditionally, so one late batch
/// from a dead stream zeroed the session totals display.)
pub(crate) fn apply_stream_records(
    store: &Store,
    tx: &Sender<Cmd>,
    root: &str,
    rid: &str,
    records: &[Value],
) {
    let mut finished_now = false;
    let mut finished_failed = false;
    let mut finished_short = false;
    let mut session = crate::transcript::SessionStats::default();
    let mut current = false;
    store.fold.update(|f| {
        if f.root_run_id() != root || !f.is_following(rid) {
            return; // stale stream from a previous run
        }
        current = true;
        let was_finished = f.finished;
        for rec in records {
            for fx in f.apply(rid, rec) {
                match fx {
                    FoldEffect::FollowRun(sub) => {
                        let _ = tx.send(Cmd::Follow {
                            root_run_id: root.to_string(),
                            run_id: sub,
                        });
                    }
                    FoldEffect::FetchImage {
                        run_id,
                        artifact_id,
                    } => {
                        let _ = tx.send(Cmd::FetchImage {
                            run_id,
                            artifact_id,
                        });
                    }
                    FoldEffect::FetchAnswer {
                        run_id,
                        artifact_id,
                    } => {
                        let _ = tx.send(Cmd::FetchAnswer {
                            run_id,
                            artifact_id,
                        });
                    }
                }
            }
        }
        finished_now = f.finished && !was_finished;
        finished_failed = f.failed;
        finished_short = f.stopped_short.is_some();
        // Thin-client honesty overlay: a conclusion folded from a
        // NON-ROOT stream means the wrapper root is still open on the
        // gateway (its own stream would have concluded the turn
        // otherwise) — say so instead of silently freeing the composer
        // over a run other apps still see as waiting/running. Root-
        // stream conclusions render nothing (the root really ended).
        // Since 2026-10-10 the overlay is a fold FLAG rendered as a
        // discreet marker on the bottom chrome line, not a transcript
        // notice: the full sentence cost two rows per turn and said
        // nothing the operator acts on (`ui::chrome::footer_line`).
        if finished_now && rid != root {
            f.root_open_at_conclusion = true;
        }
        session = f.session;
    });
    if !current {
        return; // stale stream: no signal may change
    }
    retire_live_replies(store, root, rid, records);
    store.totals.set(SessionTotals {
        input_tokens: session.input_tokens,
        output_tokens: session.output_tokens,
        total_tokens: session.total_tokens,
        runs: session.runs,
    });
    if finished_now {
        // The turn's answer landed. Wrapper bundles may keep helper
        // subflows polling after this; release the composer now and
        // stop the helper streams (the root stream stays to observe
        // the eventual terminal state).
        //
        // ORDERING CONTRACT: the outcome mailbox is written BEFORE
        // the phase flip — signal writes flush effects
        // synchronously outside a dispatch batch, and the
        // queue-drain effect keys on "phase Idle": flipping the
        // phase first ran the drain against an EMPTY mailbox
        // (test-caught: a failed run's queue drained instead of
        // pausing).
        store
            .last_outcome
            .set(crate::store::RunOutcome::for_conclusion(
                finished_failed,
                false,
                finished_short,
            ));
        store.run_started.set(None);
        store.phase.set(Phase::Idle);
        let _ = tx.send(Cmd::StopFollows);
    }
}

/// Live-reply upkeep after a folded record batch: a finished turn drops
/// every bubble (the final answer replaces them), and each `llm_call`
/// whose durable record just folded retires its bubble (the record's
/// text replaces it). Touches the `live` signal only when a bubble is on
/// screen — record batches are frequent and the live lane re-renders on
/// every write.
pub fn retire_live_replies(store: &Store, root: &str, rid: &str, records: &[Value]) {
    let (on_screen, bound) = store
        .live
        .with_untracked(|l| (!l.is_empty(), l.root() == root));
    if !on_screen || !bound {
        return;
    }
    if store.fold.with_untracked(|f| f.finished) {
        store.live.update(|l| {
            l.clear();
        });
        return;
    }
    let closes = crate::live::durable_closes(rid, records);
    let hit = store.live.with_untracked(|l| {
        l.entries().iter().any(|e| {
            closes
                .iter()
                .any(|c| c.step_id == crate::live::step_id_of(&e.call_id))
        })
    });
    if hit {
        store.live.update(|l| {
            l.retire_durable(&closes);
        });
    }
}

/// UI-thread half of one live frame from the ROOT run's stream (contract
/// S). Dropped when the frame belongs to another tree or turn, when the
/// turn already finished (no bubble after the final answer), or when the
/// call's durable record is already folded (CONTRACTS.md S-2 §2) — except
/// an `unavailable` end, which by ordering always follows the record and
/// must still be said. A bubble taken down for failure/cancel/unavailable
/// leaves a one-line note in the transcript.
pub fn apply_live_event(store: &Store, root: &str, ev: crate::live::LiveEvent) {
    use crate::live::{EndReason, LiveEnd, LiveEvent};
    if !ev.root_run_id().is_empty() && ev.root_run_id() != root {
        return;
    }
    let (current, finished, closed) = store.fold.with_untracked(|f| {
        (
            f.root_run_id() == root,
            f.finished,
            f.llm_call_closed(crate::live::step_id_of(ev.call_id())),
        )
    });
    let unavailable = matches!(
        ev,
        LiveEvent::End(LiveEnd {
            reason: EndReason::Unavailable(_),
            ..
        })
    );
    if !current || finished || (closed && !unavailable) {
        return;
    }
    let mut note = None;
    store.live.update(|l| {
        l.bind_root(root);
        note = l.apply(ev);
    });
    if let Some(text) = note {
        store.fold.update(|f| {
            if f.root_run_id() == root {
                f.push_item(Item::Info { text });
            }
        });
    }
}

/// The gateway's pause state, from the ROOT stream of `root` (`event:
/// host`). Stale-stream guarded: an abandoned run's stream changes nothing.
/// Each root (re)connect first clears it — a gateway that is still paused
/// says so again the moment the stream opens.
pub fn apply_gateway_paused(store: &Store, root: &str, paused: bool) {
    if store.fold.with_untracked(|f| f.root_run_id() != root) {
        return;
    }
    store.gateway_paused.set_if_changed(paused);
}

/// The ROOT stream (re)connected: drop every live bubble before the
/// snapshots that follow rebuild the calls still open (CONTRACTS.md S-2
/// §3).
pub fn reset_live_on_connect(store: &Store, root: &str) {
    let stale = store
        .live
        .with_untracked(|l| !l.is_empty() || l.root() != root);
    if stale {
        store.live.update(|l| {
            l.bind_root(root);
            l.reset_on_connect();
        });
    }
}

/// One run's streaming loop: SSE first, polling fallback, terminal detection.
///
/// Live reply frames are taken from the ROOT run's stream only: the
/// gateway's hub is keyed by the root and a root subscriber receives its
/// children's deltas (CONTRACTS.md S-2 §1) — taking them from the child
/// streams too would double every bubble, and each child reconnect would
/// wipe the others (§3).
#[allow(clippy::too_many_arguments)]
fn stream_run(
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    tx: Sender<Cmd>,
    root_run_id: String,
    run_id: String,
    is_root: bool,
    stop: Arc<AtomicBool>,
    start_cursor: u64,
) {
    let mut cursor: u64 = start_cursor;
    // Conn::Down evidence for THIS stream thread: status-less failures in
    // a row (stream connects + REST fallback polls both count) and a
    // once-per-streak latch. Any proof of life — a parsed SSE event, a
    // clean idle/close, a successful REST poll — resets both and clears
    // the orb if this thread flipped it (before this, a Down healed by
    // SSE reconnect rather than REST stayed stuck for the whole run: the
    // idle probe is phase-gated and nothing else wrote Ok mid-run).
    let mut soft_failures: u32 = 0;
    let mut down_reported = false;
    // Jittered exponential backoff for the error path (engine 0.2.6 —
    // reactive::connection's module doc names our previous hand-roll,
    // `(500 * consecutive_errors).min(5000)` ms with NO jitter, as the
    // thundering-herd failure mode: when a gateway restarts, N per-run
    // stream threads all retried in lockstep). `Backoff` is pure math
    // (no scope, no thread affinity — safe on this stream thread): full
    // jitter in [0, min(30s, 500ms × 2^n)]. Reset on every successful
    // read — every parsed SSE step event (below; the reset keys on
    // bytes-parsed, not cursor movement — a replayed cursor still
    // proves the gateway alive), a clean idle close, and each
    // successful REST fallback poll — so a long-healthy stream can
    // never carry grown attempts into its next hiccup. Deliberate deltas vs the old hand-roll, both directions:
    // a dead gateway's retry gaps grow toward 30s (was capped 5s —
    // recovery after a long outage can wait one draw, ≤30s, mean ~15s),
    // while a broken-SSE/healthy-REST gateway is polled HOTTER (reset
    // per successful poll ⇒ draws in [0, 500ms], records at near-live
    // latency — a liveness-over-load choice).
    let mut backoff = Backoff::default();
    let mut live_frame_error_noted = false;
    let post_records = |cursor_records: Vec<Value>| {
        if cursor_records.is_empty() {
            return;
        }
        let rid = run_id.clone();
        let root = root_run_id.clone();
        let tx = tx.clone();
        wake.post(move || apply_stream_records(&store, &tx, &root, &rid, &cursor_records));
    };

    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let wake_cursor = wake.clone();
        if is_root {
            let root = root_run_id.clone();
            wake.post(move || {
                reset_live_on_connect(&store, &root);
                apply_gateway_paused(&store, &root, false);
            });
        }
        let wake_live = wake.clone();
        let wake_host = wake.clone();
        let outcome = client.stream_ledger_with_host(
            &run_id,
            cursor,
            &stop,
            // Every parsed step event IS a successful read (this
            // callback fires per parseable envelope, advancing or not —
            // bytes parsed prove the gateway alive): reset the backoff
            // schedule here so grown attempts never survive a healthy
            // stream into its next drop (the "reset on every successful
            // read" contract, made true at the source). The same proof
            // clears the Down evidence — transition-gated so a healthy
            // stream posts nothing.
            |c| {
                cursor = c.max(cursor);
                backoff.reset();
                if soft_failures > 0 || down_reported {
                    soft_failures = 0;
                    down_reported = false;
                    wake_cursor.post(move || {
                        store.conn.set_if_changed(Conn::Ok);
                    });
                }
            },
            // One post per network read: live records reach the UI at
            // arrival cadence (batching across reads held the approval
            // modal hostage — live-verified failure).
            &post_records,
            // F7: malformed/undecodable SSE step payloads are COUNTED and
            // surfaced, never silently dropped — a fold running on a
            // record stream with holes must say so (the cursor already
            // advanced past them; a resync would re-skip the same bytes).
            |n| {
                let wake = wake.clone();
                let run = run_id.clone();
                wake.post(move || {
                    store.fold.update(|f| {
                        // Stale-stream guard (the post_records rule): an
                        // abandoned run's skip notice must not land in
                        // the NEW run's transcript.
                        if !f.is_following(&run) {
                            return;
                        }
                        f.push_item(crate::transcript::Item::Info {
                            text: format!(
                                "{n} undecodable record(s) skipped on {run} — details may be incomplete"
                            ),
                        });
                    });
                });
            },
            // Live reply frames (contract S): root stream only (see the
            // doc above). A frame that breaks the contract is said ONCE
            // per stream — the durable answer still lands, so one line
            // is enough, and a broken hub must not flood the transcript.
            |ev| {
                if !is_root {
                    return;
                }
                let root = root_run_id.clone();
                match ev {
                    Ok(ev) => wake_live.post(move || apply_live_event(&store, &root, ev)),
                    Err(reason) => {
                        if live_frame_error_noted {
                            return;
                        }
                        live_frame_error_noted = true;
                        wake_live.post(move || {
                            store.fold.update(|f| {
                                if f.root_run_id() != root {
                                    return;
                                }
                                f.push_item(crate::transcript::Item::Info {
                                    text: format!(
                                        "live reply frame unreadable ({reason}) — live text may be incomplete; the answer still arrives when the call completes"
                                    ),
                                });
                            });
                        });
                    }
                }
            },
            // The gateway's pause state (`event: host`): root stream only,
            // like the live frames — every stream of the tree carries it.
            |paused| {
                if !is_root {
                    return;
                }
                let root = root_run_id.clone();
                wake_host.post(move || apply_gateway_paused(&store, &root, paused));
            },
        );

        match outcome {
            Ok(true) => {
                // Gateway said done: the run is terminal. Drain the REST
                // tail first — records can land in the terminal-save
                // window after the stream's own final drain (the poll
                // path always had this belt; without it here a subrun's
                // flow-end record arriving in that window was never read
                // and `finish` concluded "completed without a readable
                // final answer" over an answered run — cycle-2 review
                // F4). Cursor-based: usually one empty page.
                drain_rest(&client, &run_id, &mut cursor, &post_records);
                finish(&client, &wake, &store, &tx, &root_run_id, &run_id, is_root);
                return;
            }
            Ok(false) => {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // The stream lane answered (connect + headers + clean
                // idle/close): the gateway is talking — clear any Down
                // this thread flipped.
                if soft_failures > 0 || down_reported {
                    soft_failures = 0;
                    down_reported = false;
                    wake.post(move || {
                        store.conn.set_if_changed(Conn::Ok);
                    });
                }
                backoff.reset();
                // Idle or clean close without done: check status, reconnect.
                match client.get_run(&run_id) {
                    Ok(v) => {
                        let status = v.get("status").and_then(Value::as_str).unwrap_or("");
                        if matches!(status, "completed" | "failed" | "cancelled") {
                            drain_rest(&client, &run_id, &mut cursor, &post_records);
                            finish(&client, &wake, &store, &tx, &root_run_id, &run_id, is_root);
                            return;
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(500)),
                }
            }
            Err(e) => {
                // Fatal HTTP statuses never heal by retrying: report and stop.
                if matches!(e.status, Some(401) | Some(403) | Some(404)) {
                    let msg = e.to_string();
                    let run = run_id.clone();
                    wake.post(move || {
                        // Stale-stream guard (the post_records rule —
                        // this arm was the ONE unguarded poster, found
                        // by the 0.2.6 adversary pass): a stop set while
                        // stream_ledger was in flight must not land an
                        // abandoned run's error card in the NEW run's
                        // transcript.
                        if !store.fold.with_untracked(|f| f.is_following(&run)) {
                            return;
                        }
                        store.notify(format!("stream failed: {msg}"));
                        store.fold.update(|f| {
                            f.push_item(crate::transcript::Item::Error {
                                text: format!("run stream refused ({msg}) — check credentials (/doctor, /login)"),
                            });
                        });
                    });
                    if is_root {
                        finish(&client, &wake, &store, &tx, &root_run_id, &run_id, is_root);
                    }
                    return;
                }
                // Down policy (see `marks_gateway_down`): connect-refused
                // flips the orb NOW; status-less soft errors (a 75s header
                // timeout against a busy gateway, a mid-stream reset) flip
                // only after STREAM_DOWN_AFTER in a row; HTTP statuses
                // (5xx/429) prove reachability and never flip — every one
                // of those used to brand the app "gateway unreachable" on
                // the FIRST blip while /api/health answered in ~1ms.
                if e.status.is_none() {
                    soft_failures = soft_failures.saturating_add(1);
                }
                if !down_reported && marks_gateway_down(&e, soft_failures, STREAM_DOWN_AFTER) {
                    down_reported = true;
                    let gone = e.is_gone();
                    let msg = e.to_string();
                    wake.post(move || {
                        store.conn.set_if_changed(Conn::Down(msg, gone));
                    });
                }
                // Poll fallback: the run is durable server-side; keep folding
                // from the REST ledger until the stream comes back. Pacing is
                // the jittered backoff — a successful REST read resets it (the
                // gateway answered; subsequent polls draw near the 500ms base),
                // while a dead gateway grows the draw toward the 30s cap and N
                // stream threads decorrelate instead of retrying in lockstep.
                for _ in 0..8 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    match client.get_ledger(&run_id, cursor, 500) {
                        Ok((items, next)) => {
                            soft_failures = 0;
                            down_reported = false;
                            backoff.reset();
                            wake.post(move || {
                                store.conn.set_if_changed(Conn::Ok);
                            });
                            cursor = next;
                            post_records(items);
                            if let Ok(v) = client.get_run(&run_id) {
                                let status = v.get("status").and_then(Value::as_str).unwrap_or("");
                                if matches!(status, "completed" | "failed" | "cancelled") {
                                    // The status probe runs AFTER the page read:
                                    // completion may have appended in between.
                                    // Match the SSE/clean-close terminal paths;
                                    // never discard that final ledger tail.
                                    drain_rest(&client, &run_id, &mut cursor, &post_records);
                                    finish(
                                        &client,
                                        &wake,
                                        &store,
                                        &tx,
                                        &root_run_id,
                                        &run_id,
                                        is_root,
                                    );
                                    return;
                                }
                            }
                        }
                        Err(pe) => {
                            // Failed fallback polls are the same evidence
                            // stream: count them so a genuinely wedged
                            // gateway (accepting, never answering) still
                            // reaches the threshold instead of hiding
                            // behind "the stream will retry".
                            if pe.status.is_none() {
                                soft_failures = soft_failures.saturating_add(1);
                            }
                            if !down_reported
                                && marks_gateway_down(&pe, soft_failures, STREAM_DOWN_AFTER)
                            {
                                down_reported = true;
                                let gone = pe.is_gone();
                                let msg = pe.to_string();
                                wake.post(move || {
                                    store.conn.set_if_changed(Conn::Down(msg, gone));
                                });
                            }
                        }
                    }
                    std::thread::sleep(backoff.next_delay());
                }
            }
        }
    }
}

fn drain_rest(
    client: &GatewayClient,
    run_id: &str,
    cursor: &mut u64,
    post_records: &impl Fn(Vec<Value>),
) {
    // Belt over the gateway's final drain: catch records appended in the
    // terminal-save window. Page until a short page — one page is not a
    // bound on the backlog.
    loop {
        match client.get_ledger(run_id, *cursor, 1000) {
            Ok((items, next)) => {
                *cursor = next;
                let short = items.len() < 1000;
                post_records(items);
                if short {
                    return;
                }
            }
            Err(_) => return,
        }
    }
}

fn finish(
    client: &GatewayClient,
    wake: &WakeHandle,
    store: &Store,
    tx: &Sender<Cmd>,
    root_run_id: &str,
    run_id: &str,
    is_root: bool,
) {
    // F4: never fabricate "completed" when the status cannot be read —
    // the old `unwrap_or("completed")` turned an unreachable gateway (or
    // a token that expired mid-run) into a false Success outcome, and the
    // queue drained against a dead gateway. Retry briefly (the gateway
    // may be mid-restart), then report the honest "unknown" (error card +
    // Failed outcome via `run_terminal`).
    let mut status: Option<String> = None;
    let mut terminal_output = None;
    // Who answered this turn (the run summary's `author`, a gateway with
    // turn authors; None on an older one — the answer then stays the
    // plain "assistant" row).
    let mut author = None;
    for attempt in 0..3u32 {
        if let Ok(v) = client.get_run(run_id) {
            if let Some(s) = v.get("status").and_then(Value::as_str) {
                let s = s.trim();
                if !s.is_empty() {
                    status = Some(s.to_string());
                    author = crate::mention::author_from_value(v.get("author"));
                    // The authenticated run snapshot is another authoritative
                    // output surface. Keep its own output if a final ledger
                    // read failed, rather than declaring a readable answer lost.
                    if s == "completed" {
                        terminal_output = v.get("output").filter(|o| !o.is_null()).map(|output| {
                            serde_json::json!({
                                "run_id": run_id,
                                "node_id": v.get("current_node").and_then(Value::as_str).unwrap_or(""),
                                "status": "completed",
                                "result": {"completed": true, "output": output}
                            })
                        });
                    }
                    break;
                }
            }
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    let status = status.unwrap_or_else(|| "unknown".into());
    if !is_root {
        // SUBRUN terminal (the failed-agent P0, live tree 76fc3fcb…/
        // 9c5cad22…): the ANSWER-SOURCE agent run reaching a terminal
        // status IS the turn's conclusion when no conclusion record ever
        // folded — the wrapper root absorbs the failure and parks forever
        // on its status poller, so the old "subrun streams end quietly"
        // swallowed the only signal the turn would ever get. The fold's
        // `subrun_terminal` decides (helpers/goal iterations no-op); an
        // "unknown" status never concludes a turn from a subrun — a
        // transient status-read failure on a helper must not kill a
        // healthy run.
        if status == "unknown" {
            return;
        }
        let store = *store;
        let root = root_run_id.to_string();
        let rid = run_id.to_string();
        let tx = tx.clone();
        wake.post(move || {
            if let Some(output) = terminal_output {
                apply_stream_records(&store, &tx, &root, &rid, &[output]);
            }
            let mut concluded_now = false;
            let mut failed = false;
            let mut short = false;
            store.fold.update(|f| {
                if f.root_run_id() != root || !f.is_following(&rid) {
                    return; // stale stream from a previous run
                }
                let was_finished = f.finished;
                f.subrun_terminal(&rid, &status);
                concluded_now = f.finished && !was_finished;
                failed = f.failed;
                short = f.stopped_short.is_some();
            });
            if concluded_now && store.live.with_untracked(|l| !l.is_empty()) {
                store.live.update(|l| {
                    l.clear();
                });
            }
            if concluded_now {
                // Same ordering contract as stream_run's finished_now
                // branch: outcome mailbox BEFORE the phase flip.
                store
                    .last_outcome
                    .set(crate::store::RunOutcome::for_conclusion(
                        failed,
                        status == "cancelled",
                        short,
                    ));
                store.run_started.set(None);
                store.phase.set(Phase::Idle);
                let _ = tx.send(Cmd::StopFollows);
            }
        });
        return;
    }
    let store = *store;
    let root = root_run_id.to_string();
    let rid = run_id.to_string();
    let tx = tx.clone();
    wake.post(move || {
        if let Some(output) = terminal_output {
            apply_stream_records(&store, &tx, &root, &rid, &[output]);
        }
        let mut current = false;
        let mut was_finished = false;
        store.fold.update(|f| {
            if f.root_run_id() != root {
                return; // a newer run took over; this outcome is history
            }
            current = true;
            was_finished = f.finished;
            f.run_terminal(&status);
            if let Some(a) = &author {
                let from = f.turn_start();
                f.stamp_answers_from(from, a);
            }
        });
        if current && store.live.with_untracked(|l| !l.is_empty()) {
            // The run ended: whatever was still streaming is over (the
            // hub sends a synthetic delta_end too — this is the belt).
            store.live.update(|l| {
                l.clear();
            });
        }
        if current {
            // Outcome mailbox for the queue-drain effect — written BEFORE
            // the phase flip (ordering contract; see the finished_now
            // branch in `stream_run`). Skipped when the answer already
            // delivered it (finished_now fired earlier and the fold was
            // already finished) — the root's much-later terminal must not
            // re-trigger a drain that already ran.
            if !was_finished {
                store.last_outcome.set(match status.as_str() {
                    "completed" => crate::store::RunOutcome::Success,
                    "cancelled" => crate::store::RunOutcome::Cancelled,
                    _ => crate::store::RunOutcome::Failed,
                });
            }
            store.run_started.set(None);
            store.phase.set(Phase::Idle);
        }
    });
}

/// UI-thread half of one preview load: fill the OPEN preview's body —
/// but only while `seq` still names it. A body that arrives after the
/// operator previewed something else (or closed the modal) is dropped
/// on the floor; the `upsert_image` lesson one lane over is that a late
/// arrival must never repaint a newer subject.
pub fn apply_preview(store: &Store, seq: u64, body: crate::preview::PreviewBody) {
    apply_fetched_preview(store, seq, None, body);
}

/// [`apply_preview`] for a body whose bytes came from the gateway with no
/// size known beforehand (a transcript picture): `size` is the byte count
/// that arrived, written with the body so the header names it. `None`
/// (the fetch failed, or the size was known at open) leaves it alone.
pub fn apply_fetched_preview(
    store: &Store,
    seq: u64,
    size: Option<u64>,
    body: crate::preview::PreviewBody,
) {
    // Check BEFORE writing: `Signal::update` dirties the signal
    // unconditionally, and a rejected body would still re-run the
    // modal's wrap memo over the whole document for nothing.
    let mine = store
        .preview
        .with_untracked(|p| p.as_ref().is_some_and(|s| s.seq == seq));
    if !mine {
        return;
    }
    let mut body = Some(body);
    store.preview.update(|slot| {
        if let Some(state) = slot.as_mut() {
            if let Some(b) = body.take() {
                state.body = b;
                if let Some(n) = size {
                    state.size = Some(n);
                }
            }
        }
    });
}

/// Decode-time pixel ceiling for transcript images (F3), contain-fit.
/// The in-feed mosaic renders at most IMAGE_ROWS (14) cell rows — ≤ 56 px
/// tall even on the densest glyph ladder (braille, 2×4 px/cell) — and a
/// few hundred cells wide; this box carries 3× headroom over that, so
/// the pre-scale is invisible in the rendered mosaic while a worst-case
/// entry drops from ~67 MB (4096² RGBA) to ≤ ~0.7 MB. Revisit when
/// protocol-grade rendering (engine backlog 0280) reaches feed blocks —
/// kitty/iTerm2 passthrough would want more resolution than this.
const IMAGE_PX_CEILING: (u32, u32) = (1024, 168);

/// Contain-fit `bitmap` within [`IMAGE_PX_CEILING`] (bilinear; aspect
/// preserved; never upscales). Pure — runs on the worker thread at
/// decode time, so the UI thread only ever sees bounded bitmaps.
pub fn downscale_for_transcript(
    bitmap: abstracttui::widgets::Bitmap,
) -> abstracttui::widgets::Bitmap {
    let (w, h) = (bitmap.width(), bitmap.height());
    let (cw, ch) = IMAGE_PX_CEILING;
    if w <= cw && h <= ch {
        return bitmap;
    }
    let scale = (cw as f64 / w.max(1) as f64).min(ch as f64 / h.max(1) as f64);
    let nw = ((w as f64 * scale).round() as u32).clamp(1, cw);
    let nh = ((h as f64 * scale).round() as u32).clamp(1, ch);
    bitmap.resize_bilinear(nw, nh)
}

/// Run snapshots (`GET /runs/{id}`) of the restored `@entity` mention
/// turns, by run id (list rows `workflow_id` "entity-mention", 2026-11-08).
/// A mention turn has no ledger: its snapshot holds its reply, author,
/// `repeat_of` and `updated_at`. Read before the bundles, so the bloc is
/// ordered without holding every bundle at once.
pub(crate) type MentionSnapshots =
    std::collections::HashMap<String, crate::gateway::GwResult<Value>>;

fn is_mention_row(run: &Value) -> bool {
    run.get("workflow_id").and_then(Value::as_str) == Some(crate::mention::MENTION_WORKFLOW_ID)
}

pub(crate) fn mention_snapshots(client: &GatewayClient, rows: &[&Value]) -> MentionSnapshots {
    rows.iter()
        .filter(|r| is_mention_row(r))
        .filter_map(|r| r.get("run_id").and_then(Value::as_str))
        .filter(|rid| !rid.is_empty())
        .map(|rid| (rid.to_string(), client.get_run(rid)))
        .collect()
}

/// The bloc's rows in reading order (`mention::order_restored`): each
/// mention's answer right after the turn whose words it repeats, answers
/// to the same words by `updated_at`; everything else as listed.
pub(crate) fn restored_order<'a>(rows: Vec<&'a Value>, snaps: &MentionSnapshots) -> Vec<&'a Value> {
    crate::mention::order_restored(rows, |r| {
        let rid = r.get("run_id").and_then(Value::as_str).unwrap_or("");
        let snap = snaps.get(rid).and_then(|s| s.as_ref().ok());
        let repeat_of = snap
            .and_then(|s| s.get("repeat_of"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let updated = snap
            .and_then(|s| s.get("updated_at"))
            .or_else(|| r.get("updated_at"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        (rid.to_string(), repeat_of, updated)
    })
}

/// A restored mention turn's reply, from its run snapshot, appended as
/// that entity's answer — or an error row saying it could not be read.
/// Any other turn, or one already answered: no-op.
pub(crate) fn restore_mention_reply(
    fold: &mut crate::transcript::Fold,
    run: &Value,
    snaps: &MentionSnapshots,
    from: usize,
) {
    if !is_mention_row(run) {
        return;
    }
    let answered = fold.items[from.min(fold.items.len())..].iter().any(|i| {
        matches!(
            i,
            Item::Assistant {
                final_answer: true,
                ..
            }
        )
    });
    if answered {
        return;
    }
    let rid = run.get("run_id").and_then(Value::as_str).unwrap_or("");
    let short = &rid[..rid.len().min(8)];
    let item = match snaps.get(rid) {
        Some(Ok(v)) => match crate::mention::reply_from_run(v) {
            Some((text, author)) => Item::Assistant {
                text,
                final_answer: true,
                author,
            },
            None => Item::Error {
                text: format!("this mention turn holds no reply — run {short}"),
            },
        },
        Some(Err(e)) => Item::Error {
            text: format!("the reply of one mention could not be restored — run {short}: {e}"),
        },
        None => Item::Error {
            text: format!("the reply of one mention was not read — run {short}"),
        },
    };
    fold.push_item(item);
}

/// Fold one prior run tree (a `history_bundle`) into `fold` as a full-detail
/// turn: the user's prompt card, then the tree's ledgers root-first through
/// the normal fold (cycles, tool cards, answers — identical to the live
/// render). Terminal-run hygiene: an old run must never leave a pending
/// prompt behind, and an answerless failed run says so.
/// Returns true when the turn contributed anything.
/// A turn the agent was not asked to answer (mentions routing, operator
/// 2026-11-10): the person's turn the gateway recorded for a message whose
/// chips named entities and not the agent. The marker is the gateway's,
/// `agent_addressed: false` on the turn's row (`GET /runs`, the run, the
/// history); absent or true is an ordinary turn.
pub(crate) fn agent_not_addressed(row: Option<&Value>) -> bool {
    row.and_then(|r| r.get("agent_addressed"))
        .and_then(Value::as_bool)
        == Some(false)
}

pub fn rehydrate_run_into(
    fold: &mut crate::transcript::Fold,
    root_run_id: &str,
    bundle: &Value,
    failed: bool,
    effects_out: &mut Vec<FoldEffect>,
) -> bool {
    rehydrate_turn_into(fold, root_run_id, bundle, failed, false, effects_out)
}

/// [`rehydrate_run_into`] for one listed turn. `unaddressed`: its list row
/// says the agent was not addressed ([`agent_not_addressed`]; the bundle's
/// own `run` row is read too). Such a turn restores as it showed live: the
/// person's words, no "without a readable final answer" line, no "(this
/// turn ended without an answer)"; the entities' answers follow it.
pub(crate) fn rehydrate_turn_into(
    fold: &mut crate::transcript::Fold,
    root_run_id: &str,
    bundle: &Value,
    failed: bool,
    unaddressed: bool,
    effects_out: &mut Vec<FoldEffect>,
) -> bool {
    let unaddressed = unaddressed || agent_not_addressed(bundle.get("run"));
    let before = fold.items.len();
    let prompt = bundle
        .get("input_data")
        .and_then(|i| i.get("prompt"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    // An `@entity` mention repeats the words of the person's own turn
    // (`run.repeat_of`): when that turn is restored here its card already
    // shows them, so they are shown once.
    let repeat_of = bundle
        .get("run")
        .and_then(|r| r.get("repeat_of"))
        .and_then(Value::as_str)
        .filter(|r| !r.is_empty());
    let repeated = repeat_of.is_some_and(|r| fold.prompted_runs.iter().any(|p| p == r));
    if !prompt.is_empty() && !repeated {
        fold.push_item(Item::user(prompt));
        fold.prompted_runs.push(root_run_id.to_string());
        // A mention of a turn NOT restored here (a message to entities only:
        // its recorded turn has no run in the list) shows the words once: the
        // next mention repeating that turn folds into this card (operator
        // round 6, 2026-11-11: "my message and then both of their messages").
        if let Some(r) = repeat_of {
            fold.prompted_runs.push(r.to_string());
        }
    }
    push_attachments_line(fold, bundle, effects_out);
    fold.begin_run(root_run_id);
    if unaddressed {
        fold.entities_answer_this_turn();
    }
    // Replay: done summaries keep their ledger-true facts but omit
    // elapsed (fold-time instants are not turn durations).
    fold.replay = true;
    let _ = fold_bundle_chronologically(fold, root_run_id, bundle, effects_out);
    fold.replay = false;
    // Who answered this turn (the bundle's `run.author`, a gateway with
    // turn authors): the answers it restored say so.
    if let Some(author) =
        crate::mention::author_from_value(bundle.get("run").and_then(|r| r.get("author")))
    {
        fold.stamp_answers_from(before, &author);
    }
    let has_answer = fold.items[before..].iter().any(|i| {
        matches!(
            i,
            Item::Assistant {
                final_answer: true,
                ..
            }
        )
    });
    if !has_answer && failed && !unaddressed {
        fold.push_item(Item::Error {
            text: "(this turn ended without an answer)".into(),
        });
    }
    // A prior run is HISTORY: whatever wait it died holding must not prompt.
    fold.pending_wait = None;
    fold.activity.clear();
    // F9: a replayed run that died mid-LLM-call (started with no
    // completion) must not arm the "model call Nm — provider may be
    // slow" hint on an idle, freshly-restored session.
    fold.clear_llm_inflight();
    fold.items.len() > before
}

/// What a chronological bundle fold discovered — the live-attach
/// currency: per-ledger record counts (stream cursors) plus every run
/// id the tree's own records declared (children a live attach must
/// follow even when their ledger entry is missing from the bundle).
pub struct BundleFoldReport {
    /// (run_id, LEDGER cursor of the last folded record) per bundle
    /// ledger — a stream resuming this run starts AFTER this cursor.
    /// The envelope's own `cursor` field, never the folded-record
    /// count (tail-windowed ledgers make the count diverge and a
    /// count-based resume re-serves duplicates — server audit).
    pub cursors: Vec<(String, u64)>,
    /// Run ids discovered via the tree's own spawn/wait records.
    pub discovered: Vec<String>,
    /// Honest-partiality notes: ledgers whose wrapper admits more
    /// records than the window carried (rendered as Info items ahead
    /// of the fold — never a silent hole).
    pub omissions: Vec<String>,
}

/// The shared TWO-PASS chronological fold of a history bundle's ledgers
/// (live P0, 2026-07-23: "when resuming the session I do not get the
/// same messages as before" — the report sat mid-transcript with the
/// whole tree's cycles/tools AFTER it).
///
/// PASS 1 — discovery walk (cycle-2 review F1, unchanged in spirit):
/// BFS from the root through the fold's own FollowRun effects, run
/// against a SCRATCH fold, collecting every record with a per-ledger
/// carried-forward ARRIVAL-time key (`ended_at` first — a completed
/// record reached the live screen when the step ENDED, so keying a
/// 518s tool batch by its start would replay it before sibling records
/// live rendered first (adversary P2-5) — `started_at` fallback).
/// Discovery order is the answer-binding invariant's floor (an unknown
/// parent reads as first-level; a deep child folding before its
/// discovering record would bind as the answer source). Ledgers
/// unreachable by discovery (trimmed captures) collect last, in id
/// order, so no recorded work is hidden.
///
/// PASS 2 — chronological STABLE sort by that key, then the real fold.
/// Live, records from every stream in the tree interleave by arrival;
/// folding whole ledgers sequentially put the root's ledger (which
/// ENDS with the final answer) first and every child's cycles/tools
/// after the answer. Real gateway records always carry timestamps, so
/// the sort reproduces the live interleave — and chronology implies
/// discovery order live (a child's first record cannot precede the
/// parent record that spawned it). Timestamp-less captures (trimmed
/// test fixtures) all key as "" and the STABLE sort preserves pass-1
/// order — the F1 behavior, byte-identical, by construction.
///
/// Wire-shape tolerances carried from the original reader:
/// `{run_id, total, items}` wrappers, bare arrays, `{cursor, record}`
/// envelopes, bare records.
fn fold_bundle_chronologically(
    fold: &mut crate::transcript::Fold,
    root_run_id: &str,
    bundle: &Value,
    effects_out: &mut Vec<FoldEffect>,
) -> BundleFoldReport {
    let mut report = BundleFoldReport {
        cursors: Vec::new(),
        discovered: Vec::new(),
        omissions: Vec::new(),
    };
    // Server-declared degradations (runtime R4, 2026-07-25: the bundle
    // now reports every degradation it survives — subtree discovery
    // failures, tail windows, torn-row skips; empty list = clean
    // export). A bundle that says it cannot be complete renders that
    // ahead of the fold — the operator's no-silent-failing ruling,
    // server half. Schema-tolerant: strings or objects (kind + detail
    // preferred), capped like the splash notices.
    if let Some(warnings) = bundle.get("warnings").and_then(Value::as_array) {
        const WARN_CAP: usize = 6;
        for w in warnings.iter().take(WARN_CAP) {
            let text = match w {
                Value::String(s) => s.trim().to_string(),
                Value::Object(o) => {
                    let kind = ["kind", "code", "warning"]
                        .iter()
                        .find_map(|k| o.get(*k).and_then(Value::as_str))
                        .unwrap_or("");
                    let detail = ["detail", "message", "text"]
                        .iter()
                        .find_map(|k| o.get(*k).and_then(Value::as_str))
                        .unwrap_or("");
                    match (kind.is_empty(), detail.is_empty()) {
                        (false, false) => format!("{kind}: {detail}"),
                        (false, true) => kind.to_string(),
                        (true, false) => detail.to_string(),
                        (true, true) => w.to_string(),
                    }
                }
                other => other.to_string(),
            };
            if !text.is_empty() {
                report.omissions.push(format!("(history export: {text})"));
            }
        }
        if warnings.len() > WARN_CAP {
            report.omissions.push(format!(
                "(history export: +{} more warning(s))",
                warnings.len() - WARN_CAP
            ));
        }
    }
    let Some(ledgers) = bundle.get("ledgers").and_then(Value::as_object) else {
        // A ledger-less bundle still surfaces its warnings.
        for note in &report.omissions {
            fold.push_item(Item::Info { text: note.clone() });
        }
        return report;
    };
    let mut scratch = crate::transcript::Fold::new();
    scratch.begin_run(root_run_id);
    let mut keyed: Vec<(String, String, Value)> = Vec::new(); // (ts, run_id, rec)
    let collect = |scratch: &mut crate::transcript::Fold,
                   run_id: &str,
                   entry: &Value,
                   keyed: &mut Vec<(String, String, Value)>,
                   report: &mut BundleFoldReport|
     -> Vec<String> {
        let mut discovered = Vec::new();
        let records = entry.get("items").or(Some(entry)).and_then(Value::as_array);
        let mut last_ts = String::new();
        let mut count: u64 = 0;
        // Resume cursor: the LAST envelope's own `cursor` field — the
        // ledger's absolute position. The folded-record COUNT diverges
        // on tail-windowed ledgers (server audit: a long-waiting root
        // crosses the 2,000-record window in ~75min; a count-based
        // resume then re-serves duplicates).
        let mut last_cursor: Option<u64> = None;
        if let Some(records) = records {
            for item in records {
                if let Some(c) = item.get("cursor").and_then(Value::as_u64) {
                    last_cursor = Some(c);
                }
                let rec = item.get("record").filter(|r| r.is_object()).unwrap_or(item);
                let ts = rec
                    .get("ended_at")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        rec.get("started_at")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                    });
                if let Some(ts) = ts {
                    last_ts = ts.trim().to_string();
                }
                for fx in scratch.apply(run_id, rec) {
                    if let FoldEffect::FollowRun(sub) = fx {
                        discovered.push(sub);
                    }
                }
                keyed.push((last_ts.clone(), run_id.to_string(), rec.clone()));
                count += 1;
            }
        }
        // Honest partiality (server audit: tail windows + torn-row
        // skips degrade to SILENT omission server-side — the client
        // must at least name what the wrapper admits to).
        if let Some(total) = entry.get("total").and_then(Value::as_u64) {
            if total > count {
                report.omissions.push(format!(
                    "({} older record(s) of run {} were not in this replay window)",
                    total - count,
                    &run_id[..run_id.len().min(8)]
                ));
            }
        }
        report
            .cursors
            .push((run_id.to_string(), last_cursor.unwrap_or(count)));
        discovered
    };
    let mut queue: Vec<String> = vec![root_run_id.to_string()];
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut qi = 0usize;
    while qi < queue.len() {
        let k = queue[qi].clone();
        qi += 1;
        if !visited.insert(k.clone()) {
            continue;
        }
        if let Some(entry) = ledgers.get(&k) {
            let found = collect(&mut scratch, &k, entry, &mut keyed, &mut report);
            for sub in &found {
                report.discovered.push(sub.clone());
            }
            queue.extend(found);
        }
    }
    let mut leftovers: Vec<&String> = ledgers
        .keys()
        .filter(|k| !visited.contains(k.as_str()))
        .collect();
    leftovers.sort();
    for k in leftovers {
        let _ = collect(
            &mut scratch,
            k,
            &ledgers[k.as_str()],
            &mut keyed,
            &mut report,
        );
    }
    // Stable by construction (`sort_by` is stable): equal keys keep
    // pass-1 discovery order.
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    for note in &report.omissions {
        fold.push_item(Item::Info { text: note.clone() });
    }
    for (_ts, rid, rec) in &keyed {
        for fx in fold.apply(rid, rec) {
            match fx {
                FoldEffect::FollowRun(_) => {}
                FoldEffect::FetchImage { .. } | FoldEffect::FetchAnswer { .. } => {
                    effects_out.push(fx)
                }
            }
        }
    }
    report
}

/// Rehydrate a LIVE run's already-written backlog (adversary P1-3: the
/// attach door replayed per-run in follow order — the same misorder the
/// terminal-replay fix killed — and a conclusion inside a replayed
/// backlog raced `StopFollows` against followers still posting their
/// history, measurably dropping 85-97% of a wrapper turn's detail).
/// Differences from the terminal path, all deliberate:
/// - `pending_wait` SURVIVES — a live run parked on an approval must
///   re-prompt after the swap;
/// - inflight clocks SURVIVE (back-dated by `inflight_anchor`) — the
///   strip shows honest elapsed for a mid-execution reattach;
/// - no "(this turn ended without an answer)" card — the turn is live;
/// - returns the per-ledger cursors + discovered ids so the caller
///   streams from where the bundle ends instead of replaying from 0.
pub fn rehydrate_live_backlog_into(
    fold: &mut crate::transcript::Fold,
    root_run_id: &str,
    bundle: &Value,
    effects_out: &mut Vec<FoldEffect>,
) -> BundleFoldReport {
    let prompt = bundle
        .get("input_data")
        .and_then(|i| i.get("prompt"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !prompt.is_empty() {
        fold.push_item(Item::user(prompt));
    }
    push_attachments_line(fold, bundle, effects_out);
    fold.begin_run(root_run_id);
    // Same replay rule as the terminal-path fold: a LIVE run's backlog
    // normally doesn't conclude, but a just-concluded race would push
    // a summary — its elapsed must not read as fold time.
    fold.replay = true;
    let report = fold_bundle_chronologically(fold, root_run_id, bundle, effects_out);
    fold.replay = false;
    report
}

/// Rehydrate the `📎` line (and image-attachment previews) from
/// `input_data.context.attachments` — the restore renders what the live
/// send recorded (filename from the ref; refs carry no size, so
/// name-only). Both bundle folds call this right after the user card,
/// mirroring the live `clear_sent_attachments` placement.
fn push_attachments_line(
    fold: &mut crate::transcript::Fold,
    bundle: &Value,
    effects_out: &mut Vec<FoldEffect>,
) {
    let refs: Vec<Value> = bundle
        .get("input_data")
        .and_then(|i| i.get("context"))
        .and_then(|c| c.get("attachments"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if refs.is_empty() {
        return;
    }
    let names: Vec<String> = refs
        .iter()
        .filter_map(|r| {
            r.get("filename")
                .and_then(Value::as_str)
                .or_else(|| r.get("$artifact").and_then(Value::as_str))
                .map(str::to_string)
        })
        .collect();
    if !names.is_empty() {
        fold.push_item(Item::Info {
            text: format!("📎 {}", names.join(" · ")),
        });
    }
    for r in &refs {
        if let Some((run_id, artifact_id)) = image_attachment_ref(r) {
            let name = r.get("filename").and_then(Value::as_str).unwrap_or("image");
            fold.push_item(Item::Image {
                run_id: run_id.clone(),
                artifact_id: artifact_id.clone(),
                label: format!("{ATTACHED_IMAGE_LABEL}{name}"),
            });
            effects_out.push(FoldEffect::FetchImage {
                run_id,
                artifact_id,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// /resources lane: own-thread jobs (never the serial command loop)
// ---------------------------------------------------------------------------
//
// `/host/state` is SLOW by contract and the control-plane read timeout
// is 60s — running it (or the model mutations) synchronously on the
// command loop would stall Cancel/Pause/Steer behind a hung gateway for
// up to a minute, exactly the starvation the gpu/entities lanes were
// moved off-loop to prevent. Each job is a ONE-SHOT thread (no polling;
// the no-polling contract for /host/state holds) that posts its result
// through the WakeHandle; a panic surfaces as a notice, never a silent
// loss (the `spawn_named` discipline).

/// Spawn one `/resources`-lane job on its own named thread with the
/// worker panic surface. The seam the threading test pins: the BODY runs
/// off the calling thread, and this call returns without waiting on it.
pub(crate) fn spawn_host_thread(
    name: &'static str,
    wake: WakeHandle,
    store: Store,
    body: impl FnOnce() + Send + 'static,
) {
    let _ = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
            if let Err(payload) = result {
                let msg = panic_text(payload.as_ref());
                wake.post(move || store.notify(format!("{name} thread died: {msg}")));
            }
        });
}

/// Fold one `/host/state` outcome into the store — UI THREAD ONLY
/// (called from posted closures). The honesty arms mirror the gpu
/// poller: 404 = Unsupported (a truth, not an error); another failure
/// with an earlier fetch in hand marks it STALE (kept visible, marked —
/// never indistinguishable from fresh) and says why; with nothing to
/// keep, the honest Error state.
pub(crate) fn apply_host_state_outcome(store: Store, outcome: Result<Value, GwError>) {
    match outcome {
        Ok(v) => store
            .host_state
            .set(HostState::Ready(host_state_from_response(&v))),
        Err(e) if e.status == Some(404) => store.host_state.set(HostState::Unsupported(
            "endpoint not on this gateway (404)".into(),
        )),
        Err(e) => {
            let msg = e.to_string();
            match store.host_state.get_untracked() {
                HostState::Ready(f) | HostState::Stale(f) => {
                    store.host_state.set(HostState::Stale(f));
                    store.notify(format!(
                        "host state refresh failed: {msg} — showing the last fetch (stale)"
                    ));
                }
                _ => store.host_state.set(HostState::Error(msg)),
            }
        }
    }
}

/// `/sessions` discovery, ON ITS OWN THREAD.
///
/// OFF-LOOP, deliberately (adversarial review 2026-08-29, D2). The
/// runner's command loop is a single `recv()` that handles `Steer`,
/// `Cancel`, `Pause`, `Resume` (approval) and `Start` INLINE — this
/// file's own rule, already applied to the GPU and entity lanes, is
/// that a long read must never starve them. This pass makes one
/// listing request plus up to `SESSION_PROMPT_MAX` prompt fetches;
/// at the client's 60 s read timeout that is tens of minutes of a dead
/// command loop in the worst case, with the transcript still streaming
/// (ledger SSE has its own threads) so the UI would look alive while
/// every control gesture silently queued.
pub(crate) fn spawn_load_sessions(
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    limit: u32,
) {
    let post = wake.clone();
    spawn_host_thread("sessions", wake, store, move || {
        post.post(move || {
            store.session_refreshing.set(true);
            store.session_refresh_error.set(String::new());
            if !matches!(
                store.session_index.get_untracked(),
                SessionIndex::Loaded { .. }
            ) {
                store.session_index.set(SessionIndex::Loading);
            }
        });
        let metadata = || -> Result<Value, GwError> {
            let preview = client.list_recent_runs(limit.min(200))?;
            if limit > 200 && preview.get("has_more").and_then(Value::as_bool) == Some(true) {
                let rows = fold_session_rows(
                    preview
                        .get("items")
                        .and_then(Value::as_array)
                        .map(Vec::as_slice)
                        .unwrap_or(&[]),
                );
                let archived = preview
                    .get("archived_sessions")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                post.post(move || {
                    if !matches!(
                        store.session_index.get_untracked(),
                        SessionIndex::Loaded { .. }
                    ) {
                        store.session_index.set(SessionIndex::Loaded {
                            rows,
                            truncated: true,
                            labeled: 0,
                            archived,
                        });
                    }
                });
                client.list_recent_runs(limit)
            } else {
                Ok(preview)
            }
        };
        let v = match metadata() {
            Ok(v) => v,
            Err(e) => {
                // Evidence-worded by GwError's Display; rendered
                // verbatim beside rows that still come from prefs.
                let msg = e.to_string();
                post.post(move || {
                    store.session_refreshing.set(false);
                    if matches!(
                        store.session_index.get_untracked(),
                        SessionIndex::Loaded { .. }
                    ) {
                        store.session_refresh_error.set(msg);
                    } else {
                        store.session_index.set(SessionIndex::Failed(msg));
                    }
                });
                return;
            }
        };
        let items = v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // `has_more` is the gateway's own word for "older runs exist
        // beyond this page". ABSENT defaults to TRUNCATED, not
        // complete: an unread signal must not license the strongest
        // claim the board can make ("not on the gateway") — review D7.
        let truncated = v.get("has_more").and_then(Value::as_bool).unwrap_or(true);
        let archived = v
            .get("archived_sessions")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let mut rows = fold_session_rows(&items);
        // Prompts are fetched in the order the BOARD renders (newest
        // first, `session_board_order`) — not the fold's order. They
        // differed, so on a busy gateway the row at the top of the
        // screen (a session waiting on a human since last month) went
        // unlabeled while forty finished sessions below it were
        // labeled (review D3).
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| session_board_order(&rows[a], &rows[b]));
        order.truncate(SESSION_PROMPT_MAX);

        {
            let mut rows = rows.clone();
            let labeled = order.len();
            post.post(move || {
                if let SessionIndex::Loaded { rows: previous, .. } =
                    store.session_index.get_untracked()
                {
                    for row in &mut rows {
                        if let Some(old) = previous
                            .iter()
                            .find(|old| old.id == row.id && old.first_run == row.first_run)
                        {
                            row.prompt = old.prompt.clone();
                        }
                    }
                }
                store.session_refreshing.set(false);
                store.session_index.set(SessionIndex::Loaded {
                    rows,
                    truncated,
                    labeled,
                    archived,
                })
            });
        }

        // The session's OPENING words name it — so the prompt comes
        // from its FIRST turn, not its newest (review D4: labeling a
        // session by its latest turn rendered "yes" for a session that
        // began "port the tests to rstest").
        for chunk in order.chunks(SESSION_PROMPT_BATCH) {
            for &i in chunk {
                let run = rows[i].first_run.clone();
                if run.is_empty() {
                    continue;
                }
                rows[i].prompt = session_prompt(&client, &run);
            }
            let snapshot = rows.clone();
            post.post(move || {
                // Guarded by IDENTITY: an `r` refresh or a second
                // `/sessions` replaces the whole enum, and these
                // prompts belong to the listing they were fetched for.
                store.session_index.update(|ix| {
                    if let SessionIndex::Loaded { rows, .. } = ix {
                        let same = rows.len() == snapshot.len()
                            && rows.iter().zip(snapshot.iter()).all(|(a, b)| a.id == b.id);
                        if same {
                            for (row, next) in rows.iter_mut().zip(snapshot.iter()) {
                                if next.prompt.is_some() {
                                    row.prompt = next.prompt.clone();
                                }
                            }
                        }
                    }
                });
            });
        }
    });
}

/// One session's OPENING prompt, from its first turn's `input_data`.
/// `None` on any failure — a session whose prompt we could not read
/// renders without one, never with a guess.
pub(crate) fn session_prompt(client: &GatewayClient, run_id: &str) -> Option<String> {
    let v = client.input_data(run_id).ok()?;
    // The same shape the attach path reads: `input_data.prompt`, or a
    // bare `prompt` on older gateways.
    let raw = ["input_data", ""].iter().find_map(|k| {
        let node = if k.is_empty() { Some(&v) } else { v.get(*k) };
        node.and_then(|n| n.get("prompt")).and_then(Value::as_str)
    })?;
    let one = crate::transcript::one_line(raw, 200);
    (!one.trim().is_empty()).then_some(one)
}

/// THE board's row order, shared by the renderer and the prompt
/// fetcher so the rows you can SEE are the rows that get labeled:
/// NEWEST first, by the field the gateway pages on (operator report
/// 2026-10-10: the conversations just created were not visible). It was
/// "live first, then newest" — but asks nobody answers stay `waiting`
/// forever (on the operator's gateway: 32 of 1474 sessions, March to
/// August, each ending in an unanswered human ask — 7 directly on the
/// root, 26 through the root's `subworkflow` wait on its agent child), so
/// they held the whole first screen above today's work. A session's
/// state stays on its row ("waiting on you", true for every one of them).
pub(crate) fn session_board_order(
    a: &crate::store::SessionRow,
    b: &crate::store::SessionRow,
) -> std::cmp::Ordering {
    b.last_at.cmp(&a.last_at)
}

/// One-shot `/host/state` fetch on its own thread (modal open + `r`).
pub(crate) fn spawn_load_host_state(client: GatewayClient, wake: WakeHandle, store: Store) {
    let post_wake = wake.clone();
    spawn_host_thread("host-state", wake, store, move || {
        let outcome = client.host_state();
        post_wake.post(move || apply_host_state_outcome(store, outcome));
    });
}

/// The 409 arm's ONE discriminator: only the contract's own
/// `{error:"model_locked"}` refusal teaches the force path — any other
/// 409 (reload in progress, …) reports its own body text instead of a
/// lock diagnosis the gateway never made. `err_from_ureq` carries the
/// body's `error` field in `message`.
pub(crate) fn unload_refusal_is_locked(e: &GwError) -> bool {
    e.status == Some(409) && e.message.contains("model_locked")
}

/// `POST /models/unload` on its own thread. Success verifies by fetching
/// host state IN THE SAME THREAD (ordering: the refreshed facts land
/// after the mutation's notice, still off-loop).
pub(crate) fn spawn_unload_model(
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    provider: String,
    model: String,
    force: bool,
) {
    let post_wake = wake.clone();
    spawn_host_thread("model-unload", wake, store, move || {
        match client.unload_model(&provider, &model, force) {
            Ok(_) => {
                let forced = if force { " (forced)" } else { "" };
                {
                    let (provider, model) = (provider.clone(), model.clone());
                    post_wake
                        .post(move || store.notify(format!("unloaded {provider}/{model}{forced}")));
                }
                let refreshed = client.host_state();
                post_wake.post(move || apply_host_state_outcome(store, refreshed));
            }
            Err(e) if unload_refusal_is_locked(&e) => {
                post_wake.post(move || {
                    store.notify(format!(
                        "{provider}/{model} is locked — f force-unloads, or k unlocks first"
                    ));
                });
            }
            Err(e) => {
                let msg = e.to_string();
                post_wake
                    .post(move || store.notify(format!("unload {provider}/{model} failed: {msg}")));
            }
        }
    });
}

/// `POST /models/lock|unlock` on its own thread; success verifies by
/// fetching host state in the same thread.
pub(crate) fn spawn_lock_model(
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    provider: String,
    model: String,
    lock: bool,
) {
    let post_wake = wake.clone();
    spawn_host_thread("model-lock", wake, store, move || {
        let result = if lock {
            client.lock_model(&provider, &model)
        } else {
            client.unlock_model(&provider, &model)
        };
        let verb = if lock { "locked" } else { "unlocked" };
        match result {
            Ok(_) => {
                {
                    let (provider, model) = (provider.clone(), model.clone());
                    post_wake.post(move || store.notify(format!("{verb} {provider}/{model}")));
                }
                let refreshed = client.host_state();
                post_wake.post(move || apply_host_state_outcome(store, refreshed));
            }
            Err(e) => {
                let msg = e.to_string();
                post_wake.post(move || {
                    store.notify(format!("{verb} {provider}/{model} failed: {msg}"));
                });
            }
        }
    });
}

/// `GET /models/context_estimate` on its own thread → `store.host_estimate`
/// (the `/resources` inline result line). A failed probe is an honest
/// failure line under the same subject — never a fabricated estimate.
pub(crate) fn spawn_estimate_context(
    client: GatewayClient,
    wake: WakeHandle,
    store: Store,
    provider: String,
    model: String,
    context_length: Option<u64>,
) {
    let post_wake = wake.clone();
    spawn_host_thread("ctx-estimate", wake, store, move || {
        let subject = format!("{provider}/{model}");
        let line = match client.context_estimate(&provider, &model, context_length) {
            Ok(v) => context_estimate_line(&v),
            Err(e) => format!("estimate failed: {e}"),
        };
        post_wake.post(move || store.host_estimate.set(Some((subject, line))));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A tiny HTTP gateway for runner tests: answers each request by the
    /// first route whose prefix matches the path (after `/api/gateway`),
    /// 404 `{}` otherwise. Serves until the test process exits.
    /// Read a request's header lines and its `Content-Length` body whole.
    /// A fake that answered and closed with a POST body still unread made
    /// the kernel RESET the socket instead of closing it, and the client
    /// read "connection reset" instead of the answer — at random, more often
    /// under a loaded parallel run (review round 6b F7b:
    /// `mentions_repeat_the_turn_the_same_words_started` failed 4 of 8).
    fn drain_request(reader: &mut impl std::io::BufRead) {
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = vec![0u8; length];
        let _ = reader.read_exact(&mut body);
    }

    fn fake_gateway(routes: Vec<(&'static str, String)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in l.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut reader = BufReader::new(sock.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                drain_request(&mut reader);
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                let path = path.trim_start_matches("/api/gateway").to_string();
                let (status, body) = routes
                    .iter()
                    .find(|(prefix, _)| path.starts_with(prefix))
                    .map(|(_, b)| ("200 OK", b.clone()))
                    .unwrap_or(("404 Not Found", "{}".to_string()));
                let _ = write!(
                    sock,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        url
    }

    fn runner_for(url: &str, store: Store) -> Runner {
        let (tx, _rx) = std::sync::mpsc::channel();
        Runner {
            client: GatewayClient::new(url, None),
            wake: abstracttui::reactive::wake_handle(),
            store,
            tx,
            stream_stops: Vec::new(),
            agent_workflow_ids: Vec::new(),
            goal_workflow_ids: Vec::new(),
            soft_failures: 0,
            catalog_attempted: false,
            catalog_loaded: false,
            catalog_preference: (None, None),
            requested_workflow: None,
            last_workspace_note: None,
            workspace_notice_posted: false,
            same_machine_probed: false,
            last_start: None,
            mention_lanes: Default::default(),
        }
    }

    /// Review S3: a SAVED pick that is gone degrades to the gateway default
    /// ONLY with a notice — toast AND transcript line — and the selection is
    /// the gateway default. (Silencing the notice turns this red.)
    #[test]
    fn a_stale_saved_workflow_falls_back_to_the_gateway_default_loudly() {
        let bundles = json!({
            "items": [{"bundle_id": "basic-agent", "bundle_version": "0.0.5", "entrypoints": [
                {"flow_id": "main", "name": "Basic agent",
                 "interfaces": [crate::discovery::AGENT_INTERFACE_V1]}]}],
            "default_agent_workflows": {crate::discovery::AGENT_INTERFACE_V1: {
                "bundle_id": "basic-agent", "bundle_version": "0.0.5", "flow_id": "main",
                "name": "Basic agent", "source": "default"}}
        })
        .to_string();
        let policy = json!({"policy": {"client_workspace_scope_overrides": true}}).to_string();
        let url = fake_gateway(vec![("/bundles", bundles), ("/workspace/policy", policy)]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            let mut runner = runner_for(&url, store);
            runner.load_catalog(Some("gone-agent".into()), Some("x".into()));
            for _ in 0..50 {
                abstracttui::reactive::drain_posted();
                if store.gateway_default_loaded.get_untracked() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let w = store.workflow.get_untracked();
            assert!(w.gateway_default, "selection = the gateway default: {w:?}");
            assert_eq!(w.bundle_id, "basic-agent");
            let wanted = "saved workflow 'gone-agent:x' is not on this gateway any more";
            assert!(
                store
                    .notices
                    .get_untracked()
                    .iter()
                    .any(|n| n.contains(wanted)),
                "toast: {:?}",
                store.notices.get_untracked()
            );
            let in_transcript = store.fold.with_untracked(|f| {
                f.items.iter().any(|i| {
                    matches!(i, crate::transcript::Item::Info { text } if text.contains(wanted))
                })
            });
            assert!(in_transcript, "the transcript records what changed");
        });
        root.dispose();
    }

    /// Review S4: the gateway's same-machine verdict is learned from a run's
    /// workspace answer; the first verdict that changes the send decision is
    /// announced once.
    #[test]
    fn same_machine_verdict_is_learned_and_announced_once() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store
                .workspace_candidate
                .set(Some(std::env::temp_dir().display().to_string()));
            learn_same_machine(&store, true);
            assert_eq!(store.gateway_same_machine.get_untracked(), Some(true));
            assert_eq!(store.notices.get_untracked().len(), 1);
            learn_same_machine(&store, true);
            assert_eq!(store.notices.get_untracked().len(), 1, "no repeat");
        });
        root.dispose();
    }

    /// E2E N2: the same-machine notice names the folder actually sent — none
    /// with `--no-workspace`, none (and why) for a launch folder that does
    /// not exist.
    #[test]
    fn same_machine_notice_is_truthful_about_the_folder() {
        let tmp = std::env::temp_dir().display().to_string();
        let sent = same_machine_notice(true, Some(&tmp));
        assert!(sent.contains(&tmp) && sent.contains("is sent"), "{sent}");
        let none = same_machine_notice(true, None);
        assert!(
            none.contains("no folder is sent") && none.contains("--no-workspace"),
            "{none}"
        );
        assert!(!none.contains("is sent as the workspace from"), "{none}");
        let gone = "/definitely/not/a/real/folder-acode";
        let missing = same_machine_notice(true, Some(gone));
        assert!(
            missing.contains("does not exist") && missing.contains(gone),
            "{missing}"
        );
        assert!(!missing.contains("from the next turn"), "{missing}");
        assert!(same_machine_notice(false, Some(&tmp)).contains("not sent"));
        assert!(same_machine_notice(false, None).contains("--no-workspace"));
        // Wired: learn_same_machine posts THIS text.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            learn_same_machine(&store, true);
            let notices = store.notices.get_untracked();
            assert!(
                format!("{notices:?}").contains("--no-workspace"),
                "{notices:?}"
            );
        });
        root.dispose();
    }

    /// The boot workspace notice is posted once, not on every catalog load.
    #[test]
    fn the_gateway_managed_notice_is_posted_once() {
        let bundles = json!({"items": []}).to_string();
        let policy = json!({"policy": {"client_workspace_scope_overrides": false}}).to_string();
        let url = fake_gateway(vec![("/bundles", bundles), ("/workspace/policy", policy)]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            let mut runner = runner_for(&url, store);
            runner.load_catalog(None, None);
            runner.load_catalog(None, None);
            for _ in 0..20 {
                abstracttui::reactive::drain_posted();
                std::thread::sleep(Duration::from_millis(5));
            }
            let n = store.fold.with_untracked(|f| {
                f.items
                    .iter()
                    .filter(|i| {
                        matches!(i, crate::transcript::Item::Info { text }
                            if text.starts_with("workspace: gateway-managed"))
                    })
                    .count()
            });
            assert_eq!(n, 1, "posted once across two catalog loads");
        });
        root.dispose();
    }

    #[test]
    fn workspace_preflight_note_names_mounts_and_disallowed_override_mode() {
        let policy = json!({
            "policy": {
                "target": "server",
                "mounts": [{"name": "notes"}],
                "client_workspace_scope_overrides": false,
                "allowed_access_modes": ["workspace_only", "workspace_or_allowed"]
            }
        });
        let opts = StartOpts {
            workspace_root: Some("/tmp/ws".into()),
            workspace_mode: Some("all_except_ignored".into()),
            workspace_allowed: vec!["/tmp/notes".into()],
            ..StartOpts::default()
        };
        let note = workspace_preflight_note(&policy, &opts).expect("note");
        assert!(
            note.contains("launch-folder trust OFF — gateway default workspace + extra allowed workspaces [notes]"),
            "{note}"
        );
        assert!(note.contains("all_except_ignored"), "{note}");
    }

    #[test]
    fn workspace_preflight_note_names_trusted_client_scope_when_enabled() {
        let policy = json!({
            "policy": {
                "target": "server",
                "mounts": [{"name": "notes"}],
                "client_workspace_scope_overrides": true,
                "allowed_access_modes": ["workspace_only", "workspace_or_allowed", "all_except_ignored"]
            }
        });
        let opts = StartOpts {
            workspace_root: Some("/tmp/ws".into()),
            ..StartOpts::default()
        };
        let note = workspace_preflight_note(&policy, &opts).expect("note");
        assert!(note.contains("launch-folder trust ON"), "{note}");
        assert!(note.contains("requested client workspace scope"), "{note}");
        assert!(note.contains("Extra allowed workspaces: notes."), "{note}");
    }

    #[test]
    fn workspace_note_is_announced_once_per_session_and_on_change() {
        let mut last = None;
        let note = "workspace access policy: launch-folder trust ON — x";
        assert!(announce_workspace_note(&mut last, "s1", note), "first run");
        assert!(
            !announce_workspace_note(&mut last, "s1", note),
            "same session + same policy: not restated above every prompt"
        );
        assert!(
            announce_workspace_note(&mut last, "s1", "trust OFF — x"),
            "a policy that CHANGES mid-session is news"
        );
        assert!(
            announce_workspace_note(&mut last, "s2", "trust OFF — x"),
            "a new session's transcript gets the note once too"
        );
        assert!(!announce_workspace_note(&mut last, "s2", "trust OFF — x"));
    }

    /// `/sessions` discovery folds the gateway's RUN listing into one
    /// row per session.
    ///
    /// The liveliness rule is the interesting part, and it is written
    /// so a "last run wins" implementation FAILS: the live run is the
    /// OLDEST in its session and the finished one is newest, so a rule
    /// that just takes the latest status would answer "done" for a
    /// session that is waiting on a human. (The first cut ordered them
    /// the other way round, and the sabotage passed — adversarial
    /// review 2026-08-29, test-quality matrix.)
    #[test]
    fn session_rows_fold_by_liveliness_not_by_recency() {
        let run = |sid: &str, status: &str, at: &str| {
            serde_json::json!({
                "run_id": format!("r-{sid}-{at}"), "session_id": sid,
                "status": status, "updated_at": at
            })
        };
        let rows = fold_session_rows(&[
            // A: the WAITING run is the older one; the newer finished.
            run("A", "waiting", "2026-08-28T10:00:00Z"),
            run("A", "completed", "2026-08-28T11:00:00Z"),
            // B: running (older) then failed (newer) — running wins.
            run("B", "failed", "2026-08-28T12:30:00Z"),
            run("B", "running", "2026-08-28T12:00:00Z"),
            // C: genuinely all done.
            run("C", "completed", "2026-08-27T09:00:00Z"),
            // A run with no session is not a session.
            serde_json::json!({"run_id": "orphan", "status": "running"}),
        ]);
        let by = |id: &str| rows.iter().find(|r| r.id == id).cloned().expect(id);
        assert_eq!(
            by("A").state,
            crate::store::SessionState::Waiting,
            "a waiting run outranks a NEWER finished one — recency is not liveliness"
        );
        assert_eq!(by("B").state, crate::store::SessionState::Running);
        assert_eq!(by("C").state, crate::store::SessionState::Done);
        assert_eq!(by("A").turns, 2, "both runs counted");
        assert_eq!(
            by("A").last_at,
            "2026-08-28T11:00:00Z",
            "the session's time is its NEWEST run, whatever its state"
        );
        assert_eq!(rows.len(), 3, "the sessionless run made no row");
        // Newest first, by the same field the gateway paged on.
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["B", "A", "C"]
        );
    }

    /// AbstractNote's background work (2026-11-07): a session whose ROOT
    /// workflow is in the `abstractnote` bundle (captures from the watch
    /// and the web; the drain is an occurrence the gateway filter already
    /// drops) is not a conversation row — decided by the workflow id the
    /// row carries, never by the `note-watch-` id prefix. Real-shaped rows
    /// of a live gateway 0.20.2 listing (2026-11-07).
    #[test]
    fn notes_sessions_are_not_conversation_rows() {
        let row = |sid: &str, run: &str, wf: &str, at: &str| {
            serde_json::json!({
                "run_id": run, "workflow_id": wf, "status": "completed",
                "created_at": at, "updated_at": at, "actor_id": "gateway",
                "session_id": sid, "parent_run_id": null, "session_kind": "chat",
                "automation_id": null, "role": null, "tool_calls": 2, "kind": "conversation"
            })
        };
        let capture = "note-watch-e88aa3c2-88fc-4657-8bb1-b3c250a52f46";
        let items = [
            row(
                "acode-8ec4cd0251ba",
                "r-code",
                "basic-agent@0.0.5:81795ea9",
                "2026-11-07T10:00:00Z",
            ),
            row(
                capture,
                "r-cap-2",
                "abstractnote@0.3.0:note-capture",
                "2026-11-06T21:45:52Z",
            ),
            row(
                capture,
                "r-cap-1",
                "abstractnote@0.3.0:note-capture",
                "2026-11-06T21:40:05Z",
            ),
            row(
                "note-web-0f3c2a9e",
                "r-web",
                "abstractnote@0.3.1:note-capture",
                "2026-11-06T20:00:04Z",
            ),
            // A note-shaped id on another bundle IS a conversation (no prefix rule).
            row(
                "note-watch-not-notes",
                "r-x",
                "basic-agent@0.0.5:81795ea9",
                "2026-11-05T09:00:00Z",
            ),
            // A conversation whose LATER turn ran a Notes flow stays (the root decides).
            row(
                "acode-mixed",
                "r-mixed-2",
                "abstractnote@0.3.1:note-recall",
                "2026-11-04T09:05:00Z",
            ),
            row(
                "acode-mixed",
                "r-mixed-1",
                "basic-agent@0.0.5:81795ea9",
                "2026-11-04T09:00:00Z",
            ),
        ];
        let ids: Vec<String> = fold_session_rows(&items)
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(
            ids,
            ["acode-8ec4cd0251ba", "note-watch-not-notes", "acode-mixed"]
        );
    }

    /// The board sorts and stamps by `updated_at` — the field the
    /// gateway PAGES by — falling back to `created_at` only where the
    /// listing omitted it. Sorting by creation put a session touched a
    /// minute ago below one created today and long dead (review D7).
    #[test]
    fn session_rows_follow_the_gateways_own_ordering_field() {
        let rows = fold_session_rows(&[
            serde_json::json!({
                "run_id": "old-but-hot", "session_id": "HOT", "status": "running",
                "created_at": "2026-08-01T09:00:00Z", "updated_at": "2026-08-29T12:00:00Z"
            }),
            serde_json::json!({
                "run_id": "new-but-cold", "session_id": "COLD", "status": "completed",
                "created_at": "2026-08-29T08:00:00Z", "updated_at": "2026-08-29T08:00:00Z"
            }),
        ]);
        assert_eq!(
            rows[0].id, "HOT",
            "a session created in August but touched a minute ago sorts FIRST"
        );
        assert_eq!(rows[0].last_at, "2026-08-29T12:00:00Z");
        // Fallback: a listing with no updated_at still orders.
        let rows = fold_session_rows(&[serde_json::json!({
            "run_id": "r", "session_id": "S", "status": "completed",
            "created_at": "2026-08-20T09:00:00Z"
        })]);
        assert_eq!(rows[0].last_at, "2026-08-20T09:00:00Z");
    }

    /// A status the gateway did not report is never turned into a
    /// verdict: it renders as unknown and it never drags a live
    /// session down (review D3 — it used to render as "done").
    #[test]
    fn unreported_status_is_not_a_verdict() {
        let rows = fold_session_rows(&[serde_json::json!({
            "run_id": "r1", "session_id": "S", "updated_at": "2026-08-28T10:00:00Z"
        })]);
        assert_eq!(rows[0].state, crate::store::SessionState::Unknown);
        assert_eq!(rows[0].state.label(), "—", "absent renders as absent");
        // An empty status string is what a malformed index row emits.
        let rows = fold_session_rows(&[serde_json::json!({
            "run_id": "r2", "session_id": "S", "status": "",
            "updated_at": "2026-08-28T10:00:00Z"
        })]);
        assert_eq!(rows[0].state, crate::store::SessionState::Unknown);
        // And it loses to any real answer in the fold.
        let rows = fold_session_rows(&[
            serde_json::json!({"run_id": "a", "session_id": "S", "status": "queued",
                               "updated_at": "2026-08-28T10:00:00Z"}),
            serde_json::json!({"run_id": "b", "session_id": "S", "status": "waiting",
                               "updated_at": "2026-08-28T09:00:00Z"}),
        ]);
        assert_eq!(
            rows[0].state,
            crate::store::SessionState::Waiting,
            "an unknown status contributes nothing rather than a guess"
        );
    }

    #[test]
    fn rehydrate_folds_full_detail_and_leaves_no_pending_prompt() {
        // A prior turn's bundle: prompt + a tree whose agent subrun carries
        // the cycle, a tool that DIED AWAITING APPROVAL (cancelled run), and
        // the answer. Full detail must render; the dead wait must NOT
        // prompt; the answer-source logic must find the subrun's answer.
        // Live bundle shape (verified 2026-07-21): each run's ledger is a
        // WRAPPED object {run_id, total, items: [...]} — the first reader
        // took bare arrays only and silently folded nothing.
        let bundle = json!({
            "input_data": {"prompt": "add a test",
                           "context": {"attachments": [
                               {"$artifact": "a1", "filename": "spec.md"}]}},
            "ledgers": {
                "root1": {"run_id": "root1", "total": 1, "items": [
                    {"run_id": "root1", "node_id": "n1", "status": "waiting",
                     "effect": {"type": "start_subworkflow", "payload": {}},
                     "result": {"wait": {"reason": "subworkflow",
                                          "details": {"sub_run_id": "agent1"}}}}
                ]},
                "agent1": {"run_id": "agent1", "total": 4, "items": [
                    // Real ledgers carry started+completed pairs; the
                    // STARTED reason record is what establishes the
                    // answer-source agent lane.
                    {"run_id": "agent1", "node_id": "reason", "status": "started",
                     "effect": {"type": "llm_call", "payload": {}}},
                    {"run_id": "agent1", "node_id": "reason", "status": "completed",
                     "effect": {"type": "llm_call", "payload": {}},
                     "result": {"content": "thinking about tests", "model": "m1",
                                 "usage": {"input_tokens": 900, "output_tokens": 12}}},
                    {"run_id": "agent1", "node_id": "act", "status": "waiting", "step_id": "s9",
                     "effect": {"type": "tool_calls",
                                 "payload": {"tool_calls": [{"name": "write_file"}]}},
                     "result": {"wait": {"reason": "user", "wait_key": "tool_approval:z",
                        "details": {"mode": "approval_required",
                                     "tool_calls": [{"name": "write_file",
                                                      "arguments": {"p": "t.rs"}}]}}}},
                    {"run_id": "agent1", "node_id": "end", "status": "completed",
                     "effect": {"type": "flow", "payload": {}},
                     "result": {"output": {"answer": "test added"}}}
                ]}
            }
        });
        let mut fold = crate::transcript::Fold::new();
        let mut fx = Vec::new();
        // parents wiring rides the subworkflow wait record above.
        let contributed = rehydrate_run_into(&mut fold, "root1", &bundle, false, &mut fx);
        assert!(contributed);
        assert!(fold
            .items
            .iter()
            .any(|i| matches!(i, Item::User { text, .. } if text == "add a test")));
        assert!(fold
            .items
            .iter()
            .any(|i| matches!(i, Item::Thinking { content, .. } if content.contains("thinking"))));
        assert!(fold
            .items
            .iter()
            .any(|i| matches!(i, Item::Tool { name, .. } if name == "write_file")));
        assert!(fold.items.iter().any(
            |i| matches!(i, Item::Assistant { text, final_answer: true, .. } if text == "test added")
        ));
        assert!(
            fold.pending_wait.is_none(),
            "a prior run's dead wait must never prompt after restore"
        );
        assert_eq!(fold.stats.effective_model, "m1");
        // The 📎 record rehydrates from input_data.context.attachments
        // (impl-review P2-2): restores render what the live send
        // recorded, name-only (refs carry no size).
        assert!(
            fold.items
                .iter()
                .any(|i| matches!(i, Item::Info { text } if text == "📎 spec.md")),
            "attachments line rehydrates after the user card"
        );
    }

    #[test]
    fn history_prepend_replaces_the_stub_and_keeps_run_state() {
        use crate::transcript::Fold;
        // A live fold: stub + one restored turn + the live run's state.
        let mut f = Fold::new();
        f.push_item(Item::Info {
            text: format!("{OLDER_TURNS_STUB_PREFIX}5 earlier turn(s) in this session — keep scrolling up to load them)"),
        });
        f.push_item(Item::user("turn N".into()));
        f.begin_run("live-run");
        let root_before = f.root_run_id().to_string();
        // A streamed bloc of two older turns, 3 remaining beyond it.
        let scratch = vec![Item::user("turn N-2".into()), Item::user("turn N-1".into())];
        prepend_history_items(&mut f, scratch, 3);
        // Order: updated stub, then the streamed bloc, then the present.
        assert!(
            matches!(&f.items[0], Item::Info { text } if text.contains("3 earlier turn(s)")),
            "stub replaced with the updated count: {:?}",
            f.items[0]
        );
        assert!(matches!(&f.items[1], Item::User { text, .. } if text == "turn N-2"));
        assert!(matches!(&f.items[2], Item::User { text, .. } if text == "turn N-1"));
        assert!(matches!(&f.items[3], Item::User { text, .. } if text == "turn N"));
        assert_eq!(
            f.items
                .iter()
                .filter(|i| matches!(i, Item::Info { text } if text.starts_with(OLDER_TURNS_STUB_PREFIX)))
                .count(),
            1,
            "exactly one stub"
        );
        assert_eq!(f.root_run_id(), root_before, "run state untouched");
        // Final bloc: remaining 0 → the stub disappears.
        prepend_history_items(&mut f, vec![Item::user("turn 1".into())], 0);
        assert!(
            !f.items.iter().any(
                |i| matches!(i, Item::Info { text } if text.starts_with(OLDER_TURNS_STUB_PREFIX))
            ),
            "no stub once everything streamed"
        );
        assert!(matches!(&f.items[0], Item::User { text, .. } if text == "turn 1"));
    }

    /// A runner panic mid `LoadHistory`/`ProbeAttach` must not leave the
    /// history lanes lying: pre-fix, the panic post reset only `phase`,
    /// so `restoring`/`history_loading` stayed armed forever — the idle
    /// strip claimed "streaming earlier history…", `/history` and the
    /// scroll-top auto-loader died silently on the in-flight guard, and
    /// the stub froze on "streaming N of M…".
    #[test]
    fn worker_death_resets_history_lanes_and_restores_the_stub() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            store.phase.set(Phase::Running);
            store.restoring.set(true);
            store.restore_progress.set(Some((2, 9)));
            store.history_loading.set(true);
            store.older_turns.set(4);
            store.fold.update(|f| {
                f.push_item(Item::Info {
                    text: format!("{OLDER_TURNS_STUB_PREFIX}streaming 2 of 4 earlier turn(s)…)"),
                })
            });
            apply_worker_death(&store, "boom");
            assert_eq!(store.phase.get_untracked(), Phase::Idle);
            assert!(!store.restoring.get_untracked());
            assert!(
                store.restore_progress.get_untracked().is_none(),
                "the loading screen's counters die with the worker"
            );
            assert!(!store.history_loading.get_untracked());
            store.fold.with_untracked(|f| {
                assert!(f.items.iter().any(
                    |i| matches!(i, Item::Error { text } if text.contains("gateway worker died"))
                ));
                assert!(
                    f.items.iter().any(|i| matches!(i, Item::Info { text }
                        if text.starts_with(OLDER_TURNS_STUB_PREFIX)
                            && text.contains("4 earlier turn(s)")
                            && !text.contains("streaming"))),
                    "the frozen 'streaming…' stub returns to canonical text"
                );
            });
            // Without an in-flight bloc, nothing touches the fold's stub
            // state (the flag gate keeps the restore one-shot).
            apply_worker_death(&store, "boom again");
            assert!(!store.history_loading.get_untracked());
        });
        root.dispose();
    }

    /// A failed restore records an EPHEMERAL condition and leaves the
    /// transcript ALONE.
    ///
    /// The fold assertion is the load-bearing half: the old shape
    /// pushed an `Item::Error`, so a gateway that was briefly
    /// unreachable left a permanent card telling the operator to
    /// `/sessions` and re-select — surviving the reconnection that
    /// fixed it (operator, 2026-08-31). The text is also checked for a
    /// URL, because `GwError`'s Display carries the request URL and
    /// `compact_reason()` is the form built for text that is shown.
    #[test]
    fn a_restore_failure_records_a_condition_not_a_transcript_card() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let e = crate::gateway::GwError::unreachable(
                "/runs?limit=200&session_id=acode-1d5116d2ffce: \
                 http://127.0.0.1:8080/api/gateway/runs?limit=200: Connection refused",
            );
            apply_restore_failure(&store, &e);

            let shown = store.restore_failed.get_untracked().expect("condition set");
            assert_eq!(shown, "gateway unreachable");
            assert!(
                !shown.contains("http://") && !shown.contains("/runs?"),
                "the shown reason carries no URL: {shown}"
            );
            store.fold.with_untracked(|f| {
                assert!(
                    f.items.is_empty(),
                    "an ephemeral fault writes NOTHING to the transcript, which is \
                     a permanent record: {:?}",
                    f.items.len()
                );
            });
        });
        root.dispose();
    }

    /// The session guard `probe_attach`'s restoring/progress posts now
    /// carry (adversarial review 2026-08-28, F), exercised as the
    /// runner's own posts do it: read `session_id` untracked, bail on a
    /// mismatch.
    ///
    /// The bug this pins: probe A is mid-flight (a wide window — up to
    /// ~21 fetches) when the operator picks session B. A's later posts
    /// were unguarded, so B's brand-new loading screen rendered A's
    /// counters ("restored 4 of 9" for a restore that had not begun —
    /// a fabricated number in the one surface whose contract is never
    /// to fabricate), and A's clear dropped `restoring` while B's fold
    /// was Info-only, handing the pane to the splash's "describe a task
    /// below" over a session with history in flight — verbatim the lie
    /// `ui::loading` exists to end.
    #[test]
    fn a_stale_probes_progress_never_lands_on_the_switched_session() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            store.session_id.set("session-B".into());
            // B's own probe armed the screen.
            store.restoring.set(true);
            store.restore_progress.set(None);

            // Probe A (session-A) posts, exactly as `probe_attach` does.
            let stale = "session-A".to_string();
            let guarded = |body: &dyn Fn()| {
                if store.session_id.with_untracked(|s| *s == stale) {
                    body();
                }
            };
            guarded(&|| store.restore_progress.set(Some((4, 9))));
            assert_eq!(
                store.restore_progress.get_untracked(),
                None,
                "a stale probe's counters never reach the new session's screen"
            );
            guarded(&|| {
                store.restoring.set(false);
                store.restore_progress.set(None);
            });
            assert!(
                store.restoring.get_untracked(),
                "a stale probe's clear never drops the new session's loading screen"
            );

            // B's OWN posts still land — the guard filters by session,
            // it does not disable the lane.
            let live = "session-B".to_string();
            if store.session_id.with_untracked(|s| *s == live) {
                store.restore_progress.set(Some((2, 5)));
            }
            assert_eq!(store.restore_progress.get_untracked(), Some((2, 5)));
        });
        root.dispose();
    }

    /// Stale `/history` posts (list failure / none-older) landing after
    /// a session switch must not touch the NEW session: pre-fix these
    /// two posts were the only unguarded ones in the lane — a stale
    /// none-older zeroed the new session's `older_turns` and stripped
    /// its freshly-restored stub, plus a wrong-session notify.
    #[test]
    fn stale_history_posts_never_touch_a_switched_session() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            store.session_id.set("session-B".into());
            store.older_turns.set(5);
            store
                .history_cursor
                .set(Some("2026-01-01T00:00:00Z".into()));
            store.fold.update(|f| {
                f.push_item(Item::Info {
                    text: history_stub_text(5),
                })
            });
            // Stale posts from a LoadHistory dispatched under session-A.
            apply_history_none_older(&store, "session-A");
            assert_eq!(
                store.older_turns.get_untracked(),
                5,
                "a stale none-older must not zero the new session's count"
            );
            store.fold.with_untracked(|f| {
                assert!(
                    f.items.iter().any(|i| matches!(i, Item::Info { text }
                        if text.starts_with(OLDER_TURNS_STUB_PREFIX))),
                    "the new session's stub survives the stale post"
                );
            });
            apply_history_list_failure(&store, "session-A", "boom");
            assert!(
                !store
                    .notices
                    .get_untracked()
                    .iter()
                    .any(|n| n.contains("history list failed")),
                "a stale failure never notifies the new session"
            );
            // Same-session applications keep their full behavior.
            store.history_loading.set(true);
            apply_history_list_failure(&store, "session-B", "boom");
            assert!(!store.history_loading.get_untracked());
            assert!(store
                .notices
                .get_untracked()
                .iter()
                .any(|n| n.contains("history list failed")));
            store.history_loading.set(true);
            apply_history_none_older(&store, "session-B");
            assert_eq!(store.older_turns.get_untracked(), 0);
            assert!(!store.history_loading.get_untracked());
            store.fold.with_untracked(|f| {
                assert!(
                    !f.items.iter().any(|i| matches!(i, Item::Info { text }
                        if text.starts_with(OLDER_TURNS_STUB_PREFIX))),
                    "the same-session none-older removes the stub"
                );
            });
        });
        root.dispose();
    }

    #[test]
    fn catalog_change_note_speaks_only_on_a_changed_refresh() {
        let wf = |b: &str, f: &str| Workflow {
            bundle_id: b.into(),
            flow_id: f.into(),
            name: String::new(),
            description: String::new(),
            ..Default::default()
        };
        let boot = vec![wf("basic-agent", "81795ea9")];
        // Boot (prev empty): silent regardless of what arrives.
        assert_eq!(catalog_change_note(&[], &boot), None);
        // Unchanged refresh: silent (the common /workflow open).
        assert_eq!(catalog_change_note(&boot, &boot), None);
        // Entrypoints registered while the session lived: says so
        // (an open picker renders the change live; the note serves the
        // no-picker-open moment).
        let next = vec![
            wf("basic-agent", "81795ea9"),
            wf("entity-life", "entity-chat"),
            wf("multiagent-coding", "multiagent-coder"),
        ];
        let note = catalog_change_note(&boot, &next).expect("changed catalog notes");
        assert!(note.contains("2 new"), "{note}");
        assert!(note.contains("/workflow"), "{note}");
        // Tombstoned/unpublished bundles are a change too.
        let note = catalog_change_note(&next, &boot).expect("removal notes");
        assert!(note.contains("2 removed"), "{note}");
    }

    #[test]
    fn rehydrate_unwraps_cursor_record_envelopes() {
        // Live bundle shape (verified 2026-07-22): each ledger item is a
        // {cursor, record} ENVELOPE — the same wire shape as SSE `step`
        // events. Folding the envelope itself rendered nothing. Bare
        // records stay tolerated in the same array.
        let bundle = json!({
            "input_data": {"prompt": "hi"},
            "ledgers": {
                "root1": {"run_id": "root1", "total": 2, "items": [
                    {"cursor": 1, "record":
                        {"run_id": "root1", "node_id": "act", "status": "started",
                         "effect": {"type": "tool_calls",
                                     "payload": {"tool_calls": [{"name": "read_file", "call_id": "c1"}]}}}},
                    // Bare record (older serializations): must still fold.
                    {"run_id": "root1", "node_id": "act", "status": "completed",
                     "effect": {"type": "tool_calls",
                                 "payload": {"tool_calls": [{"name": "read_file", "call_id": "c1"}]}},
                     "result": {"results": [{"call_id": "c1", "success": true, "output": "data"}]}}
                ]}
            }
        });
        let mut fold = crate::transcript::Fold::new();
        let mut fx = Vec::new();
        assert!(rehydrate_run_into(
            &mut fold, "root1", &bundle, false, &mut fx
        ));
        let tool = fold
            .items
            .iter()
            .find_map(|i| match i {
                Item::Tool { name, status, .. } => Some((name.clone(), *status)),
                _ => None,
            })
            .expect("tool card folded from the enveloped record");
        assert_eq!(tool.0, "read_file");
        assert_eq!(tool.1, crate::transcript::ToolStatus::Ok);
    }

    #[test]
    fn start_outcomes_from_a_previous_session_never_bind_or_pause_the_new_one() {
        // Cycle-3 audit, cell (f): /new — /sessions can race an in-flight
        // start's HTTP round trip. The late Ok must CANCEL the orphan run
        // (never bind it into the fresh session's view); the late Err must
        // not error-card the fresh transcript or write the Failed outcome
        // that would pause the NEW session's queue.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("session-B".into());

            // Ok landing for a run started under session-A.
            apply_start_binding(&store, &tx, "orphan-run", "session-A", false);
            match rx.try_recv() {
                Ok(Cmd::Cancel { run_id }) => assert_eq!(run_id, "orphan-run"),
                other => panic!("expected a durable cancel, got {other:?}"),
            }
            assert_eq!(
                store.run_id.get_untracked(),
                "",
                "the orphan run never binds"
            );
            assert_eq!(store.phase.get_untracked(), Phase::Idle);
            assert_eq!(
                store.fold.with_untracked(|f| f.root_run_id().to_string()),
                "",
                "begin_run never fires for the orphan"
            );

            // Err landing for a session-A start: no outcome, no error card.
            apply_start_failure(&store, "boom", false, "session-A");
            assert_eq!(
                store.last_outcome.get_untracked(),
                crate::store::RunOutcome::None,
                "a stale failure must not pause the new session's queue"
            );
            assert_eq!(store.fold.with_untracked(|f| f.items.len()), 0);

            // Same-session outcomes still work exactly as before.
            apply_start_binding(&store, &tx, "live-run", "session-B", false);
            assert_eq!(store.run_id.get_untracked(), "live-run");
            assert_eq!(store.phase.get_untracked(), Phase::Running);
            assert!(store.fold.with_untracked(|f| f.is_following("live-run")));
            store.phase.set(Phase::Idle);
            apply_start_failure(&store, "boom", false, "session-B");
            assert_eq!(
                store.last_outcome.get_untracked(),
                crate::store::RunOutcome::Failed
            );
        });
        root.dispose();
    }

    /// The false-"unreachable" regression, policy half (operator report
    /// 2026-07-23): the orb may claim Down only on gone-EVIDENCE —
    /// connect-refused now, or a run of status-less soft failures — and
    /// never on an HTTP answer (which PROVES reachability).
    #[test]
    fn down_policy_requires_gone_evidence_or_persistence() {
        let refused = GwError::unreachable("/ping: Connection Failed: refused");
        let timeout = GwError::timeout("/ping: Network Error: timed out reading response");
        let reset = GwError::transport("stream read failed: connection reset");
        let http = GwError::http(500, "internal error");

        // Connect-level evidence flips immediately, streak length aside.
        assert!(marks_gateway_down(&refused, 0, STREAM_DOWN_AFTER));
        assert!(marks_gateway_down(&refused, 1, PROBE_DOWN_AFTER));

        // One soft blip (the busy-gateway shape) NEVER flips…
        assert!(!marks_gateway_down(&timeout, 1, STREAM_DOWN_AFTER));
        assert!(!marks_gateway_down(&reset, 1, STREAM_DOWN_AFTER));
        assert!(!marks_gateway_down(&timeout, 1, PROBE_DOWN_AFTER));
        // …persistence does (the wedged-but-accepting gateway).
        assert!(marks_gateway_down(
            &timeout,
            STREAM_DOWN_AFTER,
            STREAM_DOWN_AFTER
        ));
        assert!(marks_gateway_down(
            &timeout,
            PROBE_DOWN_AFTER,
            PROBE_DOWN_AFTER
        ));

        // An HTTP answer of any code is reachability proof: never Down,
        // however long the error streak.
        assert!(!marks_gateway_down(&http, 99, STREAM_DOWN_AFTER));
    }

    /// A gateway answering every request with `status_line` (e.g.
    /// `401 Unauthorized`): a gateway that is up but refuses the credential.
    fn fake_gateway_refusing(status_line: &'static str) -> String {
        use std::io::{BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in l.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut reader = BufReader::new(sock.try_clone().unwrap());
                drain_request(&mut reader);
                let body = r#"{"detail":"Unauthorized"}"#;
                let _ = write!(
                    sock,
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        url
    }

    /// Not signed in (operator, fresh install run by full path, 2026-09-28):
    /// a gateway that answers 401 is reachable but refuses the credential.
    /// The catalog load and the probe must say "not signed in" — never a
    /// "catalog load failed" toast — and the probe must NOT re-issue the
    /// catalog loads: re-sending a request a 401 already refused is a
    /// retry loop no retry can fix. (Deleting the probe's refusal arm, or
    /// the catalog lane's, turns this red.)
    #[test]
    fn a_refused_credential_is_not_signed_in_and_the_probe_stops_reloading() {
        for status_line in ["401 Unauthorized", "403 Forbidden"] {
            let url = fake_gateway_refusing(status_line);
            let (root, ()) = abstracttui::reactive::create_root(|cx| {
                let store = Store::create(cx);
                let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
                let mut runner = runner_for(&url, store);
                runner.tx = tx;
                runner.load_catalog(None, None);
                abstracttui::reactive::drain_posted();
                let code = &status_line[..3];
                assert_eq!(
                    store.signed_out.get_untracked().as_deref(),
                    Some(format!("HTTP {code}").as_str()),
                    "the catalog lane marks the client not signed in"
                );
                assert!(
                    !store
                        .notices
                        .get_untracked()
                        .iter()
                        .any(|n| n.contains("catalog load failed")),
                    "no catalog-failure toast for a sign-in problem: {:?}",
                    store.notices.get_untracked()
                );
                store.signed_out.set(None);
                runner.probe();
                abstracttui::reactive::drain_posted();
                assert_eq!(store.conn.get_untracked(), Conn::Ok, "reachable");
                assert_eq!(
                    store.signed_out.get_untracked().as_deref(),
                    Some(format!("HTTP {code}").as_str()),
                    "the probe marks the client not signed in"
                );
                let resent: Vec<Cmd> = rx.try_iter().collect();
                assert!(
                    resent.is_empty(),
                    "the probe re-issued loads against a refused credential: {resent:?}"
                );
            });
            root.dispose();
        }
    }

    /// The restore lane: a 401 on the session history is "not signed in",
    /// not only "session history not restored".
    #[test]
    fn a_refused_restore_marks_the_client_not_signed_in() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            apply_restore_failure(&store, &crate::gateway::GwError::unreachable("down"));
            assert_eq!(
                store.signed_out.get_untracked(),
                None,
                "an outage is not a sign-in problem"
            );
            apply_restore_failure(&store, &crate::gateway::GwError::http(401, "Unauthorized"));
            assert_eq!(
                store.signed_out.get_untracked().as_deref(),
                Some("HTTP 401")
            );
        });
        root.dispose();
    }

    /// F1 under the evidence-based Down policy: a boot whose catalog load
    /// failed SOFTLY (timeout against a busy gateway — no orb flip, so no
    /// Down→Ok reload edge) must still recover once probes reach the
    /// gateway; a loaded catalog (or one never attempted) must not churn.
    #[test]
    fn probe_heal_reloads_only_an_attempted_never_loaded_catalog() {
        let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
        let pref = (
            Some("basic-agent".to_string()),
            Some("81795ea9".to_string()),
        );

        // Boot's own load hasn't run yet: never pre-empt it.
        heal_catalog_if_missing(&tx, false, false, &pref);
        assert!(rx.try_recv().is_err(), "no heal before the boot load ran");

        // Attempted and failed: re-issue BOTH loads with the preference.
        heal_catalog_if_missing(&tx, true, false, &pref);
        match rx.try_recv() {
            Ok(Cmd::LoadCatalog {
                preferred_bundle,
                preferred_flow,
            }) => {
                assert_eq!(preferred_bundle.as_deref(), Some("basic-agent"));
                assert_eq!(preferred_flow.as_deref(), Some("81795ea9"));
            }
            other => panic!("expected LoadCatalog, got {other:?}"),
        }
        assert!(matches!(rx.try_recv(), Ok(Cmd::LoadTools)));

        // Loaded: the heal is over, probes stay quiet.
        heal_catalog_if_missing(&tx, true, true, &pref);
        assert!(rx.try_recv().is_err(), "a loaded catalog never re-churns");
    }

    /// The substring half of the same regression: `apply_start_failure`
    /// used to match `msg.contains("unreachable")` — a wording our own
    /// Display minted for EVERY status-less error, and which a gateway
    /// HTTP 500 detail containing the word would also have tripped. The
    /// classification bit now travels from the runner thread; the text
    /// is never consulted.
    #[test]
    fn start_failure_flips_conn_on_classification_not_message_text() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            store.session_id.set("s".into());
            store.conn.set(Conn::Ok);

            // An HTTP failure whose detail CONTAINS the word: the old
            // substring match would have flipped Down over a gateway
            // that just ANSWERED with a 500.
            apply_start_failure(
                &store,
                "gateway HTTP 500: provider endpoint unreachable (proxied detail)",
                false,
                "s",
            );
            assert_eq!(
                store.conn.get_untracked(),
                Conn::Ok,
                "an answered start failure never claims the gateway is gone"
            );

            // Gone-classified (connect refused at the typed-error site):
            // Down still surfaces — the genuine-outage case survives.
            apply_start_failure(
                &store,
                "gateway unreachable: /runs/start: Connection Failed",
                true,
                "s",
            );
            assert!(
                matches!(store.conn.get_untracked(), Conn::Down(..)),
                "a refused start still flips the orb"
            );
        });
        root.dispose();
    }

    #[test]
    fn transcript_downscale_bounds_dimensions_and_preserves_aspect() {
        // F3: a huge decode is contained within the ceiling (never
        // retained full-res), aspect preserved; small images unchanged.
        let (cw, ch) = IMAGE_PX_CEILING;
        let big = abstracttui::widgets::Bitmap::new(2048, 2048, abstracttui::prelude::Rgba::BLACK);
        let scaled = downscale_for_transcript(big);
        assert!(
            scaled.width() <= cw && scaled.height() <= ch,
            "stored dims ≤ ceiling: {}x{}",
            scaled.width(),
            scaled.height()
        );
        assert_eq!(
            scaled.width(),
            scaled.height(),
            "square stays square (aspect preserved)"
        );

        // A wide panorama binds on width, not height.
        let wide = abstracttui::widgets::Bitmap::new(4096, 256, abstracttui::prelude::Rgba::BLACK);
        let scaled = downscale_for_transcript(wide);
        assert!(scaled.width() <= cw && scaled.height() <= ch);
        let aspect = scaled.width() as f64 / scaled.height() as f64;
        assert!((aspect - 16.0).abs() < 0.5, "aspect ~16:1, got {aspect}");

        // Already inside the ceiling: byte-identical passthrough (never
        // upscaled, never re-sampled).
        let small = abstracttui::widgets::Bitmap::new(320, 100, abstracttui::prelude::Rgba::BLACK);
        let kept = downscale_for_transcript(small);
        assert_eq!((kept.width(), kept.height()), (320, 100));
    }

    #[test]
    fn live_backlog_keeps_the_pending_wait_and_returns_cursors() {
        // Adversary P1-3: the live-attach door replays the backlog
        // through the SAME chronological fold, but with live semantics —
        // a parked approval must re-prompt after the swap (the terminal
        // path deliberately clears it), and the caller streams from the
        // bundle's cursors instead of 0.
        let bundle = json!({
            "input_data": {"prompt": "do the thing"},
            "ledgers": {
                "root1": {"run_id": "root1", "total": 2, "items": [
                    {"run_id": "root1", "node_id": "act", "status": "started",
                     "started_at": "2026-07-23T12:00:01+00:00",
                     "effect": {"type": "tool_calls", "payload": {"tool_calls": [
                         {"name": "write_file", "arguments": {"path": "a"}}
                     ]}}},
                    {"run_id": "root1", "node_id": "act", "status": "waiting",
                     "started_at": "2026-07-23T12:00:02+00:00",
                     "effect": {"type": "tool_calls", "payload": {"tool_calls": [
                         {"name": "write_file", "arguments": {"path": "a"}}
                     ]}},
                     "result": {"wait": {"reason": "user",
                        "wait_key": "tool_approval:k1",
                        "details": {"mode": "approval_required", "tool_calls": [
                            {"name": "write_file", "arguments": {"path": "a"}}
                        ]}}}}
                ]}
            }
        });
        let mut fold = crate::transcript::Fold::new();
        let mut fx = Vec::new();
        let report = rehydrate_live_backlog_into(&mut fold, "root1", &bundle, &mut fx);
        assert!(
            fold.pending_wait.is_some(),
            "a live run's parked approval survives the backlog replay"
        );
        assert!(!fold.finished, "no conclusion in the backlog");
        assert_eq!(
            report.cursors,
            vec![("root1".to_string(), 2)],
            "streams resume after the bundle's records"
        );
        assert!(
            fold.items
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "do the thing")),
            "the prompt replays from the bundle's input_data"
        );
    }

    #[test]
    fn rehydrate_orders_records_chronologically_across_tree_ledgers() {
        // Live P0 (2026-07-23, "when resuming the session I do not get the
        // same messages as before"): folding whole ledgers sequentially
        // put the ROOT's ledger — which ends with the final answer —
        // first, and every child's cycles/tools AFTER the answer. Live,
        // records interleave by time and the answer is LAST. Timestamped
        // bundles must replay in that live order.
        let bundle = json!({
            "input_data": {"prompt": "build the thing"},
            "ledgers": {
                "root1": {"run_id": "root1", "total": 2, "items": [
                    {"run_id": "root1", "status": "waiting",
                     "started_at": "2026-07-23T12:00:01+00:00",
                     "result": {"wait": {"reason": "subworkflow",
                        "wait_key": "subworkflow:child1",
                        "details": {"sub_run_id": "child1"}}}},
                    // The root's own conclusion — LAST live, but sitting
                    // in the FIRST ledger of the bundle.
                    {"run_id": "root1", "node_id": "flow_end", "status": "completed",
                     "started_at": "2026-07-23T12:00:09+00:00",
                     "effect": {"type": "flow_output", "payload": {}},
                     "result": {"output": {"response": "THE REPORT"}, "completed": true}}
                ]},
                "child1": {"run_id": "child1", "total": 2, "items": [
                    {"run_id": "child1", "node_id": "reason", "status": "started",
                     "started_at": "2026-07-23T12:00:02+00:00",
                     "effect": {"type": "llm_call", "payload": {}}},
                    {"run_id": "child1", "node_id": "reason", "status": "completed",
                     "started_at": "2026-07-23T12:00:02+00:00",
                     "effect": {"type": "llm_call", "payload": {}},
                     "result": {"content": "thinking about it",
                                 "usage": {"input_tokens": 5, "output_tokens": 2}}}
                ]}
            }
        });
        let mut fold = crate::transcript::Fold::new();
        let mut fx = Vec::new();
        assert!(rehydrate_run_into(
            &mut fold, "root1", &bundle, false, &mut fx
        ));
        let answer_pos = fold
            .items
            .iter()
            .position(|i| matches!(i, Item::Assistant { text, .. } if text.contains("THE REPORT")))
            .expect("the answer replays");
        let thinking_pos = fold
            .items
            .iter()
            .position(|i| matches!(i, Item::Thinking { content, .. } if content.contains("thinking about it")))
            .expect("the child cycle replays");
        assert!(
            thinking_pos < answer_pos,
            "chronology: the child's cycle precedes the final answer (live order), got items {:#?}",
            fold.items
        );
        let last_content = fold
            .items
            .iter()
            .rev()
            .find(|i| {
                !matches!(i, Item::Info { text }
                    if text.starts_with("✓ ") || text.starts_with("✗ ") || text.starts_with("⊘ "))
            })
            .expect("items");
        assert!(
            matches!(last_content, Item::Assistant { text, .. } if text.contains("THE REPORT")),
            "the report is the last CONTENT item, as it was live (the done summary follows it)"
        );
    }

    #[test]
    fn rehydrate_folds_in_discovery_order_never_id_order() {
        // Cycle-2 review F1: bundle ledgers used to fold in id order, so a
        // deep cycling child whose run id sorts BEFORE its parent's ledger
        // folded parentless (unknown parent ⇒ treated first-level), bound
        // as the answer source, and its INTERMEDIATE flow end rendered as
        // the restored turn's final answer — reachable whenever the root
        // never completed (failed/cancelled roots; older waiting wrapper
        // roots). Ids here are adversarial: "aaa-child" < "mmm-level1".
        let bundle = json!({
            "input_data": {"prompt": "build the thing"},
            "ledgers": {
                "root1": {"run_id": "root1", "total": 1, "items": [
                    {"run_id": "root1", "status": "waiting",
                     "result": {"wait": {"reason": "subworkflow",
                        "wait_key": "subworkflow:mmm-level1",
                        "details": {"sub_run_id": "mmm-level1"}}}}
                ]},
                "mmm-level1": {"run_id": "mmm-level1", "total": 1, "items": [
                    {"run_id": "mmm-level1", "status": "waiting",
                     "result": {"wait": {"reason": "subworkflow",
                        "wait_key": "subworkflow:aaa-child",
                        "details": {"sub_run_id": "aaa-child"}}}}
                ]},
                "aaa-child": {"run_id": "aaa-child", "total": 2, "items": [
                    {"run_id": "aaa-child", "node_id": "reason", "status": "started",
                     "effect": {"type": "llm_call", "payload": {}}},
                    // Answer-shaped INTERMEDIATE end — must never conclude
                    // the restored turn or render as its final answer.
                    {"run_id": "aaa-child", "node_id": "done", "status": "completed",
                     "result": {"completed": true,
                                 "output": {"answer": "intermediate delegate result"}}}
                ]},
                // Unreachable by discovery (trimmed capture): still folds
                // (leftover lane), so recorded work is never hidden.
                "zzz-orphan": {"run_id": "zzz-orphan", "total": 1, "items": [
                    {"run_id": "zzz-orphan", "node_id": "reason", "status": "completed",
                     "effect": {"type": "llm_call", "payload": {}},
                     "result": {"content": "…", "usage": {"input_tokens": 7, "output_tokens": 3}}}
                ]}
            }
        });
        let mut fold = crate::transcript::Fold::new();
        let mut fx = Vec::new();
        // The live root was cancelled by hand (the stuck-tree cleanup
        // shape): rehydrate flags the turn failed.
        assert!(rehydrate_run_into(
            &mut fold, "root1", &bundle, true, &mut fx
        ));
        assert!(
            !fold.finished,
            "a depth-2 cycler's intermediate end must not conclude the restored turn"
        );
        assert_eq!(
            fold.answer_run_id(),
            None,
            "the grandchild folds AFTER its discovering parent and never binds"
        );
        assert!(
            !fold.items.iter().any(|i| matches!(
                i,
                Item::Assistant {
                    final_answer: true,
                    ..
                }
            )),
            "no false final answer: {:#?}",
            fold.items
        );
        assert!(
            fold.items.iter().any(
                |i| matches!(i, Item::Error { text } if text.contains("ended without an answer"))
            ),
            "the honest no-answer card renders for the failed turn"
        );
        // Leftover ledgers still contribute: the ONLY completed llm_call
        // in the bundle lives in the undiscovered orphan (the child's
        // reason record is `started` — no usage receipt).
        assert_eq!(fold.stats.llm_calls, 1, "orphan ledger folded last");
    }

    // -----------------------------------------------------------------
    // Thin-client conformance (lane 2, 2026-07-23): the composer release
    // is a CLIENT overlay on server truth — when the turn concludes from
    // a SUBRUN's records the wrapper root is still open on the gateway
    // (44 live waiting basic-agent roots at the audit), and the client
    // must say so instead of silently going Idle over a run other apps
    // still see as waiting. docs/design/thin-client-conformance.md.
    // -----------------------------------------------------------------

    fn wrapper_wait_record() -> serde_json::Value {
        json!({"run_id": "root1", "node_id": "n1", "status": "waiting",
               "effect": {"type": "start_subworkflow", "payload": {}},
               "result": {"wait": {"reason": "subworkflow",
                                    "details": {"sub_run_id": "agent1"}}}})
    }

    fn agent_answer_records() -> Vec<serde_json::Value> {
        vec![
            json!({"run_id": "agent1", "node_id": "reason", "status": "started",
                   "effect": {"type": "llm_call", "payload": {}}}),
            json!({"run_id": "agent1", "node_id": "end", "status": "completed",
                   "effect": {"type": "flow", "payload": {}},
                   "result": {"output": {"answer": "done!"}}}),
        ]
    }

    // -----------------------------------------------------------------
    // Live replies (contract S + S-2): the UI-thread halves of the root
    // stream's live frames, driven exactly as the stream thread posts them.
    // -----------------------------------------------------------------

    fn live(call: &str, seq: u64, text: &str, snapshot: bool) -> crate::live::LiveEvent {
        crate::live::LiveEvent::Delta(crate::live::LiveDelta {
            run_id: "agent1".into(),
            root_run_id: "root1".into(),
            node_id: "reason".into(),
            call_id: call.into(),
            seq,
            text: text.into(),
            channel: crate::live::Channel::Content,
            snapshot,
            truncated: false,
            author: None,
        })
    }

    fn live_end(call: &str, reason: crate::live::EndReason) -> crate::live::LiveEvent {
        crate::live::LiveEvent::End(crate::live::LiveEnd {
            run_id: "agent1".into(),
            root_run_id: "root1".into(),
            node_id: "reason".into(),
            call_id: call.into(),
            seq: 99,
            reason,
        })
    }

    fn live_texts(store: &Store) -> Vec<(String, String)> {
        store.live.with_untracked(|l| {
            l.entries()
                .iter()
                .map(|e| (e.call_id.clone(), e.content.clone()))
                .collect()
        })
    }

    fn last_info(store: &Store) -> String {
        store.fold.with_untracked(|f| {
            f.items
                .iter()
                .rev()
                .find_map(|i| match i {
                    Item::Info { text } => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        })
    }

    #[test]
    fn live_bubbles_follow_the_s2_lifecycle() {
        use crate::live::EndReason;
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);
            apply_stream_records(&store, &tx, "root1", "root1", &[wrapper_wait_record()]);

            // Connect, then a snapshot + a live delta build the bubble.
            reset_live_on_connect(&store, "root1");
            apply_live_event(&store, "root1", live("c1", 3, "Hel", true));
            apply_live_event(&store, "root1", live("c1", 4, "lo", false));
            assert_eq!(live_texts(&store), vec![("c1".into(), "Hello".into())]);
            assert!(store.live.with_untracked(|l| l.entries()[0].child));

            // (c) A reconnect drops every bubble BEFORE the snapshots.
            reset_live_on_connect(&store, "root1");
            assert!(live_texts(&store).is_empty(), "S-2 §3");
            apply_live_event(&store, "root1", live("c1", 7, "Hello wor", true));
            assert_eq!(live_texts(&store), vec![("c1".into(), "Hello wor".into())]);

            // The durable llm_call record replaces the live text.
            let recorded = vec![
                json!({"run_id": "agent1", "step_id": "c1", "node_id": "reason",
                       "status": "started", "effect": {"type": "llm_call", "payload": {}}}),
                json!({"run_id": "agent1", "step_id": "c1", "node_id": "reason",
                       "status": "completed", "effect": {"type": "llm_call", "payload": {}},
                       "result": {}}),
            ];
            apply_stream_records(&store, &tx, "root1", "agent1", &recorded);
            assert!(
                live_texts(&store).is_empty(),
                "the record retired the bubble"
            );

            // (b) Late frames — and a reconnect snapshot — for a recorded
            // call never recreate its bubble.
            apply_live_event(&store, "root1", live("c1", 8, "ld", false));
            reset_live_on_connect(&store, "root1");
            apply_live_event(&store, "root1", live("c1", 9, "Hello world", true));
            assert!(live_texts(&store).is_empty(), "S-2 §2");

            // (b) The record can fold while NO bubble is on screen (a
            // reconnect just dropped them all); the snapshot that follows
            // for that call must still not recreate it — only the fold's
            // record of closed calls knows.
            apply_live_event(&store, "root1", live("c5", 1, "racing", false));
            reset_live_on_connect(&store, "root1");
            apply_stream_records(
                &store,
                &tx,
                "root1",
                "agent1",
                &[
                    json!({"run_id": "agent1", "step_id": "c5", "node_id": "reason",
                         "status": "completed", "effect": {"type": "llm_call", "payload": {}},
                         "result": {}}),
                ],
            );
            apply_live_event(&store, "root1", live("c5", 2, "racing ahead", true));
            assert!(
                live_texts(&store).is_empty(),
                "recorded while off screen, never recreated"
            );

            // A failed stream goes, and says so with the reason.
            apply_live_event(&store, "root1", live("c2", 1, "doomed", false));
            apply_live_event(&store, "root1", live_end("c2", EndReason::Failed));
            assert!(live_texts(&store).is_empty());
            let note = last_info(&store);
            assert!(note.contains("live reply failed"), "{note}");

            // (d) `unavailable` + detail → a one-line note, even for a
            // call that never streamed (and whose record already folded).
            apply_live_event(
                &store,
                "root1",
                live_end("c1", EndReason::Unavailable("structured_output".into())),
            );
            let note = last_info(&store);
            assert!(
                note.contains("live reply unavailable") && note.contains("structured_output"),
                "{note}"
            );

            // A frame from another tree is never shown.
            let mut foreign = live("x1", 1, "not ours", false);
            if let crate::live::LiveEvent::Delta(d) = &mut foreign {
                d.root_run_id = "other-root".into();
            }
            apply_live_event(&store, "root1", foreign);
            apply_live_event(&store, "stale-root", live("x2", 1, "stale", false));
            assert!(live_texts(&store).is_empty());

            // The final answer concludes the turn: every bubble goes, and
            // nothing streams back in after it.
            apply_live_event(&store, "root1", live("c3", 1, "almost", false));
            assert_eq!(live_texts(&store).len(), 1);
            apply_stream_records(&store, &tx, "root1", "agent1", &agent_answer_records());
            assert!(store.fold.with_untracked(|f| f.finished));
            assert!(
                live_texts(&store).is_empty(),
                "the final answer replaces the bubble"
            );
            apply_live_event(&store, "root1", live("c4", 1, "after the end", false));
            assert!(
                live_texts(&store).is_empty(),
                "no bubble after the final answer"
            );
        });
        root.dispose();
    }

    /// The model result and terminal record straddle a REST page/status probe.
    /// The old fallback stopped at the terminal status and lost the own final.
    #[test]
    fn rest_fallback_drains_completion_appended_between_page_and_status_probe() {
        use std::io::{BufRead, BufReader, Write};
        for is_root in [true, false] {
            let rid = if is_root { "root1" } else { "agent1" };
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let observed = reads.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut first = String::new();
                    let _ = reader.read_line(&mut first);
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    let path = first.split_whitespace().nth(1).unwrap_or("");
                    let (status, body) = if path.contains("/ledger/stream") {
                        ("503 Service Unavailable", "{}".into())
                    } else if path.contains("/ledger?") {
                        let n = observed.fetch_add(1, Ordering::Relaxed);
                        let record = if n == 0 {
                            json!({"run_id":rid,"step_id":"last-cycle","node_id":"reason",
                                "status":"completed","effect":{"type":"llm_call"},
                                "result":{"content":"Visible final answer."}})
                        } else {
                            json!({"run_id":rid,"node_id":"done","status":"completed",
                                "result":{"completed":true,"output":{"answer":"Visible final answer."}}})
                        };
                        (
                            "200 OK",
                            json!({"items":[record],"next_after":n+1}).to_string(),
                        )
                    } else {
                        // No output here: this case must succeed from the drain,
                        // independently of the terminal-snapshot recovery belt.
                        (
                            "200 OK",
                            json!({"run_id":rid,"status":"completed"}).to_string(),
                        )
                    };
                    let _ = write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len());
                }
            });
            let (root, ()) = abstracttui::reactive::create_root(|cx| {
                let store = Store::create(cx);
                store.session_id.set("s1".into());
                let (tx, _rx) = std::sync::mpsc::channel();
                apply_start_binding(&store, &tx, "root1", "s1", false);
                if !is_root {
                    apply_stream_records(&store, &tx, "root1", "root1", &[wrapper_wait_record()]);
                }
                apply_stream_records(
                    &store,
                    &tx,
                    "root1",
                    rid,
                    &[json!({"run_id":rid,
                    "node_id":"reason","status":"started","effect":{"type":"llm_call"}})],
                );
                stream_run(
                    GatewayClient::new(&url, None),
                    abstracttui::reactive::wake_handle(),
                    store,
                    tx,
                    "root1".into(),
                    rid.into(),
                    is_root,
                    Arc::new(AtomicBool::new(false)),
                    0,
                );
                assert!(drain_until(|| store.phase.get_untracked() == Phase::Idle));
                assert_eq!(
                    reads.load(Ordering::Relaxed),
                    2,
                    "final tail must be read after terminal probe"
                );
                store.fold.with_untracked(|f| {
                    assert_eq!(f.items.iter().filter(|i|matches!(i,Item::Assistant{text,final_answer:true, ..} if text=="Visible final answer.")).count(),1);
                    assert!(!f.items.iter().any(|i|matches!(i,Item::Thinking{content,..} if content=="Visible final answer.")));
                    assert!(!f.items.iter().any(|i|matches!(i,Item::Info{text} if text.contains("without a readable final answer"))));
                });
            });
            root.dispose();
        }
    }

    /// `@entity` mentions (2026-11-08): the mention calls of a message
    /// name the turn its words started — in this session, and only when
    /// they started one.
    #[test]
    fn mentions_repeat_the_turn_the_same_words_started() {
        let last = Some(("s1".to_string(), "r1".to_string()));
        assert_eq!(repeat_of_turn(&last, "s1", true).as_deref(), Some("r1"));
        assert_eq!(repeat_of_turn(&last, "s1", false), None, "a steer");
        assert_eq!(repeat_of_turn(&last, "s2", true), None, "another session");
        assert_eq!(repeat_of_turn(&None, "s1", true), None, "the start failed");
        // Their mention_id key: a resend's own wins; else the turn; else minted.
        assert_eq!(mention_message(Some("msg-9".into()), Some("r1")), "msg-9");
        assert_eq!(mention_message(None, Some("r1")), "r1");
        assert!(mention_message(None, None).starts_with("msg-"));
        assert_eq!(mention_message(Some(" ".into()), Some("r1")), "r1");

        // The runner records the run a start made, and forgets it when
        // the next start fails.
        let url = fake_gateway(vec![("/runs/start", json!({"run_id": "r1"}).to_string())]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let mut runner = runner_for(&url, store);
            let start = |runner: &mut Runner| {
                runner.start_run(
                    "hi".into(),
                    "agent".into(),
                    "basic-agent".into(),
                    "s1".into(),
                    StartOpts::default(),
                    Vec::new(),
                    0,
                )
            };
            start(&mut runner);
            assert_eq!(runner.last_start, Some(("s1".into(), "r1".into())));
            runner.stop_streams();
            let mut refused = runner_for(&fake_gateway(vec![]), store);
            refused.last_start = Some(("s1".into(), "old".into()));
            start(&mut refused);
            assert_eq!(refused.last_start, None, "a failed start names no turn");
        });
        root.dispose();
    }

    /// The `(path, body)` of every request a fake gateway read.
    type Requests = std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>;

    /// A fake gateway that READS each request whole (headers and
    /// `Content-Length` body) and records `(path, body)`: for the request
    /// bodies a test checks. Unrouted paths answer 404.
    fn recording_gateway(routes: Vec<(&'static str, String)>) -> (String, Requests) {
        use std::io::{BufRead, BufReader, Read, Write};
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in l.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut reader = BufReader::new(sock.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut length = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            length = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                let path = path.trim_start_matches("/api/gateway").to_string();
                log.lock()
                    .unwrap()
                    .push((path.clone(), String::from_utf8_lossy(&body).to_string()));
                let (status, answer) = routes
                    .iter()
                    .find(|(prefix, _)| path.starts_with(prefix))
                    .map(|(_, b)| ("200 OK", b.clone()))
                    .unwrap_or(("404 Not Found", "{}".to_string()));
                let _ = write!(
                    sock,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        (url, seen)
    }

    /// AbstractGateway c26d38a2: a send with chips starts its turn with the
    /// entities as the body's own `mentions` (in chip order); a send
    /// without chips sends no key. The bound turn is marked from the same
    /// opts: its agent may say nothing, and then no "without a readable
    /// final answer" line shows.
    #[test]
    fn a_start_with_mentions_names_them_and_marks_its_turn() {
        let (url, seen) =
            recording_gateway(vec![("/runs/start", json!({"run_id": "r1"}).to_string())]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let mut runner = runner_for(&url, store);
            // (mentions, the agent may say nothing): the agent's chip alone
            // is a plain agent turn, which says when it ended without an answer.
            for (mentions, quiet_turn) in [
                (vec!["castor".to_string(), "hypnos".to_string()], true),
                (vec!["agent".to_string()], false),
                (Vec::new(), false),
            ] {
                runner.start_run(
                    "@Castor and @Hypnos, hi".into(),
                    "agent".into(),
                    "basic-agent".into(),
                    "s1".into(),
                    StartOpts {
                        mentions: mentions.clone(),
                        ..Default::default()
                    },
                    Vec::new(),
                    0,
                );
                runner.stop_streams();
                let body = seen
                    .lock()
                    .unwrap()
                    .iter()
                    .rev()
                    .find(|(path, _)| path == "/runs/start")
                    .map(|(_, body)| serde_json::from_str::<Value>(body).expect("a JSON body"))
                    .expect("the start was sent");
                if mentions.is_empty() {
                    assert!(body.get("mentions").is_none(), "{body}");
                } else {
                    assert_eq!(body["mentions"], json!(mentions));
                    assert!(body["input_data"].get("mentions").is_none(), "{body}");
                }
                // The binding the start posted marks the turn from the same opts.
                abstracttui::reactive::drain_posted();
                store.fold.update(|f| f.run_terminal("completed"));
                let quiet = store.fold.with_untracked(|f| {
                    !f.items
                        .iter()
                        .any(|i| matches!(i, Item::Info { text } if text.contains("without a readable final answer")))
                });
                assert_eq!(quiet, quiet_turn, "{mentions:?}");
                store.fold.update(|f| f.items.clear());
            }
        });
        root.dispose();
        // The UI-thread half marks the bound turn from the same flag.
        let line = |store: &Store| {
            store.fold.with_untracked(|f| {
                f.items
                    .iter()
                    .filter(|i| matches!(i, Item::Info { text } if text.contains("without a readable final answer")))
                    .count()
            })
        };
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let (tx, _rx) = std::sync::mpsc::channel();
            apply_start_binding(&store, &tx, "r1", "s1", true);
            store.fold.update(|f| f.run_terminal("completed"));
            assert_eq!(line(&store), 0, "an agent that said nothing for entities");
            apply_start_binding(&store, &tx, "r2", "s1", false);
            store.fold.update(|f| f.run_terminal("completed"));
            assert_eq!(
                line(&store),
                1,
                "an ordinary turn without an answer says so"
            );
        });
        root.dispose();
    }

    /// Mentions routing (operator 2026-11-10): a start answered `agent:
    /// "not_addressed"` (the chips named entities and not the agent) binds
    /// and streams nothing: its run id is the person's recorded turn, which
    /// the message's mentions then name as `repeat_of`; the phase leaves
    /// Starting at once and no "without a readable final answer" line
    /// shows. The same start answered `started` streams its run as before.
    #[test]
    fn a_start_the_agent_was_not_addressed_in_runs_nothing_and_names_the_turn() {
        let line = |store: &Store| {
            store.fold.with_untracked(|f| {
                f.items
                    .iter()
                    .any(|i| matches!(i, Item::Info { text } if text.contains("without a readable final answer")))
            })
        };
        for (answer, addressed) in [
            (
                json!({"run_id": "run9", "turn_id": "turn1", "agent": "not_addressed"}),
                false,
            ),
            (json!({"run_id": "turn1", "agent": "started"}), true),
        ] {
            let (url, seen) = recording_gateway(vec![("/runs/start", answer.to_string())]);
            let (root, ()) = abstracttui::reactive::create_root(|cx| {
                let store = Store::create(cx);
                store.session_id.set("s1".into());
                store.phase.set(Phase::Starting);
                let mut runner = runner_for(&url, store);
                runner.start_run(
                    "@Castor is it ready?".into(),
                    "agent".into(),
                    "basic-agent".into(),
                    "s1".into(),
                    StartOpts {
                        mentions: vec!["castor".to_string()],
                        ..Default::default()
                    },
                    Vec::new(),
                    0,
                );
                assert_eq!(
                    repeat_of_turn(&runner.last_start, "s1", true).as_deref(),
                    Some("turn1"),
                    "the mentions repeat the recorded turn (turn_id) or the agent's run"
                );
                abstracttui::reactive::drain_posted();
                let ran = seen.lock().unwrap().iter().any(|(path, _)| {
                    path.starts_with("/runs/turn1") || path.starts_with("/runs/run9")
                });
                runner.stop_streams();
                if addressed {
                    assert_eq!(store.run_id.get_untracked(), "turn1");
                    assert_eq!(store.phase.get_untracked(), Phase::Running);
                } else {
                    assert!(!ran, "nothing reads or streams the person's turn");
                    assert_eq!(store.phase.get_untracked(), Phase::Idle, "no spinner");
                    assert_eq!(
                        store.last_outcome.get_untracked(),
                        crate::store::RunOutcome::Success
                    );
                    assert!(store.run_id.get_untracked().is_empty(), "no run is bound");
                    assert!(!line(&store));
                }
            });
            root.dispose();
        }
        // The UI-thread half is session-guarded: a late answer for the
        // previous session leaves this one's phase alone.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s2".into());
            store.phase.set(Phase::Starting);
            apply_unaddressed_start(&store, "s1");
            assert_eq!(store.phase.get_untracked(), Phase::Starting);
        });
        root.dispose();
    }

    /// A restored turn whose row says `agent_addressed: false` restores as
    /// it showed live: the person's words, no "without a readable final
    /// answer" line (even over a ledger that ended without one) and no
    /// "(this turn ended without an answer)". The marker on the list row
    /// or on the bundle's own run row; an ordinary turn keeps both lines.
    /// Operator round 6 (2026-11-11): "my message and then both of their
    /// messages". Two mentions repeat a turn that is not restored here (a
    /// message to entities only): the words show once; with that turn's own
    /// card restored, never again.
    #[test]
    fn mentions_repeating_one_message_restore_its_words_once() {
        let mirror = |run: &str| {
            json!({
                "input_data": {"prompt": "hey @Castor @Pollux"},
                "run": {"run_id": run, "repeat_of": "p1"},
                "ledgers": {}
            })
        };
        let users = |fold: &crate::transcript::Fold| {
            fold.items
                .iter()
                .filter(|i| matches!(i, Item::User { .. }))
                .count()
        };
        let mut fold = crate::transcript::Fold::new();
        let mut fx = Vec::new();
        rehydrate_turn_into(&mut fold, "m1", &mirror("m1"), false, false, &mut fx);
        rehydrate_turn_into(&mut fold, "m2", &mirror("m2"), false, false, &mut fx);
        assert_eq!(users(&fold), 1, "{:?}", fold.items);
        let mut shown = crate::transcript::Fold::new();
        shown.push_item(Item::user("hey @Castor @Pollux".into()));
        shown.prompted_runs.push("p1".into());
        rehydrate_turn_into(&mut shown, "m1", &mirror("m1"), false, false, &mut fx);
        rehydrate_turn_into(&mut shown, "m2", &mirror("m2"), false, false, &mut fx);
        assert_eq!(users(&shown), 1);
    }

    #[test]
    fn a_restored_turn_the_agent_was_not_addressed_in_reads_as_it_did_live() {
        let bundle = |run: Value| {
            json!({
                "input_data": {"prompt": "@Castor is it ready?"},
                "run": run,
                "ledgers": {"turn1": {"items": [
                    {"run_id": "turn1", "node_id": "done", "status": "completed",
                     "result": {"completed": true}}
                ]}}
            })
        };
        let restored = |bundle: &Value, row: &Value, failed: bool| {
            let mut fold = crate::transcript::Fold::new();
            let mut fx = Vec::new();
            rehydrate_turn_into(
                &mut fold,
                "turn1",
                bundle,
                failed,
                agent_not_addressed(Some(row)),
                &mut fx,
            );
            fold.items
        };
        let lines = |items: &[Item]| {
            items
                .iter()
                .filter(|i| match i {
                    Item::Info { text } => text.contains("without a readable final answer"),
                    Item::Error { text } => text.contains("ended without an answer"),
                    _ => false,
                })
                .count()
        };
        let skipped = json!({"run_id": "turn1", "agent_addressed": false});
        let plain = json!({"run_id": "turn1"});
        for failed in [false, true] {
            for items in [
                restored(&bundle(plain.clone()), &skipped, failed),
                restored(&bundle(skipped.clone()), &plain, failed),
            ] {
                assert!(
                    matches!(items.first(), Some(Item::User { text, .. }) if text == "@Castor is it ready?"),
                    "{items:?}"
                );
                assert_eq!(lines(&items), 0, "{items:?}");
            }
            let ordinary = restored(&bundle(plain.clone()), &plain, failed);
            assert!(
                lines(&ordinary) > 0,
                "an ordinary turn says so: {ordinary:?}"
            );
        }
        assert!(!agent_not_addressed(Some(
            &json!({"agent_addressed": true})
        )));
        assert!(!agent_not_addressed(Some(&json!({}))));
        assert!(!agent_not_addressed(None));
    }

    /// `@entity` mentions (2026-11-08): the run snapshot read at the end
    /// of a turn names who answered (`author`), and the turn's answer says
    /// so; an older gateway's snapshot (no author) leaves it exactly as it
    /// was. A reply that already names its author keeps it.
    #[test]
    fn the_run_snapshot_author_names_the_turns_answer_at_its_end() {
        let agent = json!({"kind": "agent", "name": "basic-agent", "entity_id": null,
            "identity_ref": null, "avatar": null});
        for (author, expect) in [(agent, Some("basic-agent")), (Value::Null, None)] {
            let url = fake_gateway(vec![(
                "/runs/root1",
                json!({"run_id": "root1", "status": "completed", "author": author}).to_string(),
            )]);
            let (root, ()) = abstracttui::reactive::create_root(|cx| {
                let store = Store::create(cx);
                store.session_id.set("s1".into());
                let (tx, _rx) = std::sync::mpsc::channel();
                apply_start_binding(&store, &tx, "root1", "s1", false);
                let castor = abstracttui::widgets::ChatAuthor::new(
                    abstracttui::widgets::AuthorKind::Entity,
                    "Castor",
                );
                store.fold.update(|f| {
                    f.push_item(Item::user("q".into()));
                    f.push_item(Item::Assistant {
                        text: "entity".into(),
                        final_answer: true,
                        author: Some(castor.clone()),
                    });
                    f.push_item(Item::Assistant {
                        text: "agent".into(),
                        final_answer: true,
                        author: None,
                    });
                });
                finish(
                    &GatewayClient::new(&url, None),
                    &abstracttui::reactive::wake_handle(),
                    &store,
                    &tx,
                    "root1",
                    "root1",
                    true,
                );
                assert!(drain_until(|| store.phase.get_untracked() == Phase::Idle));
                store.fold.with_untracked(|f| {
                    let name = |text: &str| {
                        f.items.iter().find_map(|i| match i {
                            Item::Assistant {
                                text: t, author, ..
                            } if t == text => Some(author.as_ref().map(|a| a.name.clone())),
                            _ => None,
                        })
                    };
                    assert_eq!(name("agent"), Some(expect.map(str::to_string)));
                    assert_eq!(name("entity"), Some(Some("Castor".to_string())));
                });
            });
            root.dispose();
        }
    }

    #[test]
    fn terminal_snapshot_recovers_own_output_when_the_tail_was_unavailable() {
        for (output, artifact) in [
            (json!({"answer":"Snapshot answer."}), false),
            (json!({"$artifact":"snapshot-answer"}), true),
        ] {
            let url = fake_gateway(vec![(
                "/runs/agent1",
                json!({"run_id":"agent1","status":"completed","output":output}).to_string(),
            )]);
            let (root, ()) = abstracttui::reactive::create_root(|cx| {
                let store = Store::create(cx);
                store.session_id.set("s1".into());
                let (tx, rx) = std::sync::mpsc::channel();
                apply_start_binding(&store, &tx, "root1", "s1", false);
                apply_stream_records(&store, &tx, "root1", "root1", &[wrapper_wait_record()]);
                apply_stream_records(
                    &store,
                    &tx,
                    "root1",
                    "agent1",
                    &[
                        json!({"run_id":"agent1","node_id":"reason","status":"started","effect":{"type":"llm_call"}}),
                    ],
                );
                finish(
                    &GatewayClient::new(&url, None),
                    &abstracttui::reactive::wake_handle(),
                    &store,
                    &tx,
                    "root1",
                    "agent1",
                    false,
                );
                assert!(drain_until(|| store.phase.get_untracked() == Phase::Idle));
                store.fold.with_untracked(|f| {
                    assert_eq!(f.items.iter().filter(|i|matches!(i,Item::Assistant{final_answer:true,..})).count(),1);
                    assert!(!f.items.iter().any(|i|matches!(i,Item::Info{text} if text.contains("without a readable final answer"))));
                });
                assert_eq!(rx.try_iter().filter(|c|matches!(c,Cmd::FetchAnswer{artifact_id,..} if artifact_id=="snapshot-answer")).count(),usize::from(artifact));
            });
            root.dispose();
        }
    }

    /// REVIEW/17: a run can END with a live bubble still open and NO
    /// `delta_end` (the terminal status wins the race). Each ending path
    /// must clear the bubble on its own — a stream `done` for the ROOT, a
    /// terminal SUBRUN concluding the turn, and a terminal ledger record.
    fn sse_done_only() -> String {
        "event: done\ndata: {}\n\n".to_string()
    }

    fn drain_until(mut done: impl FnMut() -> bool) -> bool {
        for _ in 0..300 {
            abstracttui::reactive::drain_posted();
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// One artifact route answered with RAW bytes (`fake_gateway` serves
    /// text bodies): what `GET /runs/{rid}/artifacts/{aid}/content` sends
    /// for a picture. Every other path is a 404.
    fn fake_artifact_gateway(
        route: &'static str,
        content_type: &'static str,
        bytes: Vec<u8>,
    ) -> String {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in l.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut reader = BufReader::new(sock.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                drain_request(&mut reader);
                let path = first.split_whitespace().nth(1).unwrap_or("");
                if path.ends_with(route) {
                    let _ = write!(
                        sock,
                        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = sock.write_all(&bytes);
                } else {
                    let _ = write!(
                        sock,
                        "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                    );
                }
            }
        });
        url
    }

    /// A click on a transcript picture (`Cmd::LoadArtifactPreview`): the
    /// worker fetches THAT artifact on ITS run, decodes it for the preview
    /// window, and the byte count that arrived lands with the body. A
    /// fetch that fails says so in the window and invents no size.
    #[test]
    fn a_transcript_picture_is_fetched_from_its_run_and_lands_with_its_size() {
        use crate::preview::{PreviewBody, PreviewState};
        let b64: String = include_str!("../tests/fixtures/progressive_jpeg_ref_png.b64")
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        let png = abstracttui::gfx::base64::decode(&b64).expect("fixture is valid base64");
        let url = fake_artifact_gateway(
            "/runs/run-1/artifacts/art-1/content",
            "image/png",
            png.clone(),
        );
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            let runner = runner_for(&url, store);
            let answered = || {
                store.preview.with_untracked(|p| {
                    !matches!(p.as_ref().map(|s| &s.body), Some(PreviewBody::Loading))
                })
            };

            store.preview.set(Some(PreviewState::loading(
                5,
                "art-1".into(),
                "shot.png".into(),
                None,
            )));
            runner.load_artifact_preview(5, "run-1".into(), "art-1".into(), "shot.png".into());
            assert!(drain_until(answered), "the worker answers");
            store.preview.with_untracked(|p| {
                let state = p.as_ref().expect("still open");
                assert_eq!(state.size, Some(png.len() as u64));
                match &state.body {
                    PreviewBody::Image(i) => {
                        assert_eq!(i.source_px, (96, 64));
                        assert_eq!(i.format, "PNG");
                    }
                    _ => panic!("expected the decoded picture"),
                }
            });

            // Another run's id is another route: the stub answers 404.
            store.preview.set(Some(PreviewState::loading(
                6,
                "art-1".into(),
                "shot.png".into(),
                None,
            )));
            runner.load_artifact_preview(6, "other-run".into(), "art-1".into(), "shot.png".into());
            assert!(drain_until(answered), "a failed fetch answers too");
            store.preview.with_untracked(|p| {
                let state = p.as_ref().expect("still open");
                assert_eq!(state.size, None, "no size was learned");
                match &state.body {
                    PreviewBody::Unavailable { reason } => {
                        assert!(
                            reason.starts_with("could not fetch this picture from the gateway")
                                && reason.contains("404"),
                            "{reason}"
                        );
                    }
                    _ => panic!("expected the refusal"),
                }
            });
        });
        root.dispose();
    }

    /// The goal belongs to the session on the gateway (operator ruling
    /// 2026-10-10): attaching to a session whose live run is a goal
    /// workflow derives the goal — text from the run's `input_data.goal`,
    /// identity from the run. Nothing is read from local prefs.
    #[test]
    fn the_attach_probe_derives_the_goal_from_the_live_goal_run() {
        let list = json!({"items": [
            {"run_id": "t1", "workflow_id": "basic-agent@0.0.5:main", "status": "completed",
             "created_at": "2026-10-10T09:00:00Z"},
            {"run_id": "g1", "workflow_id": "goal-agent@0.0.1:main", "status": "running",
             "created_at": "2026-10-10T10:00:00Z"}
        ]})
        .to_string();
        let input =
            json!({"input_data": {"goal": "make the suite green", "max_cycles": 8}}).to_string();
        // The live run's history: the reattach REPLACES the fold with one
        // rebuilt from it — that fold must be in goal mode.
        let bundle = json!({"input_data": {"prompt": "make the suite green"}}).to_string();
        let url = fake_gateway(vec![
            ("/runs/g1/input_data", input),
            ("/runs/g1/history_bundle", bundle),
            ("/runs?", list),
        ]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let mut runner = runner_for(&url, store);
            runner.goal_workflow_ids = vec!["goal-agent@0.0.1:main".into()];
            runner.probe_attach("s1", 0);
            assert!(
                drain_until(|| store.goal.get_untracked().is_some()),
                "the live goal run became the session's goal"
            );
            assert_eq!(
                store.goal.get_untracked(),
                Some(crate::store::GoalState {
                    text: "make the suite green".into(),
                    run_id: "g1".into(),
                })
            );
            assert!(
                drain_until(|| store.fold.with_untracked(|f| f.root_run_id() == "g1")),
                "reattached to the goal run"
            );
            assert!(
                store.fold.with_untracked(|f| f.finish_on_root_only),
                "the reattached fold is in goal mode: an iteration's answer must not conclude the run"
            );
            runner.stop_streams();
        });
        root.dispose();
    }

    #[test]
    fn a_live_run_that_is_not_a_goal_workflow_gives_no_goal() {
        let input = json!({"input_data": {"goal": "not a goal run"}}).to_string();
        let url = fake_gateway(vec![("/runs/r1/input_data", input)]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let mut runner = runner_for(&url, store);
            runner.goal_workflow_ids = vec!["goal-agent@0.0.1:main".into()];
            let items = vec![
                json!({"run_id": "r1", "workflow_id": "basic-agent@0.0.5:main",
                                    "status": "running"}),
            ];
            runner.derive_session_goal(&items, "r1", "s1");
            abstracttui::reactive::drain_posted();
            assert!(store.goal.get_untracked().is_none());
        });
        root.dispose();
    }

    /// A probe whose boot catalog load failed (`/bundles` down while
    /// `/runs` answers) loads the catalog itself before folding, so a live
    /// goal run reattaches as a goal run — once, without re-rendering.
    #[test]
    fn a_probe_loads_a_catalog_the_boot_could_not() {
        let list = json!({"items": [
            {"run_id": "g1", "workflow_id": "goal-agent@0.0.1:main", "status": "running",
             "created_at": "2026-10-10T10:00:00Z"}
        ]})
        .to_string();
        let input = json!({"input_data": {"goal": "make the suite green"}}).to_string();
        let bundle = json!({"input_data": {"prompt": "make the suite green"}}).to_string();
        let bundles = json!({"items": [{"bundle_id": "goal-agent", "bundle_version": "0.0.1",
            "entrypoints": [{"flow_id": "main", "workflow_id": "goal-agent@0.0.1:main",
                             "interfaces": [crate::discovery::GOAL_INTERFACE_V1]}]}]})
        .to_string();
        let url = fake_gateway(vec![
            ("/runs/g1/input_data", input),
            ("/runs/g1/history_bundle", bundle),
            ("/runs?", list),
            ("/bundles", bundles),
        ]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let mut runner = runner_for(&url, store);
            // The boot's load was attempted and failed.
            runner.catalog_attempted = true;
            runner.handle(Cmd::ProbeAttach {
                session_id: "s1".into(),
                replay_turns: 0,
            });
            assert!(runner.catalog_loaded, "the probe loaded the catalog");
            assert!(
                drain_until(|| store.goal.get_untracked().is_some()
                    && store.fold.with_untracked(|f| f.finish_on_root_only)),
                "the goal run reattached in goal mode"
            );
            let users = store.fold.with_untracked(|f| {
                f.items
                    .iter()
                    .filter(|i| matches!(i, Item::User { .. }))
                    .count()
            });
            assert_eq!(users, 1, "the run is rendered once");
            runner.stop_streams();
        });
        root.dispose();
    }

    /// A probe for session s1 that lands after a switch to s2 must not
    /// hand s1's goal to s2.
    #[test]
    fn a_goal_derived_for_another_session_is_dropped() {
        let input = json!({"input_data": {"goal": "s1's goal"}}).to_string();
        let url = fake_gateway(vec![("/runs/g1/input_data", input)]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s2".into());
            let mut runner = runner_for(&url, store);
            runner.goal_workflow_ids = vec!["goal-agent@0.0.1:main".into()];
            let items = vec![
                json!({"run_id": "g1", "workflow_id": "goal-agent@0.0.1:main",
                                    "status": "running"}),
            ];
            assert!(
                runner.derive_session_goal(&items, "g1", "s1"),
                "it is a goal run"
            );
            abstracttui::reactive::drain_posted();
            assert!(store.goal.get_untracked().is_none());
        });
        root.dispose();
    }

    #[test]
    fn a_goal_run_without_goal_text_binds_by_identity_and_says_so() {
        let url = fake_gateway(vec![(
            "/runs/g1/input_data",
            json!({"input_data": {}}).to_string(),
        )]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            store.session_id.set("s1".into());
            let mut runner = runner_for(&url, store);
            runner.goal_workflow_ids = vec!["goal-agent@0.0.1:main".into()];
            let items = vec![
                json!({"run_id": "g1", "workflow_id": "goal-agent@0.0.1:main",
                                    "status": "running"}),
            ];
            runner.derive_session_goal(&items, "g1", "s1");
            assert!(drain_until(|| store.goal.get_untracked().is_some()));
            assert_eq!(
                store.goal.get_untracked().map(|g| (g.text, g.run_id)),
                Some((String::new(), "g1".to_string()))
            );
            assert!(
                store
                    .notices
                    .get_untracked()
                    .iter()
                    .any(|n| n.contains("carries no goal text")),
                "said loudly: {:?}",
                store.notices.get_untracked()
            );
        });
        root.dispose();
    }

    #[test]
    fn a_root_done_frame_clears_an_open_bubble_without_delta_end() {
        // The live frame rides the SAME connection as the `done` (a bubble
        // placed before `stream_run` would be dropped by the connect reset
        // and prove nothing about the terminal clear).
        let sse = concat!(
            "event: llm.delta\ndata: {\"run_id\":\"root1\",\"root_run_id\":\"root1\",\"node_id\":\"reason\",\"call_id\":\"c1\",\"seq\":1,\"text\":\"never ended\",\"channel\":\"content\",\"snapshot\":false}\n\n",
            "event: done\ndata: {}\n\n",
        );
        let url = fake_gateway(vec![
            ("/runs/root1/ledger/stream", sse.to_string()),
            (
                "/runs/root1/ledger",
                r#"{"items": [], "next_after": 0}"#.into(),
            ),
            ("/runs/root1", r#"{"status": "failed"}"#.into()),
        ]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);
            // Peak bubble count, observed on every live write.
            let peak = std::rc::Rc::new(std::cell::Cell::new(0usize));
            {
                let peak = peak.clone();
                cx.effect(move || {
                    let n = store.live.with(|l| l.entries().len());
                    peak.set(peak.get().max(n));
                });
            }
            stream_run(
                GatewayClient::new(&url, None),
                abstracttui::reactive::wake_handle(),
                store,
                tx.clone(),
                "root1".into(),
                "root1".into(),
                true,
                Arc::new(AtomicBool::new(false)),
                0,
            );
            assert!(
                drain_until(|| store.phase.get_untracked() == Phase::Idle),
                "the terminal status landed"
            );
            assert!(
                peak.get() >= 1,
                "the bubble really opened before the terminal"
            );
            assert!(
                live_texts(&store).is_empty(),
                "the root's terminal clears the open bubble: {:?}",
                live_texts(&store)
            );
        });
        root.dispose();
    }

    #[test]
    fn a_terminal_subrun_clears_an_open_bubble_without_delta_end() {
        let url = fake_gateway(vec![
            ("/runs/agent1/ledger/stream", sse_done_only()),
            (
                "/runs/agent1/ledger",
                r#"{"items": [], "next_after": 0}"#.into(),
            ),
            ("/runs/agent1", r#"{"status": "failed"}"#.into()),
        ]);
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);
            apply_stream_records(&store, &tx, "root1", "root1", &[wrapper_wait_record()]);
            // The agent subrun starts a reason cycle (answer-source binding).
            apply_stream_records(
                &store,
                &tx,
                "root1",
                "agent1",
                &[
                    json!({"run_id": "agent1", "step_id": "c1", "node_id": "reason",
                         "status": "started", "effect": {"type": "llm_call", "payload": {}}}),
                ],
            );
            apply_live_event(&store, "root1", live("c1", 1, "never ended", false));
            assert_eq!(live_texts(&store).len(), 1, "an open bubble");
            stream_run(
                GatewayClient::new(&url, None),
                abstracttui::reactive::wake_handle(),
                store,
                tx.clone(),
                "root1".into(),
                "agent1".into(),
                false,
                Arc::new(AtomicBool::new(false)),
                0,
            );
            assert!(
                drain_until(|| store.fold.with_untracked(|f| f.finished)),
                "the failed answer-source concluded the turn"
            );
            assert!(
                live_texts(&store).is_empty(),
                "the subrun's terminal clears the open bubble: {:?}",
                live_texts(&store)
            );
        });
        root.dispose();
    }

    #[test]
    fn a_terminal_ledger_record_clears_an_open_bubble_without_delta_end() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);
            apply_stream_records(&store, &tx, "root1", "root1", &[wrapper_wait_record()]);
            apply_live_event(&store, "root1", live("c9", 1, "never ended", false));
            assert_eq!(live_texts(&store).len(), 1, "an open bubble");
            // The answer-source's conclusion record ends the turn while the
            // live call c9 never got a record or a delta_end.
            apply_stream_records(&store, &tx, "root1", "agent1", &agent_answer_records());
            assert!(store.fold.with_untracked(|f| f.finished));
            assert!(
                live_texts(&store).is_empty(),
                "the terminal record clears the open bubble: {:?}",
                live_texts(&store)
            );
        });
        root.dispose();
    }

    #[test]
    fn subrun_conclusion_renders_the_root_still_open_overlay() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);

            // Root stream: the subworkflow wait discovers the agent subrun.
            apply_stream_records(&store, &tx, "root1", "root1", &[wrapper_wait_record()]);
            match rx.try_recv() {
                Ok(Cmd::Follow { run_id, .. }) => assert_eq!(run_id, "agent1"),
                other => panic!("expected a follow for the agent subrun, got {other:?}"),
            }
            assert_eq!(store.phase.get_untracked(), Phase::Running);

            // Agent stream: the answer concludes the turn — the overlay
            // must render AFTER the answer card, the outcome mailbox must
            // be Success, and helper streams must be stopped.
            apply_stream_records(&store, &tx, "root1", "agent1", &agent_answer_records());
            assert_eq!(store.phase.get_untracked(), Phase::Idle);
            assert_eq!(
                store.last_outcome.get_untracked(),
                crate::store::RunOutcome::Success
            );
            assert!(matches!(rx.try_recv(), Ok(Cmd::StopFollows)));
            store.fold.with_untracked(|f| {
                assert!(
                    f.items.iter().any(|i| matches!(
                        i,
                        Item::Assistant {
                            final_answer: true,
                            ..
                        }
                    )),
                    "the answer card folded"
                );
                // The overlay is a FLAG for the chrome marker now — never
                // a transcript notice (operator ask 2026-10-10).
                assert!(f.root_open_at_conclusion, "the root-still-open flag is set");
                assert!(
                    !f.items.iter().any(
                        |i| matches!(i, Item::Info { text } if text == SUBRUN_CONCLUSION_NOTE)
                    ),
                    "no transcript notice: {:#?}",
                    f.items
                );
            });
            // The next turn starts clean.
            apply_start_binding(&store, &tx, "root2", "s1", false);
            assert!(!store.fold.with_untracked(|f| f.root_open_at_conclusion));
        });
        root.dispose();
    }

    #[test]
    fn root_stream_conclusion_never_claims_a_wrapper_note() {
        // A flow whose ROOT delivers the answer (coder-tree shape) really
        // ended — the overlay would be a false divergence claim there.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);
            apply_stream_records(
                &store,
                &tx,
                "root1",
                "root1",
                &[
                    json!({"run_id": "root1", "node_id": "end", "status": "completed",
                          "effect": {"type": "flow", "payload": {}},
                          "result": {"output": {"answer": "root answer"}}}),
                ],
            );
            assert_eq!(store.phase.get_untracked(), Phase::Idle);
            store.fold.with_untracked(|f| {
                assert!(f.finished);
                assert!(
                    !f.root_open_at_conclusion,
                    "no flag for a genuinely-ended root"
                );
                assert!(
                    !f.items.iter().any(
                        |i| matches!(i, Item::Info { text } if text == SUBRUN_CONCLUSION_NOTE)
                    ),
                    "no overlay for a genuinely-ended root: {:#?}",
                    f.items
                );
            });
        });
        root.dispose();
    }

    #[test]
    fn stale_stream_batches_touch_no_signals() {
        // The stale-stream guard extends past the fold: a late batch from
        // an abandoned run must not sync totals, flip the phase, or push
        // the overlay into the NEW run's transcript.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root2", "s1", false);
            store.totals.set(SessionTotals {
                input_tokens: 7,
                output_tokens: 3,
                total_tokens: 10,
                runs: 1,
            });
            let before = store.fold.with_untracked(|f| f.items.len());
            // A batch for the PREVIOUS root: guard drops it wholesale.
            apply_stream_records(&store, &tx, "root1", "agent1", &agent_answer_records());
            assert_eq!(store.fold.with_untracked(|f| f.items.len()), before);
            assert_eq!(store.phase.get_untracked(), Phase::Running);
            assert_eq!(store.totals.get_untracked().input_tokens, 7);
        });
        root.dispose();
    }

    // --- /resources lane -------------------------------------------------

    #[test]
    fn only_the_model_locked_409_teaches_the_force_path() {
        // The contract's refusal (body {error:"model_locked"} — carried in
        // e.message by err_from_ureq, quoted) offers force…
        assert!(unload_refusal_is_locked(&GwError::http(
            409,
            "\"model_locked\""
        )));
        // …any OTHER 409 must NOT be diagnosed as a lock the gateway
        // never claimed; it falls through to the generic notice.
        assert!(!unload_refusal_is_locked(&GwError::http(
            409,
            "reload already in progress"
        )));
        // And a lock-worded non-409 is not the refusal either.
        assert!(!unload_refusal_is_locked(&GwError::http(
            500,
            "model_locked table corrupt"
        )));
        assert!(!unload_refusal_is_locked(&GwError::timeout("model_locked")));
    }

    #[test]
    fn host_lane_jobs_run_off_the_calling_thread_and_return_promptly() {
        // The starvation seam (review HIGH-2): every /resources handler
        // routes through `spawn_host_thread`, so the command loop's part
        // is spawn-and-return — a hung gateway can never stall
        // Cancel/Pause/Steer behind a 60s host-state read. Pinned at the
        // seam: the body runs on ANOTHER thread, and the call returns
        // BEFORE the body completes.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let wake = abstracttui::reactive::wake_handle();
            let caller = std::thread::current().id();
            let (tx, rx) = std::sync::mpsc::channel();
            let started = std::time::Instant::now();
            spawn_host_thread("probe-lane", wake, store, move || {
                // A slow body: a synchronous implementation would make the
                // spawn call itself take ≥300ms.
                std::thread::sleep(Duration::from_millis(300));
                let _ = tx.send(std::thread::current().id());
            });
            assert!(
                started.elapsed() < Duration::from_millis(200),
                "spawn returns without waiting on the body"
            );
            let body_thread = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("body ran to completion");
            assert_ne!(body_thread, caller, "the body ran off the calling thread");
        });
        root.dispose();
    }

    #[test]
    fn host_state_load_posts_back_through_the_wake_queue() {
        // End to end off-loop: a refused connect (dropped port — fast,
        // deterministic) travels thread → wake.post → drain into the
        // honest Error state. `drain_posted()` is the same pump
        // `Driver::turn()` runs first every frame.
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            l.local_addr().unwrap().port()
        };
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let wake = abstracttui::reactive::wake_handle();
            let client = GatewayClient::new(&format!("http://127.0.0.1:{port}"), None);
            spawn_load_host_state(client, wake, store);
            let mut landed = false;
            for _ in 0..500 {
                abstracttui::reactive::drain_posted();
                if matches!(store.host_state.get_untracked(), HostState::Error(_)) {
                    landed = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(landed, "the fetch outcome landed through the wake queue");
        });
        root.dispose();
    }

    #[test]
    fn a_failed_refresh_marks_last_good_facts_stale_never_fresh() {
        // Staleness must be VISIBLE (review MEDIUM-5): last-good facts
        // survive a failed refresh but land in the Stale state — footer
        // and modal mark them — and a second failure stays Stale.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let facts = crate::store::HostFacts {
                ts: "2026-08-27T10:00:00Z".into(),
                ram_percent: Some(62.0),
                ..Default::default()
            };
            store.host_state.set(HostState::Ready(facts.clone()));
            apply_host_state_outcome(store, Err(GwError::timeout("slow host")));
            match store.host_state.get_untracked() {
                HostState::Stale(f) => assert_eq!(f, facts, "facts kept, marked stale"),
                other => panic!("expected Stale, got {other:?}"),
            }
            assert!(store
                .notices
                .get_untracked()
                .iter()
                .any(|n| n.contains("stale")));
            apply_host_state_outcome(store, Err(GwError::timeout("still slow")));
            assert!(matches!(
                store.host_state.get_untracked(),
                HostState::Stale(_)
            ));
            // A later SUCCESS returns to fresh Ready.
            apply_host_state_outcome(store, Ok(serde_json::json!({"ts": "t2"})));
            match store.host_state.get_untracked() {
                HostState::Ready(f) => assert_eq!(f.ts, "t2"),
                other => panic!("expected Ready, got {other:?}"),
            }
            // With NOTHING in hand, a failure is the honest Error state
            // and a 404 the honest Unsupported.
            store.host_state.set(HostState::Pending);
            apply_host_state_outcome(store, Err(GwError::timeout("nope")));
            assert!(matches!(
                store.host_state.get_untracked(),
                HostState::Error(_)
            ));
            apply_host_state_outcome(store, Err(GwError::http(404, "no route")));
            assert!(matches!(
                store.host_state.get_untracked(),
                HostState::Unsupported(_)
            ));
        });
        root.dispose();
    }

    /// Gateway paused process-wide (`event: host` on the root stream): the
    /// turn shows as waiting, not thinking; resuming returns it to normal.
    /// A stale run's stream changes nothing, and each connect clears it.
    #[test]
    fn a_paused_gateway_turns_the_busy_turn_into_a_wait() {
        use crate::ui::companion_view::observed_pose;
        use abstracttui::prelude::AvatarPose;
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = crate::store::Store::create(cx);
            let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
            store.session_id.set("s1".into());
            apply_start_binding(&store, &tx, "root1", "s1", false);
            assert_eq!(observed_pose(store), AvatarPose::Thinking);

            apply_gateway_paused(&store, "old-root", true);
            assert!(
                !store.gateway_paused.get_untracked(),
                "stale stream ignored"
            );

            apply_gateway_paused(&store, "root1", true);
            assert!(store.gateway_paused.get_untracked());
            assert_eq!(observed_pose(store), AvatarPose::Waiting);
            assert_eq!(AvatarPose::Waiting.label(), "Waiting");

            apply_gateway_paused(&store, "root1", false);
            assert_eq!(observed_pose(store), AvatarPose::Thinking);

            // A new turn never inherits the previous turn's pause.
            apply_gateway_paused(&store, "root1", true);
            apply_start_binding(&store, &tx, "root2", "s1", false);
            assert!(!store.gateway_paused.get_untracked());
        });
        root.dispose();
    }
}

#[cfg(test)]
#[path = "runner_sessions_tests.rs"]
mod session_refresh_tests;
