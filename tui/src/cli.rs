//! Command line: argument parsing, `login`, `doctor`, and shared options.

use crate::config;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Verifier rounds when review is on.
pub const DEFAULT_REVIEW_ROUNDS: u32 = 3;

/// `#[WARNING:TIMEOUT]` — `exec`'s wall-clock safeguard, 7200s (2h).
///
/// Source of the number: ADR-0014 §2 sets 7200s as the per-effect
/// orchestrated default and states these defaults "do not impose any maximum
/// duration on a workflow/run". ADR-0027 §2 forbids low defaults on
/// correctness-critical paths and prefers "no client-side timeout … or a very
/// high safeguard (e.g., 2h)"; §3 allows timeouts only as explicit,
/// documented, auditable safeguards.
///
/// This replaced a 900s default that abandoned any genuinely complex build
/// after 15 minutes. `--timeout 0` disables the safeguard outright, for runs
/// that should never be interrupted by this client.
pub const DEFAULT_EXEC_TIMEOUT_SECS: u64 = 7200;

/// Verifier-before-conclude is ON unless the operator says otherwise.
///
/// Aimed at premature completion: before a tool-call-free response is
/// accepted as final, a strict verifier re-reads the transcript and can force
/// more tool calls. On by default because a confidently wrong "done" costs
/// the user more than the extra call costs.
///
/// Costs one extra verifier LLM call per candidate final answer. Reach is
/// limited: see `run_input::StartOpts::review_mode`. Not sent for memact,
/// which has no review nodes.
pub const DEFAULT_REVIEW_MODE: bool = true;

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub subcommand: Option<String>,
    pub prompt: Option<String>,
    pub gateway: Option<String>,
    pub token: Option<String>,
    /// `login --account <name>`: sign in with the account a person types in
    /// the gateway console's sign-in form (its id or display name) and its
    /// password.
    pub account: Option<String>,
    /// `login --password <value>` (scripts); otherwise the password is asked
    /// on the terminal without echo. Never printed.
    pub password: Option<String>,
    pub session: Option<String>,
    /// `--resume` — reopen the gateway's NEWEST session instead of
    /// starting fresh (operator ruling 2026-07-26: launch starts a NEW
    /// session by default; continuity is explicit, via this flag,
    /// `--session`, or the in-app `/sessions` board). The gateway answers
    /// which session is newest — this client keeps no list of its own.
    pub resume: bool,
    pub workflow: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub workspace: Option<String>,
    pub no_workspace: bool,
    /// `--no-project-context` — do NOT inject the workspace's `AGENTS.md`
    /// into the agent's system prompt. Injection is the default (parity with
    /// on by default); this opts a scripted run out when
    /// it needs a byte-exact prompt independent of the repo's files.
    pub no_project_context: bool,
    /// `--review` / `--no-review` — verifier-before-conclude posture
    /// (`_runtime.review_mode`). `None` = the client default (ON, matching
    /// on by default); `Some(false)` pins it off.
    pub review: Option<bool>,
    /// `--review-rounds <N>` — verifier round budget (default 3, as
    /// abstractcode uses). 0 leaves the loop's own default.
    pub review_rounds: u32,
    pub workspace_mode: Option<String>,
    pub theme: Option<String>,
    pub max_iterations: u32,
    /// `--max-iterations` was given on THIS command line (vs the built-in
    /// default). Only an explicit budget rides `_limits` — see `run_input.rs`.
    pub max_iterations_explicit: bool,
    /// Operator-declared model context window in tokens (CTX-0);
    /// 0 = not declared. Session-scoped; `/context` persists.
    pub max_tokens: u64,
    /// Prior turns replayed in full detail at boot (0 disables).
    pub replay_turns: usize,
    /// `--reasoning <none|minimal|low|medium|high|xhigh|auto>` — reasoning
    /// effort override for the session route (first-citizen directive).
    /// Validated at parse; empty = gateway default.
    pub reasoning: Option<String>,
    pub mtp: Option<String>,
    /// `--stream <on|off|default>` — stream replies as they are written
    /// (contract S). Interactive: seeds the session (`/stream` changes and
    /// saves it). `exec`: the flag alone decides — the saved preference is
    /// not consulted for scripted runs — and `on` prints the reply to
    /// stdout as it arrives. `None` = not given.
    pub stream: Option<crate::streaming::StreamReplies>,
    /// `--ungated` — run a gating-capable workflow (the multi-agent
    /// coder) unattended, skipping its human-approval pauses
    /// (`gating_mode=auto`). REFUSED unless `--permissions` is also set
    /// on the same command line: ungated + unattended is exactly when an
    /// unwatched tool could run, so the operator must choose the tool
    /// posture explicitly (never a silent default).
    pub ungated: bool,
    /// `--permissions <read|write|all>` — the tool-permission level for
    /// this invocation (validated at parse; c5028 consolidation). `None`
    /// = the persisted prefs level applies.
    pub permissions: Option<String>,
    /// `--require-approval <name[,name]>` — per-tool ask pins for this
    /// invocation (repeatable, accumulated). In headless exec an
    /// ask-pinned tool DENIES (no interactive user); the TUI prompts.
    pub require_approval: Vec<String>,
    /// `exec --attach <path>` — files uploaded to the gateway before the
    /// run starts, riding as `context.attachments` (repeatable). Any
    /// failure exits 1 BEFORE `runs/start` — nothing spent.
    pub attach: Vec<String>,
    /// `exec --param KEY=VALUE` — extra `input_data` keys for workflow input
    /// pins (repeatable). Deterministic orchestration needs parameterizable
    /// pins: the ralph loop's `verify_command`/`max_steps_per_cycle` are
    /// declared start pins the client previously had no way to reach (the
    /// Python client has had `--param` all along). Values parse as JSON
    /// scalars when they look like one (numbers, booleans), else ride as
    /// strings. Reserved keys the client owns (prompt, workspace_root, …)
    /// are refused at parse rather than silently clobbered.
    pub params: Vec<(String, String)>,
    pub timeout_secs: u64,
    /// `--no-prompt-cache` — opt this run OUT of the runtime's prompt-cache
    /// prepare/reuse lane (`_runtime.prompt_cache = false`). Absent = the
    /// gateway/runtime default (on), byte-parity for every existing caller.
    /// Exists so a single gateway can serve an A/B measurement: the cached
    /// and uncached lanes differ only by this key.
    pub no_prompt_cache: bool,
    /// `--animation <on|off>` — the launch animation, PERSISTED. `None`
    /// = leave the saved preference alone (default: on). The engine's own
    /// boot gate still applies on top: no tty, `NO_COLOR`, `TERM=dumb` or
    /// `ABSTRACTTUI_NO_SPLASH` skip it regardless of this.
    pub animation: Option<bool>,
    /// `--voice-python <PATH>` — the Python with AbstractVoice that plays
    /// replies and records dictation on this computer (default: the one
    /// next to the installed `abstractgateway`, else `python3`).
    pub voice_python: Option<String>,
    pub show_caps: bool,
    pub show_help: bool,
    pub show_version: bool,
}

