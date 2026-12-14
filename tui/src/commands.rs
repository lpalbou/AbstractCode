//! Slash-command parsing for the composer.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    /// Open the independent Gateway-grounded documentation conversation.
    Docs,
    /// `/files` (also `/workspace files`) — the current run's workspace
    /// on the gateway host: browse folders, preview files (§W).
    Files,
    /// `/workspace send [auto|always|never]` — the stored
    /// `send_local_workspace` preference (`None` reports it).
    WorkspaceSend(Option<String>),
    /// `/about` — app + version, AbstractFramework identity, links, and the
    /// gateway's package versions when known.
    About,
    NewSession,
    Theme(Option<String>),
    Workflow,
    Model,
    Tools,
    /// `/permissions [read|write|all]` — THE tool-permission surface (the
    /// converged consolidation, c5028): one persisted per-session level.
    /// `None` reports the current level; `Some(raw)` sets it (refusing
    /// unknown spellings loudly). Replaces both `/tools tier` and the
    /// deleted `/auto` blanket — the blanket's three latent holes
    /// (ask-pin bypass, served-disabled-clamp bypass, empty-batch
    /// auto-approve) die with it.
    Permissions(Option<String>),
    /// `/settings [panel]` — the settings rail (Activity, Files, Model,
    /// Workflow, Workspace, Tools, Skills, Voice) bound to this
    /// conversation; `/activity` opens it on Activity.
    Settings(Option<String>),
    /// `/archive` — archive this conversation (the board opens with the
    /// question asked; nothing is deleted).
    Archive,
    /// `/automations [id]` — the gateway's automations (every client's):
    /// list, open one, its runs, waits and controls. An id opens it.
    Automations(Option<String>),
    /// `/automation [task]` — "New automation": create an automation that
    /// runs the current workflow (the Code web's dialog, seven steps); the
    /// task defaults to the conversation's last prompt. `/schedule` stays a
    /// silent alias for one release (0.10.0 → removed in the next).
    NewAutomation(Option<String>),
    /// `/workspace` — root / access mode / allowed paths modal.
    Workspace,
    Skills,
    Mcp,
    Cache,
    /// `None` opens the picker; `Some(id)` switches directly (the old
    /// separate `/session` command folded in — one surface, 2026-07-22).
    Sessions(Option<String>),
    /// `/details [full|fold]` — bare toggles transcript verbosity:
    /// every cycle panel open (content, labelled reasoning, every tool
    /// call with args + output) vs. folded (the default: one row per
    /// cycle — first words, hidden-reasoning note, tool calls counted by
    /// status, time + tokens). A click on a cycle row opens that one
    /// cycle alone (`Store::expanded_cycles`).
    Details(Option<String>),
    /// `/reasoning [level]` — the effort dial for the current route
    /// (stage 3 of the model picker, opened directly); with an argument,
    /// applies the level without the modal.
    Reasoning(Option<String>),
    Mtp(Option<String>),
    /// `/stream [on|off|default]` (alias `/streaming`): the "Stream
    /// replies" setting; bare opens the picker.
    Stream(Option<String>),
    /// `/gating [auto|wait]` — gating mode for gating-capable workflows
    /// (the multi-agent coder): auto runs unattended (skips human
    /// approval pauses), wait restores gated. Bare shows/toggles.
    Gating(Option<String>),
    /// `/review [on|off|rounds N]` — verifier-before-conclude, the
    /// premature-completion guard (parity with abstractcode's `/review`).
    Review(Option<String>),
    /// `/status` — the run/session status card (client phase + server
    /// run status probe + connection + workspace facts).
    Status,
    /// `/history [n|all]` — stream the previous bloc of session turns
    /// from the gateway ledgers (boot loads only the last bloc; older
    /// history rapidly on request — the 2026-07-25 ruling).
    History(Option<String>),
    /// `/attach [path]` — stage a file for the NEXT plain-prompt send;
    /// `preview [n|path]` opens it (text or picture) without staging.
    /// `None` opens the pending manager (or prints usage when empty);
    /// `Some(rest)` is a path candidate (raw rest kept — paths contain
    /// spaces; `clear` resolved at dispatch, the /export precedent).
    Attach(Option<String>),
    /// `/export [md|markdown|jsonl] [--details] [path]` — transcript
    /// export (archival markdown / SFT JSONL). Parse keeps the raw rest
    /// (the /queue//goal//context convention); token semantics (format
    /// word, --details flag, output path) live in `crate::export` beside
    /// the renderers, where they are unit-tested without the UI.
    Export(Option<String>),
    Pause,
    Resume,
    Cancel,
    /// `/conclude [note]` — ask the agent to stop and answer from what it
    /// already has. The verb and its consequences live on the gateway
    /// (`POST /commands {type:"conclude"}`), so every client has it.
    Conclude(String),
    Steer(String),
    /// `/entities [name]` — roster modal; a name deep-links to its card.
    Entities(Option<String>),
    /// `/brain <name>` — open (or focus) a FLOW-BRAIN conversation with
    /// the entity: each message is one door summon of the entity-chat
    /// VisualFlow (continuity in the entity's graph; the view is
    /// session-local). `None` reports the focused conversation's brain.
    Brain(Option<String>),
    /// `/task <name> <title>` — durable task-inbox delegation (no visit).
    Task {
        name: String,
        title: String,
    },
    /// `/end [name] [reason]` — close a visit with closed_by=operator.
    End {
        name: Option<String>,
        reason: String,
    },
    /// `/focus <name|agent>` — explicit conversation focus switch.
    FocusSwitch(String),
    /// `/queue [text]` — queued prompts (worker-1 lane; variant added
    /// here because the parse below already referenced it mid-edit).
    Queue(Option<String>),
    /// `/goal [text]` — goal-agent runs (plan item 3). `None` = status;
    /// the exact word `stop` = cancel (dispatch decides — parse keeps the
    /// raw rest so "stop the noisy warnings" stays a goal text).
    Goal(Option<String>),
    /// `/gpu` — toggle the gateway-host GPU meter (OBS-6).
    Gpu,
    /// `/resources` (alias `/host`) — gateway-host memory, resident
    /// models (row_v1) and session caches, with unload/lock/estimate
    /// actions. `/models` was NOT reusable: it aliases `/model`. Gated on
    /// the gateway's declared `host_state` contract — an old gateway gets
    /// an honest "not supported" modal, never a fabricated view.
    Resources,
    /// `/context [tokens|off]` — the operator-declared context window
    /// (CTX-0). `None` reports the current declaration + usage; a token
    /// count declares; `off`/`0` clears. Persisted.
    Context(Option<String>),
    /// `/iterations [N|off]` — the iteration budget REQUESTED for new runs
    /// (`_limits.max_iterations`). `None` reports what is in force and where
    /// it came from; `N` requests that budget; `off`/`0` requests nothing and
    /// takes the server's own. Persisted; applies to the NEXT run, never
    /// mid-turn.
    ///
    /// Exists so the server's own remedy ("Raise the iteration budget") names
    /// an action this client can actually perform — see `Store::max_iterations`.
    Iterations(Option<String>),
    /// `/redraw` — force a full-screen repaint (HDR-2; Ctrl+L twin).
    /// `/stance [line|figure|off]` — the Cognitive Monitor's conduct read
    /// for the current turn (effort, action, attention, rigor), as one
    /// line or as the figure. Bare cycles; session-scoped.
    Stance(Option<String>),
    /// Recovers from external screen clears the damage tracker cannot see.
    Redraw,
    /// `/voice [read-aloud on|off | space on|off]` — voice settings (engines = the
    /// gateway's default routes, output/input device, tests, read aloud,
    /// latency); `read-aloud on|off` flips that switch without the screen.
    Voice(Option<String>),
    /// `/speak [stop]` — read the latest reply aloud through the gateway's
    /// streaming voice route (Ctrl+P); `stop` (or Esc) stops it.
    Speak(Option<String>),
    /// `/dictate` — record from this computer's microphone, transcribe with
    /// the gateway's default speech-to-text route, text into the composer
    /// (Ctrl+R starts and stops).
    Dictate,
    Quit,
    Unknown(String),
}

