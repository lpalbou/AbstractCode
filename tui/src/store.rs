//! App-scale reactive state: a store struct of signals provided as context.
//!
//! All signals are written on the UI thread only — worker threads post
//! closures through `WakeHandle` (the engine rule).

use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

use abstracttui::prelude::*;
use abstracttui::widgets::Bitmap;

use crate::transcript::Fold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Starting,
    Running,
}

/// Gateway connection state. `Down` carries the evidence-worded message
/// (from `GwError`'s kind-aware `Display`) plus `gone: bool` — `true` only
/// on connect-level proof (refused/DNS/host-down, `GwError::is_gone()`),
/// `false` when the down-mark came from the soft-failure threshold
/// (repeated timeouts against a gateway that may just be busy). Display
/// sites use the flag to pick honest words ("unreachable" vs "not
/// responding") instead of re-deriving from message substrings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conn {
    Unknown,
    Ok,
    Down(String, bool),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Workflow {
    pub bundle_id: String,
    pub flow_id: String,
    pub name: String,
    pub description: String,
    /// The bundle version the gateway resolved (`bundle_version`), when it
    /// said one. Display only: the run-start request never pins it.
    pub version: String,
    /// This selection IS "the gateway default" (§D): the run-start sends
    /// the `@default` sentinel and the gateway resolves it. `bundle_id` /
    /// `flow_id` then hold what the gateway currently resolves it to —
    /// display + capability hints only, refreshed from every catalog load
    /// and every start response, never sent as the choice.
    pub gateway_default: bool,
}

impl Workflow {
    /// Whether this workflow exposes the human-approval gating control
    /// (the multi-agent coder's `gating_mode` pin). Heuristic on the
    /// bundle id today — the coder is the one gating-capable workflow;
    /// this is the SINGLE place to swap for a gateway-served capability
    /// marker when flow ships one (the design's `abstractcode.gated.v1`
    /// interface), so the modal trigger moves in one edit.
    pub fn supports_gating(&self) -> bool {
        self.bundle_id.contains("multiagent-coding") || self.flow_id.contains("multiagent-cod")
    }

    pub fn label(&self) -> String {
        if self.name.is_empty() {
            format!("{}:{}", self.bundle_id, self.flow_id)
        } else {
            self.name.clone()
        }
    }

    /// `label()` plus ` @version` when known — the "<name> @ver" form the
    /// gateway-default row and the run-start notice use.
    pub fn versioned_label(&self) -> String {
        if self.version.trim().is_empty() {
            self.label()
        } else {
            format!("{} @{}", self.label(), self.version.trim())
        }
    }

    /// What the header / status card show: the gateway default names
    /// itself as such, so the operator can tell "I picked X" from "the
    /// gateway currently runs X for me".
    pub fn display_label(&self) -> String {
        if self.gateway_default {
            format!("{} (gateway default)", self.versioned_label())
        } else {
            self.label()
        }
    }
}

/// Where the gateway's answer to "who is this?" (`GET /me`) stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IdentityAnswer {
    /// Not asked yet, or asked and not answered yet.
    #[default]
    Pending,
    /// The gateway answered (its `user_id` may still be empty).
    Answered,
    /// The request failed (`error` says why).
    Failed,
}

/// Who this terminal is signed in as: the ONE source the top bar's account
/// control and its menu both read ([`AccountIdentity::name`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountIdentity {
    /// The user id `/me` reported (empty until it answers).
    pub user_id: String,
    pub tenant_id: String,
    pub error: String,
    /// The account the sign-in in use names (a saved session's account,
    /// or this computer's gateway's `acts_as`), known at launch; empty
    /// for a token sign-in. Shown until `/me` answers.
    pub signed_in_as: String,
    pub answer: IdentityAnswer,
}
impl AccountIdentity {
    /// The identity at launch, before `/me` answers.
    pub fn from_sign_in(source: &crate::config::TokenSource) -> Self {
        let signed_in_as = match source {
            crate::config::TokenSource::Session { account, .. }
            | crate::config::TokenSource::Local { account, .. } => account.clone(),
            _ => String::new(),
        };
        Self {
            signed_in_as,
            ..Self::default()
        }
    }

    pub fn from_response(v: &Value) -> Self {
        let mut identity = Self::default();
        identity.apply_answer(Ok(v));
        identity
    }

    /// Take the gateway's `/me` answer, keeping the sign-in's account. A
    /// failed check never erases an account the gateway already
    /// confirmed: it keeps the name and only records the failure.
    pub fn apply_answer(&mut self, answer: Result<&Value, String>) {
        if let Err(error) = &answer {
            if self.copyable_user_id().is_some() {
                self.error = error.clone();
                return;
            }
        }
        let signed_in_as = std::mem::take(&mut self.signed_in_as);
        *self = match answer {
            Ok(v) => {
                let p = v.get("principal").unwrap_or(v);
                let field = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                Self {
                    user_id: field("user_id"),
                    tenant_id: field("tenant_id"),
                    answer: IdentityAnswer::Answered,
                    ..Self::default()
                }
            }
            Err(error) => Self {
                error,
                answer: IdentityAnswer::Failed,
                ..Self::default()
            },
        };
        self.signed_in_as = signed_in_as;
    }

    /// The name the bar and the menu show: `/me`'s answer once it came,
    /// the sign-in's account until then, `None` when neither names one
    /// (`Failed` = never confirmed in this session).
    pub fn name(&self) -> Option<&str> {
        let name = match self.answer {
            IdentityAnswer::Pending => &self.signed_in_as,
            IdentityAnswer::Answered => &self.user_id,
            IdentityAnswer::Failed => return None,
        };
        (!name.is_empty()).then_some(name.as_str())
    }

    /// The account menu's first line.
    pub fn menu_line(&self) -> String {
        match (self.name(), self.answer) {
            (Some(name), _) => format!("Signed in as {name}"),
            (None, IdentityAnswer::Pending) => "Checking who you are signed in as…".into(),
            (None, _) => "Identity unavailable".into(),
        }
    }

    /// The user id "Copy user id" copies: only what `/me` reported.
    pub fn copyable_user_id(&self) -> Option<&str> {
        (self.answer == IdentityAnswer::Answered && !self.user_id.is_empty())
            .then_some(self.user_id.as_str())
    }
}

/// What the capability probe learned about one (provider, model) pair.
/// `supported: None` = probe failed or capability genuinely unknown —
/// the picker OFFERS with a caveat (three-state coupling, contract v1);
/// it never fabricates a lock from absence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasoningProbe {
    pub provider: String,
    pub model: String,
    pub supported: Option<bool>,
    pub levels: Vec<String>,
    /// Match provenance when served ("exact"/"alias"/"default"/"" —
    /// core's capability_source ask; empty until the registry serves it).
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProviderInfo {
    pub name: String,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    /// Gateway grouping ("files", "web", "system", MCP server name, …).
    pub toolset: String,
    /// Server-served capability tier ("tier2_world", …) — informational
    /// (`None` until the gateway bounce that adds the field). ALL
    /// core-registry tools are tier2_world by the ruled boundary; the
    /// finer approval dial below is the real discriminator.
    pub tier: Option<String>,
    /// Server-served per-tool approval default ("auto" | "ask"). `None` =
    /// not served (the client name table classifies instead).
    pub approval: Option<String>,
    /// Served `risk_rank` (core's band: observe=1 act=2 outreach=3
    /// destroy=4). Floors the tier mapping — see
    /// `tool_policy::server_tier` (the c5028 transitional-belt rule).
    pub risk_rank: Option<u8>,
    /// Served `enabled: false` (tool-tiers item H, the full-catalog
    /// surfacing fix — this seat's c4555 consumer commitment): the row
    /// EXISTS on the gateway but a gate disables it. VISIBLE, never
    /// grantable: the /tools modal renders it with its gate and refuses
    /// toggles/pins; run allowlists and the auto-approve expansion
    /// exclude it (disabled rows always ask — the F3 clamp, client
    /// side). `false` (the derive default) = enabled: the gateway only
    /// stamps the field on disabled rows.
    pub served_disabled: bool,
    /// The named gate that would enable a served-disabled row (env var /
    /// config knob — served as `enable_gate`).
    pub enable_gate: String,
    /// The gateway's one-line reason for the disablement.
    pub why_disabled: String,
    /// A process-spawning tool's command-sandbox state (R12.1 / R14.4):
    /// the row's `sandboxed` + `sandbox` text and the answer's
    /// `command_sandbox.sentence`, verbatim. `None` on every tool the
    /// gateway does not mark.
    pub sandbox: Option<crate::sandbox_line::ToolSandboxState>,
}

/// What a session's runs say it is doing RIGHT NOW, folded from the
/// gateway's own run summaries — never from anything this client
/// remembers. Ordered by how much it wants a human: a session with one
/// paused run and nine finished ones is Paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// A run is blocked on a human — an approval or an ask. (A PAUSED
    /// run reaches the client as `waiting` too: `GET /runs` hardcodes
    /// `"paused": False` on its index-row fast path
    /// — `routes/gateway.py:8007`, the only `paused` in the whole
    /// listing response — so a separate Paused state could never be
    /// derived here. It was removed rather than left as a variant
    /// nothing can produce; reading real pause state needs the gateway
    /// to report it on the listing.)
    Waiting,
    Running,
    Failed,
    /// Every run reached a terminal state.
    Done,
    /// The gateway reported a status this client has no word for (an
    /// empty string from a malformed index row, or a status added
    /// server-side since this build). NOT a verdict: it never beats a
    /// known state in the fold, and it renders as absent.
    Unknown,
}