pub fn usage() -> String {
    // Every default printed below comes from the constant the code uses —
    // a literal here drifted once (`--replay-turns` said 20 while the code
    // used 5); `tests::help_defaults_come_from_the_constants` pins it.
    let replay_default = crate::runner::REHYDRATE_DEFAULT_TURNS;
    let review_rounds_default = DEFAULT_REVIEW_ROUNDS;
    let timeout_default = DEFAULT_EXEC_TIMEOUT_SECS;
    let timeout_hours = DEFAULT_EXEC_TIMEOUT_SECS / 3600;
    format!(
        r#"abstractcode {VERSION} — AbstractCode on AbstractTUI (gateway client)

USAGE:
  abstractcode [OPTIONS]                    launch the TUI
  abstractcode exec "<prompt>" [OPTIONS]    headless one-shot run (prints events)
  abstractcode login --account <name>       sign in with an account and its password
  abstractcode login --token <TOKEN>        sign in with a gateway token
  abstractcode logout                       remove the saved sign-in (ends a session)
  abstractcode doctor [OPTIONS]             diagnose the gateway connection
  abstractcode --caps                       print the terminal capability report

OPTIONS:
  --gateway-url <URL>     gateway base url; --gateway is an alias (default:
                          the saved login, else the local gateway pointer
                          ~/.abstractframework/gateway.json, else
                          http://127.0.0.1:8080)
  --token <TOKEN>         bearer token (default: ABSTRACTCODE_GATEWAY_TOKEN, a
                          token handed to this launch; else the saved sign-in,
                          when the gateway URL is the one it was saved for;
                          else this computer's gateway, for the local gateway
                          pointer's URL; else ABSTRACTGATEWAY_AUTH_TOKEN /
                          ABSTRACTFLOW_GATEWAY_AUTH_TOKEN, a token variable
                          left in the shell)
  --account <NAME>        login: the account, as typed in the gateway
                          console's sign-in form (its id or display name);
                          its password is then asked without echo
  --password <VALUE>      login --account: the password, for scripts (on a
                          command line other users of this computer can see
                          it; prefer the prompt)
  --session <ID>          durable session id (default: a fresh session)
  --resume                reopen the gateway's newest session (also: --continue)
  --reasoning <LEVEL>     reasoning effort: none|minimal|low|medium|high|xhigh|auto
  --mtp <DEPTH|off|inherit>  multi-token prediction (MTP) draft depth for runs;
                          needs native support on the selected host (/mtp in
                          the app shows what the model supports)
  --stream <on|off|default>  stream replies as the model writes them (default:
                          your /stream choice, else the gateway's default);
                          exec: `on` prints the reply to stdout live
  --ungated               run a gating-capable workflow unattended (skips its
                          human approval pauses); requires --permissions
  --workflow <B[:F]>      agent workflow bundle[:flow], or `default` for the
                          gateway's default (default: your /workflow choice,
                          else the gateway default)
  --provider <NAME>       provider override (default: gateway defaults)
  --model <NAME>          model override
  --workspace <PATH>      workspace root for tools; always sent when given
                          (default: the current directory, sent only when the
                          gateway is on this machine or prefs
                          send_local_workspace is `always`; otherwise the agent
                          works in a gateway-side session folder)
  --no-workspace          do not send a workspace root
  --no-project-context    do not inject the workspace AGENTS.md into the
                          agent system prompt (injected by default)
  --no-prompt-cache       opt this run out of the runtime prompt cache
                          (_runtime.prompt_cache=false); default: server truth
  --review / --no-review  verifier-before-conclude: before accepting a
                          tool-call-free response as final, a strict
                          verifier re-reads the transcript and can force
                          more tool calls (default: on; /review toggles)
  --review-rounds <N>     verifier round budget (default {review_rounds_default})
  --workspace-mode <M>    workspace access mode: workspace_only |
                          workspace_or_allowed | all_except_ignored
                          (default: server-managed; /workspace edits + persists)
  --voice-python <PATH>   the Python with AbstractVoice that plays spoken
                          replies and records dictation on this computer
                          (default: the one next to the installed
                          abstractgateway, else python3)
  --theme <ID>            start theme (26 built-in; /theme lists them)
  --animation <on|off>    the launch animation (default: on) — SAVED to
                          prefs.json, so `--animation off` once disables it
                          for good. Also skipped, without the flag, when
                          stdout is not a tty, NO_COLOR or TERM=dumb is set,
                          or ABSTRACTTUI_NO_SPLASH is set.
  --max-iterations <N>    ask the server for a specific iteration budget
                          (default: the server's own — this client sets none)
  --max-tokens <N>        declare the model's context window in tokens
                          (e.g. 262144 or 262k) — drives the ctx N/M (%)
                          meter and rides runs as _limits.max_tokens;
                          /context <tokens> sets + persists it
                          (aliases: --context, --context-window)
  --replay-turns <N>      prior turns replayed in full at boot (default: {replay_default}; 0 disables)
  --permissions <LEVEL>   tool permissions for this invocation: read | write | all
                          (all = every tool auto-approves; per-tool 'ask' pins and
                          gateway-disabled tools still gate)
  --require-approval <T>  gate these tools regardless of level (comma-separated,
                          repeatable); headless exec DENIES them, the TUI prompts
  --attach <PATH>         exec: attach a file to the prompt (repeatable; uploads
                          to the gateway before the run starts, exits 1 on failure)
  --param <K=V>           exec: extra input_data key for a workflow input pin
                          (repeatable; numbers/booleans parse, else string —
                          e.g. --param verify_command='node --check game.js'
                          --param max_steps_per_cycle=16)
  --timeout <SECS>        exec: wall-clock safeguard, 0 = none (default:
                          {timeout_default} = {timeout_hours}h — a complex agentic run may take
                          hours, so this is a safeguard, not a performance knob)
  -h, --help              this help
  -V, --version           version

CONFIG (prefs.json — the TUI writes it; headless `exec` reads the SAME file):
  tool_approval.accepted_tier   read | write | all — tool batches at-or-below
                                auto-approve; above it the TUI prompts and
                                exec DENIES (naming the rule). /permissions.
  tool_approval.overrides       {{"tool_name": "auto"|"ask"}} per-tool pins.
  workspace_mode                access mode sent by `exec` runs.
  workspace_allowed             extra allowlisted roots sent by `exec` runs as
                                workspace_allowed_paths (the interactive
                                terminal uses /workspace instead).
  send_local_workspace          auto | always | never — whether this folder is
                                sent as the workspace root (auto: only when the
                                gateway is on this machine; /workspace send).
  speculation                   MTP request: absent = inherit, false = off, or
                                a native_mtp depth object (/mtp, --mtp).
  animation                     launch animation on/off (--animation).
  stream_replies                gateway_default | on | off (/stream) — the TUI's
                                "Stream replies" setting; exec uses --stream only.
  context_window                operator-declared model context window in
                                tokens (/context; 0 = undeclared) — drives
                                the footer's ctx used/window (%) meter.
  The gateway enforces workspace policy server-side; it may clamp client
  paths to operator-controlled roots.

ENVIRONMENT:
  ABSTRACTCODE_GATEWAY_URL / ABSTRACTFLOW_GATEWAY_URL / ABSTRACTGATEWAY_URL
      legacy aliases of --gateway-url (the flag wins; first set wins; beats
      the login store)
  ABSTRACTCODE_GATEWAY_TOKEN / ABSTRACTGATEWAY_AUTH_TOKEN / ABSTRACTFLOW_GATEWAY_AUTH_TOKEN
      legacy aliases of --token. ABSTRACTCODE_GATEWAY_TOKEN is a token handed to this
      launch: it wins over the saved sign-in. The other two are a token
      variable left in the shell (legacy): the saved sign-in and this
      computer's gateway win over them.
      Order: --token > ABSTRACTCODE_GATEWAY_TOKEN > saved sign-in >
      this computer's gateway > ABSTRACTGATEWAY_AUTH_TOKEN /
      ABSTRACTFLOW_GATEWAY_AUTH_TOKEN > none.
      The saved sign-in goes only to the URL it was saved for; saved without
      a URL, only to the pointer's or the default URL. This computer's
      gateway (<its data folder>/auth/local-terminal.json, named by the local
      gateway pointer) is used only for the pointer's URL. `login --token`
      reads all three variables before the saved sign-in.
  ABSTRACTCODE_GATEWAY_CONNECTION_FILE   login store path (default ~/.abstractcode/gateway.json)
  ABSTRACTCODE_PREFS_FILE            preferences path (default ~/.abstractcode/prefs.json)
  ABSTRACTTUI_THEME                      start theme

On the gateway's own computer, under the gateway's account, a plain
`abstractcode` works with no sign-in: this computer's gateway signs it in.
`login` chooses another sign-in, or a remote gateway: `--account` (a
password, asked without echo; the session the gateway grants is saved) or
`--token` (the flag or one of the three variables; it never prompts). Both
are checked, then saved to the login store: ~/.abstractcode/gateway.json
(0600). It saves a gateway URL only when you give one (flag or env): a URL
found through the gateway pointer is not saved, so the client keeps
following the pointer. `logout` removes the saved sign-in (and ends a
session on the gateway it was saved for); this computer's gateway then
applies again. A plain http:// address to another computer gets a one-line
warning before a password or token is sent; redirects are never followed.
"#
    )
}

pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut args = Args {
        max_iterations: 0,
        // The verifier round budget; see DEFAULT_REVIEW_ROUNDS.
        review_rounds: DEFAULT_REVIEW_ROUNDS,
        replay_turns: crate::runner::REHYDRATE_DEFAULT_TURNS,
        // #[WARNING:TIMEOUT] exec wall-clock safeguard. ADR-0027 §2 forbids
        // low defaults on correctness-critical paths and prefers none or a
        // very high safeguard; ADR-0014 sets 7200s per effect and states that
        // defaults impose NO maximum duration on a run. The old 900s default
        // gave up on any genuinely complex build — a coding agent can work for
        // an hour — and the abandoned run kept burning tokens server-side.
        // `--timeout 0` disables the safeguard entirely.
        timeout_secs: DEFAULT_EXEC_TIMEOUT_SECS,
        ..Args::default()
    };
    let mut i = 0;
    let mut positionals: Vec<String> = Vec::new();
    while i < argv.len() {
        let a = argv[i].as_str();
        let mut take = |name: &str| -> Result<String, String> {
            i += 1;
            argv.get(i)
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a {
            "-h" | "--help" => args.show_help = true,
            "-V" | "--version" => args.show_version = true,
            "--caps" => args.show_caps = true,
            "--gateway" | "--gateway-url" => args.gateway = Some(take(a)?),
            "--token" => args.token = Some(take(a)?),
            "--account" => args.account = Some(take(a)?),
            "--password" => args.password = Some(take(a)?),
            "--session" => args.session = Some(take(a)?),
            "--resume" | "--continue" => args.resume = true,
            "--ungated" | "--no-gate" | "--auto" => args.ungated = true,
            "--reasoning" | "--thinking" => {
                let v = take(a)?.trim().to_ascii_lowercase();
                if !crate::config::valid_reasoning_level(&v) {
                    return Err(format!(
                        "--reasoning takes none|minimal|low|medium|high|xhigh|auto (got {v:?})"
                    ));
                }
                args.reasoning = Some(v);
            }
            "--mtp" => {
                let value = take(a)?;
                crate::speculation::parse(&value)?;
                args.mtp = Some(value);
            }
            "--stream" | "--streaming" => {
                let value = take(a)?;
                args.stream = Some(
                    crate::streaming::StreamReplies::parse(&value).ok_or_else(|| {
                        format!("--stream takes on | off | default (got {value:?})")
                    })?,
                );
            }
            "--workflow" | "--agent" => args.workflow = Some(take(a)?),
            "--provider" => args.provider = Some(take(a)?),
            "--model" => args.model = Some(take(a)?),
            "--workspace" => args.workspace = Some(take(a)?),
            "--no-workspace" => args.no_workspace = true,
            "--no-project-context" => args.no_project_context = true,
            "--no-prompt-cache" => args.no_prompt_cache = true,
            "--voice-python" => args.voice_python = Some(take(a)?),
            "--review" => args.review = Some(true),
            "--no-review" => args.review = Some(false),
            "--review-rounds" => {
                args.review_rounds = take(a)?
                    .parse()
                    .map_err(|_| "--review-rounds needs a number".to_string())?
            }
            "--workspace-mode" => args.workspace_mode = Some(take(a)?),
            "--theme" => args.theme = Some(take(a)?),
            "--animation" => {
                let v = take(a)?;
                args.animation = Some(match v.trim().to_ascii_lowercase().as_str() {
                    "on" | "true" | "yes" | "1" => true,
                    "off" | "false" | "no" | "0" => false,
                    _ => return Err(format!("--animation takes on|off (got {v:?})")),
                });
            }
            "--max-iterations" => {
                let v = take(a)?;
                args.max_iterations = v
                    .parse::<u32>()
                    .map_err(|_| format!("--max-iterations: not a number: {v}"))?;
                args.max_iterations_explicit = true;
            }
            "--max-tokens" | "--context" | "--context-window" => {
                let v = take(a)?;
                args.max_tokens = crate::config::parse_token_count(&v)
                    .ok_or_else(|| format!("{a}: not a token count: {v} (try 262144 or 262k)"))?;
            }
            "--replay-turns" => {
                let v = take(a)?;
                args.replay_turns = v
                    .parse::<usize>()
                    .map_err(|_| format!("--replay-turns: not a number: {v}"))?
                    .min(100);
            }
            "--permissions" | "--permission" => {
                let v = take(a)?;
                if crate::tool_policy::Tier::parse(&v).is_none() {
                    return Err(format!(
                        "--permissions: unknown level {v:?} — expected read, write, or all"
                    ));
                }
                args.permissions = Some(v);
            }
            "--param" => {
                let v = take(a)?;
                let (k, val) = v
                    .split_once('=')
                    .ok_or_else(|| format!("--param: expected KEY=VALUE, got {v}"))?;
                let k = k.trim();
                const RESERVED: [&str; 8] = [
                    "prompt",
                    "workspace_root",
                    "workspace_access_mode",
                    "gating_mode",
                    "provider",
                    "model",
                    "use_session_history",
                    "max_iterations",
                ];
                if k.is_empty() {
                    return Err("--param: empty key".into());
                }
                if RESERVED.contains(&k) {
                    return Err(format!(
                        "--param: '{k}' is client-owned (set it with its dedicated flag)"
                    ));
                }
                args.params.push((k.to_string(), val.to_string()));
            }
            "--require-approval" => {
                let v = take(a)?;
                args.require_approval.extend(
                    v.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                );
            }
            "--attach" => args.attach.push(take(a)?),
            // Removed spellings TEACH the replacement (hard error, never
            // a silent alias: the semantics changed — the level persists
            // pins, where the old flag silently bypassed them).
            "--approve-all" | "--auto-approve" => {
                return Err(
                    "--approve-all was removed — use --permissions all (per-tool 'ask' \
                     pins still gate; --require-approval <names> adds gates)"
                        .to_string(),
                );
            }
            "--timeout" => {
                let v = take(a)?;
                args.timeout_secs = v
                    .parse::<u64>()
                    .map_err(|_| format!("--timeout: not a number: {v}"))?;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other} (see --help)"));
            }
            other => positionals.push(other.to_string()),
        }
        i += 1;
    }
    let mut positionals = positionals.into_iter();
    if let Some(first) = positionals.next() {
        match first.as_str() {
            "exec" | "login" | "logout" | "doctor" => {
                args.subcommand = Some(first);
                args.prompt = positionals.next();
            }
            other => {
                return Err(format!(
                    "unknown subcommand {other} (expected exec, login, logout, or doctor)"
                ));
            }
        }
    }
    if positionals.next().is_some() {
        return Err("too many positional arguments".into());
    }
    Ok(args)
}

/// Split `bundle[:flow]` into (bundle, flow?).
/// `--workflow default` (or `@default`): run the gateway's default agent
/// workflow (§D) — the gateway decides, exactly like a fresh install.
pub fn is_gateway_default_ref(raw: &str) -> bool {
    let t = raw.trim();
    t.eq_ignore_ascii_case("default") || t == crate::discovery::GATEWAY_DEFAULT_SENTINEL
}

/// A `--workflow` value as the `(bundle, flow)` preference pair;
/// `(None, None)` = the gateway default.
pub fn workflow_ref_preference(raw: &str) -> (Option<String>, Option<String>) {
    if is_gateway_default_ref(raw) {
        return (None, None);
    }
    let (b, f) = split_workflow_ref(raw);
    (Some(b), f)
}

pub fn split_workflow_ref(raw: &str) -> (String, Option<String>) {
    match raw.split_once(':') {
        Some((b, f)) if !f.trim().is_empty() => (b.trim().to_string(), Some(f.trim().to_string())),
        _ => (raw.trim().to_string(), None),
    }
}

// ---------------------------------------------------------------------------
// login / doctor
// ---------------------------------------------------------------------------

pub fn login(args: &Args) -> i32 {
    let url = config::resolve_gateway_url(args.gateway.as_deref());
    if let Some(w) = &url.warning {
        eprintln!("note: {w}");
    }
    if let Some(account) = args.account.as_deref().map(str::trim) {
        if account.is_empty() {
            eprintln!("✗ --account needs the account's name");
            return 2;
        }
        if args.token.is_some() {
            eprintln!("✗ login takes --account (with its password) or --token, not both");
            return 2;
        }
        return login_with_password(args, &url, account);
    }
    // `login` saves what it is handed (flag, then env), so a token from the
    // environment replaces a stale saved one; the saved token is verified
    // again only for the URL it was saved for (config::resolve_login_token).
    let (token, token_source) = config::resolve_login_token(args.token.as_deref(), &url);
    if token.is_none() {
        // Nothing handed, and a session saved for this gateway: check it again.
        if let Some((session, config::TokenSource::Session { account, .. })) =
            config::saved_sign_in(&url)
        {
            let client = crate::gateway::GatewayClient::with_credential(&url.value, Some(session));
            return match client.ping() {
                Ok(_) => {
                    println!(
                        "✓ signed in to {} as {account} (the saved session; ping ok)",
                        url.value
                    );
                    0
                }
                Err(e) if crate::signin::refuses_credential(&e) => {
                    eprintln!(
                        "✗ the sign-in saved for {account} has ended: {}",
                        crate::signin::account_login_command(url.url_to_save(), Some(&account))
                    );
                    1
                }
                Err(e) => {
                    eprintln!("✗ gateway at {}: {e}", url.value);
                    2
                }
            };
        }
    }
    if token.is_some() {
        warn_if_unencrypted(&url.value);
    }
    let client = crate::gateway::GatewayClient::new(&url.value, token.as_deref());
    match client.ping() {
        Ok(_) => match config::write_login(url.url_to_save(), token.as_deref()) {
            Ok(path) => {
                if token.is_some() {
                    println!("✓ authenticated against {} (ping ok)", url.value);
                } else {
                    // No token was sent (none was handed, and a saved one belongs to
                    // another gateway): the gateway answered without asking for one.
                    println!(
                        "✓ {} answered without asking for a token (ping ok); saved without a token",
                        url.value
                    );
                }
                println!("✓ saved to {} (0600)", path.display());
                print_url_note(&url);
                0
            }
            Err(e) => {
                eprintln!("✗ verified but could not save login: {e}");
                1
            }
        },
        Err(e) => {
            eprintln!("✗ gateway at {} refused: {e}", url.value);
            if crate::signin::refuses_credential(&e) {
                eprintln!(
                    "  Nothing saved: {}.",
                    crate::signin::refused_why(&token_source)
                );
            } else {
                eprintln!("  Nothing saved. Is the gateway running?");
            }
            if e.status.is_none() {
                2
            } else {
                1
            }
        }
    }
}

/// One line when a sign-in is about to travel unencrypted to another
/// computer: plain `http://` to a host that is not this computer's loopback.
fn warn_if_unencrypted(url: &str) {
    if let Some(host) = unencrypted_host(url) {
        eprintln!(
            "note: this sign-in travels unencrypted on the network to {host}; an https:// address protects it."
        );
    }
}

/// The host a sign-in to `url` would reach unencrypted, if any.
pub(crate) fn unencrypted_host(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("http://")?;
    if crate::workspace_files::is_loopback_url(url) {
        return None;
    }
    Some(
        rest.split(['/', '?', '#'])
            .next()
            .unwrap_or(rest)
            .to_string(),
    )
}

/// What `login` says about the URL it saved, or did not.
fn print_url_note(url: &config::Resolved) {
    if url.url_to_save().is_none() {
        println!(
            "  the URL is not saved: it came from the {}, which keeps being followed \
             (pass --gateway-url to pin one)",
            if url.origin == config::UrlOrigin::Pointer {
                "local gateway pointer"
            } else {
                "built-in default"
            }
        );
    }
    if url.source.starts_with("env") {
        println!("  note: a gateway URL in the environment overrides the saved login when set (doctor shows which source wins).");
    }
}

/// `login --account <name>`: the password (the flag, else asked without
/// echo), a "remember me" sign-in at `POST /session/login`, a check that
/// the session it handed over is accepted, then the session saved (0600).
/// The gateway answers a password sign-in in one step: there is no second
/// factor to ask for.
fn login_with_password(args: &Args, url: &config::Resolved, account: &str) -> i32 {
    warn_if_unencrypted(&url.value);
    let password = match args.password.clone() {
        Some(p) => p,
        None => {
            match crate::password_prompt::ask(&format!("Password for {account} at {}: ", url.value))
            {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("✗ {e}");
                    return 2;
                }
            }
        }
    };
    if password.is_empty() {
        eprintln!("✗ no password given; nothing saved");
        return 2;
    }
    let anon = crate::gateway::GatewayClient::new(&url.value, None);
    let grant = match anon.session_login(account, &password) {
        Ok(g) => g,
        Err(e) => {
            match e.status {
                Some(_) => eprintln!("✗ {} did not sign {account} in: {}", url.value, e.message),
                None => eprintln!("✗ gateway at {}: {e}", url.value),
            }
            if e.status == Some(409) {
                eprintln!(
                    "  Sign in with a token instead: {}",
                    crate::signin::login_command(url.url_to_save())
                );
            }
            eprintln!("  Nothing saved.");
            return if e.status.is_none() { 2 } else { 1 };
        }
    };
    let session = crate::gateway::Credential::Session {
        session: grant.session.clone(),
        csrf: grant.csrf.clone(),
    };
    if let Err(e) = crate::gateway::GatewayClient::with_credential(&url.value, Some(session)).ping()
    {
        eprintln!(
            "✗ {} signed {} in but refused the session it handed over: {e}. Nothing saved.",
            url.value, grant.user_id
        );
        return 1;
    }
    match config::write_session_login(url.url_to_save(), &grant) {
        Ok(path) => {
            let until = grant
                .expires_at
                .as_deref()
                .map(|t| format!(", until {t}"))
                .unwrap_or_default();
            println!("✓ signed in to {} as {}{until}", url.value, grant.user_id);
            println!("✓ saved to {} (0600)", path.display());
            print_url_note(url);
            0
        }
        Err(e) => {
            eprintln!("✗ signed in but could not save the sign-in: {e}");
            1
        }
    }
}