/// Parse composer text. `None` means "not a command — treat as a prompt".
pub fn parse(text: &str) -> Option<Command> {
    let t = text.trim();
    if !t.starts_with('/') {
        return None;
    }
    let mut parts = t.splitn(2, char::is_whitespace);
    let head = parts.next().unwrap_or("").to_lowercase();
    let rest = parts.next().unwrap_or("").trim().to_string();
    let cmd = match head.as_str() {
        "/help" | "/?" => Command::Help,
        "/docs" => Command::Docs,
        "/about" | "/version" => Command::About,
        "/new" | "/clear" => Command::NewSession,
        "/theme" | "/themes" => Command::Theme(if rest.is_empty() { None } else { Some(rest) }),
        "/workflow" | "/agent" | "/workflows" => Command::Workflow,
        "/model" | "/models" | "/provider" | "/providers" => Command::Model,
        // `/tools` opens the grants modal; the permission LEVEL moved to
        // its own `/permissions` surface (the c5028 consolidation).
        // `/tools tier` teaches the move instead of silently opening the
        // modal (muscle memory from the pre-consolidation spelling).
        "/tools" => {
            let mut words = rest.splitn(2, char::is_whitespace);
            match words.next() {
                Some("tier") => {
                    let arg = words.next().unwrap_or("").trim().to_string();
                    Command::Permissions(if arg.is_empty() { None } else { Some(arg) })
                }
                _ => Command::Tools,
            }
        }
        "/permissions" | "/permission" | "/perms" => {
            Command::Permissions(if rest.is_empty() { None } else { Some(rest) })
        }
        "/workspace" | "/ws" if rest.eq_ignore_ascii_case("files") => Command::Files,
        "/workspace" | "/ws" if rest.to_ascii_lowercase().starts_with("send") => {
            let arg = rest[4..].trim().to_string();
            Command::WorkspaceSend(if arg.is_empty() { None } else { Some(arg) })
        }
        "/settings" | "/panels" | "/rail" => {
            Command::Settings(if rest.is_empty() { None } else { Some(rest) })
        }
        "/activity" => Command::Settings(Some("activity".into())),
        "/archive" => Command::Archive,
        "/workspace" | "/ws" => Command::Workspace,
        "/files" | "/file" => Command::Files,
        "/automations" | "/autos" => {
            Command::Automations(if rest.is_empty() { None } else { Some(rest) })
        }
        // `/schedule`: the old name, a silent alias for one release (not
        // in the completions or the help).
        "/automation" | "/schedule" => {
            Command::NewAutomation(if rest.is_empty() { None } else { Some(rest) })
        }
        "/skills" | "/skill" => Command::Skills,
        "/mcp" => Command::Mcp,
        "/cache" | "/caching" => Command::Cache,
        // `/session` stays as a spelling alias of `/sessions` (muscle
        // memory); one command, one behavior.
        "/sessions" | "/session" => {
            Command::Sessions(if rest.is_empty() { None } else { Some(rest) })
        }
        "/details" | "/detail" | "/verbose" => {
            Command::Details(if rest.is_empty() { None } else { Some(rest) })
        }
        "/reasoning" | "/thinking" => {
            Command::Reasoning(if rest.is_empty() { None } else { Some(rest) })
        }
        "/mtp" | "/speculation" => Command::Mtp(if rest.is_empty() { None } else { Some(rest) }),
        "/stream" | "/streaming" => {
            Command::Stream(if rest.is_empty() { None } else { Some(rest) })
        }
        "/gating" | "/gate" => Command::Gating(if rest.is_empty() { None } else { Some(rest) }),
        "/review" | "/verify" => Command::Review(if rest.is_empty() { None } else { Some(rest) }),
        "/status" => Command::Status,
        "/history" => Command::History(if rest.is_empty() { None } else { Some(rest) }),
        "/attach" => Command::Attach(if rest.is_empty() { None } else { Some(rest) }),
        "/export" => Command::Export(if rest.is_empty() { None } else { Some(rest) }),
        // The /auto blanket is DELETED (c5028): its spellings open the
        // permissions REPORT (teaches where the knob went) instead of
        // silently setting a now-PERSISTENT level the old toggle never
        // persisted — or vanishing into "unknown command".
        "/auto" | "/autoapprove" | "/approveall" => Command::Permissions(None),
        "/pause" => Command::Pause,
        "/resume" | "/continue" => Command::Resume,
        "/cancel" | "/stop" => Command::Cancel,
        "/conclude" | "/wrapup" => Command::Conclude(rest),
        "/steer" => Command::Steer(rest),
        // The whole rest is the prompt TEXT (no subcommands on purpose: a
        // queued prompt legitimately starts with words like "clear").
        // NO `/q` alias: that spelling belongs to /quit below.
        "/queue" => Command::Queue(if rest.is_empty() { None } else { Some(rest) }),
        "/goal" => Command::Goal(if rest.is_empty() { None } else { Some(rest) }),
        "/gpu" => Command::Gpu,
        "/resources" | "/host" => Command::Resources,
        "/context" | "/ctx" => Command::Context(if rest.is_empty() { None } else { Some(rest) }),
        "/iterations" | "/iters" => {
            Command::Iterations(if rest.is_empty() { None } else { Some(rest) })
        }
        "/stance" | "/conduct" => Command::Stance(if rest.is_empty() { None } else { Some(rest) }),
        "/redraw" => Command::Redraw,
        "/voice" => Command::Voice(if rest.is_empty() { None } else { Some(rest) }),
        "/speak" | "/say" => Command::Speak(if rest.is_empty() { None } else { Some(rest) }),
        "/dictate" | "/mic" => Command::Dictate,
        "/entities" | "/entity" => {
            Command::Entities(if rest.is_empty() { None } else { Some(rest) })
        }
        "/brain" => Command::Brain(if rest.is_empty() { None } else { Some(rest) }),
        "/task" => {
            // `/task <name> <title>` — both required; a missing half is
            // reported at dispatch (Unknown would hide the usage hint).
            let mut halves = rest.splitn(2, char::is_whitespace);
            let name = halves.next().unwrap_or("").trim().to_string();
            let title = halves.next().unwrap_or("").trim().to_string();
            Command::Task { name, title }
        }
        "/end" => {
            let mut halves = rest.splitn(2, char::is_whitespace);
            let name = halves.next().unwrap_or("").trim().to_string();
            let reason = halves.next().unwrap_or("").trim().to_string();
            Command::End {
                name: if name.is_empty() { None } else { Some(name) },
                reason,
            }
        }
        "/focus" => Command::FocusSwitch(rest),
        "/quit" | "/exit" | "/q" => Command::Quit,
        other => Command::Unknown(other.to_string()),
    };
    Some(cmd)
}