impl SessionState {
    pub fn label(self) -> &'static str {
        match self {
            SessionState::Waiting => "waiting on you",
            SessionState::Running => "running",
            SessionState::Failed => "failed",
            SessionState::Done => "done",
            SessionState::Unknown => "—",
        }
    }

    /// How much this state wants a human — lower folds over higher, so
    /// one waiting run makes the whole session "waiting on you".
    /// `Unknown` ranks LAST: an unreported status contributes nothing
    /// rather than dragging a live session down to a guess.
    pub fn rank(self) -> u8 {
        match self {
            SessionState::Waiting => 0,
            SessionState::Running => 1,
            SessionState::Failed => 2,
            SessionState::Done => 3,
            SessionState::Unknown => 4,
        }
    }

    /// True where the session still wants something from you (waiting
    /// or running). The board no longer sorts by it — newest first, see
    /// `runner::session_board_order`.
    pub fn is_live(self) -> bool {
        matches!(self, SessionState::Waiting | SessionState::Running)
    }
}

/// One session as the GATEWAY reports it (`/sessions` discovery). The
/// human label is NOT here: it is the session's first prompt, which
/// only the local prefs remember, and merging the two is the picker's
/// job — so a row this client has never seen still renders honestly
/// with its id and its live state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub id: String,
    pub state: SessionState,
    /// `updated_at` of the session's NEWEST root run (RFC3339, as the
    /// gateway wrote it) — the sort key and the "when" column. The
    /// gateway pages by this field, so the board's order matches the
    /// page's membership.
    pub last_at: String,
    /// Root runs the gateway listed for this session. A root run IS a
    /// turn, so this is the session's turn count — EXACT when the
    /// listing was complete (`SessionIndex::Loaded.truncated == false`)
    /// and a floor when it was not. The picker says which.
    pub turns: usize,
    /// The session's FIRST root run — the turn whose prompt names the
    /// session. (Its newest run is not needed once the board sorts and
    /// stamps by `last_at`.)
    pub first_run: String,
    /// The session's opening prompt, FROM THE GATEWAY (`input_data`).
    /// `None` = not fetched (the listing itself carries no prompt: the
    /// `/runs` summary has no such field, and neither does the session
    /// turn list, so it costs one request per session and is bounded).
    pub prompt: Option<String>,
    /// Tool calls across the session's turns (`include_metrics=true`:
    /// each root run's `tool_calls`, sub-runs included). `None` when any
    /// listed turn carried no number — a partial sum is never shown.
    pub tools: Option<u64>,
}

/// The gateway's session listing, as a THREE-state fact — the absence
/// of an answer is never rendered as an empty gateway (ADR 0001: a
/// blank list would say "you have no sessions there" about a fetch that
/// has not happened or has failed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionIndex {
    /// Never asked (the picker asks at open).
    Unfetched,
    /// A request is in flight — the board shows its waiting surface.
    Loading,
    /// The gateway answered. `truncated` = the listing hit its limit,
    /// so older sessions exist beyond these rows and the picker says so.
    Loaded {
        rows: Vec<SessionRow>,
        truncated: bool,
        /// How many of `rows` the prompt pass covers. Beyond this the
        /// board has no prompt to show and SAYS so, instead of leaving
        /// one glyph to mean "still arriving", "outside the bound" and
        /// "genuinely none" at once (review D3).
        labeled: usize,
        /// `archived_sessions`: how many sessions the gateway holds as
        /// archived (left out of `rows`) — the board's `Archived · N`.
        archived: usize,
    },
    /// The gateway refused or could not be reached; the message is the
    /// evidence-worded one from `GwError`. Local rows still render —
    /// with the live column marked unavailable, never faked.
    Failed(String),
}

/// The two durable verbs the quit modal can send (leave sends nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuitVerb {
    Pause,
    Cancel,
}

/// Quit-with-live-run state machine (design: untracked/reviews/
/// quit-modal-design.md). `None` = no quit in flight; `Choosing` = the
/// modal is up; `Delivering` = a verb was sent and the app quits only
/// on the gateway's ACCEPTANCE (the durable command store's 2xx —
/// never "the run finished pausing"); `Failed` = honest failure state
/// offering quit-anyway/stay.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum QuitState {
    #[default]
    None,
    Choosing,
    Delivering {
        verb: QuitVerb,
        run_id: String,
        gen: u64,
    },
    /// The gateway ACCEPTED the verb; the app is exiting — exists so
    /// the post-teardown echo can say "paused durably"/"cancel
    /// accepted" instead of misreading a resolved delivery as
    /// unconfirmed.
    Acked {
        verb: QuitVerb,
        run_id: String,
    },
    Failed {
        verb: QuitVerb,
        run_id: String,
        /// True when the failure is DEFINITIVE (the gateway answered
        /// with an error / the worker is dead) — the command will NOT
        /// land. False = timeout: the request may still be in flight
        /// in this app and can land if the user stays. The Failed copy
        /// splits on it (audit P2: "may still land" was false for the
        /// definitive arm).
        definitive: bool,
        error: String,
    },
}

/// Structured pause/cancel outcome (the quit sequencer's ack channel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerbAck {
    pub verb: QuitVerb,
    pub run_id: String,
    pub ok: bool,
    /// On failure: TRUE when the command definitively did NOT land
    /// (every attempt was refused/answered — server spoke or connect
    /// never made); FALSE when any attempt was AMBIGUOUS (timeout /
    /// transport after the request may have left — the command may
    /// have landed with only the response lost). Derived from error
    /// CLASSES by the send authority, never from message text (D2:
    /// a blanket `definitive: true` overclaimed for transport-
    /// exhausted retries).
    pub definitive: bool,
    pub error: String,
}

/// One file staged for the NEXT plain-prompt send (attachments design
/// §4.1). Validated at ATTACH (exists, regular, ≤ cap when known);
/// uploaded at SEND on the worker thread — send-time upload is the only
/// shape that survives `/new` session rotation and makes removing a chip
/// a true no-op (session uploads are permanent server-side).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PendingAttachment {
    /// Absolute, canonicalized at attach.
    pub path: String,
    /// File name for chips + notices.
    pub name: String,
    /// Attach-time stat (display + pre-check; the upload re-reads).
    pub size: u64,
    /// Send-time upload result cached for retry-after-start-failure:
    /// (session_id at upload, the WHOLE ref object). A cached ref is
    /// reused only while the session matches — never re-uploaded, never
    /// carried across sessions.
    pub uploaded: Option<(String, serde_json::Value)>,
}

/// The ONE `ToolInfo → ToolClass` projection (policy-relevant fields
/// only; `why_disabled` is render-side and deliberately not carried).
/// It was hand-copied in `Store::tool_classes` and exec's discovery
/// mapping — when `risk_rank` landed, both sites had to be found and
/// touched (the agreement-by-coincidence class this codebase names).
impl From<&ToolInfo> for crate::tool_policy::ToolClass {
    fn from(t: &ToolInfo) -> Self {
        crate::tool_policy::ToolClass {
            name: t.name.clone(),
            approval: t.approval.clone(),
            tier: t.tier.clone(),
            served_disabled: t.served_disabled,
            enable_gate: t.enable_gate.clone(),
            risk_rank: t.risk_rank,
        }
    }
}

/// One gateway fetch's state, as the modal renders it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Fetch<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    /// The HTTP error, verbatim (a missing route is a 404 the user sees).
    Failed(String),
}

/// `/files` — the run workspace browser's state (§W).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilesView {
    /// The run whose workspace is shown.
    pub run_id: String,
    pub info: Fetch<crate::workspace_files::WorkspaceInfo>,
    /// The folder shown, relative to the root ("" = the root).
    pub dir: String,
    pub listing: Fetch<crate::workspace_files::WorkspaceListing>,
}

/// The `/skills` envelope beside the list (§X): where the shelf lives, how
/// it was chosen, and the gateway's own explanation when the list is empty.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillShelf {
    /// Shelf path on the GATEWAY host ("" = the gateway did not say).
    pub shelf: String,
    /// `saved` | `env` | `seeded` ("" = not reported).
    pub shelf_source: String,
    pub bundled_version: String,
    /// The gateway's warnings, verbatim.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub trust: String,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpServer {
    pub name: String,
    pub url: String,
    pub description: String,
    pub auth_required: bool,
}

/// Prompt-cache posture for the effective provider/model route.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CacheInfo {
    pub provider: String,
    pub model: String,
    pub supported: bool,
    /// "keyed" | "local" | … (the gateway's capability answer).
    pub mode: String,
}

/// One GPU utilization sample from the gateway host (`/host/metrics/gpu`).
#[derive(Debug, Clone, PartialEq)]
pub struct GpuSample {
    /// Top-level `utilization_gpu_pct` (0–100).
    pub util_pct: f64,
    /// First GPU's name ("Apple M5 Max"); empty when the host names none.
    pub name: String,
}

/// `/gpu` meter state (OBS-6). The DATA half lives here — the poller
/// thread (`gateway::gpu`) posts transitions; the status-bar render
/// matches on this enum. Honesty contract: `Unsupported` means the host
/// SAID so (`supported:false`, or the endpoint is absent) and polling
/// has STOPPED — the meter must never fabricate a number; `Error` keeps
/// the last failure visible while polling continues (transient).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum GpuMeter {
    /// Toggled off (`/gpu`) — zero polling, renders nothing.
    #[default]
    Off,
    /// Enabled; the first sample is in flight.
    Pending,
    Ready(GpuSample),
    /// The gateway host cannot serve GPU metrics (reason). Poller stopped.
    Unsupported(String),
    /// The last poll failed (message); the poller keeps trying.
    Error(String),
}

/// Which host/resource CONTRACTS this gateway declares
/// (`/discovery/capabilities` → `contracts.common`). The `/resources`
/// surface is gated on `host_state`: absent contract = the modal says
/// "not supported by this gateway", never a fabricated view. `None` in
/// the store means the capabilities fetch has not answered yet (still
/// probing); `Some(default())` means the gateway ANSWERED and declares
/// none of these.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostContracts {
    pub model_residency: bool,
    pub host_state: bool,
    pub session_caches: bool,
    /// task → display label from `model_residency.modality_ui.colors`
    /// (`{task: {color, label}}`). The hex color is deliberately DROPPED:
    /// this client styles with theme inks only — modality is
    /// distinguished by LABEL text.
    pub modality_labels: Vec<(String, String)>,
    /// `(package, version)` for every AbstractFramework package the
    /// capabilities envelope reports installed on the gateway host
    /// (`capabilities.<abstract*>.version`), sorted — the About screen's
    /// gateway rows. Empty on gateways that report none.
    pub package_versions: Vec<(String, String)>,
    /// `capabilities.streaming.deltas === true`: the gateway streams live
    /// replies on the run SSE (contract S) and honours `_runtime.stream`.
    /// False = not advertised (older gateway) — nothing streams and the
    /// client sends no stream setting.
    pub deltas: bool,
    /// `capabilities.streaming.default` — the gateway's own
    /// `agents.streaming_default`, which a run without `_runtime.stream`
    /// gets. `None` when the gateway does not say.
    pub streaming_default: Option<bool>,
}