/// `abstractcode logout`: end a saved session on the gateway it is for,
/// remove the saved sign-in, and say what signs this client in now.
pub fn logout(args: &Args) -> i32 {
    // A session is ended on the gateway it was saved for, whatever URL this
    // command was given.
    if let Some((credential, account, at)) = config::saved_session_and_its_gateway() {
        let client = crate::gateway::GatewayClient::with_credential(&at, Some(credential));
        match client.session_logout() {
            Ok(true) => println!("✓ the session of {account} is ended on {at}"),
            Ok(false) => println!("✓ {at} had already ended the session of {account}"),
            Err(e) => println!(
                "  the session of {account} could not be ended on {at} ({e}); it ends on its own when its time is up"
            ),
        }
    }
    let path = match config::write_login(None, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("✗ could not remove the saved sign-in: {e}");
            return 1;
        }
    };
    println!("✓ the saved sign-in is removed ({})", path.display());
    let now = config::resolve_gateway_url(args.gateway.as_deref());
    match config::local_credential(&now) {
        Ok(local) => {
            println!(
            "  On this computer, abstractcode now signs in through this computer's gateway, as {}.",
            if local.user_id.is_empty() { "its account" } else { &local.user_id }
        )
        }
        Err(why) => println!(
            "  abstractcode is not signed in to {} until you run `abstractcode login` ({why}).",
            now.value
        ),
    }
    0
}