/// Canonical spellings + hints for the composer's `/` completion
/// dropdown (one entry per command, no aliases — the dropdown teaches
/// the canonical name; `parse` still accepts the aliases).
pub const COMPLETIONS: &[(&str, &str)] = &[
    ("help", "commands + keys"),
    (
        "about",
        "version, AbstractFramework, author, links, gateway versions",
    ),
    ("new", "fresh session"),
    ("theme", "pick a theme"),
    ("workflow", "pick the agent workflow"),
    ("review", "verifier before the agent may conclude"),
    ("model", "pick provider + model + reasoning"),
    ("reasoning", "reasoning effort for the current route"),
    (
        "mtp",
        "multi-token prediction depth: inherit | off | N · bare opens the model-aware picker",
    ),
    (
        "stream",
        "stream replies as they are written: on | off | default · bare opens the picker",
    ),
    (
        "voice",
        "voice settings: engines (gateway default), devices, tests, read aloud",
    ),
    (
        "speak",
        "read the latest reply aloud (Ctrl+P pauses / resumes) · stop",
    ),
    (
        "dictate",
        "dictate into the composer with this computer's microphone (Ctrl+R)",
    ),
    (
        "gating",
        "coder approval gating: auto (unattended) | wait (gated)",
    ),
    ("tools", "enable/disable gateway tools"),
    (
        "permissions",
        "tool permissions: read|write|all (sticky per session)",
    ),
    (
        "workspace",
        "this conversation's workspaces (Use my default, Read-only / Read & write / Refused)",
    ),
    (
        "settings",
        "settings panels: Model, Workflow, Workspace, Tools, Skills, Voice",
    ),
    ("activity", "this conversation's work, one group per step"),
    ("archive", "archive this conversation (asks first)"),
    (
        "files",
        "browse + preview the run's workspace files on the gateway",
    ),
    (
        "automations",
        "the gateway's automations: runs, approvals, pause/run now/stop/revise/archive, discuss",
    ),
    (
        "automation",
        "New automation: run this workflow on a schedule or when an email arrives",
    ),
    ("skills", "attach gateway skills"),
    ("mcp", "MCP server registry"),
    ("cache", "prompt-cache + context metrics"),
    (
        "status",
        "run + session status card (client phase vs gateway run status)",
    ),
    (
        "history",
        "stream earlier session turns (boot loads the last bloc only)",
    ),
    ("sessions", "pick or set a session"),
    (
        "details",
        "open/fold every cycle panel (Ctrl+D); a click on a cycle row opens just that one",
    ),
    (
        "attach",
        "attach a file to your next message · bare /attach manages · preview looks inside",
    ),
    (
        "export",
        "export the transcript: markdown or SFT JSONL · --details adds reasoning + tools",
    ),
    ("pause", "pause the run durably"),
    ("resume", "resume a paused run"),
    ("cancel", "cancel the active run"),
    (
        "conclude",
        "ask the agent to wrap up now and answer with what it has · optional note",
    ),
    ("steer", "steer the active run"),
    (
        "queue",
        "queue a prompt for after this run · bare /queue manages",
    ),
    (
        "goal",
        "run a goal to completion (goal workflow) · /goal stop cancels",
    ),
    ("gpu", "toggle the gateway-host GPU meter"),
    (
        "resources",
        "gateway-host memory, resident models + session caches (/host too)",
    ),
    (
        "context",
        "declare the model context window (drives ctx N/M %) · /context off clears",
    ),
    (
        "iterations",
        "iteration budget asked for on new runs · /iterations off takes the server's",
    ),
    ("redraw", "repaint the whole screen (Ctrl+L)"),
    ("entities", "entity roster + identity cards"),
    (
        "brain",
        "flow-brain conversation with an entity (summon-per-prompt)",
    ),
    ("task", "leave a task on an entity's desk"),
    ("end", "close an entity visit (reflection runs)"),
    ("focus", "switch conversation focus (Alt+E cycles)"),
    ("quit", "leave"),
];