impl HostContracts {
    /// The served label for a task, or the task id itself.
    pub fn label_for<'a>(&'a self, task: &'a str) -> &'a str {
        self.modality_labels
            .iter()
            .find(|(t, _)| t == task)
            .map(|(_, l)| l.as_str())
            .unwrap_or(task)
    }
}

/// One resident-model row (`/host/state` → `models[]`, row_v1). Every
/// numeric field is `Option` — the wire fields are nullable and absence
/// renders as absence, never as a fabricated zero. `resident` is
/// TRI-STATE by contract: `None` = the gateway does not know — rendered
/// distinct from "no".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResidencyRow {
    pub runtime_id: String,
    pub task: String,
    pub provider: String,
    pub model: String,
    pub source: String,
    pub resident: Option<bool>,
    pub state: String,
    pub locked: bool,
    /// TRI-STATE like `resident`: `None` = the gateway did not say.
    /// It must NOT read as "not lockable" — `POST /models/lock` now
    /// ADOPTS externally-loaded (sweep) models, and those rows are
    /// exactly the ones that arrive with a null here.
    pub lockable: Option<bool>,
    pub modalities: Vec<String>,
    pub size_bytes: Option<u64>,
    pub size_vram_bytes: Option<u64>,
    /// The gateway's ESTIMATE of the weight footprint (derived from the
    /// artifact, not measured on the host) — the last resort of
    /// [`ResidencyRow::display_size`], and why that helper hands back an
    /// "estimated" flag instead of a bare number.
    pub est_weights_bytes: Option<u64>,
    /// KV/prompt cache the runtime holds FOR THIS MODEL — a SECOND
    /// figure beside the weights, never folded into the size.
    pub cache_bytes: Option<u64>,
    pub context_length: Option<u64>,
    pub calibrated_context_length: Option<u64>,
    pub context_calibrated: bool,
    pub is_default: bool,
    pub loaded_at: String,
    pub last_used_at: String,
}

impl ResidencyRow {
    /// THE DISPLAY-SIZE COALESCE, shared by every surface that prints a
    /// per-model footprint: first KNOWN of `size_bytes` →
    /// `size_vram_bytes` → `est_weights_bytes`. The flag is `true` only
    /// for the third — an estimate, not a measurement — so no renderer
    /// can present it as reported (the `~` marker).
    pub fn display_size(&self) -> Option<(u64, bool)> {
        self.display_size_source().map(|(b, est, _)| (b, est))
    }

    /// [`ResidencyRow::display_size`] plus WHICH FIELD supplied the
    /// number, spelled as the breakdown's source phrase. Defined here —
    /// and `display_size` defined in terms of it — so the coalesce order
    /// and the sentence naming it can never drift apart.
    pub fn display_size_source(&self) -> Option<(u64, bool, &'static str)> {
        self.size_bytes
            .map(|b| (b, false, "reported by the model server (size_bytes)"))
            .or(self
                .size_vram_bytes
                .map(|b| (b, false, "reported by the model server (size_vram_bytes)")))
            .or(self
                .est_weights_bytes
                .map(|b| (b, true, "estimated on-disk weight size (est_weights_bytes)")))
    }

    /// Does this row CLAIM residency? `resident` is tri-state: only an
    /// explicit `true` is a yes (a null is unknown, never a yes).
    pub fn is_resident(&self) -> bool {
        self.resident == Some(true)
    }
}

/// What the `k` key offers on a row — the ONE authority behind the key
/// handler, the row's own hint and the tests.
///
/// The rule: EVERY resident line offers the lock verb, sweep rows
/// included, because `POST /models/lock` now ADOPTS a model LM Studio or
/// ollama loaded. `locked` outranks residency, so a locked-but-evicted
/// row keeps its Unlock. A row that is not resident carries no lock verb
/// at all — and the refusal names why rather than being a dead key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockAction {
    Unlock,
    /// Lock; `adopt` when the row looks externally loaded.
    Lock {
        adopt: bool,
    },
    Refused(&'static str),
}

pub fn lock_action(r: &ResidencyRow) -> LockAction {
    if r.locked {
        return LockAction::Unlock;
    }
    if !r.is_resident() {
        return LockAction::Refused(match r.resident {
            Some(false) => "not resident — only a loaded model can be locked",
            _ => "residency unknown — r refreshes before locking",
        });
    }
    if r.lockable == Some(false) {
        return LockAction::Refused("this gateway reports the model as not lockable");
    }
    // `lockable: null` is UNKNOWN, never a "no": the gateway is the
    // authority, and it adopts externally-loaded models.
    LockAction::Lock {
        // `provider_server` is the ONE string the gateway stamps on a
        // host-sweep row (core `server/app.py`, runtime
        // `_merge_host_sweep_into_text_records`), and the ONE selector
        // every surface keys the adopt wording off (spec PART D1).
        // `sweep`/`external` were tolerated aliases the wire never emits;
        // accepting them only made a fixture disagree with the wire.
        adopt: r.source == "provider_server",
    }
}

/// May the unload verb target this row? A row the host says is NOT
/// resident has nothing to unload; an UNKNOWN residency still may — the
/// tri-state's third answer is not a "no", and the gateway is the
/// authority on what it holds.
pub fn unload_refusal(r: &ResidencyRow) -> Option<&'static str> {
    match r.resident {
        Some(false) => Some("not resident — there is nothing to unload"),
        _ => None,
    }
}

/// One session prompt-cache row (`/host/state` → `session_caches[]`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionCacheRow {
    pub key: String,
    pub provider: String,
    pub model: String,
    pub session_id: String,
    pub bytes: Option<u64>,
    pub token_count: Option<u64>,
}

/// Parsed `/host/state` facts. Same honesty contract as [`GpuMeter`]:
/// unknown → `None`/empty, never a fabricated number.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HostFacts {
    /// The gateway's own `ts` for this snapshot (served verbatim; "" =
    /// not reported). Carried so staleness is VISIBLE: after a failed
    /// refresh the view says "as of <ts>" instead of rendering last-good
    /// numbers indistinguishable from fresh ones.
    pub ts: String,
    /// `memory.host.host_name` when served; "" = not reported.
    pub host_name: String,
    pub ram_total: Option<u64>,
    pub ram_used: Option<u64>,
    pub ram_available: Option<u64>,
    pub ram_percent: Option<f64>,
    /// This gateway process's RSS.
    pub process_rss: Option<u64>,
    /// `memory.device.backend` ("mlx", "cuda", …); "" = not reported.
    pub device_backend: String,
    /// PROCESS-LOCAL allocation. On Metal this counts only what THIS
    /// gateway process allocated: the live host serves `0` here while a
    /// 93 GB GGUF is resident under LM Studio. Never the meter's first
    /// choice — see [`HostFacts::device_meter`].
    pub device_allocated: Option<u64>,
    pub device_total: Option<u64>,
    pub device_free: Option<u64>,
    /// ACCELERATOR-HEAP bytes in use across ALL PROCESSES (ioreg "In use
    /// system memory"), and the OS's wired limit for it. It is a genuine
    /// accelerator counter — and it is BLIND to memory-mapped GGUF
    /// weights, so it is never the machine's memory use and never a
    /// denominator for "how full is this host".
    pub device_host_in_use: Option<u64>,
    pub device_wired_limit: Option<u64>,
    /// `gpu.supported` — false/absent = no GPU number is rendered.
    pub gpu_supported: bool,
    pub gpu_util_pct: Option<f64>,
    pub models: Vec<ResidencyRow>,
    pub caches: Vec<SessionCacheRow>,
    /// Numeric totals as served (key, value) — `*_bytes` keys humanize
    /// at render; non-numeric totals are omitted (unknown = omission).
    pub totals: Vec<(String, u64)>,
    /// Degraded lanes, each folded with its reason when `reasons{}`
    /// names one ("gpu: ioreg unavailable").
    pub degraded: Vec<String>,
}

/// WHOSE accelerator-heap bytes a meter is showing. The scope MUST ride
/// with the number: a process-local figure presented as everyone's is
/// the exact lie that made this meter read "0 B allocated" beside a full
/// machine. The scope words are `all processes` / `this process only` —
/// never the word "host" in any spelling, and nothing else that reads as
/// whole-system usage, because this counter is the ACCELERATOR HEAP and
/// is blind to memory-mapped GGUF weights (spec PART A3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceScope {
    /// `host_in_use_bytes / wired_limit_bytes` — every process.
    AllProcesses,
    /// `allocated_bytes / total_bytes` — this gateway process only.
    Process,
}

impl DeviceScope {
    pub fn label(self) -> &'static str {
        match self {
            DeviceScope::AllProcesses => "all processes",
            DeviceScope::Process => "this process only",
        }
    }
}

impl HostFacts {
    /// THE ACCELERATOR FIGURE (spec PART A2): the all-processes reading
    /// wins wherever it exists; the process-local one is the LABELLED
    /// fallback; absence of both is `None` — a figure is never drawn
    /// from nothing. The ceiling is OPTIONAL: a `used` with no ceiling
    /// is still a fact, it just cannot draw a bar.
    pub fn accelerator_figure(&self) -> Option<(u64, Option<u64>, DeviceScope)> {
        let ceiling = |c: Option<u64>| c.filter(|t| *t > 0);
        if let Some(used) = self.device_host_in_use {
            // An all-processes figure with no wired limit still beats the
            // process-local one: the device total is its denominator.
            return Some((
                used,
                ceiling(self.device_wired_limit).or_else(|| ceiling(self.device_total)),
                DeviceScope::AllProcesses,
            ));
        }
        self.device_allocated
            .map(|used| (used, ceiling(self.device_total), DeviceScope::Process))
    }