pub fn doctor(args: &Args) -> i32 {
    let url = config::resolve_gateway_url(args.gateway.as_deref());
    let (credential, token_source, local_note) =
        config::resolve_gateway_token_noted(args.token.as_deref(), &url);
    println!("abstractcode ⇄ gateway doctor");
    println!("  URL:   {}   (source: {})", url.value, url.source);
    if let Some(w) = &url.warning {
        println!("  note:  {w}");
    }
    println!(
        "  Token: {}   (source: {})",
        if credential.is_some() {
            "present"
        } else {
            "none"
        },
        token_source.label()
    );
    if let Some(why) = &local_note {
        println!("  This computer's gateway: not used ({why})");
    }

    // 1) Reachability (no auth): any HTTP response = server up.
    let anon = crate::gateway::GatewayClient::new(&url.value, None);
    let reachable = match anon.ping() {
        Ok(_) => {
            println!("  [1/3] reachability   ✓ server up (no auth required)");
            true
        }
        Err(e) if e.status.is_some() => {
            println!("  [1/3] reachability   ✓ server up (auth enforced)");
            true
        }
        Err(e) => {
            println!("  [1/3] reachability   ✗ {e}");
            false
        }
    };
    if !reachable {
        println!(
            "Result: UNREACHABLE — start one with `abstractgateway serve` or fix the URL (login)."
        );
        return 2;
    }

    // 2) Authentication.
    let client = crate::gateway::GatewayClient::with_credential(&url.value, credential);
    let auth_ok = match client.ping() {
        Ok(_) => {
            println!("  [2/3] authentication ✓ ping ok");
            true
        }
        Err(e) if crate::signin::refuses_credential(&e) => {
            println!(
                "  [2/3] authentication ✗ {e} ({}) — run `abstractcode login`",
                crate::signin::refused_why(&token_source)
            );
            false
        }
        Err(e) => {
            println!("  [2/3] authentication ✗ {e} — run `abstractcode login`");
            false
        }
    };

    // 3) Agent workflow catalog.
    let mut catalog_ok = false;
    if auth_ok {
        match client.list_bundles() {
            Ok(v) => {
                let flows = crate::discovery::agent_workflows_from_bundles(&v);
                // An empty agent catalog is DEGRADED, not healthy: the TUI
                // cannot start a run without an agent.v1 entrypoint.
                catalog_ok = !flows.is_empty();
                let names: Vec<String> = flows
                    .iter()
                    .map(|w| format!("{}:{}", w.bundle_id, w.flow_id))
                    .collect();
                if flows.is_empty() {
                    println!("  [3/3] catalog        ✗ no agent workflows (abstractcode.agent.v1) — install the basic-agent bundle on the gateway");
                } else {
                    println!(
                        "  [3/3] catalog        ✓ {} agent workflow(s): {}",
                        flows.len(),
                        names.join(", ")
                    );
                }
            }
            Err(e) => println!("  [3/3] catalog        ✗ {e}"),
        }
    } else {
        println!("  [3/3] catalog        - skipped (authentication failed)");
    }

    let healthy = auth_ok && catalog_ok;
    println!("Result: {}", if healthy { "HEALTHY" } else { "DEGRADED" });
    if healthy {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_http_sign_in_is_unencrypted_only_to_another_computer() {
        assert_eq!(
            unencrypted_host("http://192.0.2.1:9/").as_deref(),
            Some("192.0.2.1:9")
        );
        assert_eq!(
            unencrypted_host("http://gw.lan:8080").as_deref(),
            Some("gw.lan:8080")
        );
        for safe in [
            "https://gw.example.com",
            "http://127.0.0.1:8080",
            "http://localhost:8080",
            "http://[::1]:8080",
        ] {
            assert_eq!(unencrypted_host(safe), None, "{safe}");
        }
    }

    #[test]
    fn parse_defaults_and_flags() {
        let args = parse(&[]).unwrap();
        assert!(args.subcommand.is_none());
        // No client-side budget: absent `--max-iterations`, this client says
        // nothing and the SERVER's default applies — the same one every other
        // client gets (operator ruling 2026-08-21).
        assert_eq!(args.max_iterations, 0);
        assert!(!args.max_iterations_explicit);
        assert_eq!(args.max_tokens, 0, "window undeclared by default");
        assert_eq!(
            args.timeout_secs, 7200,
            "ADR-0014 §2 / ADR-0027 §2: the exec safeguard is the framework's \
             2h default, never a low performance knob — a complex agentic run \
             can legitimately take hours"
        );

        let argv: Vec<String> = ["exec", "do things", "--permissions", "all", "--model", "m1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let args = parse(&argv).unwrap();
        assert_eq!(args.subcommand.as_deref(), Some("exec"));
        assert_eq!(args.prompt.as_deref(), Some("do things"));
        assert_eq!(args.permissions.as_deref(), Some("all"));
        assert_eq!(args.model.as_deref(), Some("m1"));
    }

    #[test]
    fn stream_flag_takes_three_words_and_refuses_junk() {
        use crate::streaming::StreamReplies;
        let p = |v: &str| parse(&["exec".into(), "go".into(), "--stream".into(), v.into()]);
        assert_eq!(p("on").unwrap().stream, Some(StreamReplies::On));
        assert_eq!(p("off").unwrap().stream, Some(StreamReplies::Off));
        assert_eq!(
            p("default").unwrap().stream,
            Some(StreamReplies::GatewayDefault)
        );
        assert!(p("loud")
            .unwrap_err()
            .contains("--stream takes on | off | default"));
        assert_eq!(parse(&[]).unwrap().stream, None);
        assert!(usage().contains("--stream <on|off|default>"));
    }

    /// One flag name for "where is the gateway" across every app and TUI
    /// (wave-2 decision): `--gateway-url` is the documented flag, `--gateway`
    /// the kept alias.
    #[test]
    fn gateway_url_is_the_primary_flag_and_gateway_its_alias() {
        let help = usage();
        assert!(
            help.contains("--gateway-url <URL>     gateway base url"),
            "{help}"
        );
        assert!(help.contains("--gateway is an alias"), "{help}");
        assert!(help.contains("~/.abstractframework/gateway.json"), "{help}");
        for flag in ["--gateway-url", "--gateway"] {
            let args = parse(&[flag.to_string(), "http://gw:18894".to_string()]).unwrap();
            assert_eq!(args.gateway.as_deref(), Some("http://gw:18894"), "{flag}");
        }
    }

    /// New switches are launch flags; the environment variables are only
    /// documented legacy aliases of them, and the help says so.
    #[test]
    fn help_labels_the_environment_as_legacy_aliases_of_the_flags() {
        let help = usage();
        assert!(help.contains("legacy aliases of --gateway-url"), "{help}");
        assert!(help.contains("legacy aliases of --token"), "{help}");
    }

    #[test]
    fn help_defaults_come_from_the_constants() {
        let help = usage();
        assert!(
            help.contains(&format!(
                "(default: {}; 0 disables)",
                crate::runner::REHYDRATE_DEFAULT_TURNS
            )),
            "--replay-turns default"
        );
        assert_eq!(
            parse(&[]).unwrap().replay_turns,
            crate::runner::REHYDRATE_DEFAULT_TURNS
        );
        assert!(help.contains(&format!(
            "verifier round budget (default {DEFAULT_REVIEW_ROUNDS})"
        )));
        assert!(help.contains(&format!(
            "{DEFAULT_EXEC_TIMEOUT_SECS} = {}h",
            DEFAULT_EXEC_TIMEOUT_SECS / 3600
        )));
        // User-facing text carries no internal references.
        assert!(!help.contains("ADR-"), "internal reference in --help");
        // The workspace default states its condition.
        assert!(help.contains("sent only when the"));
        // Every documented pref is listed.
        for key in [
            "send_local_workspace",
            "speculation",
            "stream_replies",
            "animation",
        ] {
            assert!(
                help.contains(&format!("\n  {key} ")),
                "{key} missing from CONFIG"
            );
        }
    }

    /// ADR-0027 §2/§3 contract for the one wall-clock cap this binary owns.
    /// Pinned because the failure mode is invisible: a lowered default does
    /// not break any test, it just starts abandoning long runs.
    #[test]
    fn exec_timeout_is_a_high_explicit_safeguard_and_zero_disables_it() {
        let with_cap =
            parse(&["exec".into(), "go".into(), "--timeout".into(), "30".into()]).unwrap();
        assert_eq!(with_cap.timeout_secs, 30, "an explicit cap is honored");

        // 0 is the documented "never interrupt this run" spelling. It must
        // survive parsing as 0 — `exec` widens it to a ~10-year deadline. The
        // trap this guards: exec's old `.max(10)` clamp would have turned
        // "unlimited" into the shortest cap in the program.
        let uncapped =
            parse(&["exec".into(), "go".into(), "--timeout".into(), "0".into()]).unwrap();
        assert_eq!(uncapped.timeout_secs, 0, "0 reaches exec as 0 = no cap");

        assert!(
            usage().contains("0 = none"),
            "the uncapped spelling must be discoverable in --help"
        );
    }

    #[test]
    fn permissions_flag_validates_and_removed_spellings_teach() {
        // Valid levels parse; garbage refuses AT PARSE with the three
        // levels named (never a silent misconfiguration at run time).
        let ok = parse(&[
            "exec".into(),
            "x".into(),
            "--permissions".into(),
            "write".into(),
        ])
        .unwrap();
        assert_eq!(ok.permissions.as_deref(), Some("write"));
        let err = parse(&[
            "exec".into(),
            "x".into(),
            "--permissions".into(),
            "yolo".into(),
        ])
        .unwrap_err();
        assert!(
            err.contains("read, write, or all"),
            "refusal teaches the levels: {err}"
        );
        // --require-approval accumulates across repeats + comma lists.
        let args = parse(&[
            "exec".into(),
            "x".into(),
            "--require-approval".into(),
            "write_file,execute_command".into(),
            "--require-approval".into(),
            "fetch_url".into(),
        ])
        .unwrap();
        assert_eq!(
            args.require_approval,
            vec!["write_file", "execute_command", "fetch_url"]
        );
        // The removed flag TEACHES its replacement (hard error — the
        // semantics changed: pins gate even at all, where the old flag
        // silently bypassed them).
        let err = parse(&["exec".into(), "x".into(), "--approve-all".into()]).unwrap_err();
        assert!(
            err.contains("--permissions all"),
            "removed spelling teaches: {err}"
        );
    }

    #[test]
    fn ungated_flag_parses_all_spellings_and_defaults_off() {
        assert!(!parse(&[]).unwrap().ungated, "gated is the default");
        for flag in ["--ungated", "--no-gate", "--auto"] {
            assert!(
                parse(&[flag.to_string()]).unwrap().ungated,
                "{flag} arms ungated"
            );
        }
    }

    #[test]
    fn resume_flag_parses_both_spellings_and_defaults_off() {
        // Operator ruling 2026-07-26: launch = fresh session; --resume
        // (or --continue) is the explicit continuity act.
        let a = parse(&[]).unwrap();
        assert!(!a.resume, "fresh session is the default posture");
        for flag in ["--resume", "--continue"] {
            let a = parse(&[flag.to_string()]).unwrap();
            assert!(a.resume, "{flag} arms resume");
        }
    }

    /// `--animation` takes a SIDE, spelled several honest ways, and
    /// refuses anything else rather than guessing — the value is
    /// persisted, so a typo would silently save the wrong preference.
    #[test]
    fn parse_animation_takes_a_side_and_refuses_junk() {
        for (v, want) in [
            ("on", true),
            ("ON", true),
            ("true", true),
            ("yes", true),
            ("1", true),
            ("off", false),
            ("Off", false),
            ("false", false),
            ("no", false),
            ("0", false),
        ] {
            let argv = vec!["--animation".to_string(), v.to_string()];
            assert_eq!(
                parse(&argv).unwrap().animation,
                Some(want),
                "--animation {v}"
            );
        }
        // Absent = leave the saved preference alone.
        assert_eq!(parse(&[]).unwrap().animation, None);
        let err = parse(&["--animation".into(), "maybe".into()]).unwrap_err();
        assert!(err.contains("on|off"), "the error names the values: {err}");
        assert!(
            parse(&["--animation".to_string()]).is_err(),
            "needs a value"
        );
    }

    #[test]
    fn parse_rejects_unknown() {
        assert!(parse(&["--frobnicate".to_string()]).is_err());
        assert!(parse(&["frobnicate".to_string()]).is_err());
        assert!(parse(&["--model".to_string()]).is_err());
    }

    #[test]
    fn parse_max_tokens_accepts_counts_and_refuses_junk() {
        let argv: Vec<String> = ["--max-tokens", "262k"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(parse(&argv).unwrap().max_tokens, 262_000);
        let argv: Vec<String> = ["--max-tokens", "262144"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(parse(&argv).unwrap().max_tokens, 262_144);
        let argv: Vec<String> = ["--max-tokens", "lots"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(parse(&argv).is_err(), "junk refuses loudly");
        // Aliases: the /context spelling and the prefs-key spelling both
        // land on the same declaration; errors name the flag AS TYPED.
        let argv: Vec<String> = ["--context-window", "128k"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(parse(&argv).unwrap().max_tokens, 128_000);
        let argv: Vec<String> = ["--context", "32768"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(parse(&argv).unwrap().max_tokens, 32_768);
        let argv: Vec<String> = ["--context-window", "lots"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let err = parse(&argv).unwrap_err();
        assert!(
            err.contains("--context-window"),
            "the error names the flag as typed: {err}"
        );
    }

    #[test]
    fn workflow_ref_split() {
        assert_eq!(
            split_workflow_ref("coding-agent:coder"),
            ("coding-agent".into(), Some("coder".into()))
        );
        assert_eq!(
            split_workflow_ref("basic-agent"),
            ("basic-agent".into(), None)
        );
        // `default` / `@default` = the gateway decides (§D).
        for d in ["default", "@default", " Default "] {
            assert!(is_gateway_default_ref(d), "{d}");
            assert_eq!(workflow_ref_preference(d), (None, None));
        }
        assert_eq!(
            workflow_ref_preference("coding-agent:coder"),
            (Some("coding-agent".into()), Some("coder".into()))
        );
        assert!(usage().contains("`default` for the"));
    }
}
