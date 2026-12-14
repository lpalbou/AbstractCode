# Reference: CLI, commands, keys

## CLI

```
abstractcode [OPTIONS]                    launch the TUI
abstractcode exec "<prompt>" [OPTIONS]    headless one-shot run
abstractcode login --account <NAME>       sign in with an account and its password (asked)
abstractcode login --token <TOKEN>        sign in with a token
abstractcode logout                       remove the saved sign-in (ends its session)
abstractcode doctor [OPTIONS]             diagnose the connection
abstractcode --caps                       terminal capability report
abstractcode --help | --version
```

### Options

| Option | Meaning | Default |
| --- | --- | --- |
| `--gateway-url <URL>` | Gateway base URL (`--gateway` is an alias) | flag > env > login store (a saved `http://127.0.0.1:8080` gives way to the pointer) > the local gateway pointer `~/.abstractframework/gateway.json` (loopback URL, schema 1, a regular file you own that no other user can write, at most 64 KiB, checked on the opened file; anything else is ignored with one notice) > `http://127.0.0.1:8080` |
| `--token <TOKEN>` | Bearer token | flag > `ABSTRACTCODE_GATEWAY_TOKEN` (a token handed to this launch) > your saved sign-in, a token or a session (only for the URL it was saved for; a store with no URL, only for the pointer's or the default URL) > this computer's gateway (`<data_dir>/auth/local-terminal.json` named by the pointer: schema 1, a regular file you own that no other user can open, for the pointer's URL only; never saved, never printed) > `ABSTRACTGATEWAY_AUTH_TOKEN` / `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN` (a token variable left in the shell; legacy) > none. `login --token` reads all three variables before the login store |
| `--account <NAME>` | `login` (one warning line when the address is plain `http://` to another computer, also for `--token`): sign in with this account (as typed in the gateway console's sign-in form: its id or display name) and its password, asked without echo; saves the gateway's session (`"kind": "session"`), sent as `x-abstractgateway-session` plus `x-abstractgateway-csrf`, never as `Authorization` | — |
| `--password <VALUE>` | `login --account`: the password, for scripts (visible to other users of the computer on a command line; prefer the prompt) | asked |
| `--session <ID>` | Durable session id | a fresh mint (`acode-<hex>`); `--resume`/`--continue` reopens the last one |
| `--ungated` | Run a gating-capable workflow unattended (`gating_mode=auto`, skips its approval pauses); also `--no-gate`/`--auto`. REFUSED unless `--permissions` is set on the same command line | gated |
| `--reasoning <LEVEL>` | Reasoning effort: `none\|minimal\|low\|medium\|high\|xhigh\|auto` (also `--thinking`; validated at launch; works on `exec` too) | gateway default |
| `--mtp <DEPTH\|off\|inherit>` | Native-MTP request override; an explicit depth must be honored by the execution host. Works on `exec` too | saved TUI choice, otherwise inherit; `exec` inherits unless the flag is supplied |
| `--stream <on\|off\|default>` | Stream replies as the model writes them (`--streaming` too). Interactive: this launch only (`/stream` saves). `exec`: the flag alone decides, and `on` prints the reply to stdout live | saved `/stream` choice, else **gateway default**; `exec`: gateway default unless the flag is given |
| `--workflow <bundle[:flow]\|default>` | Agent workflow (`--agent` too); `default` = the gateway's default (the gateway resolves it at every run start) | your `/workflow` choice, else the gateway default; with neither, the app asks you to pick (`exec` exits 2 and lists the workflows) |
| `--provider <NAME>` | Provider override | gateway defaults |
| `--model <NAME>` | Model override | gateway defaults |
| `--workspace <PATH>` | Requested workspace root (always sent when given) | current directory when the gateway is on this machine — the gateway's own verdict once a run has started, a loopback URL before that; none for a gateway on another machine (the agent works in a gateway-side session folder). `/workspace send auto\|always\|never` overrides (saved as `send_local_workspace`) |
| `--no-workspace` | Send no workspace root | — |
| `--workspace-mode <M>` | Workspace access mode sent by `abstractcode exec` (the interactive terminal uses the conversation's workspaces, `/workspace`) | server default |
| `--theme <ID>` | Start theme | `ABSTRACTTUI_THEME`, else saved pick |
| `--animation <on\|off>` | Launch animation; **persisted** to `prefs.json` (`animation`). Also skipped when stdout is not a tty, `NO_COLOR`/`TERM=dumb` is set, or `ABSTRACTTUI_NO_SPLASH` is set | on |
| `--max-iterations <N>` | Ask the server for a specific iteration budget | none — **this client sets no budget**. Absent the flag the server's own default applies (the same one every client gets); the hard ceiling is the runtime's, enforced at run start |
| `--replay-turns <N>` | Prior turns replayed in full detail at boot (0 disables; at most 100) | 5 |
| `--permissions <level>` | Tool permissions for this launch: `read` \| `write` \| `all`. Applies to interactive launches and `exec` alike, for that launch only — never saved (`/permissions` is what saves a level). Interactive: a startup notice says the level in force ("permissions: write (from --permissions, this launch)") | the saved level of the session |
| `--require-approval <t>` | Gate these tools regardless of level (comma list, repeatable), for this launch only (not saved). Interactive: the app asks before each one, and a startup notice names them; `exec` denies them | — |
| `--review` / `--no-review` | Verifier before conclude: before a tool-call-free response is accepted as final, a verifier re-reads the transcript and can send the agent back for more work (`/review` toggles in the app) | on |
| `--review-rounds <N>` | Verifier round budget | 3 |
| `--no-project-context` | Do not add the workspace `AGENTS.md` to the agent's system prompt | added |
| `--max-tokens <N>` | Declare the model's context window for this session (`262144`, `262k`; `--context`, `--context-window` too) — see `/context` | undeclared |
| `--attach <PATH>` | exec: upload a file before the run starts and attach it to the prompt (repeatable; exits 1 on failure) | — |
| `--param <K=V>` | exec: extra `input_data` key for a workflow input pin (repeatable; numbers and booleans parse, else a string; client-owned keys such as `prompt` are refused) | — |
| `--voice-python <PATH>` | The Python with AbstractVoice that plays spoken replies and records dictation on **this** computer (see [Voice](#voice-voice-speak-dictate)) | the interpreter next to the installed `abstractgateway` (or `abstractvoice`) command, else `python3` |
| `--no-prompt-cache` | exec: opt the run out of the runtime prompt cache (`_runtime.prompt_cache=false`) | server truth (on) |
| `--timeout <SECS>` | exec: wall-clock safeguard (`0` = none) | 7200 (2 h) |

### Environment

| Variable | Meaning |
| --- | --- |
| `ABSTRACTCODE_GATEWAY_URL` / `ABSTRACTFLOW_GATEWAY_URL` / `ABSTRACTGATEWAY_URL` | Legacy aliases of `--gateway-url` (the flag wins; first set wins; beats the login store) |
| `ABSTRACTCODE_GATEWAY_TOKEN` / `ABSTRACTGATEWAY_AUTH_TOKEN` / `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN` | Aliases of `--token`: `ABSTRACTCODE_GATEWAY_TOKEN` is a token handed to this launch and wins over the login store; the other two are a token variable left in the shell (legacy): the login store and this computer's gateway win over them when they apply to the URL in force. `login` reads all three before the login store, so a token in any of them replaces the saved one |
| `ABSTRACTCODE_GATEWAY_CONNECTION_FILE` | Login store path (default `~/.abstractcode/gateway.json`) |
| `ABSTRACTCODE_PREFS_FILE` | Preferences path (default `~/.abstractcode/prefs.json`) |
| `ABSTRACTTUI_THEME` | Start theme id |
| `ABSTRACTTUI_NO_SPLASH` | Set to anything but `0` to skip the launch animation for one run (the persisted switch is `--animation off`) |

### Exit codes (`exec`)

`0` completed · `1` failed · `2` usage/config error · `124` timeout ·
`130` cancelled.

## Slash commands (composer)

| Command | Effect |
| --- | --- |
| `/help` | Command + key reference modal |
| `/new` | Fresh session (new durable id, cleared view); stops current and queued speech (`/clear` too) |
| `/voice [read-aloud on\|off \| auto-send on\|off \| space on\|off]` | Voice settings (see [Voice](#voice-voice-speak-dictate)); `read-aloud on\|off` flips that switch without the screen; `auto-send off` reviews held voice in the prompt; `auto-send on` sends it on release (default); `space on\|off` turns hold-Space-to-talk on or off (on by default) |
| `/speak [stop]` | Read the latest reply aloud (`/say` too; `Ctrl+P`); `stop` stops it (so does `Esc`) |
| `/dictate` | Record from this computer's microphone and put the transcript in the composer (`/mic` too; `Ctrl+R` starts, `Ctrl+R` again transcribes, `Esc` cancels) |
| `/docs` | Open the Docs assistant drawer: a separate conversation grounded in the Gateway documentation corpus |
| `/theme [id]` | Live-preview theme picker, or set directly |
| `/workflow` | Pick the agent workflow (`/agent` too). First row: **Gateway default → name @version** — the gateway decides at every new turn. Below it: the catalog's `abstractcode.agent.v1` entrypoints (a pick pins that workflow). The start of each turn names what ran. When the gateway keeps your account's **Default for new conversations** (AbstractGateway 0.13.1+; see [Settings panels](#settings-panels-settings)), this picks THIS conversation's workflow only and saves nothing on this computer; with an older gateway the pick is also saved on this computer for new conversations, as before |
| `/files` | The run's workspace on the gateway host (`/workspace files` too): full path and machine, folders (`Enter` opens, `←`/`Backspace` goes up), sizes, the gateway's own list cut when it applies. `Enter` on a file previews it (text, Markdown, JSON, PNG/JPEG/GIF; a large file shows its first 512 KiB, labelled). `c` copies the path; `o` shows the workspace folder itself (never a sub-folder; never a folder that would be launched, such as `.app`) in your file manager, only when the gateway is on this machine and allows it; `r` refreshes |
| `/automations [id]` | The gateway's automations (`/autos` too), shared with every client, as the Code web's cards: the name (+ **waiting for you** while an approval or a question waits), `↻ Every 24 hours (UTC) · last 3 h ago` (the schedule is always the gateway's own sentence, `schedule_rule_text` — Repeat with its bounds too, e.g. `Every 7 days (UTC) · 12 runs max`; a missing one shows `—`) (`waiting since 5 min` while a run waits on you, `running now` while one runs, `last never` before the first), then `next in 20 h` (absent when nothing is scheduled) with the **Active** switch; a Daily / Weekly / Monthly / Once automation reads the same way (`↻ Every day at 08:00 (Europe/Paris) · last …`), and every next run is the gateway's (`next_run_at`; the one-automation screen's Run now line adds `Next scheduled run: 2026-10-09 08:00 Europe/Paris.`, cut from the served `next_run_local` — the terminal never computes a next run or a time zone; a gateway older than round 16 serves none of these fields, only `next_fire_at`: the list still reads, the schedule shows `—` and the next run is that `next_fire_at`, in UTC) at the right (`[x]` runs on its schedule, `[ ]` paused, `[-]` cannot change). The quiet **Archived · N** line ends the list (N = the gateway's `archived_automations`; absent at 0): `Enter` opens the archived ones inline, `Enter`/`u` on one unarchives it (it comes back paused). Keys: `Enter` opens · `Space` switches Active (`p` too) · `g` Run now (once now; the next scheduled run keeps its time) · `x` Stop · `e` Edit (the settings panels on its definition, see below) · `a` Archive (asks inline: `y` archives, `n`/`Esc` keeps it) · `u` Unarchive · `n` new · `r` refresh. In one automation: `Automations / <title>`, then panels — the header panel (the Active switch, the timing line `Every 24 hours (UTC) · last 3 h ago · next in 14 h`, what runs now and what waits for you) beside the **Details** panel (Runs and revision, Context, Tools, Workflow, Workspace as a short name — `w` browses it); below, the runs as a table, newest first under the waits that need you (`#`, status in its colour, when, tick; `y`/`n` approve/deny a tool call, `Enter` answers a question or an event), beside the selected row's panel: the run's output as Markdown, its artifacts folded to `5 artifacts — l lists them` (`l` lists their names, again folds them), then its task. `PgUp`/`PgDn`/`Home`/`End` scroll that panel; the mouse wheel scrolls the runs over the runs and the output anywhere else, three rows a notch. The key hints are two rows: the automation's keys, then the selected row's. Narrow and short terminals stack the panels without frames and put the details at the end of the output. `o` **Open as chat** (or `Enter` on a run): the automation's loaded runs in the conversation's transcript widget, read-only — a separator per run (`#7 · completed · <trigger> · <time>`), its task as your turn, its answer as the reply, then what it notified, its failure and artifacts; `↑↓`, `PgUp`/`PgDn`, `Home`/`End` and the wheel scroll, it opens on the run you selected (else the newest), `Esc` goes back; `d` discuss the selected run (a new chat; this session switches to it), `Ctrl+P` reads the selected run's reply aloud (again = stop; spoken through the automation's run, like the Code web), `w` browse its folder, `Esc` back. Re-read every 15 s while open. Outside `/automations`, the status line shows what waits for you (**N waiting for you · M new** from your event stream; **Automations · N waiting** on a gateway without it; see [Status surfaces](#status-surfaces)). See [Automations](../../docs/automations.md) |
| `/automation [task]` | **New automation** (the Code web's name; `/schedule`, the old name, is a silent alias in 0.11.0) — the Code web's dialog in seven steps (`New automation — n/7 …`), in its words: **1/7 What** (the **Workflow**: the conversation's own to start with; `Enter` lists the workflows you may run, `GET /bundles?executable_for=abstractcode.agent.v1`, **Gateway default — <what it resolves to>** first; and the **Task**, default: your last prompt — `Enter` on it opens a multiline editor, the composer's widget: it wraps and scrolls, `Enter` and `Ctrl+J` insert a newline, `Home`/`End` move along the line, **Continue — When** (`Tab` then `Enter`, or a click) keeps the text, `Esc` goes back without it; every line is sent as the prompt), **2/7 When** (**Repeat** with the UTC presets or every N minutes/hours/days — a fixed interval in UTC; **Daily**, **Weekly** (the days as `[x] Mon` toggles), **Monthly** (**on day** 1–31 or **last**; a day the month does not have runs on its last day), each with **Time of day** `HH:MM`; **Once at…** (`Run once at` `YYYY-MM-DD HH:MM`) — Daily, Weekly, Monthly and Once run on your account's time zone; or **When an email arrives** with its check interval, batch size and filters — offered only when `GET /api/gateway/me/email` says your mailbox is usable, otherwise disabled with "Connect a mailbox first — open My email"). Every schedule kind (Repeat too) shows the gateway's answer to `POST /api/gateway/automations/schedule-preview` — its sentence, e.g. `Runs every 24 hours (UTC), first run now.` or `Runs every day at 08:00 (Europe/Paris), first run Fri 9 Oct 08:00.` (the calendar kinds and Once add `in Europe/Paris (your account's time zone)`; Repeat does not), "Checking the schedule…" while it answers, or its refusal (which stops **Continue**); every schedule kind is sent as `schedule@2`; the words are the ui-kit's (`assets/automation_controls.json`, `schedule` block, byte-identical), **3/7 Context** (Independent / Growing + **Max growing context (tokens)**), **4/7 Tools** (every tool starts **deselected** and **Use workflow default tools** off; **Select all** / **Unselect all** on top; each toolset's header carries a box that shows its state — `[x]` all, `[ ]` none, `[~]` some, `[-]` nothing grantable on this gateway — and turns its tools on, or off when all were; then the `/tools` rows; a click on a line toggles it, `Space`/`Enter` toggle the focused line and the focus stays there, the mouse wheel and `PgUp`/`PgDn` scroll the list; then **Run without asking** / **Ask me before each tool call (the run waits for you)**), **5/7 Workspaces** (starting from **Use my default**; `input_data.workspace`), **6/7 Mailbox** (**Email result**, **Recipients**), **7/7 Title and limits** (Title; First run at (UTC; empty = now) for Repeat; Stop after this many runs and Stop at (UTC) for Repeat, Daily, Weekly and Monthly; the gateway's line for the rule with its limits) and **Create automation**. The run input is the web's: the workflow's input schema defaults, then this conversation's provider/model, reasoning, stream setting, iteration and token limits, tools and skills (never its workspace or approval policy), checked against the schema before anything is sent — a problem shows the check's sentence (e.g. "Topic is required.") on the last step. `↑↓` move (`PgUp`/`PgDn`, `Home`/`End` too), `Enter`/`Space` change a row or continue, `Esc` goes back to the previous step with its values kept (on **1/7 What** it closes the dialog, first asking "Discard this new automation?" — a second `Esc` in a row discards, any other key clears the question — when something was entered); a step opens with the cursor on **Continue**, a change keeps it on the row changed (`End` goes back to **Continue**). Opens the automation once the gateway answers |
| `/workspace send [auto\|always\|never]` | Whether your folder is sent as the workspace: `auto` (default) = only when the gateway is on this machine; `always` = also to a gateway on another machine that sees the same path (a shared mount); `never`. Bare reports what is in force. Saved in `prefs.json` |
| `/about` | Version, "Part of AbstractFramework", author and licence, website / source / documentation / issue / feedback links, contact, and the gateway's package versions (`/version` too) |
| `/model` | Pick provider, then model, from gateway discovery, then the reasoning effort, then MTP (see below). `Esc` at a step keeps the current value |
| `/mtp [depth\|off\|inherit]` | Native-MTP request policy (`/speculation` alias). Bare command opens a provider/model capability-driven picker; explicit values persist locally and ride `_runtime.speculation`. Inherit omits the override; Off sends `false`; a depth sends `native_mtp` with `require_acceleration=true` |
| `/stream [on\|off\|default]` | "Stream replies" (`/streaming` alias). Bare opens the picker: **Gateway default** (names the gateway's current setting), **On**, **Off**. Saved in `prefs.json` as `stream_replies`; see "Streamed replies" below |
| `/review [on\|off\|rounds N]` | The verifier the agent must pass before it may conclude (`/verify` too); same as `--review` / `--review-rounds` |
| `/iterations [n\|off]` | Iteration budget requested for new runs (`_limits.max_iterations`; `/iters` too). Bare reports what is in force and where it came from; `off` takes the server's own. Applies to the next run; persisted |
| `/tools` | Tool and category modes: **Off** excludes, **Ask** requires approval, **Auto** skips approval. Select a tool or category, then use the named buttons or Space/Enter to cycle. Category changes affect currently listed available tools; Gateway-disabled members stay unavailable. Descriptions are the Gateway inventory text. Changes apply to future runs; workflow and Gateway limits still apply |
| `/permissions [read\|write\|all]` | THE tool-permission surface (bare = report): batches classifying at-or-below the level auto-approve. `read` = proven read-only tools only; `write` adds workspace file mutations; `all` auto-approves everything, **including arbitrary shell and network egress** — deliberate use only. Per-tool `ask` pins and gateway-disabled tools still gate. Sticky per session (`/tools tier` remains a spelling alias) |
| `/workspace` | This conversation's workspaces: the Workspace panel (Use my default, posture, Read-only / Read & write / Refused per workspace, Add a workspace path, the effective line, My default workspaces), see [Workspaces](#workspaces-workspace). Stored on the conversation by the gateway |
| `/skills` | Attach gateway skills to your runs (`Space` toggles; sent as `input_data.skills`). An empty shelf shows where the shelf is on the gateway host, how it was chosen, and the gateway's warnings |
| `/mcp` | The gateway's MCP server registry (read-only; their tools appear in `/tools` once declared) |
| `/cache` | Prompt-cache + context metrics: route, latest call, run, session |
| `/resources` | Gateway-host resources (`/host` is an alias): memory (RAM/device meter bars, GPU utilization when the host supports it, the gateway's process RSS, host name), resident models (modality label, tri-state residency — an unreported residency reads `unknown`, never "no" — size, `ctx N` with `*` = calibrated, 🔒 = residency lock, `default`), session prompt caches, totals. Admin actions on the selected model: `u` unload (two-step confirm; a 409 `model_locked` refusal offers `f` force), `k` lock/unlock, `e` context estimate, `r` refresh — keys under "Modal keys" below. Data is fetched at open, on `r`, and after a mutation — never polled; a failed refresh keeps the last snapshot marked STALE. Requires the gateway's declared `host_state` contract (`/discovery/capabilities`) — older gateways get an honest "not supported". Feeds the footer's `mem NN%` segment |
| `/history [n\|all]` | Stream the PREVIOUS bloc of this session's turns from the gateway ledgers, prepended in full detail. Boot replays only the last bloc (`--replay-turns` sizes it, default 5); a stub line names how many earlier turns exist. **Scrolling to the top of the transcript auto-loads the previous bloc** — the stub becomes a live progress line and holding at the top cascades bloc-by-bloc until the session is fully loaded (Esc returns to the tail and stops the cascade). Failures name their cause — never a silent hole |
| `/status` | The status card: workflow, route, workspace, session, connection, client phase + run id + last outcome, and a LIVE gateway run-status probe — the one place client view vs server truth is inspectable (wrapper roots legitimately stay `waiting` after your turn concluded) |
| `/sessions` | The conversations board, as the Code web's list: each conversation is its title (the opening prompt, else `Conversation <id>`) with its live state at the right while it wants something, then `Oct 2 · 2 turns · 7 tools` (the day of the newest turn in local time; turns = root runs; tool counts appear only when supplied by the Gateway; discovery omits ledger metrics to stay responsive). `Enter` continues one · `a` Archive (asks inline: "Archive this conversation? It stays searchable and auditable; it just leaves this list." `y` archives through `POST /sessions/{id}/archive`, `n`/`Esc` cancels; archiving the open conversation opens the next one, else the previous, else a new one) · the quiet **Archived · N** line (N = the gateway's `archived_sessions`) opens the archived ones inline, `Enter`/`u` unarchives · `n` new conversation · `r` refresh · `/` **Search conversations**: typing filters the cards on the title and the id, like the Code web (the opening prompt and the session id, case-insensitive; `<query> · N of M`, "No conversations match your search."); letters type into the search while it is open, `Backspace` narrows back, `Enter` continues the selected one, `Esc` clears the search before closing. Nothing is ever deleted |
| `/archive` | Archive this conversation: the board opens with the question asked (`y` archives, `n` keeps it) |
| `/settings [panel]` | The settings panels (`/panels`, `/rail` too), see [Settings panels](#settings-panels-settings). `panel` = `activity`, `files`, `model`, `workflow`, `workspace`, `tools`, `skills` or `voice` |
| `/activity` | The settings panels on **Activity**: this conversation's work in foldable groups, one per model step |
| `/session [id]` | Show or switch the session id (switching probes for a live run to reattach) |
| `/details [full\|fold]` | Toggle transcript verbosity (`Ctrl+D`): `fold` (the default) renders each reasoning cycle as ONE row — its first words, a `∴ N words` note when its reasoning is hidden, its tool calls counted by status (`✓` ok, `✗` failed, `?` awaiting approval, `»` running, …), duration and tokens; a click on a cycle row opens that one cycle. `full` opens every cycle UNCUT: the content as markdown, the labeled reasoning, and every tool call as a full card (arguments on their own rows, the `↳` error, the `│`-guttered output entire) — nothing shortened |
| `/gating [auto\|wait]` | Approval gating for gating-capable workflows (the multi-agent coder): `auto` runs unattended (skips the workflow's human-approval pauses), `wait` re-gates (the default). Selecting the coder also opens a gated/unattended choice. Rides `input_data.gating_mode`; tool approval is a SEPARATE axis (`/permissions`) |
| `/reasoning [level]` | Reasoning effort for the current route (`none\|minimal\|low\|medium\|high\|xhigh\|auto`; `default` clears). Bare `/reasoning` opens the dial — also stage 3 of `/model`: pick provider, then model, then effort. Non-reasoning models show a locked `none` (set-anyway override available while capability provenance is unserved); the choice is pair-coupled — changing provider or model resets it. Rides the run as `_runtime.thinking` (absent = gateway default) |
| `/export [md\|jsonl] [--details] [path]` | Export the agent transcript to a file: `md` (default) = archival markdown; `jsonl` = SFT training lines. `--details` adds reasoning + full tool cards. Bare `/export` auto-names in the cwd; never overwrites — see "Transcript export" below |
| `/attach [path\|preview\|clear]` | Stage a file for your NEXT message (chips above the composer; uploaded at send as `context.attachments`; **session uploads are permanent** server-side). Accepts `~`, quotes, escaped spaces, `file://`, relative paths. Bare `/attach` opens the file browser (nothing staged) or the pending manager (chips staged); `preview [n\|path]` opens the file itself (text or PNG/JPEG — staged or not); `clear` discards. Dropping a file onto the terminal attaches directly — `Ctrl+O` undoes (chips out, path text back). Agent lane only — see "Attachments" below |
| `/auto` | Opens the `/permissions` report; use `/permissions` to set the auto-approval level |
| `/pause` | Pause the run tree durably on the gateway (stops at the next step boundary; survives quitting the client) |
| `/resume` | Resume a paused run tree |
| `/cancel` | Cancel the active run |
| `/conclude [note]` | Ask the agent to **wrap up now** and answer from what it already has — the missing verb between `/pause` (freeze) and `/cancel` (throw away). The loop stops reasoning at its next boundary and runs its tool-free conclusion, so the turn ends with a real answer plus what is left to do. A `note` is quoted to the model verbatim. Server-side verb (`POST /commands {type:"conclude"}`): the same request from AbstractObserver, the console or a chat bridge behaves identically, and the turn reports `stop_reason.code = "operator_conclude"` — not a failure, not a spent budget |
| `/steer <text>` | Explicit steering (plain Enter during a run steers too; buffered until the run's first reasoning cycle when it has not started cycling yet). A send that hits a transport failure is retried once with the same command id — the gateway dedups on it, so the retry is exactly-once — and if it still fails your words are kept: they ride the error card and return to the composer when it is empty |
| `/queue [text]` | Queue a prompt (FIFO): auto-runs after the current run **succeeds**; halts on failure/cancel (explicit resume). Lives only while the app runs (kept in memory per conversation across switches, restored **paused** — a restore never auto-starts; quitting lists what was not sent). Bare `/queue` opens the manager (keys under "Modal keys" below). Agent-lane only: under entity focus the visit's held-draft lane is the queue |
| `/goal [text\|stop]` | Start a goal run on a goal workflow (`abstractcode.goal.v1`): loops until verified done or `max_cycles` (prefs `goal_max_cycles`, default 8). Bare `/goal` shows status; `/goal stop` cancels durably. Ships dark until a goal bundle is published on the gateway |
| `/context [n\|off]` | Declare the model's context window in tokens (`262144`, `262k`, `1m`) — the footer meter becomes `ctx used/window tk (%, declared)`, warn ≥75% / error ≥90%, and the declaration rides runs as `_limits.max_tokens`. Bare `/context` reports; `off` clears. Persisted (`context_window`); `--max-tokens` declares for one session. Source-labeled "declared" — never a client capability table |
| `/gpu` | Toggle the gateway-host GPU meter in the footer |
| `/stance [line\|figure\|off]` | How the turn is going, from mechanical facts (effort, calls, verify-shaped share of calls); floats bottom-right over the transcript, `Ctrl+G` folds it (`/conduct` too) |
| `/redraw` | Force a full-screen repaint (`Ctrl+L`) — recovery from an external terminal clear (Cmd+K), which damage-tracked rendering cannot detect |
| `@` + pick | Mention an entity. `@` opens a list of the entities this account may see (the cached roster); a pick is one chip in the box (Backspace removes it whole), and a typed `@name` that was not picked is plain text. The list starts with the conversation's agent, under its workflow's name (its chip is sent as `agent`). A message that is only one entity chip opens (or focuses) that entity's durable visit. Any other message starts its turn with the chips it holds (`mentions` on `POST /api/gateway/runs/start`, in chip order, each once). Entities without the agent: the gateway answers `agent: "not_addressed"` with the recorded turn's `turn_id`, no agent run starts, nothing streams, and no spinner or "without a readable final answer" line shows; a restored turn marked `agent_addressed: false` reads the same. With the agent's chip: the agent answers only the part meant for it, or says nothing, and an empty reply adds no line. Then each picked entity is asked in order through `POST /api/gateway/sessions/{id}/mentions`, the next once the previous answered. Until it answers, each entity has a bubble at the end of the transcript (`● Castor · entity  answering •··`, the dots on the run ticker); its answer replaces it (`● Castor · entity`) and a refusal removes it. The sent message's card shows its chips in the box's chip style (a restored turn shows the plain words), and your words show once before the answers. Needs AbstractGateway 0.21.0. An entity picked twice is asked once, and a message's entities are asked after those of the previous message in the same conversation. "Castor is in another conversation." and the gateway's other refusals are shown and the next entity is asked; "Castor cannot answer: …" (or a failed call) stops the asking and puts the message back in the box, with only the entities not answered left as chips: Enter on it unchanged asks only those, starting no new turn; each mention carries its own id, so an entity whose answer was lost on the way is never asked twice (the gateway gives back its first answer). A gateway without the route says "This gateway does not offer mentions yet." once and `@` then offers nothing. Under an entity's focus the chips ask no one (a notice says so) |
| `/entities [name]` | Entity roster + identity cards (opens instantly on the cached roster, refreshes async — the live fetch can be slow behind the gateway's drives fold). `[name]` deep-links to that card |
| `/brain <name>` | FLOW-BRAIN conversation with an entity: each message is one summon of the `entity-chat` VisualFlow through the entity door (poll to terminal; the structured `degraded`/`moment_error` contract renders as warn lines). Continuity rides the entity's own memory graph under one client-minted session id; the view is session-local, and `/end` closes it locally (no server visit exists). One conversation per entity: a live visit refuses with "/end first"; bare `/brain` reports the focused conversation's brain |
| `/task <name> <title>` | Leave a task on the entity's desk — durable, no visit needed, works while the entity sleeps. Pickup happens at the entity's own boundary (day end, wake check, or visit close), never "immediately" |
| `/end [name] [reason]` | Close the visit (the entity's reflection runs server-side; a visit that woke a sleeping entity restores the sleep). Refused mid-turn — entity turns are non-interruptible |
| `/focus <name\|agent>` | Switch conversation focus (`Alt+E` cycles) |
| `/quit` | Exit — with a live agent run, the quit gate opens first (see "Quitting with a live run") |

Anything that is not a command is a task (when idle) or steering guidance
(while a run is active). Under **entity focus**, submitted text is that
visit's next turn — or the held draft while a turn runs (later text
replaces the hold; it auto-sends when the turn parks).

MTP is separate from reasoning. It is the last step of `/model` (after the reasoning
dial; `Esc` at either step moves on / keeps the current value) — but only for a model the
gateway's capability answer reports MTP-capable (`execution.speculation.supported: true`).
Otherwise `/model` ends after the reasoning step with one transcript line: "<model> cannot
use MTP — /mtp still lets you set it", or "MTP support unknown: <error> — …" when the check
failed or reported nothing. `/mtp` opens the step for the current route regardless. The
provider list itself shows providers only — MTP is a feature of a provider's inference
engine, not a provider. The picker only offers depths the execution host advertises;
unknown capabilities and head-not-ready/reload reasons remain visible. A saved unavailable
depth is retained, not silently replaced. Typed depths are explicit requests, not a claim
that the current backend can execute them: the host validates them and refuses unsupported
strict requests. Neither discovery nor `/mtp` downloads a head or loads a model. Inherited
defaults remain host-owned (fresh Core configurations use depth 2 for compatible models).

### Streamed replies (`/stream`)

A gateway that streams replies says so in `GET /discovery/capabilities` as
`streaming: {"deltas": true, "default": <bool>}`. Its run stream
(`GET /runs/{id}/ledger/stream`) then carries two extra events with no `id:`
line — they are not ledger records and never move the resume cursor:
`llm.delta` (`run_id`, `root_run_id`, `node_id`, `call_id`, `seq`, `text`,
`channel` = `content` | `reasoning`, `snapshot`, optional `truncated`) and
`llm.delta_end` (`call_id`, `seq`, `reason` = `completed` | `failed` |
`cancelled` | `unavailable` with a `detail`).

What the app does with them:

- It reads them from the turn's ROOT run stream only (the gateway sends a
  child run's deltas there too) and shows one live bubble per call, below the
  transcript: "reply · <node>", or "sub-agent · <node>" for a child run.
  `content` text grows in the bubble (Markdown, rendered as it arrives);
  `reasoning` text is shown only as a collapsed "∴ thinking: <newest line>
  (N chars of reasoning so far)" line — its newest line cut to 100
  characters, with "…" marking the cut — and never joins the reply.
  `truncated: true` adds a `[#TRUNCATION]` line to the bubble.
- The call's recorded `llm_call` step (its `step_id` is the `call_id`)
  replaces the bubble; the final answer removes every bubble; no bubble is
  created for a call already recorded, or after the final answer.
- `failed` / `cancelled` remove the bubble and add a transcript line
  ("live reply failed — the partial text (N chars) was discarded…").
  `unavailable` adds "live reply unavailable (<node>): <detail>" — once per
  reason per turn. An end for a call that never streamed is normal and shows
  nothing (except `unavailable`).
- `cancelled` with `detail: "reinvoked"` (the model call is run again after a
  stray kill) is not a cancellation: the bubble goes, the transcript says
  "reply restarted", and the re-run streams as a new bubble (call id
  `<step_id>:reinvoke`), retired by the step's record like any other.
  `exec` prints `[reply restarted]` and the re-run on a new `✎` line.
- On every (re)connect all bubbles are dropped; the gateway's `snapshot`
  frames then rebuild the calls still open.
- A live frame that breaks this shape is reported once per stream as a
  transcript line and skipped; the stream keeps going and the recorded
  answer still arrives.

The setting: **Gateway default** sends nothing, so the gateway's own
`agents.streaming_default` applies. **Off** always sends
`input_data._runtime.stream: false` — your "off" is never left to the
gateway's default. **On** sends `true` only to a gateway that advertises
`streaming.deltas`: a gateway without live replies would accept it but stream the provider
call internally with nothing to show for it, so the app sends nothing, the
header says "stream on (gateway has no live replies)", and the transcript
says "this gateway does not support streaming" once per session.

`exec --stream on` opens the root run's stream for these frames only (the
transcript still comes from the REST ledger) and prints the reply as it
arrives, as a line starting `✎ `. When the final answer is exactly what was
printed live, the answer block reads `━━━ answer ━━━ (streamed above)`
instead of repeating it; otherwise (a failed, restarted or cut live text) the
answer prints in full. Reasoning is not printed.

### Transcript export (`/export`)

`/export [md|markdown|jsonl] [--details] [path]` — every token optional.
Bare `/export` writes markdown, auto-named
`abstractcode-export-<sid8>-<YYYYMMDD-HHMMSS>.md` in the current
directory. The format word wins over the path's extension; a conflict
(`/export md out.jsonl`) refuses. A known extension alone infers the
format. `--details` is the export's own flag — the `Ctrl+D` view toggle
never changes the output. `/export` writes the **agent-lane** transcript
(entity visits are separate conversations).

- **Markdown** (archival): a header (session, workflow, timestamp, item
  counts, and an explicit incompleteness note when the client view has
  truncated older items), then the conversation with `## User` /
  `## Assistant` markers. Default mirrors the clean view plus one-line
  tool activity summaries; `--details` adds reasoning cycles (quoted) and
  full tool cards (fenced args + result previews). Errored tools keep
  their full card in both modes. Images are referenced by artifact id,
  never bytes.
- **JSONL** (SFT/CPT training): OpenAI chat schema, **one line per
  completed turn**, each line carrying the cumulative message prefix up
  to and including that turn's final answer — every line is a
  self-contained training example; the last line is the whole session
  (take just it for whole-session/CPT use). Unanswered turns
  (failed/cancelled runs) are **skipped** — a dangling user prompt is
  provider-hostile — and counted in the notice, never written to the
  file. Default lines carry **only** `messages` (strict validators
  accept them as-is); `--details` adds a `details` side field (that
  turn's tools/cycles/steers as full strings — deliberately
  not fabricated `tool_calls`: the client holds a humane rendering, not
  wire-faithful call structures; full traces live in the gateway run
  ledgers).

Honesty bounds: bodies export as rendered — prompts/answers full text,
tool args/results preview-bounded upstream by the client fold. Writes
refuse existing files (never overwrite), never create parent
directories, and `~` is not expanded. Paths with spaces are not
supported (composer grammar); one path token max.

### Attachments (`/attach`, drag & drop, `exec --attach`)

Files stage as PENDING chips (validated at attach: exists, regular
file, within the gateway's size cap when it declares one) and upload at
SEND on the worker thread — removing a chip before sending is a true
no-op. Refs ride the run as `context.attachments` (the agent lane's
preferred media key); text-like files inline into the model's context
server-side (120 KB/item), PDFs extract on `open_attachment`, images
need a vision-capable route, other binaries are listable-not-readable
(the attach notice says which).

- **The chips row is interactive**: a staged file's NAME opens its
  preview, and the `×` beside it unstages the file. Removing a chip
  before the send is a true no-op (nothing has been uploaded yet).
  Names are capped at 20 characters plus an ellipsis so one long
  filename cannot own the row; the preview header and the manager spell
  the full name out.
- **A picture in the transcript opens on a click**: the image a sent
  attachment shows, and a picture a run produced, open in the preview
  window when you click the picture or the first row of its title. A
  click is a press and a release on the same cell; a drag selects text
  there as everywhere else. The window takes the whole terminal and
  draws the picture as large as it fits, from a copy fetched again from
  the gateway (PNG, JPEG, GIF; up to 64 MB) rather than the 14-row one
  in the transcript. The title carries the picture's name (the file
  name of an attachment, the prompt of a generated picture), its size
  and its pixel dimensions; on a narrow terminal the name is shortened
  and those are kept. When the picture cannot be fetched or drawn, the
  window says why. While it is open, a run that starts waiting for an
  approval or an answer says so on the window's last row; the prompt
  opens when the window closes. `Esc` or `Enter` closes it.
- **Custody**: an upload or start failure blocks the send and KEEPS the
  chips (error card names the server detail); refs minted before the
  failure are cached, so the retry never duplicates artifacts. Chips
  clear only when the run actually starts — a `📎` line then records
  what rode the turn (and rehydrates on session restore). Send
  snapshots the staged set: a chip removed while the upload is already
  in flight still rides that run (you pressed send with it staged);
  removal governs the NEXT send.
- **Drag & drop**: dropping files onto the terminal arrives as a paste
  of their paths; a verified drop (engine spelling classifier +
  client existence check) attaches directly — nothing lands in the
  composer — with `Ctrl+O` as the undo (chips out, the raw path text
  back). Ambiguous pastes (prose, unescaped-space multi-drops on raw
  terminals, nonexistent paths) insert as text, byte-identical.
  Folders refuse (drop files, not folders).
- **Image attachments** render a mosaic preview in the transcript when
  they ride a run (and again on session restore) — you see exactly
  what was attached. Reminder: the image reaches the MODEL only on a
  vision-capable route.
- **Preview** (click the chip, `/attach preview [n|path]`, or `p`/`Enter`
  in the manager) opens the file's real bytes BEFORE it rides anything: a
  scrolling, line-numbered document for text-like files, or the picture
  itself for PNG/JPEG (same mosaic ladder as the transcript). Magic
  bytes decide the kind, never the extension. It is a look, not an
  attach — `/attach preview <path>` works on a file that is not staged
  and stages nothing. Bounds are stated, never silent: text previews
  the first 512 KB of a larger file and the header says so; invalid
  UTF-8 is labeled; tabs expand to 4 columns; long lines WRAP (the
  wrapped tail carries no line number, so the numbers stay a true index
  into the file) and re-wrap when the terminal is resized. ANSI escape
  sequences are removed so colored logs read, and the header says they
  were; BOM'd UTF-16 is transcoded and labeled. Known limit: BOM-less
  UTF-16 is indistinguishable from binary and refuses as such. The engine draws PNG and JPEG only — GIF/WebP/BMP/TIFF
  and PDFs say so by name and remind you the attachment itself still
  uploads and works. Reading and decoding run on their own thread, so a
  large photo shows `reading…` rather than freezing the interface.
- **Boundaries**: session uploads are PERMANENT server-side (the
  session's attachment index has no delete surface). `/new` and session
  switches discard pending chips with a notice. Chips never ride
  steers, `/queue` drains, or `/goal` runs; entity lanes refuse.
- **Headless**: `exec --attach <path>` (repeatable) uploads before the
  run starts and exits 1 on any failure — nothing spent.

### Voice (`/voice`, `/speak`, `/dictate`)

Same contract and wording as the Voice settings of Code web and every kit
app (ui-kit 0.7.1 `AfVoiceSection`). Speech is synthesised and transcribed
on the **gateway**; this client only plays and records audio on this
computer.

- **Engines.** `Text → speech` and `Speech → text` read
  `Gateway default · supertonic / supertonic-3` and
  `Gateway default · faster-whisper / large-v3` from ONE answer,
  `GET /api/gateway/voice/defaults` (the `output.voice` / `input.voice`
  capability routes) — never from the voice catalog's engine fields.
  `not set` = the administrator set no route; `unknown` = the gateway
  could not be asked ("The gateway's default voice routes could not be
  read. Requests still use them."). `Enter` on a row offers Gateway default
  or an override for this app from `GET /voice/voices?compact=true`.
- **Interrupting speech.** Submitting a new message stops current speech and clears
  queued narration before starting the next run or buffering guidance. This includes
  paused/preparing speech; late chunks/completions cannot resume the old reply.
  `/new`, `/clear` and switching conversations also stop current/queued speech.
  Typing alone and opening settings do not interrupt it.
- **Speaking a reply** (`Ctrl+P`, `/speak`, the `▶` at the top right of
  any message, or **Read aloud**): `POST
  /api/gateway/runs/{run_id}/voice/tts/stream` (before the first run, the
  session's media run `session_memory_<session id>`) with the text
  and only the fields you overrode (an empty request = the gateway's
  route). The gateway splits the text at sentence boundaries and sends each
  WAV segment as soon as it is synthesised; each segment goes to the
  speaker while the next one is synthesised. `♪ Preparing speech… · Esc
  stops` becomes a live histogram of what the SPEAKER plays at the first
  audio —
  `♪ Speaking… ▂▅▇▅▃ Ctrl+P pauses · Esc stops`. `Ctrl+P` (or the
  message's `‖`) PAUSES the reply where it is (`‖ Paused · Ctrl+P
  resumes`) and again RESUMES it; `Esc` stops at once and drops the
  stream, which ends the synthesis on the gateway. A refusal reads as one
  sentence, e.g. `Reading aloud failed: <the gateway's reason>.`
- **Message icons**: your messages and each final answer carry `▶` at
  their top right — a click reads THAT message; while it plays the icon
  is `‖` (pause), paused it is a lit `▶` (resume).
- **Read aloud narrates the run**: with Read aloud on, each reasoning
  cycle's own words are read as the cycle lands, then the answer, queued
  one after the other (the agent explaining what it does as it works).
  The reasoning channel is never read; an answer identical to the last
  cycle's words is read once; a restored history is never read.
- **Hold Space to talk** (on by default; `/voice space off` turns it
  off): on an EMPTY prompt, hold `Space`, speak, release — the words are
  transcribed and sent by default. Set **Voice messages → Review before sending**
  in `/voice`, or use `/voice auto-send off`, to place them in the editable prompt
  instead. With automatic sending on, they go exactly as `Enter` would (a task when
  idle, guidance while a run streams, a message under entity focus).
  Recording starts on the press itself (nothing is typed), and the row
  above the prompt shows a live histogram of your voice (its spectrum,
  updated ~20 times a second):
  `● Listening… 3 s ▂▃▅▇▅▃ release Space to send · Esc cancels`. A TAP
  is discarded unsent, and `Space` in a draft with words is ordinary
  typing. On terminals that speak the kitty keyboard protocol (kitty,
  Ghostty, WezTerm, foot, iTerm2 ≥ 3.5) the key-up ends the recording.
  Elsewhere (Terminal.app, …) only presses arrive: the key's auto-repeat
  tells a hold from a tap (no repeat within macOS's "Delay until repeat",
  read from your settings, plus 0.25 s = a tap), and the release is the
  moment the repeats stop — the approach Claude Code's `/voice` takes on
  the same terminals.
- **Dictation** (`Ctrl+R`, `/dictate`): `● Recording… 3 s · Ctrl+R
  transcribes · Esc cancels`, then `Transcribing… 4 s · faster-whisper /
  large-v3` (the override, else the gateway default). The 16 kHz WAV is
  uploaded as a session attachment (`POST /attachments/upload`) and sent to
  `POST /runs/{run_id}/audio/transcribe` with `provider`/`model` only when
  overridden and `language` when you named one; the text lands at the end
  of the draft. Too short, silent ("Nothing was heard. Check the
  microphone in Settings → Voice (Test), then try again."), no answer
  within 180 s, or a refusal: one sentence each, never a silent spinner.
  Before the first run of a session, transcription rides the session's
  media run, `session_memory_<session id>` (the gateway creates it on
  first use; Code web and Observer use the same run), so the first message
  can be spoken. Only a session id outside the gateway's run-id alphabet
  still answers "Start a conversation to enable dictation."
- **The screen** (`/voice`): Text → speech (choose a catalog voice, saved with its
  human label for this app), Speech → text, Voice messages (Send automatically /
  Review before sending; Ctrl+R always dictates into the draft), Output device (this computer's speakers, from
  AbstractVoice) + Test speaker (a short chime), Reply volume (`←`/`→`),
  Input device + Test microphone (3 s recorded with a live level meter,
  then played back), Spoken language (naming it skips detection:
  transcription is faster), Input level, `[x] Read aloud — Speak each new
  reply.`, Voice latency (`quality_preset`), and the last reply's
  `first audio 0.41 s · engine on cpu`. Saved in `prefs.json` under `voice`
  with the kit's `VoiceClientPreferences` keys. The client-only `voice_label` and
  `auto_send_voice` fields are never sent as synthesis parameters.
  The devices are this client's settings: a saved speaker or microphone that
  is not connected (or no longer opens) is replaced by the system default
  automatically, and the screen says so (`System default · saved speaker not
  connected`). An AbstractVoice too old to choose a speaker plays on the
  system default.
- **Host audio.** A terminal cannot play or record, and this crate ships no
  audio engine: the client runs `assets/voice_bridge.py` with the Python
  that has AbstractVoice (`--voice-python`, else the one next to the
  installed `abstractgateway`/`abstractvoice` command, else `python3`) and
  talks to it in JSON lines. Playback is AbstractVoice's
  `NonBlockingAudioPlayer` on the chosen output; recording is PortAudio
  capture (AbstractVoice's `audio-io` dependency). The bridge starts on
  first use and stays warm. Without AbstractVoice the first voice action
  says so and names each interpreter tried.

### Settings panels (`/settings`)

The Code web's right rail, as one overlay: the open panel on the left, the
rail on the right edge — **Activity**, **Files**, **Model**, **Workflow**,
**Workspace**, **Tools**, **Skills**, **Voice**, the web's order and names.
`←`/`→` (or `Tab`, or `1`–`8`) changes panel · `↑`/`↓` moves · `Enter`
changes the selected row · `Space` flips a `[x]` switch · `d` puts the row
back to **Gateway default** · `Esc` closes (an automation's Edit: `Esc` goes back to the automation). A picker or a text field opened
from a panel comes back to the same panel and row.

The panels follow what is selected:

- **This conversation** (`/settings`): the first line says `Conversation
  <title>`. Model (`Gateway default: <provider> · <model>.` until you pick a
  route; Reasoning effort, MTP depth; Behavior: Iteration limit, Context
  token limit, Stream replies), Workflow (this conversation's workflow, then
  **Default for new conversations** — see below), Workspace (`Current workspace`,
  then this conversation's workspaces — see [Workspaces](#workspaces-workspace)),
  Tools (Permissions and one `[x]` switch per tool; a process-spawning tool
  shows the gateway's command-sandbox state under its name, and the
  gateway's sentence follows the list; `More tool options` opens `/tools`), Skills
  (`[x]` per skill), Voice. These are the same settings `/model`,
  `/workflow`, `/workspace`, `/tools` and `/skills` change — one apply path.
- **An automation's calendar rule** (Workflow panel of a Daily / Weekly /
  Monthly automation): **When** (Daily / Weekly / Monthly), the `[x] Mon`
  day toggles, **on day** 1–31 or **last**, **Time of day**, then
  `in <zone> (this automation's time zone)` and the gateway's sentence for
  the stored rule (schedule-preview). Each change is one revision: the rule
  plus the automation's own time zone, max runs and stop time, which the
  terminal never edits.
- **An automation** (`e` in `/automations`): the rail shows **Sections
  (1–5)** — "the automation's definition — changes save as a new revision"
  — and only what a definition holds, named by what it edits: **1 Task and
  schedule** (the panel Edit opens on), **2 Model and limits**, **3
  Workspaces**, **4 Tools**, **5 Skills** (Activity, Files and Voice belong
  to a conversation; an automation's runs and folder are on its own
  screen). `1`–`5`, `←`/`→` or a click on a section switches; the current
  one is highlighted. The panel scrolls: `↑`/`↓`, `PgUp`/`PgDn`,
  `Home`/`End` move the cursor and keep its row in view (the first row
  shows the panel's top, the last its end), the mouse wheel scrolls
  without moving it. The header: `Automation <title>`,
  `Revision N` and the save line — "Changes are saved as a new revision and
  apply from the next run.", then "Saving…", "Saved as revision 4; applies
  from the next run.", "Not saved: …", or, when someone else saved first,
  "Not saved: the automation changed elsewhere. The latest revision is
  shown; make the change again.". While the panels are open they re-read
  the automation every 15 s and right after a save, so a revision saved
  elsewhere appears without reopening them. Every change is one `PATCH
  /automations/{id}` with `expected_revision`, writing the same
  `input_data` keys a conversation turn writes (`provider`/`model` +
  `_runtime.provider`/`model`, `_runtime.thinking`, `_runtime.speculation`,
  `_limits.max_iterations`/`max_tokens`, `_runtime.system_prompt_extra`,
  `tools` + `_runtime.allowed_tools`, `workspace`, `skills`); a value put
  back to the default is
  removed, never written as `""`. **Task and schedule** holds the definition
  form in the New automation dialog's sections and order: **What** (Workflow,
  Task), **When** (Repeat every (UTC); an email automation: **Check for new
  mail every**, never under 60 s), **Context** (Independent / Growing; a
  growing automation adds **Max growing context (tokens)** with the kit's
  help line — one revision with `context` `{mode: "growing", growing:
  {max_tokens}}`, the mode alone at the default 50000), **Tools** (Run
  without asking / Ask before each tool call), **Mailbox**, then **Title and
  limits** (Title; for a repeating schedule **Stop after this many runs** and
  **Stop at (UTC)** — empty = no limit; one revision with `trigger.config`
  `count` / `until`). **Mailbox**: **Email result** (`[x]`/`[ ]`; one revision with `notify`)
  and **Recipients** (**Only me (default)** / **Me and these addresses**).
  Without a usable mailbox (`GET /api/gateway/me/email`) the Mailbox shows
  "Connect a mailbox first — open My email" and the switch reads `[-] Email
  result — Connect a mailbox first.`. A refusal (the form's sentence or the
  gateway's) stays on the revision line. Tools
  switches between **All tools** and a **Custom allowlist**. The Workspace
  panel shows `Runs work in the automation folder`, then the automation's
  workspaces (the run level, see below).

**Default for new conversations** (the conversation's Workflow panel): the
workflow your ACCOUNT's new conversations start on, kept by the gateway
(`GET`/`PUT /api/gateway/accounts/me/preferences`, `default_workflow` of
`abstractcode.agent.v1`) and shared with the Assistant, AbstractCode in the
browser and the console's Accounts → Preferences. The first choice is the
gateway's own label, verbatim — **Gateway default (Basic agent)** — then the
workflows you may run. `Enter` picks, `d` puts it back to the gateway
default; each change is ONE `PUT` at once: "Saved.", or "Not saved." and the
gateway's sentence (the previous choice stays shown). Under the row: "Kept
by the gateway for your account: the Assistant and every browser use the
same choice. This conversation's workflow is picked above.", or the
gateway's reason when the saved choice no longer runs. A fresh conversation
and `/new` start on it; `abstractcode exec` without `--workflow` uses it too.
The workflow this computer remembered from before is uploaded once when
your account has none, then removed here (also when the gateway refuses
it; kept when the gateway cannot be reached). A gateway older than 0.13.1
has no such route: the panel says "This gateway does not keep a default for
your account (it needs a newer gateway): /workflow saves your choice on this
computer, as before."

### Workspaces (`/workspace`)

`/workspace` opens the Workspace panel. Its chooser is the one AbstractCode
in the browser, the gateway console, Flow, Observer and the AbstractAssistant
show, with the same words. Top to bottom:

- `Gateway: <the gateway's eligible workspaces>` — the admin's ceiling,
  verbatim;
- `[x] Use my default` — on: your account's default workspaces apply; off:
  this conversation keeps its own rows, starting from what applied;
- **Workspaces agents may use** — "Deny everything, allow listed
  workspaces" or "Allow everything, refuse listed workspaces";
- **Allowed workspaces** / **Refused workspaces** — each path with
  `(•) Read & write  ( ) Read-only  ( ) Refused`. A mode above the gateway's
  cap shows `(-)` with the gateway's reason ("The gateway allows this
  workspace read-only"); `Enter` on a row picks a mode or **Remove**s it;
- **Everything else** (under "Allow everything, refuse listed workspaces");
- **Add a workspace path** — the gateway checks the path;
- the private-workspace note and the effective line, verbatim;
- **My default workspaces** — your account's default (**Follow the gateway
  policy** returns to the gateway's).

Each change is one request with the full choice: `PUT
/api/gateway/sessions/{id}/workspaces` for the conversation (stored on the
conversation by the gateway, so every app opening it sees the same
workspaces), `PUT /api/gateway/workspace/policy/me` for your default. A
refusal shows the gateway's sentence followed by "Not saved." under the
control, and nothing changes; a change that is accepted shows "Saved". `d`
on the switch returns to **Use my default**. Runs started from the terminal
send no workspace list of their own: the gateway applies this conversation's
workspaces (or your default) when the run starts.

On an automation (its Workspace panel, and the **Workspaces** step of
`/automation`), the same chooser edits the automation's own workspaces, stored
in its definition as `input_data.workspace`; what they mean is the gateway's
dry run (`POST /api/gateway/workspace/effective/me`). On an existing
automation each change is saved as one revision; **Use my default** removes
the stored choice.

### Command sandbox

The gateway confines every process-spawning tool (`execute_command`,
`shell_exec`, `local_helper_start`, `execute_python`) to the run's
workspaces. The terminal shows the gateway's own words:

- **Tool cards** (the Tools panel and `/tools`): `Sandboxed to this run's
  workspaces`, or the refused / unsandboxed state, from `GET
  /api/gateway/discovery/tools`;
- **Run views** (the transcript, `/details` and Activity): each command shows
  one line, `↳ Sandbox: macOS sandbox-exec · 4 workspaces enforced` or
  `↳ Sandbox: none — refused`; an opened row and `/details` list the enforced
  paths with their modes, from the run ledger's `output.sandbox`.

**Activity** groups the work: for the conversation one group per model step
(`Start`, `Step 1`, `Step 2`, …) with its status (`Running`, `Waiting for
you`, `Failed`, `Done`), the newest open; for an automation one group per run
(`Run #3 · 2 h ago · completed`), the latest open, its steps read from that
run's ledger when the group opens (`Enter` folds and unfolds). **Files**
opens the conversation's files (`/files`) or the automation's folder.
**Voice** shows the engines ("Gateway default · supertonic /
supertonic-3", from the voice module's single `GET /voice/defaults` read),
Read aloud and Voice latency; `Enter` opens the voice screen (`/voice`).

### Quitting with a live run

The agent runs on the gateway — quitting this client never stops it.
Every quit gesture (`Ctrl+Q`, `/quit`, double-`Ctrl+C`) funnels through
one gate: idle quits instantly; a live agent run opens a modal with
three verbs — **leave it running** (Enter — the default: nothing is
sent, the run continues durably, relaunching this session reattaches),
**pause, then quit** (`p` — durable gateway pause; `/resume` after
relaunch continues it), **cancel it, then quit** (`c`). `Esc` stays.

Honesty mechanics: pause/cancel quit only after the gateway ACCEPTS the
durable command (up to 8s) — a failure shows an honest state offering
quit-anyway/stay instead of pretending delivery. Repeat quit gestures
always resolve to the safe verb (leave): `Ctrl+C`×3 or `Ctrl+Q`×2 leaves
the run going and quits, and cancel is never reachable by repetition. A run concluding while the modal is open
auto-quits (queued prompts are not started; the quit line lists them). Entity visits never gate — visits park on quit by design;
reopening resumes them. Honest limit: closing the terminal window
(SIGHUP/SIGKILL) shows no modal — the run continues and boot reattach
recovers it.

## Keys

| Key | Context | Effect |
| --- | --- | --- |
| `Enter` | composer | Send task / send steering |
| `Ctrl+J` | composer | Insert a newline — works in **every** terminal (it is the LF byte on the legacy wire); the composer grows to 4 rows |
| `Alt+Enter` | composer | Insert a newline (Option+Enter on macOS with "Option as Meta/Esc+"); `Shift+Enter` also works wherever the kitty keyboard protocol is live (kitty/Ghostty/foot from startup; iTerm2 ≥ 3.5, VS Code/Cursor, Warp via the mid-session probe) |
| `↑` / `↓` | composer at buffer edge | Recall sent messages (input history) |
| `Tab` / `Enter` | `/` and `@` completion dropdowns | Accept the highlighted entry (Esc dismisses; a fully-typed command submits directly on the first Enter; an `@` row becomes a chip, and the next Enter sends) |
| `Esc` | composer with text | Clear the composer |
| `Esc` | scrolled up | Jump back to the live tail — that press is consumed (it never arms cancel) |
| `Esc Esc` | while running, at the tail | Cancel the run (within 900ms). Under entity focus it explains instead: entity turns are non-interruptible |
| `PgUp` / `PgDn` | anywhere | Scroll the transcript (PgDn to the tail re-sticks) |
| `Home` / `End` | empty composer, or the keyboard outside it | The beginning / the end of the transcript; `End` re-sticks to the live tail as `Esc` does, `Home` lets older turns load as at the top. In a draft they move the caret (line start / end; `Ctrl+Home` / `Ctrl+End`: the draft's ends) |
| mouse wheel | transcript | Scroll (unsticks from the tail) |
| `Ctrl+D` | anywhere | Toggle detail view (thinking + tool results vs answers only) |
| `Alt+E` | anywhere | Cycle conversation focus: agent → entity visit 1 → … → agent. Cycle order is the order conversations were opened — it never changes with how the header paints chips. Option+E on macOS with "Option as Meta/Esc+"; `/focus <name\|agent>` needs no modifier setting. (`Ctrl+E` is move-to-line-end in the composer) |
| `Ctrl+T` | anywhere | Cycle theme |
| click on the workflow name | header | Workflow picker (as `/workflow`) |
| click on the provider/model | header | Model picker (as `/model`) |
| click on the user / connection light | header, right | Account menu: signed-in identity, Gateway, connection status (as `/status`), copy user id, and confirmed disconnect of this terminal |
| click on the workspace path (`⌂ …`) | status bar, middle | The conversation's authorised workspaces (as `/workspace`) |
| click on the session id | status bar, middle | Sessions modal (as `/sessions`) |
| click on the workspace mode | header | The conversation's authorised workspaces (as `/workspace`) |
| click on **Tools** | header | Grouped Tools, Skills and MCP server choices; opens the same panels as `/tools`, `/skills`, `/mcp` |
| click on **Docs** / **About** | header, right | Documentation assistant drawer / version and framework links |
| click on **Menu** | narrow header | Workflow, Model, Docs assistant, Theme, About and Connection status |
| click on context or token counts | status bar | Prompt-cache and context metrics for the latest call, run and session (as `/cache`) |
| click on GPU or memory meters | status bar | Gateway host resources (as `/resources`); opening the panel does not unload or change a model |
| click on `? keys + commands` | status bar | Keys and commands reference (as `/help`) |
| `Tab` to the header or the status bar, then `←`/`→`, `Enter`/`Space` | header, status bar | Moves between that bar's widgets and opens the one highlighted (reverse video) |
| click / `Tab`+`→`+`Enter` on **Theme** | header, right (or **Menu**) | Theme dropdown: every theme grouped Dark / Light; arrows, Page Up/Down and the mouse wheel preview LIVE; `Enter` or a click keeps it (saved like `Ctrl+T`); `Esc` restores |
| `Ctrl+P` | anywhere | Read the latest reply aloud; while it plays = pause; paused = resume (`/speak`; `Esc` stops). In one automation (`/automations <id>`): the selected run's reply; again = stop |
| `Space` (held) | empty prompt | Hold to talk: speak, release to SEND (`/voice space off` turns it off) |
| `Enter` | empty composer, the status line shows the attention chip (**N waiting for you**, **Automations · M new**, or **Automations · N waiting** on an older gateway) | Open the automation that waits for you (a pending approval or question first, else unseen results); a click on the chip does the same |
| `Ctrl+R` | anywhere | Dictate: start recording; again = transcribe into the composer (`/dictate`) |
| `Esc` | while speaking / recording | Stop the spoken reply / cancel the recording — that press is consumed (it never clears the draft or arms cancel) |
| `Ctrl+G` | anywhere | Fold / unfold the `/stance` panel |
| `Ctrl+L` | anywhere | Force a full-screen repaint (`/redraw`) — recovers from a terminal clear |
| `Ctrl+O` | while a drop's chips are still pending | Undo the newest file drop: chips out, the pasted path text back in the composer. Expires once the chips ride a run or are removed |
| `?` + Enter | empty composer | Open the keys + commands reference (the footer's `? keys + commands`) |
| `Ctrl+Q` | anywhere | Quit |
| `Ctrl+C` | anywhere | Clear the current prompt (if any) and arm quit — a second Ctrl+C within 2s quits (with a live run, the quit gate opens; a third press = leave & quit) |
| click outside | ordinary dialogs | Close without activating the control underneath; the tool approval, the agent question and the "Disconnect this terminal?" confirmation stay open until answered |
| wheel | a dialog | Scroll the dialog's content wherever the pointer is; the wheel over a tool approval or an agent question never scrolls the conversation behind |
| `↑↓` + `Enter`/`Space` | pickers | Move + choose — Space confirms too, single-select semantics (theme picker previews live) |
| `Tab` | anywhere | Move focus (composer ↔ transcript ↔ modal fields) |
| any character | transcript focused | Return focus to the composer and keep the character — typing is never dropped because focus wandered. `/` opens the command dropdown the same way |
| paste / file drop | transcript focused | Same: pasted text lands in the draft, a dropped file becomes an attachment chip, and focus returns so you can type the prompt that goes with it |
| `Ctrl+A` / `Ctrl+E` | composer | Move to line start / line end (`Home` / `End` also work) |
| `Alt+B` / `Alt+F` | composer | Move one word left / right (`Ctrl+←` / `Ctrl+→` also work). Hold `Shift` on any form to extend the selection |
| `Ctrl+W` / `Alt+D` | composer | Delete the word before / after the caret (`Alt+Backspace`, `Ctrl+Backspace`, `Alt+Delete`, `Ctrl+Delete` also work) |

### Modal keys

| Modal | Keys |
| --- | --- |
| approval | `a` approve · `A` approve all (sets permissions: `all`, sticky per session) · `d` deny · `f` toggle full JSON of the calls · `Esc` defer (the run keeps waiting; Enter on the empty composer reopens) |
| ask (agent question) | `Enter` send the answer · `Esc` keeps the run waiting |
| `/review [on\|off\|rounds N]` | The verifier the agent must pass before it may conclude (`/verify` too); same as `--review` / `--review-rounds` |
| `/iterations [n\|off]` | Iteration budget requested for new runs (`_limits.max_iterations`; `/iters` too). Bare reports what is in force and where it came from; `off` takes the server's own. Applies to the next run; persisted |
| `/tools` | Arrows / Page Up/Down / mouse wheel browse · Space/Enter cycles Off → Ask → Auto · `c` cycles the current category (Mixed starts at Ask) · named Off/Ask/Auto buttons apply to the selected row · Esc closes |
| `/queue` | `↑↓` select · `x` remove · `u`/`d` move up/down · `c` clear all · `r` resume a paused queue · `e` pop the prompt into the composer for editing · `Enter`/`Esc` close |
| chips row | click a staged file's name to preview it · click its `×` to unstage it |
| `/attach` manager | `↑↓` select · `Enter`/`p` preview · `x` remove · `c` clear · `b` browse (file picker) · `Esc` close |
| attachment preview | `↑↓` scroll · `PgUp`/`PgDn` page · `Home`/`End` ends · `Enter`/`Esc` close |
| `/attach` picker | type to filter · `↑↓` move · `Enter` descend into a folder / attach the file (marked set when non-empty) · `Space` mark files for multi-attach · `Backspace`/`←` parent folder (filter empty) · `Esc` close |
| `/resources` | `↑↓` move (model, cache and totals rows are all reachable; admin keys act on the selected MODEL row) · `u` unload → `y`/`Enter` confirms · `f` force-unload (confirm labeled FORCED) · `n`/`Esc` cancel an armed confirm · `k` lock/unlock residency · `e` context estimate (inline result) · `r` refresh (re-probes capabilities while the contract is unconfirmed) · `Enter`/`Esc` close |
| `/entities` | `↑↓` browse (the identity card follows) · `Enter` talk (opens its visit, as a lone `@` chip does) · `t` leave a task (title prompt) · `e` end that entity's open visit · `Ctrl+D` show per-section provenance · `Esc` close |
| `/workspace` | the Workspace panel: `↑↓` move · `Enter` changes the row (a mode picker, the posture, **Add a workspace path**) · `Space` flips **Use my default** · `d` back to **Use my default** · `Esc` close |
| `/settings` | `←`/`→`/`Tab`/`1`–`8` panel (an automation's Edit: `1`–`5`, or a click on a section) · `↑↓` move · `PgUp`/`PgDn`/`Home`/`End` · wheel scrolls · `Enter` change · `Space` switch · `d` Gateway default · `Esc` close (an automation's Edit: back to the automation) |
| `/sessions` | `↑↓` move · `Enter` continue / open `Archived · N` / unarchive · `a` Archive → `y` archives, `n`/`Esc` cancels · `u` Unarchive · `n` new conversation · `r` refresh · `/` search (typing filters on title + id; `Backspace`; `Esc` clears it) · `Esc` close |
| `/automations` | `↑↓` move · `Enter` open / open `Archived · N` / unarchive · `Space` Active · `g` Run now · `x` Stop · `e` Edit · `a` Archive → `y`, `n`/`Esc` keeps it · `u` Unarchive · `n` new · `r` refresh · `Esc` close; in one automation `↑↓` select a run or a wait · `PgUp`/`PgDn`/`Home`/`End` and the wheel scroll the selected run's output · `l` lists its artifacts · `y`/`n` approve/deny · `d` Discuss · `w` Folder · `Ctrl+P` read aloud · `o` Open as chat (or `Enter` on a run; `Esc` back) |

## Selected content

Click a mapped assistant passage to highlight a word, then choose **Explain**,
**Use as context** or **Change** in the action row above the composer. The action
adds quoted content to the existing draft; review it and press the normal Send
key when ready. Sending uses the same new-run or active-run steering behavior as
other coding prompts. Selection itself never sends, executes tools or approves work.

A second click selects a sentence and a third selects its paragraph. Dragging
selects a source span across wraps. Table cells include their header, row and
column in the quoted context; code includes language and source lines. Local
context excerpts surround the selected passage and label omitted earlier/later
text. **Word**, **Sentence** and **Paragraph**, **Cell** or **Code block** change
units. Narrow windows use **More** or **Actions** for the same choices.

The controls reuse the existing one-row spacer, so selecting does not move the
transcript under the pointer. Tab reaches the action host; Left/Right choose a
visible action, Enter or Space activates it, and overflow menus use Up/Down and
Enter. Esc cancels selection and any active voice capture/playback while preserving
the coding draft. **Cancel** also preserves the draft. Finish or clear a slash-command
draft before adding selected context; the app refuses to append context to a command.

Mapped selection covers assistant Markdown prose, tables, code, plain/rich Feed
blocks and streamed replies. User cards, custom tool previews and custom JSON
blocks retain screen-copy selection until their producers supply source geometry;
these regions do not offer semantic context actions. Links, scrollbars, disclosure
controls and playback buttons keep their normal behavior. Source replacement or a
session/conversation change clears stale selection.

## Transcript vocabulary

The transcript reads as TURNS. Your message opens each one as a tinted
CARD (`▌ ❯ …` on the theme's raised surface, an accent bar down its left
edge) so it stands out while you scroll; a `══ assistant ══…` rule closes
the turn with the answer (markdown). Between them, each reasoning cycle is
a collapsible PANEL, folded by default to one row:

```
▸ cycle 3  I'll read the manifest, then run the tests   2 tools ✗1 ✓1 · ∴ 12 words · 4.1s · 9.8k↑ 210↓ tk
```

— the model's first words (or, for a cycle that only called tools, the
names of its calls), its calls counted by status, a `∴ N words` note when
the row hides a reasoning channel, and the model call's duration, token
cost and — when the provider reports it — how much of the prompt was
served from cache. When the row is narrow, the stats drop first, then the
note; the status counts always stay. A click on the row opens the panel
(`▾ cycle 3 ──── …`) with the content as markdown, the labeled reasoning,
and every tool call of the cycle as a full card; a second click folds it.
Opening scrolls the header toward the top of the view. `Ctrl+D` /
`/details full` opens every cycle at once (there the rows are not
toggles).

| Element | Item |
| --- | --- |
| `▌ ❯ …` (tinted card) | Your task (turn opener) |
| `▸ cycle N  words…  chips · stats` | One reasoning cycle, folded (click to open) |
| `▾ cycle N ──── chips · stats` | The same cycle, open |
| `∴ reasoning  N words` | The cycle's reasoning channel (open panels) |
| `✓ name · ok` | Tool call: glyph, name (info ink), status word; args below |
| `? · awaiting approval` / `» · running` | Tool paused / executing |
| `✗ · failed` / `⊘ · denied` / `◌ · interrupted` | Failed / denied / run ended first |
| `↳ …` | A tool error, attached under its card (error ink) |
| `│ …` | Tool result output (JSON output is laid out instead: indented, keys / strings / numbers in the theme's syntax inks) |
| `▶` / `‖` (top right) | Read this message aloud / pause it |
| `══ assistant ══…` | The answer (markdown; `✦ assistant (update)` mid-run). When the gateway names the turn's author the rule reads `✦ basic-agent · agent` for the agent and `● Castor · entity` for an entity, the mark in the entity's own colour |
| `↪ steer` | Guidance you sent mid-run |
| `▦` | Generated image (unicode mosaic) |
| `·` | Informational notice |

Three voices, three markings: prose is the model's (content as markdown,
reasoning in the muted ink under its label), `│` is tool output, `↳` is an
error. A tool call that ran before any cycle in its turn stands alone as a
one-line row with its own `▸ N lines` disclosure.

The bottom line of the window (the status bar) shows the instruments on
the left, the folder this session was launched for (`⌂ ~/…`; the
`--workspace` root, else the current directory) and the session id in the
middle, and the
`hold Space to talk` hint (`Ctrl+R speak` with the gesture off), and — when a turn's answer came from an
agent subrun while the wrapper root run was still open on the gateway —
the discreet `◌ root finalizes on gateway` marker (nothing to do: the
gateway finalizes the root server-side).

**`/details full` truncates nothing.** *Every* body renders
whole: your own prompts and steers, tool arguments, result bodies, tool
errors, thinking and its reasoning channel, error and info notices,
memory-probe digests, and an image's fetch error. No row cap, no
`[#TRUNCATION …]`, no elision of any kind. The client keeps the full
text the ledger reported — nothing is shortened on the way in either —
so the full view has everything to show; use the scrollback (or
`/export`, which writes the uncut arguments in its detailed mode) to
read a long one. A failed tool shows its error AND its output: the
error says that it failed, the body says why.

The FOLDED view is a summary by definition: a cycle is one row, and
what it hides is named on it — the calls counted by status (a failure or
a pending approval stays visible as `✗1` / `?1`), the reasoning as
`∴ N words`. Bodies outside cycles are bounded and anything cut is
labeled (`… (+N more lines)`); result bodies elide middle-out so their
final lines (the `wc` total, the test verdict) survive. Asks TO you are never truncated in either mode, and neither
is the approval modal's `f` JSON view — a question you cannot fully
read is a question you cannot answer.

Entity conversations reuse the same vocabulary. After each entity turn a
`·` line counts what the probe reported (memories in context, diary
entries, tools ran); the full memory digests sit behind the details toggle
(`Ctrl+D`). Tool cards in entity transcripts come from the run's ledger
(`tool_details`), never from reply prose.

## What this client decides, and what it only shows

AbstractCode's TUI is a **thin host**. The gateway is the single place run
semantics live, because the same session is meant to be watched from
AbstractObserver, a web client, or a chat bridge, and all of them must show the
same answer to "did it finish, and what do I do about it?" A verdict derived
locally by each host would drift between hosts.

So the loop's terminal node authors the verdict and this client renders it:

| Field on `result.output` | Who writes it | What the host does |
| --- | --- | --- |
| `stop_reason.code` | agent loop | `final_answer`, `iteration_budget`, `stuck_repeat`, `stuck_oscillation` — carried, never interpreted for wording |
| `stop_reason.finished` | agent loop | drives the ⚠/✓ glyph and the `exec` exit code |
| `stop_reason.label` | agent loop | printed verbatim in the fixed chrome (`last run: …`) and as the headless one-liner |
| `stop_reason.headline` + `.remedy` | agent loop | printed verbatim as the conclusion card |
| `stop_reason.budget_exhausted` | agent loop | whether the iterations were actually SPENT — false for a stuck-loop stop; carried so no host re-derives the cause |
| `notices[].{code,severity,text}` | agent loop | `text` printed verbatim; `severity` picks the ink (`error` renders as an error line, anything else as info); `code` is the stable key |

**Engines without this contract** send no `stop_reason`. The host then
reports the bare fact — "the agent STOPPED, it did not finish" — and says
explicitly that the engine reported no reason. It does not guess one: an
exhausted budget and a stuck-loop stop both arrive as
`outcome: "iteration_budget"`, and only the engine can tell them apart.

## Gateway compatibility (0.13.1 and round 16)

The terminal works end to end on the released AbstractGateway 0.13.1 and on
AbstractGateway 0.14 (round 16). Of the 67 gateway routes it calls (method +
path under `/api/gateway`, checked against the route table of both
releases), exactly one is round-16-only: `POST /automations/schedule-preview`
(the When line of **New automation** and the line under a calendar rule in
an automation's Edit). It ships with the `schedule@2` trigger (Daily, Weekly,
Monthly, Once at… in the account's time zone).

- **Probed once per session.** The first preview answers it: a 404/405 means
  this gateway lacks the round-16 schedule API, and nothing asks again. A
  create made before any preview probes first, once.
- **One sentence, in place.** Where the feature would be — the line that
  shows the next run — the terminal says "Not available on this gateway
  (needs AbstractGateway 0.14)." It never shows the route's raw error, never
  as a toast, never twice.
- **The flow stays usable.** On 0.13.1 the When step keeps **Repeat** (UTC
  interval), **Once at…** (the time is read as UTC there, and the step says
  so) and **When an email arrives**; **Continue** always works. **Daily**,
  **Weekly** and **Monthly** are shown as `(-) Daily · needs 0.14`; choosing
  one is refused with the sentence. Create sends Repeat and Once as
  `schedule@1`, the trigger 0.13.1 runs.
- The account's default workflow (`/accounts/me/preferences`) exists on
  0.13.1; a gateway without it (404 or 405) gets the panel's own "needs a
  newer gateway" line, and `/workflow` saves on this computer as before.
- `@` mentions (`POST /sessions/{id}/mentions`, the `mentions` key on
  `POST /runs/start`) and the turn's `author` need AbstractGateway 0.21.0. On
  an older gateway `@` says "This gateway does not offer mentions yet." once
  and then offers nothing, the `mentions` key is ignored, and every answer
  reads `assistant` as before.

### Automation actions show a pending state

`space` Active, `g` Run now, `x` Stop, `a` Archive and `u` Unarchive mark
their row at once: the switch reads `[…] Active` with "Pausing…" or
"Activating…"; the other actions show their own words ("Starting a run…",
"Stopping…", "Archiving…", "Unarchiving…"). Input for the controls is ignored
until the answer. The gateway accepts a command when it is queued and its
controller applies it moments later, so the row stays pending until a
re-read shows the new state, or until the last follow-up read (about 4 s).
Then the row shows the result ("Automation paused.", "Run requested.", …). A
refusal ends the pending state with the gateway's sentence. A revision save
in an automation's Edit panel marks the row being saved with `…` next to
"Saving…", ignores further changes until the gateway answers, then reads
"Saved as revision N" (or why it was not saved).

## Status surfaces

- **Header**: wordmark · workflow · route · entity chips · cockpit facts ·
  session id · connection orb (green ok / red down). With no override the
  route names what "gateway defaults" resolves to — the gateway's
  configured text route, replaced by the model that actually served once
  a run reports it. The facts span carries the workspace directory's
  basename, the workspace access mode, `skills N · mcp N` (when nonzero),
  and the session token total at rest. One chip per entity conversation
  (`◆castor parked`, `◆castor ✎42s` while a turn runs); chips render
  whole or collapse into an honest `+N` tail at narrow widths — the
  **focused** chip always renders (painted first when it would otherwise
  hide), while `Alt+E` keeps cycling in open order regardless of paint
  order; facts paint after chips and clip first.
- **Activity strip** (while running): spinner · current activity · cycle ·
  the in-flight model call (`model call 14s · 41 tok/s (last call)` —
  elapsed from the started record, rate from the previous completed
  call's usage receipt; ≥60s appends "provider may be slow") · elapsed ·
  live token counts · `ctx` (input tokens of the latest model call — the
  live context size) · `cache` (tokens served from the provider cache,
  when reported) · tool count · per-cycle output sparkline. When idle:
  session totals + last context size; a fresh session shows its session
  line instead of a blank row.
- **Status bar**: the persistent instrument row — first, while something
  waits for you, the attention chip. On a gateway with your event stream
  (`GET /api/gateway/me/events?after=`, `GET /api/gateway/me/events/stream`)
  it follows that stream: **N waiting for you** (approvals and questions
  raised and not yet answered, seen or ended), **Automations · M new**
  (automation results raised above the last one seen), or both
  (**N waiting for you · M new**); absent at 0. The stream is read at start
  and when the gateway comes back; its live tail (SSE, resumed with
  `Last-Event-ID`) stays open only while you are at the terminal (a key,
  click or paste in the last 5 minutes), otherwise one catch-up read per
  minute. An automation event re-reads the automation list (one read per
  burst), so `Enter` on an empty prompt or a click opens the automation that
  waits. On a gateway without the stream (404) the chip is
  **Automations · N waiting** (N = the automations'
  `attention.pending_waits + attention.unseen_count` summed, the badge on
  the Code web's Automations header), read every 15 s ONLY while something
  waits or an active automation asks before each tool call — then `ctx used[/window] tk
  ([%,] declared)` (the window comes from `/context`/`--max-tokens`;
  warn ink ≥75%, error ≥90%; no declaration = the honest absolute) ·
  session tokens (`N↑ N↓ tk session` when the provider reports the
  split; the honest `N tk session` total when it doesn't) · `gpu N%`
  (when the `/gpu` meter is on) · `mem N%` (host RAM from the last
  `/resources` fetch — graded on the rounded percent, warn ≥75% / error
  ≥90%; `mem N%*` marks a stale snapshot after a failed refresh; absent
  when no percent is known) ·
  `? keys + commands` (+ error detail when the connection drops). Tools,
  Skills and MCP share the header Tools menu; Theme and the signed-in
  identity/connection menu live at the header's right. The key legend lives behind `?` (bare `?` +
  Enter) and `/help`; the phase/focus teachings live in the composer
  placeholder. When the row is too narrow for every instrument,
  segments drop WHOLE from the right — never `…` fragments.
- **Screen recovery**: `Ctrl+L` / `/redraw` force-repaints the whole
  frame — recovery from an external terminal clear (Cmd+K), which a
  damage-tracked renderer cannot detect on its own.

## Assistant drawer

Open **Docs** (under **Menu** on narrow terminals) or run `/docs`. The drawer
uses message bubbles with a separate composer, Markdown answers and scrolling.
**Documentation** answers questions about AbstractCode documentation and the main
conversation. **Companion**, opened by the avatar or account menu, answers questions
about the conversation and run state currently loaded in this client. These have
separate titles, conversations and drafts; there are no scope tabs.
Closing the drawer preserves them and your coding draft.

Both use the Gateway-hosted `docs-qa@0.1.1:docsqa001` grounded question workflow.
Both modes receive a fresh, explicitly labelled snapshot of user requests, guidance
and assistant replies from the main conversation, including visible streaming content.
Tool payloads and hidden reasoning are excluded. Messages are never shortened and
there is no message-count or character limit: the snapshot holds the newest whole
turns (a request plus the guidance and replies after it) up to 50,000 tokens:
the same rule the Gateway applies when it replays a session, with a
characters / 4 estimate (the Gateway counts with AbstractCore's estimator). A
newest turn larger than the window is still included whole. When older messages
are left out, the snapshot begins with a `#TRUNCATION` note that counts them, and
the drawer shows the same count beside your question.
Docs additionally supplies the corpus from `/docs/corpus?app=code`, cached separately
from conversation context. The snapshot includes session/run identity and state, and says when earlier records are
not loaded. These questions do not steer, approve or execute tools in the coding
run. Switching coding conversations starts a separate run-question history.

Missing documentation or failed runs display an error. **Retry** submits the
question again; temporary connection errors follow the existing run. **New
conversation** clears the selected scope after the current answer finishes.
A genuine approval or user-question step takes priority over the drawer.

The terminal displays completed answers and keeps native history while the
process is open. It has no native history selector or attachments; Gateway
assistant sessions remain durable independently.

### Companion and side-conversation controls

The action row uses ↑ Send, ＋ New conversation, ● Record / ■ Stop recording,
⚙ Companion settings, and ↻ Retry after failure. Icon controls have accessible
labels and hover/focus explanations. The microphone destination is the selected
side conversation, with editable transcription before sending. Esc cancels it;
changing the main session or resetting that side conversation discards late input.

Open Companion settings from the account menu or drawer gear. It offers:

| Setting | Default | Effect |
|---|---|---|
| Enable companion | Off | Show the activity avatar and enable companion interaction preferences |
| Appearance | Halo orb | Preview all 44 catalog designs and activity phases before saving |
| Animate activity | On | Activity motion; off gives reduced motion |
| Offer comments | Off | Short change-driven observations through Gateway |
| Read side replies | Off | Narrate new side replies and accepted comments through the shared speaker queue |
| Speaking voice | Main assistant voice | Independent Gateway catalog voice; main device and volume settings remain in force |
| Position | Top right | Top right or Bottom right within the transcript, clear of composer and audio rows |

The avatar floats below the right header controls or at the bottom right, with its caption and action
row centred together. Empty artwork cells leave the transcript visible; only
the shape, caption and controls paint above it. Occupied terminal cells replace
the underlying glyph, including soft edges and glow. It does not reserve a sidebar
or reduce transcript width. Controls elsewhere
continue to use the normal keyboard/mouse focus path.

The avatar reflects observed activity: ready, thinking, executing tools, waiting,
recording, speaking or error. Paused speech is static. Below 120 columns or 22 rows
it becomes a compact control. The full avatar yields to drawers, modals and entity
focus. It does not load a model or initiate microphone capture.
Hover visibly leans with a raised hand while listening, rests lower with a dimmed
downward gaze and sequential pulsing indicators while waiting, and bobs with
thruster sparks while working. Ready breathes at2fps, Waiting uses6fps and active
phases use up to12fps; Error stays still. Halo intake/emission rings distinguish
Listening and Speaking even at a fixed audio level. Reduced motion stops clocks.
Ready eyes follow actual terminal pointer movement or clicks and center after two seconds of
inactivity. Abstract orbs turn subtly; tracking samples at up to12fps. It stops
outside Ready, in reduced motion and when hidden. Error is static with red X eyes
for Hover/Rover, or one central X for Eye. A terminal failure stays in Error until
a new run or higher-priority activity. New live tool/run failures hold Error for at
least one second, including during speech or an immediate recovery; each new failure
restarts that second. Replayed history never triggers the transient cue, and leaving
the session or hiding the companion clears it. Pointer movement never starts a task.

While speech is playing or paused, the bottom histogram and avatar action row
include ‖ Pause / ▶ Resume for that current audio. The bottom control sits directly
beside the live histogram at narrow and wide terminal sizes. They never select a different
message or start a reply. Message-level play/pause controls remain available.

Appearance opens a silent preview with all 44 catalog styles and Ready, Listening, Thinking,
Working, Speaking, Waiting and Error phases. A selected phase is held; **Auto cycle**
advances phases about every 3.5 seconds. **Pause motion** freezes the demonstration.
Keyboard controls are 1–7 for phases, left/right to step and c to cycle/hold.
The preview labels the saved appearance **In use** and another choice **Not applied**.
The saved design is initially focused and a ● marks the selected design even when
keyboard focus moves. **Enter** on a focused design applies it and closes the
preview. Clicking a design only previews it; **Apply avatar** also saves and closes
the preview to show the new avatar immediately; Cancel/Esc discards it. Preview playback can be
started explicitly with reduced motion enabled, without changing that preference.
The preview has no inference, recording or speech side effects. Choose **Watch Halo**,
**Watch Wave**, **Watch Hover**, **Watch Rings** or **Watch Eye** for the enhanced
reference procedures; similarly named original shaded styles retain their identities.

Automatic comments use a dedicated grounded-QA conversation, separate from manual
Documentation/Companion history and coding commands. They require a new meaningful visible
conversation revision, allow one request at a time and enforce at least 60 seconds
between attempts, including failures. Restoring/loading earlier history establishes
a baseline; tool payload/hidden-reasoning changes do not trigger a request. Changes
coalesce and stale, duplicate or NO_ADVICE responses are not displayed. The cap is
per running TUI process; shared multi-client ownership is not implemented here.

Comments read the same snapshot as Companion questions (the 50,000-token history
window above) and are shown whole; the request asks the model for two short
sentences. The side assistant has no history-browsing tool. Older history can be
loaded into the client before asking again; omission notes remain explicit.

Preferences live under `companion` in the client's prefs.json. They do not change
Gateway defaults or entity-owned appearance/voice. Device preferences stay local.
Queued automatic side speech respects current opt-out settings, source session and
side-conversation identity, waits behind active speech/recording, and shares Stop.
Side speech failures notify without modifying the coding transcript.


## Final-answer recovery

A completed answer is displayed as the normal assistant response, outside collapsed
reasoning cycles. Reconnect terminal checks drain the last ledger page and reconcile
readable canonical run output before declaring an answer missing. Late canonical
completion can replace the current provisional missing-answer notice and summary;
helper outputs, arbitrary cycle text and failed/cancelled/previous turns cannot.
The existing message playback and historical read-aloud suppression remain in force.

## Session-list discovery

The conversations board first requests up to 200 turn-root summaries, then a
larger metadata-only listing when older roots exist. It never requests ledger
lengths or ledger-derived metrics to discover conversations. The board labels
partial results; turn counts on a partial listing are floors. Opening prompts
are filled in progressively. Refresh keeps the last Gateway snapshot and known
titles visible, and a refresh error leaves them available. Repeated refreshes
while a listing is in flight are coalesced.

## Caching and context

The gateway enables prompt caching automatically per run when the provider
supports it. Interactive sessions take the server default; there is nothing to
configure. `/cache` is a scrollable panel (`↑↓`/`PgUp`/`PgDn`) reporting three
scopes:

- **route** — the requested route, the model that actually served the run,
  whether that provider/model supports prompt caching (and in which mode), the
  pair the capability probe asked about, and how many calls carried a
  provider-reported hit count.
- **latest model call** — context sent, its new-vs-carried split with
  percentages, cache hits, output tokens, call time and output tok/s.
- **this run** and **session (every run in this conversation)** — model and
  tool calls, token totals, re-send amplification (input sent per output
  token), cache hits against reported input, cumulative new-vs-carried,
  peak context with a count of context resets, and model time with the
  per-call average.

Token counts are exact (`29,200`), not the chrome's rounded `29k`: the panel is
the detail view opened when the rounded number was not enough.

Two kinds of number live there and are never mixed silently. Cache hits are
provider-reported; local providers (e.g. LM Studio) often cache without
reporting hit counts, and the panel says "never reported by this provider"
rather than inventing a zero that would read as a cold cache — once any call
reports a count, a later zero is labeled as a real miss. The new-vs-carried
split is DERIVED client-side from consecutive context sizes (the carried part
is the prefix a cache can serve), and is labeled "derived" everywhere it
appears. A context that shrank is counted as a reset, and credits nothing as
carried — the cached prefix is gone.

### `--no-prompt-cache`

`exec --no-prompt-cache` opts a headless run out of the runtime prompt cache by
sending `_runtime.prompt_cache = false` in the run's start vars. Absent, the run
takes the gateway default (on). It exists so one gateway can serve both sides of
an A/B measurement: the cached and uncached lanes then differ only by that key.

```bash
# uncached lane
abstractcode exec "<prompt>" --session bench-off --workflow react-agent:react \
  --provider mlx --model mlx-community/Qwen3-4B-Instruct-2507-4bit \
  --no-project-context --no-review --permissions read --max-iterations 4 \
  --no-prompt-cache

# cached lane: the same command without --no-prompt-cache
```

**Scope.** The flag reaches the model calls of the run `exec` starts, and only
those.

- **It is `exec`-only.** The interactive client always takes the server default.
- **It does not reach flow-graph bundles.** `coding-agent`, `basic-agent` and
  `multiagent-coding` — `basic-agent` is the gateway's shipped default — run their agent loop in
  an Agent-node child run. The visual-flow compiler builds that child's
  `_runtime` namespace from an explicit inheritance list: provider, model,
  thinking, audio policy, transcription language, skills block and
  `prompt_cache_binding` are carried across; **`prompt_cache` is not.** The child
  therefore resolves the posture for itself and takes the gateway default,
  whatever the parent was sent. Flow-graph bundles cannot be A/B'd from the
  client today.
- **Use `--workflow react-agent:react` for an A/B.** Its model calls run in the
  run `exec` starts, so the posture governs them.

**Verify the lane from the ledger, never from the flag.** On providers with an
in-process cache, every model call that received a cache key carries
`metadata.prompt_cache`. Absence of that metadata on *every* call is what proves
an uncached lane; presence on any call in a lane you believe is off means the
flag did not reach it. Check before trusting any comparison built on it.

### What to expect when the cache is on

Caching removes prompt prefill, not decoding, so the gain grows with prefix
length and shrinks on short prompts with long answers, and it varies by model
architecture.

Measured through this client over three-turn sessions at ~5.6k-token contexts: a
full-attention 4B served 96% of its prompt tokens from cache after the first
turn, and two hybrid-attention models (4B and 27B) served about 47%, spending one
turn rebuilding where the transcript first grows. Turns after the first were
roughly twice as fast on those models, though the ratio moves by up to ×2 between
repeat runs — treat it as an order of magnitude, not a figure. The first turn is
slightly slower, because it builds the prefix cache the later turns reuse.

GGUF models are the exception to watch: llama.cpp reuses the prefix on its own,
and setting a cache key replaces that reuse rather than adding to it. The
recorded comparison came out slower with the key, but it ran on CPU (Metal
offload is disabled once PyTorch is in the process), so it is not a verdict for a
GPU-offloaded GGUF host. Benchmark your own workload before enabling it there.

See
[AbstractCore's prompt-caching guide](https://github.com/lpalbou/AbstractCore/blob/main/docs/prompt-caching.md)
for the per-model support matrix, the pending measurement list, and the
measurement method.