    /// THE DEVICE-METER RULE: [`HostFacts::accelerator_figure`] narrowed
    /// to the pairs that can actually draw a BAR (a known ceiling).
    pub fn device_meter(&self) -> Option<(u64, u64, DeviceScope)> {
        self.accelerator_figure()
            .and_then(|(used, ceiling, scope)| ceiling.map(|t| (used, t, scope)))
    }
}

/// `/resources` host-state lane (the [`GpuMeter`] shape): written on the
/// UI thread only; the worker posts transitions through the wake handle.
/// `Unsupported` means the gateway SAID so (404 / contract absent) —
/// the view never fabricates a state.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum HostState {
    /// Never fetched (the modal open triggers the first fetch).
    #[default]
    Idle,
    /// A fetch is in flight.
    Pending,
    Ready(HostFacts),
    /// A refresh FAILED but an earlier fetch is still held: the facts
    /// were true when taken and stay visible, MARKED stale (footer `*`,
    /// modal banner) — last-good must never render indistinguishable
    /// from fresh.
    Stale(HostFacts),
    /// The endpoint is not on this gateway (reason).
    Unsupported(String),
    /// The fetch failed (message); a later refresh may succeed.
    Error(String),
}

/// Upper bound on retained image entries (F3): with decode-time
/// downscaling (`runner::downscale_for_transcript`) each entry is
/// ≤ ~0.7 MB, so the worst case stays ~22 MB instead of unbounded
/// full-resolution bitmaps across a whole session.
pub const IMAGE_ENTRY_CAP: usize = 32;

#[derive(Clone)]
pub struct ImageEntry {
    pub artifact_id: String,
    pub bitmap: Option<Arc<Bitmap>>,
    pub error: String,
}

/// One queued prompt (`/queue <text>`): FIFO. Held IN MEMORY for the app's
/// lifetime only — never written to disk (operator ruling 2026-10-10: a
/// client stores no session information locally). A session switch stashes
/// the leaving conversation's queue in memory (`Store::queue_stash`) and a
/// switch back restores it PAUSED; quitting discards it, and the quit line
/// lists what was not sent.
///
/// Thin-client conformance (class ii, 2026-07-23): queued prompts are
/// CLIENT-HELD future work — un-submitted composer text, plural. The
/// gateway has NO completion-chained queue primitive today
/// (`POST /runs/schedule` is time-based only), so nothing server-side
/// could hold them; other apps see the work only once each item starts
/// as a normal traceable gateway run. The `/queue` help line names this
/// locality; the server-side primitive ask is on the record in
/// docs/roadmap/conformance-ledger-asks.md.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedPrompt {
    /// Stable identity for modal edits (remove/reorder survive drains).
    pub id: u64,
    pub text: String,
}

/// Text buffered while the run has NO cycling target yet (Starting, or
/// Running before the first reason-cycle record). Delivery keys on the
/// fold's `cycling_target()` landing PLUS a run-identity predicate — a
/// root-targeted steer is silently never folded on wrapper bundles (the
/// agent loop drains guidance in a SUBRUN), and a stale previous-run
/// cycle must never satisfy delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSteer {
    /// `fold.root_run_id()` at buffer time.
    pub armed_at_root: String,
    /// Armed during Starting: deliver only once a NEW root began
    /// (`root != armed_at_root`). Armed while Running: deliver only
    /// while the SAME root lives (`root == armed_at_root`).
    pub armed_while_starting: bool,
    pub text: String,
}

/// The active `/goal` run for this session (client half of the goal-agent
/// contract; the bundle is flow-seat-owned and may not be published yet).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GoalState {
    pub text: String,
    /// Empty while the start is in flight; bound by `wire_goal` when the
    /// run reaches Running (starts are phase-serialized, so the next
    /// Running run IS the goal run).
    pub run_id: String,
}

/// How the last run ended — written by the runner at terminal points,
/// CONSUMED (reset to None) by the queue-drain effect. Take-semantics
/// makes the drain edge-triggered: a resume must not re-pause against a
/// stale Failed, and a replayed Success must not double-drain.
///
/// Semantics note (thin-client conformance): `Success` means "the TURN
/// concluded with a usable conclusion" — on wrapper bundles the ROOT run
/// may still be open on the gateway at that moment (it finalizes
/// server-side; the transcript overlay says so). This mailbox is client
/// scheduling state, never a claim about the root's server status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunOutcome {
    #[default]
    None,
    Success,
    /// The turn ENDED without finishing — the loop stopped it (iteration
    /// budget, stuck loop, …). Not a failure and not a success: the work is
    /// incomplete, so the queue must not stack the next prompt on top of it.
    /// `/help` promises the queue "auto-runs after the current run succeeds";
    /// folding this into `Success` broke that promise on the one outcome
    /// where continuing is most likely to compound the problem.
    StoppedShort,
    Failed,
    Cancelled,
}

impl RunOutcome {
    /// The ONE mapping from a concluded turn's facts to the outcome the
    /// queue reads. A pure function on purpose: the two conclusion sites in
    /// `runner.rs` live inside async closures that no test reaches, and the
    /// decision they were making — "unfinished counts as success" — was
    /// invisible until an auditor read it.
    pub fn for_conclusion(failed: bool, cancelled: bool, stopped_short: bool) -> Self {
        if failed {
            RunOutcome::Failed
        } else if cancelled {
            RunOutcome::Cancelled
        } else if stopped_short {
            RunOutcome::StoppedShort
        } else {
            RunOutcome::Success
        }
    }

    /// The turn did not complete its work: the queue must hold rather than
    /// stack the next prompt on top of it.
    pub fn holds_the_queue(self) -> bool {
        matches!(
            self,
            RunOutcome::Failed | RunOutcome::Cancelled | RunOutcome::StoppedShort
        )
    }
}

/// Session-scope token totals (across runs; per-run stats live in the fold).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionTotals {
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Cumulative total tokens: the only honest number for providers that
    /// report no input/output split (the coder-run shape, bug (e)).
    pub total_tokens: u64,
    pub runs: u64,
}