/// Fuzzy completion over [`COMPLETIONS`] (UX-14, POLISH-1): prefix
/// matches rank FIRST (in table order — the muscle-memory hit stays on
/// top), then case-insensitive subsequence matches (`/wf` finds
/// `/workflow`, `/tt` finds `/tools tier`). Pure — the composer's `/`
/// trigger provider calls this instead of a bare `starts_with` filter.
pub fn completion_matches(query: &str) -> Vec<&'static (&'static str, &'static str)> {
    let q = query.to_lowercase();
    let mut prefix = Vec::new();
    let mut fuzzy = Vec::new();
    for entry in COMPLETIONS {
        if entry.0.starts_with(q.as_str()) {
            prefix.push(entry);
        } else if is_subsequence(&q, entry.0) {
            fuzzy.push(entry);
        }
    }
    prefix.append(&mut fuzzy);
    prefix
}

/// True when every char of `needle` appears in `hay` in order.
fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut hay_chars = hay.chars();
    needle.chars().all(|n| hay_chars.by_ref().any(|h| h == n))
}

pub const HELP_LINES: &[(&str, &str)] = &[
    (
        "<text> + Enter",
        "send a task to the agent (steers when a run is active)",
    ),
    ("/help", "this help"),
    ("/docs", "Docs assistant, separate from the coding task"),
    (
        "/new",
        "fresh session (cancels an active run, new durable id)",
    ),
    (
        "/theme [id]",
        "pick a theme (26 built-in) or set one directly",
    ),
    (
        "/review",
        "verifier the agent must survive before it may conclude (on|off|rounds N)",
    ),
    (
        "/workflow",
        "pick the agent workflow from the gateway catalog",
    ),
    (
        "/model",
        "pick provider + model (default: the gateway routes)",
    ),
    ("/tools", "enable/disable gateway tools for your runs"),
    (
        "/permissions [t]",
        "tool permissions read|write|all — at-or-below auto-approves; sticky per session; bare reports",
    ),
    (
        "/workspace",
        "this conversation's workspaces (what tools may touch)",
    ),
    ("/skills", "attach gateway skills to your runs"),
    ("/mcp", "show the gateway MCP server registry"),
    ("/cache", "prompt-cache + context metrics: route, latest call, run, session"),
    (
        "/sessions [id]",
        "pick a recent session, or switch straight to an id",
    ),
    (
        "/settings [panel]",
        "settings panels bound to this conversation (Activity Files Model Workflow Workspace Tools Skills Voice)",
    ),
    ("/activity", "this conversation's work, one group per step"),
    ("/archive", "archive this conversation (asks first; Archived · N brings it back)"),
    (
        "/mtp [depth|off|inherit]",
        "multi-token prediction (MTP) for new runs: depth, off or inherit; bare opens the picker; --mtp at launch",
    ),
    (
        "/stream [on|off|default]",
        "stream replies as the model writes them (default: the gateway's setting); bare opens the picker; --stream at launch",
    ),
    (
        "/details [full|fold]",
        "transcript verbosity (Ctrl+D): `fold` (default) = each reasoning cycle is ONE row — its first words, a `∴ N words` note when reasoning is hidden, its tool calls counted by status (✓ ok, ✗ failed, ? awaiting approval, » running), time and tokens; a click on a cycle row opens that cycle alone. `full` = every cycle open: the content, the labelled reasoning, every tool call with its args, output and error",
    ),
    (
        "/reasoning [level]",
        "reasoning effort for the current route: none|minimal|low|medium|high|xhigh|auto — bare /reasoning opens the dial; the model picker's third stage sets it too",
    ),
    (
        "/history [n|all]",
        "stream the previous bloc of this session's turns from the gateway, prepended in full detail — boot replays only the LAST bloc (--replay-turns sizes it); the stub line above the transcript names how many earlier turns exist",
    ),
    (
        "/status",
        "the status card: workflow, route, session, connection, client phase, run id, and a LIVE gateway run-status probe (server truth vs client view)",
    ),
    (
        "/attach [path]",
        "attach a file to your NEXT message (uploads at send; session uploads are permanent) — accepts ~, quotes, file:// spellings; bare /attach browses or manages pending; /attach preview [n|path] shows the file itself (text documents and PNG/JPEG pictures, staged or not); /attach clear discards; dropping a file onto the terminal attaches it directly (Ctrl+O undoes)",
    ),
    (
        "/export [fmt] [--details] [path]",
        "export the agent transcript to a file — md (default) for archival, jsonl for SFT training (one line per completed turn); --details adds reasoning + full tool cards; auto-names in the cwd, never overwrites",
    ),
    (
        "/pause",
        "pause the run durably on the gateway (survives quit)",
    ),
    ("/resume", "resume a paused run"),
    ("/cancel", "cancel the active run (Esc Esc does the same)"),
    ("/steer <text>", "explicitly steer the active run"),
    (
        "/queue [text]",
        "queue a prompt (FIFO): auto-runs after the current run succeeds; halts on failure/cancel; held in memory by this client while it runs (other apps see runs only once started; switching back to the conversation restores it PAUSED; quitting lists what was not sent); bare /queue opens the manager",
    ),
    (
        "/goal [text|stop]",
        "start a goal run — the goal workflow loops SERVER-side until verified done or max_cycles (one durable gateway run); bare /goal shows status; /goal stop cancels",
    ),
    (
        "/gpu",
        "toggle the gateway-host GPU meter (polls ~3s active / ~30s idle)",
    ),
    (
        "/resources",
        "gateway-host resources: memory, resident models (u unload · f force · k lock/unlock · e context estimate), session caches — fetched at open + r refresh, never polled; /host is an alias",
    ),
    (
        "/context [n|off]",
        "declare the model context window in tokens (262144 / 262k) — the footer shows ctx used/window (%); labeled \"declared\", warns ≥75%; off clears; persisted",
    ),
    (
        "/iterations [n|off]",
        "iteration budget REQUESTED for new runs (_limits.max_iterations) — bare reports what is in force and where it came from; off asks for nothing and takes the server's own; applies to the NEXT run, never mid-turn; persisted",
    ),
    (
        "/stance [line|figure|off]",
        "how this turn is going, from mechanical facts: EFF effort (think time + output vs this session's median) · ACT calls · RIG verify-shaped share of call names (ATT memories only on an entity visit). Floats bottom-right over the transcript; Ctrl+G folds/unfolds it",
    ),
    (
        "/redraw",
        "force a full-screen repaint (Ctrl+L) — recovers from a terminal clear (Cmd+K)",
    ),
    (
        "@name [text]",
        "talk with a summoned entity (bare @name opens; text sends a turn)",
    ),
    (
        "/entities [name]",
        "entity roster + identity card (cached; refreshes async)",
    ),
    (
        "/brain <name>",
        "flow-brain conversation: each message is one door summon (entity-chat flow); memory persists in the entity's graph, the view is session-local; bare reports the focused brain",
    ),
    (
        "/task <name> <title>",
        "leave a task on the entity's desk (works while asleep)",
    ),
    (
        "/end [name] [reason]",
        "close the entity visit (reflection runs; close restores sleep)",
    ),
    (
        "/focus <name|agent>",
        "switch conversation focus (Alt+E cycles)",
    ),
    (
        "/files",
        "the run's workspace on the gateway host: browse, preview (Enter), copy path (c)",
    ),
    (
        "/automations [id]",
        "the gateway's automations (shared with the Assistant and the Observer): state, what runs now, the next run; Enter opens one — its runs as chat pairs, approvals (y/n), answers, space switches Active · g run now · x stop current · e revise · a archive (hides and stops, history kept) · d discuss a run (a new chat, in place) · w its folder. g run now: Run it once now, without waiting for the schedule; the next scheduled run keeps its time.",
    ),
    (
        "/automation [task]",
        "New automation — the Code web's dialog in seven steps: What (the workflow and the task, a multiline text; default: your last prompt), When (Repeat, Daily, Weekly, Monthly, Once at…, or When an email arrives), Context, Tools (none selected until you choose; Select all / Unselect all, a box per category), Workspaces, Mailbox, Title and limits",
    ),
    (
        "/voice [read-aloud on|off | space on|off]",
        "`space on|off` = hold Space to talk (on by default: on an empty prompt hold Space, speak, release to send). Voice settings: Text → speech and Speech → text (Gateway default · the gateway's routes, or an override), output device + Test, reply volume, microphone + Test with a level meter, spoken language, Read aloud, voice latency; audio plays and records on THIS computer through AbstractVoice (--voice-python <path> picks the Python)",
    ),
    (
        "/speak [stop]",
        "read the latest reply aloud — streamed sentence by sentence from the gateway (Ctrl+P: read, pause, resume; Esc stops; ▶ at the top right of any message reads that message)",
    ),
    (
        "/dictate",
        "record from this computer's microphone, transcribe with the gateway's default speech-to-text route, text lands in the composer (Ctrl+R starts and stops; Esc cancels)",
    ),
    ("/about", "version, author, licence, links, gateway versions"),
    ("/quit", "leave (Ctrl+Q too; Ctrl+C clears the prompt — twice in a row quits)"),
];