#[derive(Clone, Copy)]
pub struct Store {
    pub account: Signal<AccountIdentity>,
    pub docs_chat: Signal<crate::docs_chat::DocsChat>,
    pub advice_chat: Signal<crate::docs_chat::DocsChat>,
    pub advice_draft: Signal<String>,
    pub companion_tick: Signal<u64>,
    /// UI-only live error indication; never a run verdict or persisted setting.
    pub companion_error_active: Signal<bool>,
    pub companion_advice: Signal<Option<(String, String)>>,
    pub docs_open: Signal<bool>,
    pub docs_draft: Signal<String>,
    pub help_scope: Signal<crate::docs_chat::ChatScope>,
    pub run_chat: Signal<crate::docs_chat::DocsChat>,
    pub run_question_draft: Signal<String>,
    pub fold: Signal<Fold>,
    pub phase: Signal<Phase>,
    pub conn: Signal<Conn>,
    pub session_id: Signal<String>,
    pub run_id: Signal<String>,
    pub workflow: Signal<Workflow>,
    pub workflows: Signal<Vec<Workflow>>,
    /// What the gateway reports as its default agent workflow for
    /// `abstractcode.agent.v1` (`/bundles` → `default_agent_workflows`,
    /// §D), already marked `gateway_default`. `None` = not loaded yet OR the
    /// gateway reports none — `gateway_default_loaded` tells them apart.
    pub gateway_default_workflow: Signal<Option<Workflow>>,
    /// Why the gateway serves no default (its `reason`, verbatim, or the
    /// fact that it reports none). Meaningful only while the default is
    /// `None` after a load.
    pub gateway_default_reason: Signal<String>,
    /// `true` once a catalog load answered (with or without a default).
    pub gateway_default_loaded: Signal<bool>,
    pub provider: Signal<String>,
    pub model: Signal<String>,
    /// Gating mode for the current session ("" = the workflow default,
    /// gated; "auto" = unattended, skip the workflow's human pauses). Set
    /// by the workflow-select modal or /gating; sent as input_data.gating_mode.
    pub gating_mode: Signal<String>,
    /// Verifier-before-conclude for this session (`_runtime.review_mode`):
    /// before a tool-call-free response is accepted as final, a strict
    /// verifier re-reads the transcript and can force more tool calls.
    /// Seeded from `--review`/`--no-review` (default ON — abstractcode's
    /// long-standing default) and toggled by `/review`.
    pub review_mode: Signal<bool>,
    /// Verifier round budget (`_runtime.review_max_rounds`); `/review rounds N`.
    pub review_rounds: Signal<u32>,
    /// Iteration budget REQUESTED for new runs (`_limits.max_iterations`);
    /// `0` = ask for nothing and take the server's own, which is what every
    /// other client gets.
    ///
    /// A signal, not a `UiCtx` copy, for the reason stated on
    /// `workspace_mode`: the launch flag seeds it and `/iterations` edits it,
    /// so there is exactly ONE authority and nothing to drift.
    ///
    /// Why it exists at all: when a turn dies on the budget the server's
    /// remedy reads "Raise the iteration budget, or send the remaining work
    /// as a follow-up turn." Until 2026-08-22 the first half of that named
    /// an action this client could not perform — `--max-iterations` is a
    /// LAUNCH flag, `--param max_iterations=` is refused as client-owned
    /// (`cli.rs`), and no command, pref or modal touched it. The operator had
    /// to quit and relaunch to follow the advice they were just given.
    pub max_iterations: Signal<u32>,
    /// Reasoning effort override ("" = gateway default). The third leg
    /// of the route triple; provider/model changes reset it (coupling
    /// rule — an effort may only apply under the model it was chosen
    /// for).
    pub reasoning: Signal<String>,
    pub speculation: Signal<Option<serde_json::Value>>,
    /// The "Stream replies" setting (`/stream`, `--stream`, prefs
    /// `stream_replies`) — see `crate::streaming`.
    pub stream_replies: Signal<crate::streaming::StreamReplies>,
    /// Live (streamed) replies of the current run tree — a SEPARATE
    /// signal from `fold` on purpose: deltas arrive many times a second
    /// and must not wake every fold reader (the transcript sync, chrome,
    /// strip); only the live lane re-renders per delta.
    pub live: Signal<crate::live::LiveReplies>,
    /// The session that already got the "streaming is not supported by
    /// this gateway" transcript notice (once per session, REVIEW/15).
    pub stream_notice_session: Signal<String>,
    pub execution_probe: Signal<Option<(String, String, serde_json::Value)>>,
    /// `/model` finished its reasoning step and waits for the capability
    /// answer for this (provider, model) to decide whether the MTP step
    /// opens (`ui::modals::offer_mtp_step`).
    pub mtp_step_pending: Signal<Option<(String, String)>>,
    /// Per-model reasoning capability probe result for the picker's
    /// third stage: (provider, model, probe). None while in flight.
    pub reasoning_probe: Signal<Option<ReasoningProbe>>,
    pub providers: Signal<Vec<ProviderInfo>>,
    pub tools: Signal<Vec<ToolInfo>>,
    pub tools_error: Signal<String>,
    /// Tools the user switched OFF (persisted per session; `/tools`).
    pub disabled_tools: Signal<Vec<String>>,
    /// EPHEMERAL: this session has no persisted tool-prefs slot yet, so
    /// camera tools (privacy-sensitive) should be seeded OFF once the tool
    /// inventory loads (operator ask: camera off by default). Cleared the
    /// moment the seed runs OR when a session with a saved slot loads —
    /// never re-seeds a session the user has already shaped.
    pub camera_seed_pending: Signal<bool>,
    /// Gateway skill shelf (`/skills`).
    pub skills_catalog: Signal<Vec<SkillInfo>>,
    pub skills_error: Signal<String>,
    /// The `/skills` envelope (shelf, source, warnings); `None` until a
    /// load answered — so "loading…" and "empty" are never confused.
    pub skills_shelf: Signal<Option<SkillShelf>>,
    /// `/files` browser state (§W).
    pub files: Signal<FilesView>,
    /// `/automations` + `/schedule`: the list, the open automation, the
    /// in-flight action (`crate::automations::View`).
    pub automations: Signal<crate::automations::View>,
    /// The settings rail and the conversations board (R7.3): policy,
    /// voice routes, run activity, archived sessions, save state.
    pub rail: Signal<crate::rail::RailData>,
    /// The workspace choosers (R14.4): this conversation, my default, an
    /// automation's dry run, the status under the control last changed.
    pub workspaces: Signal<crate::workspaces::WsData>,
    /// The account's default workflow for new conversations (R17.1:
    /// `GET/PUT /accounts/me/preferences`), the row's busy/note state.
    pub account_workflow: Signal<crate::account_prefs::View>,
    /// Which automations run in Ask mode (`definition.tool_approval`),
    /// read once per revision for the ambient attention poll (R17.1).
    pub automation_ask: Signal<crate::attention::AskModes>,
    /// The person's event stream folded (backlog 1047): what waits for you.
    pub event_attention: Signal<crate::attention::EventAttention>,
    /// Whether that stream is followed (else the list poll rules the chip).
    pub events_state: Signal<crate::attention::EventsState>,
    /// The GATEWAY's verdict on whether this terminal is on its machine
    /// (`host.caller_is_this_machine` from `GET /runs/{rid}/workspace`);
    /// `None` until a run's workspace has been read.
    pub gateway_same_machine: Signal<Option<bool>>,
    /// Stored `send_local_workspace` preference (`/workspace send`).
    pub send_local_workspace: Signal<crate::workspace_files::SendLocalWorkspace>,
    /// The launch root came from an explicit `--workspace` (always sent).
    pub workspace_explicit: Signal<bool>,
    /// The launch root CANDIDATE (`--workspace`, else the cwd); `None` with
    /// `--no-workspace`. Read by the same-machine notice so it never claims
    /// a folder is sent when there is none.
    pub workspace_candidate: Signal<Option<String>>,
    /// Skill names attached to every run (persisted; `input_data.skills`).
    pub selected_skills: Signal<Vec<String>>,
    /// Gateway MCP server registry (`/mcp`), plus its honest empty-state note.
    pub mcp_servers: Signal<Vec<McpServer>>,
    pub mcp_note: Signal<String>,
    /// Prompt-cache capability for the effective route (None until probed).
    pub cache: Signal<Option<CacheInfo>>,
    /// `/gpu` meter state (OBS-6): written only by the UI thread (the
    /// poller posts closures through the wake handle, generation-guarded
    /// in `gateway::gpu` so a disabled poller's late sample never lands).
    pub gpu: Signal<GpuMeter>,
    /// `/resources` host state (memory + resident models + caches):
    /// fetched on modal open + explicit refresh only — never polled
    /// (`/host/state` is slow by contract).
    pub host_state: Signal<HostState>,
    /// Which host/resource contracts the gateway declares
    /// (`/discovery/capabilities`); `None` until the boot fetch answers.
    pub host_contracts: Signal<Option<HostContracts>>,
    /// Speak replies / dictate (`crate::voice`): playback, recording,
    /// devices and the gateway's default voice routes.
    pub voice: crate::voice::VoiceSignals,
    /// Latest `/models/context_estimate` answer for the `/resources`
    /// modal's inline result line: (subject "provider/model", line).
    pub host_estimate: Signal<Option<(String, String)>>,
    /// OPERATOR-DECLARED context window in tokens (CTX-0; 0 = not
    /// declared). Seeded from `--max-tokens`/prefs; `/context` edits +
    /// persists. Drives the `ctx N/M (P%)` meter — always labeled
    /// "declared", never a client capability table.
    pub context_window: Signal<u64>,
    /// tok/s of the newest COMPLETED llm_call (OBS-1a-live), measured
    /// client-side by `wire_llm_meter`: the cumulative-OUTPUT delta
    /// across the call's started→completed transition over the
    /// client-observed wall window. The numerator is receipt-true in
    /// both usage shapes — splitless receipts add nothing to
    /// `stats.output_tokens`, so they never mint a rate (honest
    /// absence; the cycle-2 P1-A overstatement — total tokens over wall
    /// time — is structurally unreachable). Network + ledger latency
    /// ride the denominator, so a measured rate slightly UNDERSTATES
    /// provider throughput (conservative, labeled "(last call)"). None
    /// until a split-usage call completes; cleared at session
    /// boundaries.
    pub last_call_rate: Signal<Option<f64>>,
    /// The gateway's configured default text route (provider, model) — what
    /// "gateway defaults" actually resolves to (capability input.text route).
    pub default_route: Signal<(String, String)>,
    pub images: Signal<Vec<ImageEntry>>,
    pub totals: Signal<SessionTotals>,
    pub run_started: Signal<Option<Instant>>,
    pub elapsed_secs: Signal<u64>,
    /// Pending toast texts; a UI effect drains them into Toast overlays.
    pub notices: Signal<Vec<String>>,
    /// Bumped by Esc; two within a second cancels the run.
    pub last_esc: Signal<Option<Instant>>,
    /// Transcript VERBOSITY. true = every reasoning cycle OPEN (content,
    /// the labeled reasoning channel, every tool call as a full card —
    /// args, output, error) and every body uncapped. false (default) =
    /// each cycle FOLDED to one row (operator ask 2026-10-10, superseding
    /// the 2026-08-19 one-line-per-call view): first words, a named
    /// hidden-reasoning note, the calls counted by status, time and
    /// tokens; `expanded_cycles` opens single cycles. Toggled by Ctrl+D /
    /// /details; /details full|fold set it directly.
    /// `/animation` — 0 = the transcript, N = ambient variant N showing
    /// in its place. Session-scoped and opt-in: nothing else writes it,
    /// and Esc or a click puts it back to 0.
    pub animation: Signal<u8>,
    pub show_details: Signal<bool>,
    /// Tool cards whose OUTPUT is expanded inline in the collapsed view
    /// — the per-card override of `show_details` (operator ask,
    /// 2026-08-28: "an icon (+) or equivalent where we could see more
    /// information about a cycle or tool call"). Keyed by
    /// `Fold::tool_key` (`run_id:node_id:index:call_id`), the code's
    /// single authority for card identity: the feed's own `i{index}`
    /// keys are POSITIONS and a truncation drain shifts every one of
    /// them, which would silently move an expansion onto a different
    /// call. A `Vec` rather than a set because it holds a handful of
    /// entries and is cloned once per sync pass.
    ///
    /// Session-scoped and never persisted: expansion is a reading
    /// gesture, not a preference. `/details full` outranks it (every
    /// card is expanded, and the markers stop rendering).
    pub expanded_tools: Signal<Vec<String>>,
    /// Reasoning cycles the operator OPENED (operator ask 2026-10-10: a
    /// cycle is a collapsible panel, folded by default to one row of
    /// first words + key stats; open = all its text and every tool call
    /// in full). Keyed by `ui::transcript_view::cycle_key` — a content
    /// identity, because the feed's `i{index}` keys are positions a
    /// truncation drain shifts. Session-scoped, never persisted, like
    /// `expanded_tools`; `/details full` opens every cycle.
    pub expanded_cycles: Signal<Vec<String>>,
    /// The GATEWAY's session listing, fetched when `/sessions` opens
    /// and on `r` — never polled (the `/resources` rule). See
    /// [`SessionIndex`] for why absence is its own state.
    pub session_index: Signal<SessionIndex>,
    pub session_refreshing: Signal<bool>,
    pub session_refresh_error: Signal<String>,
    /// The active run tree is PAUSED on the gateway (durable /pause).
    pub paused: Signal<bool>,
    /// The WHOLE gateway is paused (tray / Console "Pause"), as the active
    /// run's stream says (`event: host`): the turn waits, nothing works.
    pub gateway_paused: Signal<bool>,
    /// Files staged for the NEXT plain-prompt send (chips above the
    /// composer). Uploaded at SEND; kept on failure; cleared on started;
    /// discarded (with a notice) at session boundaries.
    pub pending_attachments: Signal<Vec<PendingAttachment>>,
    /// Gateway attachment size cap (`/workspace/policy` →
    /// `max_attachment_bytes`); 0 = unknown → no client pre-refusal
    /// (the server 413 stays the authority).
    pub max_attachment_bytes: Signal<u64>,
    /// Quit-with-live-run flow (quit-modal design, 2026-07-25): the
    /// modal's state machine. `Delivering.gen` guards the timeout job
    /// (a stale timer must never fail a NEWER delivery).
    pub quit_state: Signal<QuitState>,
    /// Structured pause/cancel outcome posted by the ONE send authority
    /// (`runner::send_verb_blocking` — reached from the worker's slash-
    /// command handlers AND the quit modal's dedicated send thread; both
    /// post via wake, so the write lands on the UI thread). The quit
    /// sequencer matches verb + run_id; outside a quit nothing reads
    /// it. Toast text is never matched — the error-substring class
    /// stays banned.
    pub verb_ack: Signal<Option<VerbAck>>,
    /// `/status` server-truth probe result: `(run_id, status-line)` from
    /// a live `get_run` at modal open — client phase vs gateway status
    /// divergence made inspectable (visibility review P2-5). `None` =
    /// no probe yet / probing.
    pub run_status_probe: Signal<Option<(String, String)>>,
    /// /history cursor: `created_at` of the OLDEST restored turn — the
    /// next bloc streams turns strictly before it. None = nothing
    /// restored yet / no older history.
    /// A history bloc is streaming (auto-load or /history) — the stub
    /// line renders progress, the strip names it, and the scroll-top
    /// auto-loader refuses to double-dispatch while true. Reset on
    /// session switches and on every runner completion path.
    pub history_loading: Signal<bool>,
    pub history_cursor: Signal<Option<String>>,
    /// Older turns known to exist on the gateway beyond the restored
    /// bloc (the boot lists wide, fetches the last bloc only — the
    /// ruling's shape). Drives the stub + /history availability.
    pub older_turns: Signal<usize>,
    /// Session-history rehydration in flight (boot / session switch):
    /// the idle strip says "restoring session history…" instead of the
    /// "no runs yet" lie while up to ~21 bundles fetch (visibility
    /// review P2-7), and the transcript pane shows the animated
    /// loading screen (`ui::loading`, operator ask 2026-08-28).
    pub restoring: Signal<bool>,
    /// A session restore that FAILED and may yet succeed — an
    /// EPHEMERAL condition, not a transcript entry (operator,
    /// 2026-08-31: "those kinds of ephemeral warnings/errors would be
    /// better served as temporary modal that disappear if the
    /// connexion is re-established").
    ///
    /// It used to be an `Item::Error` pushed into the fold, which is
    /// the wrong shape three ways: a permanent card for a transient
    /// fact, it survived the reconnection that resolved it, and it
    /// told the user to `/sessions` and re-select by hand when the app
    /// reconnects on its own. The text is `compact_reason()`-class —
    /// URL-free, because a failure label carrying the gateway's own
    /// endpoint is an instruction kit on a screen-share (2026-07-23).
    ///
    /// Cleared by: a successful restore, the Down→Ok reconnect (which
    /// also RETRIES it), a session switch, and `/new`.
    pub restore_failed: Signal<Option<String>>,
    /// Not signed in: the gateway answers, but refuses this client's
    /// credential (401/403 — `signin::refuses_credential`). Holds the
    /// URL-free reason (`HTTP 401`). While set, the status strip says so
    /// with the way to sign in (`signin::signed_out_line`), the header
    /// says "not signed in" instead of "no workflow yet", and the probe
    /// stops re-issuing catalog loads a retry cannot fix. Cleared when a
    /// probe is accepted again (which the self-heal edge treats like a
    /// reconnection: catalog and history are reloaded).
    pub signed_out: Signal<Option<String>>,
    /// The loading screen's counters: `(fetched, total)` prior-turn
    /// bundles of the current ProbeAttach window, posted by the worker
    /// as each bundle lands. `None` while the run list itself is in
    /// flight (the bar sweeps, indeterminate — the denominator is not
    /// yet a fact). Meaningful only while `restoring` is true; cleared
    /// with it on every completion path.
    pub restore_progress: Signal<Option<(usize, usize)>>,
    /// Drop-undo slot: (raw paste text, paths attached from it). Armed
    /// when a dropped-path paste is consumed into chips; Ctrl+O undoes —
    /// removes those chips and puts the RAW text into the composer
    /// (the pasted-path-as-prose escape hatch). One level, newest wins.
    pub paste_undo: Signal<Option<(String, Vec<String>)>>,
    /// The open attachment preview (`/attach preview`, `p` in the
    /// manager). Minted on the UI thread as `Loading`, filled by the
    /// worker's loader thread; `None` = no preview open. The modal
    /// renders this signal, so the body can arrive after the frame that
    /// opened it. See [`crate::preview`].
    pub preview: Signal<Option<crate::preview::PreviewState>>,
    /// Monotonic mint for `PreviewState::seq` — the staleness guard
    /// that keeps a slow loader from overwriting a newer preview.
    pub preview_seq: Signal<u64>,
    /// PERSISTED permissions level ("read"|"write"|"all"; "" reads as
    /// "read"): batches at-or-below it auto-approve (`/permissions`;
    /// the c5028 consolidation — the old session-scoped /auto blanket
    /// signal is DELETED, its three latent holes with it). Mirrors
    /// `prefs.tool_approval.accepted_tier` (at-rest key unchanged:
    /// documented hand-editable for headless).
    pub accepted_tier: Signal<String>,
    /// Per-tool approval pins (name → "auto"|"ask"), persisted.
    pub tool_overrides: Signal<Vec<(String, String)>>,
    /// Live workspace access mode for new runs ("" = server-managed:
    /// send nothing). Seeded from --workspace-mode/prefs; edited by
    /// `/workspace`; persisted.
    pub workspace_mode: Signal<String>,
    /// Extra allowlisted roots sent as `workspace_allowed_paths`
    /// (`/workspace`; persisted; applies in workspace_or_allowed mode).
    pub workspace_allowed: Signal<Vec<String>>,
    // -- queue / steer lane ---------------------------------------------
    /// FIFO prompt queue (`/queue <text>`); drains as NEW runs when a run
    /// completes successfully. In memory only (see [`QueuedPrompt`]).
    pub queue: Signal<Vec<QueuedPrompt>>,
    /// The queues of conversations switched away from IN THIS RUN of the
    /// app, `(session id, prompts)` — restored PAUSED on a switch back.
    /// In memory only: gone at quit, never on disk.
    pub queue_stash: Signal<Vec<(String, Vec<String>)>>,
    /// Halted after a failure/cancel/restore; explicit resume (`r`).
    pub queue_paused: Signal<bool>,
    /// Text submitted with no cycling target yet (Starting, or Running
    /// pre-first-cycle), buffered until the fold's cycling target lands
    /// (delivered as a steer into the CYCLING run) or the run dies
    /// (error/info-carded). The old behavior DROPPED the text.
    pub pending_steer: Signal<Option<PendingSteer>>,
    /// Terminal outcome mailbox for the drain effect (take-semantics).
    pub last_outcome: Signal<RunOutcome>,
    /// Monotonic id mint for `QueuedPrompt::id`.
    pub queue_next_id: Signal<u64>,
    /// One-shot composer seed (queue modal `e` pops an item into the
    /// composer; root() owns the TextAreaState and drains this).
    pub composer_seed: Signal<Option<String>>,
    /// One-shot RESTORE of an undelivered steer (2026-08-20). Distinct
    /// from `composer_seed` on purpose: the seed REPLACES the draft
    /// because the operator asked for it, while a restore must never
    /// clobber words typed since the failure — root() drops it when the
    /// composer is non-empty, and the error card keeps the text either
    /// way, so nothing is ever lost.
    pub steer_restore: Signal<Option<String>>,
    // -- /goal lane -------------------------------------------------------
    /// The active goal (text + bound run id), persisted per session.
    pub goal: Signal<Option<GoalState>>,
    /// Catalog entrypoints carrying the GOAL interface
    /// (`abstractcode.goal.v1`) — disjoint from `workflows` (agent.v1).
    pub goal_workflows: Signal<Vec<Workflow>>,
    // -- entity collaboration lane -------------------------------------
    /// Which conversation the transcript pane mirrors (agent or entity).
    pub focus: Signal<crate::convo::Focus>,
    /// Every entity conversation of this session (open, parked, closed —
    /// closed transcripts stay readable; never removed in-session).
    pub convos: Signal<Vec<crate::convo::EntityConvo>>,
    /// Cached entity roster (last-good; `/entities` + '@' completion read
    /// this and NEVER trigger a synchronous fetch).
    pub entities: Signal<Vec<crate::entities::EntityInfo>>,
    /// "HH:MM" (UTC) label of the roster snapshot; empty = never fetched.
    pub entities_as_of: Signal<String>,
    pub entities_loading: Signal<bool>,
    pub entities_error: Signal<String>,
    /// Identity cards by slug (async-filled; browsing hits the cache).
    pub entity_cards: Signal<Vec<(String, crate::entities::EntityCard)>>,
    /// MCP registry honesty (source path + probed flag) for `/mcp`.
    pub mcp_info: Signal<crate::entities::McpRegistryInfo>,
    // -- @entity mentions (2026-11-08) -----------------------------------
    /// The gateway answered the mention route with "no such route": the
    /// `@` popup offers nothing for the rest of this process, and the
    /// person read "This gateway does not offer mentions yet" once.
    pub mentions_off: Signal<bool>,
    /// A message whose mention chain stopped (503, failure): the draft put
    /// back with only the unsent chips, and what a resend of that exact
    /// draft asks (client review 2026-11-09 B2). Any other send drops it.
    pub mention_retry: Signal<Option<crate::gateway::mentions::Unsent>>,
    /// The mentioned entities' answers on their way, in send order: one
    /// bubble each at the transcript's end (`mention::PendingMention`).
    pub pending_mentions: Signal<Vec<crate::mention::PendingMention>>,
}

impl Store {
    pub fn create(cx: Scope) -> Store {
        Store {
            account: cx.signal(Default::default()),
            docs_chat: cx.signal(Default::default()),
            advice_chat: cx.signal(Default::default()),
            advice_draft: cx.signal(String::new()),
            companion_tick: cx.signal(0),
            companion_error_active: cx.signal(false),
            companion_advice: cx.signal(None),
            docs_open: cx.signal(false),
            docs_draft: cx.signal(String::new()),
            help_scope: cx.signal(Default::default()),
            run_chat: cx.signal(Default::default()),
            run_question_draft: cx.signal(String::new()),
            fold: cx.signal(Fold::new()),
            phase: cx.signal(Phase::Idle),
            animation: cx.signal(0u8),
            conn: cx.signal(Conn::Unknown),
            session_id: cx.signal(String::new()),
            run_id: cx.signal(String::new()),
            workflow: cx.signal(Workflow::default()),
            workflows: cx.signal(Vec::new()),
            gateway_default_workflow: cx.signal(None),
            gateway_default_reason: cx.signal(String::new()),
            gateway_default_loaded: cx.signal(false),
            provider: cx.signal(String::new()),
            model: cx.signal(String::new()),
            gating_mode: cx.signal(String::new()),
            review_mode: cx.signal(crate::cli::DEFAULT_REVIEW_MODE),
            review_rounds: cx.signal(crate::cli::DEFAULT_REVIEW_ROUNDS),
            // 0 = request nothing; the server's own default applies, the
            // same one every other client gets.
            max_iterations: cx.signal(0u32),
            reasoning: cx.signal(String::new()),
            speculation: cx.signal(None),
            stream_replies: cx.signal(crate::streaming::StreamReplies::default()),
            live: cx.signal(crate::live::LiveReplies::default()),
            stream_notice_session: cx.signal(String::new()),
            execution_probe: cx.signal(None),
            mtp_step_pending: cx.signal(None),
            reasoning_probe: cx.signal(None),
            providers: cx.signal(Vec::new()),
            tools: cx.signal(Vec::new()),
            tools_error: cx.signal(String::new()),
            disabled_tools: cx.signal(Vec::new()),
            camera_seed_pending: cx.signal(false),
            skills_catalog: cx.signal(Vec::new()),
            skills_error: cx.signal(String::new()),
            skills_shelf: cx.signal(None),
            files: cx.signal(FilesView::default()),
            automations: cx.signal(crate::automations::View::default()),
            rail: cx.signal(crate::rail::RailData::default()),
            workspaces: cx.signal(crate::workspaces::WsData::default()),
            account_workflow: cx.signal(crate::account_prefs::View::default()),
            automation_ask: cx.signal(crate::attention::AskModes::default()),
            event_attention: cx.signal(crate::attention::EventAttention::default()),
            events_state: cx.signal(crate::attention::EventsState::default()),
            gateway_same_machine: cx.signal(None),
            send_local_workspace: cx.signal(Default::default()),
            workspace_explicit: cx.signal(false),
            workspace_candidate: cx.signal(None),
            selected_skills: cx.signal(Vec::new()),
            mcp_servers: cx.signal(Vec::new()),
            mcp_note: cx.signal(String::new()),
            cache: cx.signal(None),
            gpu: cx.signal(GpuMeter::Off),
            host_state: cx.signal(HostState::Idle),
            host_contracts: cx.signal(None),
            voice: crate::voice::VoiceSignals::create(cx),
            host_estimate: cx.signal(None),
            context_window: cx.signal(0),
            last_call_rate: cx.signal(None),
            default_route: cx.signal((String::new(), String::new())),
            images: cx.signal(Vec::new()),
            totals: cx.signal(SessionTotals::default()),
            run_started: cx.signal(None),
            elapsed_secs: cx.signal(0),
            notices: cx.signal(Vec::new()),
            last_esc: cx.signal(None),
            // Collapsed by default: the readable scan view (thinking
            // gists + tagged one-line tool calls); /details expands.
            show_details: cx.signal(false),
            expanded_tools: cx.signal(Vec::new()),
            expanded_cycles: cx.signal(Vec::new()),
            session_index: cx.signal(SessionIndex::Unfetched),
            session_refreshing: cx.signal(false),
            session_refresh_error: cx.signal(String::new()),
            paused: cx.signal(false),
            gateway_paused: cx.signal(false),
            quit_state: cx.signal(QuitState::None),
            verb_ack: cx.signal(None),
            run_status_probe: cx.signal(None),
            history_loading: cx.signal(false),
            history_cursor: cx.signal(None),
            older_turns: cx.signal(0),
            restoring: cx.signal(false),
            restore_failed: cx.signal(None),
            signed_out: cx.signal(None),
            restore_progress: cx.signal(None),
            pending_attachments: cx.signal(Vec::new()),
            max_attachment_bytes: cx.signal(0),
            paste_undo: cx.signal(None),
            preview: cx.signal(None),
            preview_seq: cx.signal(0),
            accepted_tier: cx.signal(String::new()),
            tool_overrides: cx.signal(Vec::new()),
            workspace_mode: cx.signal(String::new()),
            workspace_allowed: cx.signal(Vec::new()),
            queue: cx.signal(Vec::new()),
            queue_stash: cx.signal(Vec::new()),
            queue_paused: cx.signal(false),
            pending_steer: cx.signal(None),
            last_outcome: cx.signal(RunOutcome::None),
            queue_next_id: cx.signal(1),
            composer_seed: cx.signal(None),
            steer_restore: cx.signal(None),
            goal: cx.signal(None),
            goal_workflows: cx.signal(Vec::new()),
            focus: cx.signal(crate::convo::Focus::Agent),
            convos: cx.signal(Vec::new()),
            entities: cx.signal(Vec::new()),
            entities_as_of: cx.signal(String::new()),
            entities_loading: cx.signal(false),
            entities_error: cx.signal(String::new()),
            entity_cards: cx.signal(Vec::new()),
            mcp_info: cx.signal(Default::default()),
            mentions_off: cx.signal(false),
            mention_retry: cx.signal(None),
            pending_mentions: cx.signal(Vec::new()),
        }
    }