/// Key bindings + recovery lines for the help modal (keyboard truths that
/// are otherwise only discoverable by reading docs).
pub const HELP_EXTRA: &[(&str, &str)] = &[
    (
        "Esc",
        "stop a spoken reply / cancel a recording / clear the draft / defer an open prompt (Enter reopens) / when scrolled up, jump back to the live tail (that press never arms cancel)",
    ),
    (
        "PgUp / PgDn",
        "scroll the transcript (PgDn to the tail re-sticks)",
    ),
    (
        "Home / End",
        "on an empty composer (or with the keyboard outside it): the beginning / the end of the transcript (End re-sticks to the live tail, as Esc does; in a draft they move the caret)",
    ),
    (
        "Ctrl+L",
        "force a full-screen repaint (/redraw) — recovers from a terminal clear (Cmd+K)",
    ),
    (
        "?",
        "on an empty composer: open this reference (the footer's `? keys + commands`)",
    ),
    (
        "Tab",
        "move focus (composer / transcript / modal fields) — outside a modal, typing / pasting / dropping a file returns focus to the composer and keeps what arrived (a dropped file becomes a chip, as always)",
    ),
    ("Ctrl+T", "cycle theme"),
    (
        "theme ▾",
        "Theme in the top bar (or compact Menu): click, or Tab then arrows and Enter, for every theme — arrows / the wheel preview LIVE, Enter or a click keeps, Esc restores",
    ),
    (
        "chrome",
        "Tools groups this session's Tools, Skills and MCP; the top right has Docs, Theme, About and your identity/status menu (compact Menu on narrow terminals); footer meters open /cache or /resources, ? opens help — Tab, arrows, Enter/Space",
    ),
    (
        "Ctrl+P",
        "read the latest reply aloud; while it plays, pause; paused, resume (/speak) — Esc stops; in one automation: the selected run's reply, again = stop",
    ),
    (
        "click ▶ / ‖",
        "top right of a message: read that message aloud / pause / resume",
    ),
    (
        "hold Space",
        "on an empty prompt: talk — release sends what you said (/voice space off turns it off)",
    ),
    (
        "Enter",
        "on an empty composer while the status line shows \"Automations · N waiting\": open the automation that waits for you",
    ),
    ("Ctrl+R", "dictate: start recording, press again to transcribe (/dictate)"),
    (
        "click a cycle row",
        "open or fold that reasoning cycle (▸ folded, ▾ open); Ctrl+D opens or folds them all",
    ),
    (
        "◌ root finalizes on gateway",
        "bottom-line marker: the turn's answer came from an agent subrun while the wrapper root run was still open on the gateway; the gateway finalizes it server-side (nothing to do)",
    ),
    (
        "select text",
        "drag to select in-app; release copies (OSC 52 clipboard) — Shift/Option-drag still selects natively",
    ),
    (
        "Ctrl+J",
        "newline — works in EVERY terminal (it is the LF byte on the legacy wire); Shift+Enter works where the kitty keyboard protocol is live (kitty/Ghostty/foot from startup; iTerm2 ≥ 3.5, VS Code/Cursor, Warp via the mid-session probe); Alt+Enter = Option+Enter with \"Option as Meta/Esc+\" on macOS",
    ),
    (
        "Alt+E",
        "cycle conversation focus (agent ↔ open entity visits) — Option+E on macOS with \"Option as Meta/Esc+\"; `/focus <name|agent>` works on every terminal. Was Ctrl+E before 0.4.0: the composer's editor keymap now owns that chord (move to line end)",
    ),
    (
        "entity turns",
        "non-interruptible mid-turn; Enter during a turn HOLDS the draft and sends it when the turn parks; mid-prompt @name completion inserts the name — the NEXT Enter submits",
    ),
    (
        "connection",
        "CLI: abstractcode doctor / abstractcode login",
    ),
    (
        "workspace",
        "the gateway decides: /workspace chooses this conversation's workspaces among the eligible ones (stored on the conversation; My default workspaces for all of them); /files browses the run's workspace on the gateway host. A remote gateway is not sent this machine's folder unless you pass --workspace or set /workspace send always (auto|always|never)",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// `/automation` creates one ("New automation"); `/schedule` is its old
    /// name, a silent alias for one release (not completed, not in help);
    /// `/automations` stays the list.
    #[test]
    fn automation_creates_and_schedule_is_a_silent_alias() {
        assert_eq!(
            parse("/automation check the disk"),
            Some(Command::NewAutomation(Some("check the disk".into())))
        );
        assert_eq!(parse("/automation"), Some(Command::NewAutomation(None)));
        assert_eq!(
            parse("/schedule check the disk"),
            Some(Command::NewAutomation(Some("check the disk".into())))
        );
        assert_eq!(parse("/automations"), Some(Command::Automations(None)));
        assert_eq!(
            parse("/autos x"),
            Some(Command::Automations(Some("x".into())))
        );
        assert!(COMPLETIONS.iter().any(|(c, _)| *c == "automation"));
        assert!(!COMPLETIONS.iter().any(|(c, _)| *c == "schedule"));
        assert!(HELP_LINES
            .iter()
            .any(|(c, _)| c.starts_with("/automation [task]")));
        assert!(!HELP_LINES.iter().any(|(c, _)| c.contains("/schedule")));
    }

    /// MTP must be discoverable everywhere a user looks: /help, the `/`
    /// completions, `--help`, and both command spellings.
    #[test]
    fn mtp_is_discoverable_on_every_surface() {
        assert!(HELP_LINES.iter().any(|(k, d)| k.starts_with("/mtp")
            && d.contains("multi-token prediction")
            && d.contains("--mtp")));
        assert!(completion_matches("mt").iter().any(|(k, _)| *k == "mtp"));
        assert!(crate::cli::usage().contains("--mtp <DEPTH|off|inherit>  multi-token prediction"));
        assert_eq!(parse("/mtp 3"), Some(Command::Mtp(Some("3".into()))));
        assert_eq!(parse("/speculation"), Some(Command::Mtp(None)));
    }

    #[test]
    fn stream_is_discoverable_on_every_surface() {
        assert!(HELP_LINES
            .iter()
            .any(|(k, d)| k.starts_with("/stream") && d.contains("--stream")));
        assert!(completion_matches("stre")
            .iter()
            .any(|(k, _)| *k == "stream"));
        assert_eq!(parse("/stream"), Some(Command::Stream(None)));
        assert_eq!(
            parse("/streaming on"),
            Some(Command::Stream(Some("on".into())))
        );
    }

    #[test]
    fn files_parses_with_its_alias_and_is_listed() {
        assert_eq!(parse("/files"), Some(Command::Files));
        assert_eq!(parse("/workspace files"), Some(Command::Files));
        assert_eq!(parse("/ws files"), Some(Command::Files));
        assert_eq!(parse("/workspace"), Some(Command::Workspace));
        assert_eq!(
            parse("/workspace send always"),
            Some(Command::WorkspaceSend(Some("always".into())))
        );
        assert_eq!(parse("/ws send"), Some(Command::WorkspaceSend(None)));
        assert!(HELP_LINES.iter().any(|(k, _)| *k == "/files"));
        assert!(completion_matches("fil").iter().any(|(k, _)| *k == "files"));
    }

    #[test]
    fn about_parses_and_is_listed() {
        assert_eq!(parse("/about"), Some(Command::About));
        assert_eq!(parse("/docs"), Some(Command::Docs));
        assert_eq!(parse("/version"), Some(Command::About));
        assert!(HELP_LINES.iter().any(|(k, _)| *k == "/about"));
        assert!(completion_matches("abo").iter().any(|(k, _)| *k == "about"));
    }

    #[test]
    fn plain_text_is_not_a_command() {
        assert_eq!(parse("write a snake game"), None);
        assert_eq!(parse("  spaced prompt"), None);
    }

    #[test]
    fn capability_commands_parse() {
        assert_eq!(parse("/skills"), Some(Command::Skills));
        assert_eq!(parse("/mcp"), Some(Command::Mcp));
        assert_eq!(parse("/cache"), Some(Command::Cache));
        assert_eq!(parse("/sessions"), Some(Command::Sessions(None)));
        assert_eq!(parse("/tools"), Some(Command::Tools));
        assert_eq!(parse("/workspace"), Some(Command::Workspace));
        assert_eq!(parse("/ws"), Some(Command::Workspace));
    }

    #[test]
    fn permissions_parses_and_legacy_spellings_teach() {
        // The consolidated surface (c5028): /permissions is THE level
        // command; bare reports, an argument sets.
        assert_eq!(parse("/permissions"), Some(Command::Permissions(None)));
        assert_eq!(
            parse("/permissions write"),
            Some(Command::Permissions(Some("write".into())))
        );
        assert_eq!(
            parse("/perms all"),
            Some(Command::Permissions(Some("all".into())))
        );
        assert_eq!(
            parse("/permission read"),
            Some(Command::Permissions(Some("read".into())))
        );
        // Legacy `/tools tier` keeps working (muscle memory) — same
        // consolidated dispatch, word-boundary split preserved.
        assert_eq!(parse("/tools tier"), Some(Command::Permissions(None)));
        assert_eq!(
            parse("/tools tier write"),
            Some(Command::Permissions(Some("write".into())))
        );
        // "tierx" is NOT the tier subcommand; junk after /tools stays the
        // plain modal (which the user can navigate out of), never a
        // silent level change.
        assert_eq!(parse("/tools tierx"), Some(Command::Tools));
        assert_eq!(parse("/tools something"), Some(Command::Tools));
        // The deleted /auto blanket's spellings open the REPORT (teach
        // where the knob went) — never a silent state change, never
        // "unknown command".
        assert_eq!(parse("/auto"), Some(Command::Permissions(None)));
        assert_eq!(parse("/approveall"), Some(Command::Permissions(None)));
        assert_eq!(parse("/autoapprove"), Some(Command::Permissions(None)));
    }

    #[test]
    fn queue_parses_text_and_bare_form_and_never_steals_slash_q() {
        assert_eq!(parse("/queue"), Some(Command::Queue(None)));
        assert_eq!(
            parse("/queue run the tests"),
            Some(Command::Queue(Some("run the tests".into())))
        );
        // A queued prompt may start with any word — no subcommands.
        assert_eq!(
            parse("/queue clear the cache dir"),
            Some(Command::Queue(Some("clear the cache dir".into())))
        );
        // `/q` stays the QUIT alias (pre-existing muscle memory).
        assert_eq!(parse("/q"), Some(Command::Quit));
    }

    #[test]
    fn goal_parses_status_text_and_stop_word() {
        assert_eq!(parse("/goal"), Some(Command::Goal(None)));
        assert_eq!(
            parse("/goal make the suite green"),
            Some(Command::Goal(Some("make the suite green".into())))
        );
        // The exact word "stop" is the cancel verb (dispatch decides);
        // a goal that STARTS with "stop" keeps its whole text.
        assert_eq!(
            parse("/goal stop"),
            Some(Command::Goal(Some("stop".into())))
        );
        assert_eq!(
            parse("/goal stop the flaky retries"),
            Some(Command::Goal(Some("stop the flaky retries".into())))
        );
    }

    #[test]
    fn commands_parse_with_args() {
        assert_eq!(parse("/help"), Some(Command::Help));
        assert_eq!(
            parse("/theme nord"),
            Some(Command::Theme(Some("nord".into())))
        );
        assert_eq!(parse("/theme"), Some(Command::Theme(None)));
        // `/animation` is DELIBERATELY not a command (2026-08-21): the
        // ambient-pane variants stay in the tree behind
        // `docs/backlog/proposed/ambient-run-animations.md`, but nothing
        // ships a way to launch them. This assertion is the lock — if a
        // parse arm comes back, it comes back on purpose.
        assert_eq!(
            parse("/animation"),
            Some(Command::Unknown("/animation".into()))
        );
        assert_eq!(
            parse("/steer focus on tests"),
            Some(Command::Steer("focus on tests".into()))
        );
        // `/session` is a spelling alias of `/sessions` (one command).
        assert_eq!(
            parse("/session abc-123"),
            Some(Command::Sessions(Some("abc-123".into())))
        );
        assert_eq!(
            parse("/sessions abc-123"),
            Some(Command::Sessions(Some("abc-123".into())))
        );
        assert_eq!(parse("/nope"), Some(Command::Unknown("/nope".into())));
        assert_eq!(parse("/CANCEL"), Some(Command::Cancel));
        // `/conclude` is a pure SURFACE for a gateway verb: the client sends
        // the command and nothing else. What the model is told, and how the
        // turn is then reported, are authored server-side so an operator gets
        // the same behaviour from the TUI, AbstractObserver or a bridge.
        assert_eq!(parse("/conclude"), Some(Command::Conclude(String::new())));
        assert_eq!(
            parse("/conclude just the table, skip the analysis"),
            Some(Command::Conclude(
                "just the table, skip the analysis".into()
            ))
        );
        assert_eq!(parse("/wrapup"), Some(Command::Conclude(String::new())));
    }

    #[test]
    fn help_and_completions_cover_every_command_exactly_once() {
        // Cycle-3 audit (item 5): three lanes appended commands
        // concurrently — pin that every new command surface appears in
        // BOTH teaching surfaces exactly once, every completion entry
        // parses to a real command, and no duplicates crept in.
        let completion_heads: Vec<&str> = COMPLETIONS.iter().map(|(c, _)| *c).collect();
        let help_heads: Vec<&str> = HELP_LINES.iter().map(|(k, _)| *k).collect();
        // Every completion candidate must parse as a KNOWN command (the
        // dropdown teaching an Unknown spelling would be a lie).
        for head in &completion_heads {
            let cmd = parse(&format!("/{head}")).expect("completion is a slash command");
            assert!(
                !matches!(cmd, Command::Unknown(_)),
                "/{head} from COMPLETIONS parses as Unknown"
            );
        }
        // No duplicate completion entries.
        let mut seen = std::collections::HashSet::new();
        for head in &completion_heads {
            assert!(seen.insert(*head), "duplicate completion entry: {head}");
        }
        // Every lane's new command appears in BOTH surfaces exactly once.
        for needle in [
            "queue",
            "goal",
            "gpu",
            "resources",
            "context",
            "redraw",
            "workspace",
            "entities",
            "task",
            "end",
            "focus",
            "permissions",
            "export",
            "attach",
            "status",
            "history",
            "voice",
            "speak",
            "dictate",
        ] {
            assert_eq!(
                completion_heads.iter().filter(|c| **c == needle).count(),
                1,
                "{needle} exactly once in COMPLETIONS"
            );
            assert_eq!(
                help_heads
                    .iter()
                    .filter(|k| {
                        // Help keys carry usage decoration ("/queue [text]").
                        k.trim_start_matches('/')
                            .split_whitespace()
                            .take(needle.split_whitespace().count())
                            .collect::<Vec<_>>()
                            .join(" ")
                            == needle
                    })
                    .count(),
                1,
                "{needle} exactly once in HELP_LINES"
            );
        }
        // And no duplicate help keys at all.
        let mut seen_help = std::collections::HashSet::new();
        for k in &help_heads {
            assert!(seen_help.insert(*k), "duplicate help line: {k}");
        }
    }

    #[test]
    fn export_parses_with_raw_rest() {
        // Token semantics (format word, --details, path) live in
        // `crate::export::parse_args` and are unit-tested there; parse
        // keeps the raw rest like /queue//goal//context.
        assert_eq!(parse("/export"), Some(Command::Export(None)));
        assert_eq!(
            parse("/export jsonl --details /tmp/t.jsonl"),
            Some(Command::Export(Some("jsonl --details /tmp/t.jsonl".into())))
        );
        assert_eq!(
            parse("/EXPORT md"),
            Some(Command::Export(Some("md".into()))),
            "head is case-insensitive, rest verbatim"
        );
    }

    #[test]
    fn attach_parses_with_raw_rest() {
        // Paths contain spaces — the rest stays verbatim; `clear` and
        // spelling expansion resolve at dispatch (the /export precedent).
        assert_eq!(parse("/attach"), Some(Command::Attach(None)));
        assert_eq!(
            parse("/attach ~/My Report.pdf"),
            Some(Command::Attach(Some("~/My Report.pdf".into())))
        );
        assert_eq!(
            parse("/attach clear"),
            Some(Command::Attach(Some("clear".into())))
        );
    }

    #[test]
    fn context_and_redraw_parse() {
        assert_eq!(parse("/context"), Some(Command::Context(None)));
        assert_eq!(
            parse("/context 262k"),
            Some(Command::Context(Some("262k".into())))
        );
        assert_eq!(
            parse("/ctx off"),
            Some(Command::Context(Some("off".into())))
        );
        assert_eq!(parse("/redraw"), Some(Command::Redraw));
    }

    /// The server's budget-exhaustion remedy says "Raise the iteration
    /// budget". Before this command the only route was `--max-iterations` at
    /// LAUNCH — the operator had to quit and relaunch to follow advice they
    /// were just given mid-session.
    #[test]
    fn iterations_parses_report_set_and_clear() {
        assert_eq!(parse("/iterations"), Some(Command::Iterations(None)));
        assert_eq!(
            parse("/iterations 60"),
            Some(Command::Iterations(Some("60".into())))
        );
        assert_eq!(
            parse("/iters off"),
            Some(Command::Iterations(Some("off".into())))
        );
        // The rest is kept raw so the dispatcher owns validation and can
        // report the usage hint instead of the command vanishing as Unknown.
        assert_eq!(
            parse("/iterations lots"),
            Some(Command::Iterations(Some("lots".into())))
        );
    }

    #[test]
    fn gpu_toggle_parses() {
        assert_eq!(parse("/gpu"), Some(Command::Gpu));
        // Trailing junk still toggles (no argument surface to protect).
        assert_eq!(parse("/gpu on"), Some(Command::Gpu));
    }

    #[test]
    fn resources_parses_with_host_alias_and_models_stays_taken() {
        assert_eq!(parse("/resources"), Some(Command::Resources));
        assert_eq!(parse("/host"), Some(Command::Resources));
        // `/models` was ALREADY an alias of /model — the resources verb
        // must never steal it (muscle memory + the picker's own aliases).
        assert_eq!(parse("/models"), Some(Command::Model));
    }

    #[test]
    fn completion_matching_is_fuzzy_with_prefix_ranked_first() {
        // POLISH-1 / UX-14: `/wf` finds `/workflow` (subsequence).
        let hits: Vec<&str> = completion_matches("wf").iter().map(|(c, _)| *c).collect();
        assert!(hits.contains(&"workflow"), "wf → workflow: {hits:?}");
        // Prefix matches rank before fuzzy ones: "t" puts the t-prefixed
        // commands (theme/tools/task/…) ahead of mere-subsequence hits.
        let hits: Vec<&str> = completion_matches("t").iter().map(|(c, _)| *c).collect();
        let first_fuzzy = hits
            .iter()
            .position(|c| !c.starts_with('t'))
            .unwrap_or(hits.len());
        assert!(
            hits[..first_fuzzy].iter().all(|c| c.starts_with('t'))
                && hits[..first_fuzzy].len() >= 3,
            "prefix block first: {hits:?}"
        );
        // Subsequence matching still finds mid-word targets ("prm" →
        // permissions; the old multi-word "tt" example died with the
        // /tools tier completion row).
        let hits: Vec<&str> = completion_matches("prm").iter().map(|(c, _)| *c).collect();
        assert!(hits.contains(&"permissions"), "{hits:?}");
        // Empty query = the full table in table order.
        assert_eq!(completion_matches("").len(), COMPLETIONS.len());
        // No match = empty, never a panic.
        assert!(completion_matches("zzzz").is_empty());
        // Case-insensitive.
        assert!(completion_matches("WF")
            .iter()
            .any(|(c, _)| *c == "workflow"));
    }

    #[test]
    fn entity_commands_parse() {
        assert_eq!(parse("/entities"), Some(Command::Entities(None)));
        assert_eq!(
            parse("/entities castor"),
            Some(Command::Entities(Some("castor".into())))
        );
        assert_eq!(
            parse("/task castor look at the door logs"),
            Some(Command::Task {
                name: "castor".into(),
                title: "look at the door logs".into()
            })
        );
        assert_eq!(
            parse("/task castor"),
            Some(Command::Task {
                name: "castor".into(),
                title: String::new()
            }),
            "missing title parses; dispatch reports usage"
        );
        assert_eq!(
            parse("/end"),
            Some(Command::End {
                name: None,
                reason: String::new()
            })
        );
        assert_eq!(
            parse("/end castor thanks for the check"),
            Some(Command::End {
                name: Some("castor".into()),
                reason: "thanks for the check".into()
            })
        );
        assert_eq!(
            parse("/focus agent"),
            Some(Command::FocusSwitch("agent".into()))
        );
    }
}