    pub fn notify(&self, text: impl Into<String>) {
        let text = text.into();
        self.notices.update(|n| n.push(text));
    }

    /// Mint a stable id for a queued prompt.
    pub fn mint_queue_id(&self) -> u64 {
        let id = self.queue_next_id.get_untracked();
        self.queue_next_id.set(id.wrapping_add(1));
        id
    }

    /// Reset the STEER half of the lane at a session boundary (/new,
    /// session switch). Returns the dropped buffer so callers can echo it
    /// visibly. The QUEUE is deliberately NOT touched here: it is stashed
    /// per session in memory and swapped by the session boundary itself —
    /// a pending steer is moment-bound guidance for a run that no longer
    /// matters, a queue is work the user asked for.
    pub fn reset_steer_lane(&self) -> Option<PendingSteer> {
        let dropped = self.pending_steer.get_untracked();
        self.pending_steer.set(None);
        self.last_outcome.set(RunOutcome::None);
        dropped
    }

    /// The live inventory as tool-policy classification facts (name +
    /// served tier/approval). Empty server fields fall back to the name
    /// table inside `tool_policy`. Read untracked — callers use this at
    /// discrete moments (run start, approval decision), not reactively.
    /// The ONE effective-user-disabled predicate (cycle-3 adversary
    /// P2-2: the run-start "customized?" decision and the /tools title
    /// carried it as two textual copies — agreement by coincidence is
    /// the divergence class this wave just fixed once already): a
    /// user-disabled NAME counts only when it matches an ENABLED
    /// inventory row. Served-disabled matches are a server fact, not a
    /// customization — the row cannot run either way.
    pub fn effective_user_disabled(inventory: &[ToolInfo], disabled: &[String]) -> usize {
        disabled
            .iter()
            .filter(|d| {
                inventory
                    .iter()
                    .any(|t| t.name == **d && !t.served_disabled)
            })
            .count()
    }

    /// Every tool this session could actually be granted: the inventory
    /// minus server-disabled rows minus the user's `/tools` opt-outs.
    ///
    /// This is the materialized form of "the default tool set" — needed for
    /// bundles that require an EXPLICIT `tools` list and treat a missing one
    /// as an empty one (see the goal lane), where sending nothing means
    /// sending nothing rather than "your defaults, please".
    pub fn grantable_tool_names(&self) -> Vec<String> {
        let disabled = self.disabled_tools.get_untracked();
        self.tools.with_untracked(|inv| {
            inv.iter()
                .filter(|t| !t.served_disabled)
                .map(|t| t.name.clone())
                .filter(|n| !disabled.contains(n))
                .collect()
        })
    }

    pub fn tool_classes(&self) -> Vec<crate::tool_policy::ToolClass> {
        self.tools.with_untracked(|inv| {
            inv.iter()
                .map(crate::tool_policy::ToolClass::from)
                .collect()
        })
    }

    pub fn image_for(&self, artifact_id: &str) -> Option<ImageEntry> {
        self.images
            .with(|imgs| imgs.iter().find(|e| e.artifact_id == artifact_id).cloned())
    }

    /// Insert or replace the image entry for its artifact id — UPSERT,
    /// never append: session revisits re-request the same artifacts (the
    /// fold's dedup resets with the fold), and append-only entries both
    /// leaked bitmaps and let a transient error entry permanently shadow
    /// a later successful fetch, because `image_for` returns the first
    /// match (adversary finding 7, 2026-07-22).
    ///
    /// Success is STICKY: artifacts are immutable, so an already-decoded
    /// bitmap stays valid forever — a transient re-fetch error must not
    /// clobber it (last-wins would degrade a rendered image to an error
    /// card on a gateway hiccup). Successful decodes always replace.
    ///
    /// Bounded (F3): at most [`IMAGE_ENTRY_CAP`] entries, oldest-inserted
    /// evicted first. An evicted artifact still in the scrollback renders
    /// its placeholder again (a session revisit re-fetches it); the cap
    /// exists because decoded bitmaps are the client's dominant retained
    /// allocation and the list previously grew forever.
    pub fn upsert_image(&self, entry: ImageEntry) {
        self.images.update(|imgs| {
            match imgs.iter_mut().find(|e| e.artifact_id == entry.artifact_id) {
                Some(slot) => {
                    if entry.bitmap.is_some() || slot.bitmap.is_none() {
                        *slot = entry;
                    }
                }
                None => imgs.push(entry),
            }
            if imgs.len() > IMAGE_ENTRY_CAP {
                let overflow = imgs.len() - IMAGE_ENTRY_CAP;
                imgs.drain(..overflow);
            }
        });
    }
}

#[cfg(test)]
mod tests {

    /// One identity, three answers: unavailable is said only after `/me`
    /// failed or named no one; until it answers, the sign-in's account.
    #[test]
    fn account_identity_says_unavailable_only_after_me_fails() {
        use super::AccountIdentity;
        use crate::config::TokenSource;
        let local = TokenSource::Local {
            path: "/x/auth/local-terminal.json".into(),
            account: "admin".into(),
        };
        let mut known = AccountIdentity::from_sign_in(&local);
        assert_eq!(known.name(), Some("admin"));
        assert_eq!(known.menu_line(), "Signed in as admin");
        assert_eq!(known.copyable_user_id(), None);

        let token = AccountIdentity::from_sign_in(&TokenSource::Login("/x/login.json".into()));
        assert_eq!(token.name(), None);
        assert_eq!(token.menu_line(), "Checking who you are signed in as…");

        known.apply_answer(Ok(&serde_json::json!({"principal": {"user_id": "admin"}})));
        assert_eq!(known.menu_line(), "Signed in as admin");
        assert_eq!(known.copyable_user_id(), Some("admin"));
        // A later failed check never erases what the gateway confirmed:
        // the name stays, and the failure is said on its own row.
        known.apply_answer(Err("connection refused".into()));
        assert_eq!(known.name(), Some("admin"));
        assert_eq!(known.menu_line(), "Signed in as admin");
        assert_eq!(known.copyable_user_id(), Some("admin"));
        assert_eq!(known.error, "connection refused");
        // The next answer names someone else (signed in as another
        // account elsewhere): the new name, and the failure is gone.
        known.apply_answer(Ok(
            &serde_json::json!({"principal": {"user_id": "laurent"}}),
        ));
        assert_eq!(known.name(), Some("laurent"));
        assert_eq!(known.menu_line(), "Signed in as laurent");
        assert_eq!(known.copyable_user_id(), Some("laurent"));
        assert!(known.error.is_empty());
        assert_eq!(known.signed_in_as, "admin");
        // Never confirmed in this session, and the check failed.
        let mut never = AccountIdentity::from_sign_in(&local);
        never.apply_answer(Err("connection refused".into()));
        assert_eq!(never.name(), None);
        assert_eq!(never.menu_line(), "Identity unavailable");
        assert_eq!(never.copyable_user_id(), None);
        // An answer that names no one.
        let mut nobody = AccountIdentity::from_sign_in(&local);
        nobody.apply_answer(Ok(&serde_json::json!({"principal": {}})));
        assert_eq!(nobody.menu_line(), "Identity unavailable");
    }

    /// The queue's contract in one place: only a turn that FINISHED lets the
    /// next prompt start. A stop is not a failure, and it is not a success
    /// either — reporting it as one drained the queue onto incomplete work
    /// while every other surface of this client called the turn unfinished.
    #[test]
    fn only_a_finished_turn_releases_the_queue() {
        use super::RunOutcome as O;
        assert_eq!(O::for_conclusion(false, false, false), O::Success);
        assert_eq!(O::for_conclusion(false, false, true), O::StoppedShort);
        assert_eq!(O::for_conclusion(true, false, false), O::Failed);
        assert_eq!(O::for_conclusion(false, true, false), O::Cancelled);
        // Failure outranks the rest — a failed turn is reported as failed
        // whatever else was true of it.
        assert_eq!(O::for_conclusion(true, true, true), O::Failed);

        assert!(!O::Success.holds_the_queue());
        assert!(O::StoppedShort.holds_the_queue());
        assert!(O::Failed.holds_the_queue());
        assert!(O::Cancelled.holds_the_queue());
    }

    use super::*;
    use abstracttui::widgets::Bitmap;

    #[test]
    fn queue_lane_mints_ids_and_steer_reset_leaves_the_queue_alone() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            let a = store.mint_queue_id();
            let b = store.mint_queue_id();
            assert_ne!(a, b, "ids are unique");
            store.queue.update(|q| {
                q.push(QueuedPrompt {
                    id: a,
                    text: "one".into(),
                });
                q.push(QueuedPrompt {
                    id: b,
                    text: "two".into(),
                });
            });
            store.queue_paused.set(true);
            store.pending_steer.set(Some(PendingSteer {
                armed_at_root: "r1".into(),
                armed_while_starting: true,
                text: "buffered".into(),
            }));
            store.last_outcome.set(RunOutcome::Failed);

            // The steer reset drops the moment-bound buffer + mailbox but
            // NEVER the queue (queues are stashed per session, not reset).
            let dropped = store.reset_steer_lane();
            assert_eq!(dropped.map(|p| p.text).as_deref(), Some("buffered"));
            assert_eq!(
                store.queue.with_untracked(|q| q.len()),
                2,
                "the queue survives a steer-lane reset"
            );
            assert!(store.queue_paused.get_untracked(), "pause flag untouched");
            assert!(store.pending_steer.get_untracked().is_none());
            assert_eq!(store.last_outcome.get_untracked(), RunOutcome::None);
            // Ids keep minting past a reset (identity never recycles
            // within a session — modal edits key on it).
            assert!(store.mint_queue_id() > b);
        });
        root.dispose();
    }

    #[test]
    fn image_upsert_replaces_by_artifact_id_and_keeps_good_bitmaps() {
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            let entry = |id: &str, bitmap: Option<Arc<Bitmap>>, error: &str| ImageEntry {
                artifact_id: id.into(),
                bitmap,
                error: error.into(),
            };
            let bitmap = || {
                Some(Arc::new(Bitmap::new(
                    1,
                    1,
                    abstracttui::prelude::Rgba::BLACK,
                )))
            };

            // A transient error entry must NOT permanently shadow a later
            // successful fetch (`image_for` returns the first match).
            store.upsert_image(entry("a1", None, "image fetch failed: timeout"));
            store.upsert_image(entry("a2", None, ""));
            store.upsert_image(entry("a1", bitmap(), ""));
            assert_eq!(
                store.images.with_untracked(|v| v.len()),
                2,
                "upsert never grows"
            );
            let a1 = store.image_for("a1").expect("entry exists");
            assert!(a1.bitmap.is_some(), "success replaced the error entry");
            assert!(a1.error.is_empty());

            // Success is sticky: a transient error on a session-revisit
            // re-fetch must not clobber the already-decoded bitmap
            // (artifacts are immutable; the old pixels are still true).
            store.upsert_image(entry("a1", None, "image fetch failed: 503"));
            let a1 = store.image_for("a1").expect("entry exists");
            assert!(
                a1.bitmap.is_some(),
                "a good bitmap survives a transient re-fetch error"
            );
            assert_eq!(store.images.with_untracked(|v| v.len()), 2);

            // A fresh successful decode still replaces (same artifact,
            // same pixels — replacement is harmless and keeps one entry).
            store.upsert_image(entry("a1", bitmap(), ""));
            assert_eq!(store.images.with_untracked(|v| v.len()), 2);

            // An error for an artifact with NO good bitmap does land
            // (the honest failure state renders in the transcript).
            store.upsert_image(entry("a3", None, "decode failed"));
            let a3 = store.image_for("a3").expect("entry exists");
            assert!(a3.bitmap.is_none());
            assert_eq!(a3.error, "decode failed");
        });
        root.dispose();
    }

    #[test]
    fn image_list_is_capped_evicting_oldest_first() {
        // F3: the entry list is bounded — a long session's images must
        // not accumulate bitmaps forever. Oldest-inserted evict first;
        // the newest CAP entries survive.
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            for i in 0..(IMAGE_ENTRY_CAP + 8) {
                store.upsert_image(ImageEntry {
                    artifact_id: format!("art-{i}"),
                    bitmap: None,
                    error: String::new(),
                });
            }
            assert_eq!(
                store.images.with_untracked(|v| v.len()),
                IMAGE_ENTRY_CAP,
                "the list never exceeds the cap"
            );
            assert!(
                store.image_for("art-0").is_none(),
                "the oldest entry evicted"
            );
            assert!(
                store
                    .image_for(&format!("art-{}", IMAGE_ENTRY_CAP + 7))
                    .is_some(),
                "the newest entry survives"
            );
            // An upsert of an EXISTING id never evicts (no growth).
            store.upsert_image(ImageEntry {
                artifact_id: format!("art-{}", IMAGE_ENTRY_CAP + 7),
                bitmap: None,
                error: "retry".into(),
            });
            assert_eq!(store.images.with_untracked(|v| v.len()), IMAGE_ENTRY_CAP);
        });
        root.dispose();
    }

    #[test]
    fn gpu_meter_defaults_off() {
        // OBS-6: the meter starts OFF (zero polling until /gpu).
        let (root, ()) = abstracttui::reactive::create_root(|cx| {
            let store = Store::create(cx);
            assert_eq!(store.gpu.get_untracked(), GpuMeter::Off);
        });
        root.dispose();
    }
}
