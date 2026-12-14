# abstractcode

AbstractCode on [AbstractTUI](https://github.com/lpalbou/AbstractTUI): a reactive
terminal client for the [AbstractGateway](https://github.com/lpalbou/abstractgateway)
control plane. The coding agent runs **durably on the gateway**; this binary is the
cockpit — it starts runs, streams their ledgers live, renders reasoning cycles,
tool calls, and answers as they happen, resolves tool-approval and ask-user waits,
steers the agent mid-run, and keeps a durable session with server-side history.

Status: **0.17.0**, pre-alpha. What's new in 0.17.0: **Home** and **End** go to the
beginning and to the end of the transcript when the composer is empty (in a draft
they still move the caret). What's new in 0.16.0: on the computer that runs the
gateway, `abstractcode` works with nothing to set up; `abstractcode login --account <name>`
signs in with a password and `abstractcode logout` ends it; a saved sign-in is used only
for its own gateway and wins over a token left in the shell; a picture in the
conversation opens full-terminal on a click. What's new in 0.15.0: `@` mentions an entity from
the conversation and every answer names its author (`✦ basic-agent · agent`,
`● Castor · entity`); the agent leaves what you ask an entity to that entity, and
a message to entities only does not reach it (`@` lists the agent first); one
automation reads as panels, with its runs as a table and the selected run's output
you can scroll with the wheel; built on AbstractTUI 0.8.0
([CHANGELOG.md](CHANGELOG.md#0150---2026-11-10)).

## What it looks like

```
 ▲ AbstractCode  basic-agent  ·  lmstudio · qwen3.6-35b  ·  skills 2       127.0.0.1:8080 ●
 ❯ you
   Create a snake game in rust, then run the tests.
 ∴ cycle 1
   I will scaffold the crate first…
 » write_file · running   {"file_path":"src/main.rs", …}
 ✓ cargo_build            exit 0 — 0 warnings
 ✦ assistant
   Done — the game builds clean and all 12 tests pass. …
 ⠹ cycle 3 · model call 4s · 39 tok/s (last call) · 42s · 8.1k↑ 612↓ tk   ▂▃▅▂▇
❯ ▐ describe a task — Enter sends · Ctrl+J newline · /help                    ▌
 ctx 8.1k/262k tk (3%, declared) · 12k tk session  ⌂ ~/snake · acode-93db824cec83  Nord ▾
```

- **Live activity**: reasoning cycles, tool cards that update in place
  (awaiting approval → running → ✓/✗), status lines, token counts, and a
  per-cycle output sparkline — streamed over SSE from the run ledger into
  the engine's keyed `Feed` widget (windowed paint, follow-tail pinning
  that disengages while you read scrollback and re-pins at the bottom).
- **A real composer**: multiline (grows 1..4 rows), `Ctrl+J` newline in
  every terminal (`Alt+Enter` too; `Shift+Enter` wherever the kitty
  keyboard protocol is live — kitty/Ghostty/foot from startup, iTerm2
  ≥ 3.5, VS Code/Cursor and Warp via the mid-session probe — and the
  composer hint names the best chord for YOUR terminal), multi-line
  paste inserts whole, `↑`/`↓` recall sent messages, and a `/` command
  completion dropdown at the caret (Tab/Enter accept — a fully-typed
  command always submits on the first Enter).
- **Select and copy in-app**: drag to select rendered text; releasing
  copies via OSC 52 (Shift/Option-drag still reaches the terminal's
  native selection).
- **Approvals**: mutating tools pause the run durably; a focus-trapped modal
  shows the exact calls + arguments; `a` approves, `d` denies, `A` approves
  the batch AND sets permissions to `all` (sticky per session —
  `/permissions read` restores prompting).
- **Steering**: type while the agent works — Enter folds your guidance into
  its next reasoning cycle (the gateway's durable steer sidecar). Guidance
  sent before the run starts cycling is buffered and delivered on the
  first cycle, never dropped.
- **A prompt queue**: `/queue <text>` lines up the next task (FIFO); each
  queued prompt runs as its own turn after the current run succeeds, with
  the finished answer in its context. Failure or cancel pauses the queue;
  it lives only while the app runs, restores paused when you switch back to
  its conversation, and quitting lists what was not sent (`/queue` manages).
- **Goal loops**: `/goal <text>` starts a self-verifying run that keeps
  cycling until its own checks pass or the cycle budget runs out; `/goal`
  shows status, `/goal stop` cancels durably. Requires a goal workflow
  (`abstractcode.goal.v1`) published on the gateway — without one, `/goal`
  says so and starts nothing.
- **Summoned entities**: type `@` and pick an entity (`/entities` lists
  the roster with identity cards). A message that is only that chip opens
  a durable visit with it; a chip among other words mentions it: with
  entity chips only the agent stays out (no agent run starts), with the
  agent's chip too (listed first) your message starts
  the agent's turn, which leaves the entity's part to it; then the entity
  answers in the conversation as `● Castor · entity` (until it does, its
  bubble reads `● Castor · entity  answering •··`), and your sent message
  keeps its chips (AbstractGateway 0.21.0). Each visit gets its own transcript
  and header chip, and `Alt+E`
  cycles focus between the agent and open visits. Entity turns are
  non-interruptible and stream no mid-turn progress (a server-side
  boundary, rendered honestly) — typing during a turn holds one draft and
  auto-sends it when the turn parks. `/task` leaves work on an entity's
  desk without a visit; `/end` closes the visit (its reflection runs
  server-side).
- **Permissions**: `/permissions read|write|all` sets the persisted
  auto-approval level — proven read-only tools, then workspace file
  writes, then everything. Per-tool pins (`p` in `/tools`) override the
  level in both directions, and gateway-disabled tools never run. `all`
  auto-approves arbitrary shell commands and network egress: a
  deliberate, eyes-open choice, never the default. Sticky per session.
- **Workspaces**: `/workspace` shows THIS conversation's workspaces, the
  same chooser and words as AbstractCode in the browser: the gateway's
  eligible workspaces on top, **Use my default**, the posture, each
  workspace as Read-only / Read & write / Refused, **Add a workspace path**
  and the effective line. The gateway stores the choice on the
  conversation, so every app opening it sees the same workspaces; **My
  default workspaces** sets what your conversations start from.
- **Command sandbox**: process-spawning tools show the gateway's state on
  their card (**Sandboxed to this run's workspaces**), and each command in
  the transcript and in Activity shows the sandbox it ran under
  (`Sandbox: macOS sandbox-exec · 4 workspaces enforced`).
- **Session files**: `/files` browses the run's workspace on the gateway
  host — its full path and which machine it is on, folders with sizes, and a
  preview of any text, Markdown, JSON or image file (`Enter`). `c` copies a
  path; `o` shows the workspace folder in your file manager when the gateway
  is on this machine.
- **Automations**: `/automations` lists the gateway's automations (the same
  ones the Assistant, the Observer and Code web show) as cards —
  `↻ Every 24 hours (UTC) · last 3 h ago` (the gateway's words), `next in 20 h` and the **Active** switch —
  with **Run now**, **Stop**, **Edit**, **Archive** and an **Archived · N**
  line with **Unarchive**; open one to see its header and Details panels and
  its runs as a table, read the selected run's output (Markdown; `l` lists its
  artifacts; the wheel and `PgUp`/`PgDn` scroll it), approve its tool calls,
  browse its folder, discuss a run as a new chat in place, or hear a run's
  reply (`Ctrl+P`). `/automation [task]` (**New automation**; `/schedule`
  still works in 0.11.0) creates one with the Code web's
  dialog: the workflow (the conversation's, or any workflow you may run),
  the task (a multiline editor), when (Repeat in UTC, Daily, Weekly, Monthly or Once at — the
  calendar rules on your account's time zone and worded by the gateway —
  or **When an email arrives**), context, tools, workspaces, **Mailbox**
  (**Email result**) and title and limits — with this conversation's model,
  tools and skills as the run input. An automation's **Edit** also changes
  its calendar rule, run limits and email options. While something waits
  for you, the status line says so (**1 waiting for you · 2 new**, from your
  event stream on the gateway) — `Enter` on an empty prompt opens the
  automation that waits.
- **Settings panels**: `/settings` — Activity, Files, Model, Workflow,
  Workspace, Tools, Skills, Voice — bound to this conversation, or to an
  automation's definition (each change saved as a new revision).
- **Sessions and memory**: one durable session id per conversation, and a
  `/sessions` board over them (`Oct 2 · 2 turns`), with
  **Search conversations** (`/`, title + id), Archive and **Archived · N** /
  Unarchive — nothing is ever deleted.
  The client carries the live conversation into each run; the gateway
  replays prior turns server-side across restarts (`use_session_history`).
- **Crash-proof by construction**: quit or crash, relaunch, and you are
  back where you were — prior turns replay in full detail from their run
  ledgers (cycles, tool cards, answers), a live run reattaches with its
  prompt and full activity, pending approvals re-surface. `/pause` parks
  the run durably on the gateway (it survives quitting); `/resume`
  continues it.
- **Capability control**: the header's **Tools** menu groups Tools, Skills and
  MCP servers. `/tools` selects Off/Ask/Auto per tool or category, `/skills` attaches gateway skills, and `/mcp`
  shows the gateway's MCP server registry. Direct commands remain available.
- **Top-right controls**: **Docs** opens Documentation; the avatar or account menu opens Companion.
  **Theme** previews appearance choices, **About** shows versions and framework
  links, and the account/status menu shows your gateway identity, connection
  details and a confirmed option to disconnect this terminal. Narrow terminals
  collect the first three controls under **Menu**. Use `/docs` for direct access
  to the Docs assistant; its answers use the gateway's documentation corpus.
- **Dialogs**: click outside an ordinary dialog to close it and return to the
  composer. The tool approval, the agent question and the "Disconnect this
  terminal?" confirmation stay open until you respond. The mouse wheel scrolls
  a dialog's content wherever the pointer is.
- **Honest telemetry**: the header names the workflow, provider/model and
  workspace mode; the footer keeps context, session token and host resource
  meters, the workspace, session and keys reference. Click context/tokens for
  `/cache`, GPU/memory for `/resources`, or `?` for help. Workspace mode opens
  `/workspace`. Controls also work with Tab, arrows and Enter/Space; closing
  a panel returns typing to the composer. The activity
  strip shows live context size (`ctx`), cache hits, and the in-flight
  model call with its last-call tok/s; `/cache` is the detail panel:
  prompt-cache posture for the effective route (auto = on when available)
  plus exact metrics for the latest call, this run, and the whole session —
  hits, the derived new-vs-carried split, re-send amplification, peak
  context, resets, and model time.
- **Host resources**: `/resources` (alias `/host`) opens the gateway
  host's live picture — RAM and device memory with meter bars, GPU
  utilization where the host supports it, the gateway's own RSS, every
  resident model (modality, tri-state residency — an unreported
  residency reads `unknown`, size, context length with `*` marking a
  calibrated value, 🔒 marking a residency lock), session prompt
  caches, and totals — plus admin actions on the selected model:
  unload (two-step confirm; force offered when a lock refuses),
  lock/unlock, and a context estimate. Fetched at open and on `r`,
  never polled; unknown numbers are omitted, never invented. The
  footer gains a `mem NN%` segment from the same fetch. Requires a
  gateway that declares the `host_state` contract — older gateways get
  an honest "not supported".
- **A context meter you declare**: `/context 262k` declares the model's
  window (persisted; `--max-tokens` for one session) and the footer
  reads `ctx 41k/262k tk (15%, declared)` — warn at 75%, error at 90%.
  No declaration = the honest absolute; the label always names the
  source (the client never ships a fabricated capability table). The
  declaration also rides runs as `_limits.max_tokens`.
- **Screen recovery**: `Ctrl+L` (or `/redraw`) force-repaints the whole
  frame — the recovery from a terminal clear (Cmd+K) that a damage-
  tracked renderer cannot otherwise see — and an externally cleared
  screen also heals itself at the next focus round-trip (engine
  redraw-on-focus-gained, on by default here).
- **Detail on demand**: `Ctrl+D` (or `/details`) toggles between the full
  live view (reasoning cycles, tool cards, results) and a clean answers-only
  view — finished tool cards fold away; active, failed, and denied tools
  plus errors always stay visible.
- **Transcript export**: `/export` writes the conversation to a file —
  readable archival markdown as shown, or SFT-ready JSONL (OpenAI chat
  schema, one line per completed turn); `--details` adds reasoning + full
  tool cards. Never overwrites.
- **26 themes** with a live-preview picker (`/theme`, last choice saved),
  markdown answers, inline images (generated artifacts render as unicode
  mosaic), and a zero-cost idle footprint — all from AbstractTUI.

## Install

```sh
cargo install abstractcode
```

Rust 2021 (MSRV 1.87, inherited from AbstractTUI); macOS and Linux are the
live-verified platforms.
Windows is unverified for this crate (AbstractTUI itself compiles there, but
this client's TLS stack has not been built or run on Windows yet).

## Quickstart

You need a running AbstractGateway (the control plane that hosts the agent):

```sh
abstractgateway serve                                  # or use an existing one
abstractcode                                       # launch the TUI
```

On the gateway's own computer, under the gateway's account, that is all: the
gateway signs AbstractCode in. To use another account, or a gateway on another
computer, sign in once:

```sh
abstractcode login --account <name>                # asks the password; saves a session
abstractcode login --gateway-url https://gw.example.com --token <token>
abstractcode doctor                                # reachability · auth · catalog
abstractcode logout                                # remove the saved sign-in
```

Archiving conversations, **Archived · N** and the gateway-default voice
wording need AbstractGateway 0.13.0 or later.

`login` verifies against the gateway before saving; only the password of
`--account` is asked. The store is `~/.abstractcode/gateway.json` (0600).

Inside the app:

- type a task and press Enter — the agent workflow runs on the gateway
- `/workflow` picks the agent: the first row, **Gateway default**, runs the
  workflow your gateway's operator set (a change there applies to your next
  turn); below it, every catalog entrypoint implementing
  `abstractcode.agent.v1`. The workflow NEW conversations start on is your
  account's **Default for new conversations** (`/settings workflow`), kept
  by the gateway and shared with the Assistant and the browser.
  `/model` picks provider + model, then the
  reasoning effort, then MTP (multi-token prediction — also `/mtp`), `/theme` restyles
- `/stream` chooses whether replies stream in as the model writes them
  (gateway default, on, off); a streamed reply shows under the transcript
  and the recorded reply replaces it when the call completes
- type while a run is active to steer it; `Esc Esc` cancels; `/new` starts a
  fresh session
- tool approvals and agent questions open as modals; the run waits durably
  (server-side) until you answer — even across client restarts
- `@` + pick talks with a summoned entity when the gateway hosts them: a
  chip alone opens its visit, a chip among other words mentions it
  (`/entities` lists the roster); `Alt+E` cycles conversation focus
- `Ctrl+P` reads the latest reply aloud, pauses and resumes it (`▶` at the
  top right of any message reads that one; bottom-meter and avatar ‖/▶ controls
  pause/resume the current audio; streamed sentence by sentence from
  the gateway's voice route; `Esc` stops); on an empty prompt, HOLD
  `Space`, speak and release to send what you said (choose **Voice messages →
  Review before sending** in `/voice` to edit it first); `Ctrl+R` dictates into
  the composer with the gateway's default speech-to-text route, `/voice` shows
  the engines ("Gateway default · supertonic / supertonic-3"), this
  computer's speaker and microphone (each with a Test) and **Read aloud**.
  Audio plays and records through AbstractVoice on this computer
  (`--voice-python <PATH>` names the Python that has it).

## Headless one-shots

```sh
abstractcode exec "Summarize the workspace layout" \
  --provider lmstudio --model qwen/qwen3.6-35b-a3b --permissions all
```

Prints transcript events as they fold; exit codes: 0 completed answer,
1 failure, 2 usage/config error, 124 timeout, 130 cancelled.
`--permissions <read|write|all>` sets the tool level for the invocation
(`--require-approval <names>` adds per-tool gates that deny headlessly);
without a raised level, mutating tools are denied with an explanation the
model sees.
Ask-user waits get an honest "no interactive user" refusal so unattended
runs never stall.
`--stream on` prints the reply as it is written (when the gateway streams)
and does not print it a second time at the end.

## Options

```
--gateway-url <URL> --token <TOK> connection (URL: flag > env > login store; token: flag >
                                  ABSTRACTCODE_GATEWAY_TOKEN (handed to this launch) >
                                  your saved sign-in (only for the URL it was saved for) >
                                  this computer's gateway (the pointer's URL only) >
                                  ABSTRACTGATEWAY_AUTH_TOKEN /
                                  ABSTRACTFLOW_GATEWAY_AUTH_TOKEN (left in the shell);
                                  --gateway is an alias)
--account <NAME> [--password <P>] login: an account and its password (asked without echo)
--session <ID>                    durable session id (default: fresh session)
--resume                          reopen the gateway's newest session (`--continue` alias)
--workflow <bundle[:flow]|default>  agent workflow (default: your /workflow
                                  choice, else the gateway's default)
--provider <P> --model <M>        route override (default: gateway defaults)
--stream <on|off|default>         stream replies (default: your /stream choice,
                                  else the gateway's setting; exec: the flag only)
--workspace <PATH>                requested workspace root (see note)
--mtp <DEPTH|off|inherit>         multi-token prediction request (default: /mtp)
--theme <ID>                      start theme (ABSTRACTTUI_THEME works too)
--animation <on|off>              launch animation (default: on) — SAVED, so
                                  `--animation off` once disables it for good
--voice-python <PATH>             the Python with AbstractVoice for spoken replies
                                  and dictation (default: next to abstractgateway,
                                  else python3)
--caps                            print the terminal capability report
```

**Workspace note**: the gateway's server-managed workspace policy (the default
posture) clamps client-provided paths — tools then execute in the gateway's
workspace root or a managed per-session folder, and the app tells you so at
startup. To honor client workspace roots (trusted/local setups), the gateway's
operator allows client workspace scope in the gateway console's workspace
settings. A gateway on another machine is not sent your current folder
(`/workspace send always` overrides this for a shared mount).

## How it relates to the browser client

AbstractCode ships two clients over the same gateway: this terminal
application and the browser application in [`web/`](../web/). Both are thin
clients that render the same durable run ledger and submit the same durable
commands, so a session is portable between them — a run gated on approval here
can be approved there, and the reverse.

## Documentation

- [docs/getting-started.md](docs/getting-started.md) — install to first run
- [docs/architecture.md](docs/architecture.md) — threading model, the ledger
  fold, gateway contract
- [docs/api.md](docs/api.md) — CLI options, slash commands, key bindings
- [docs/faq.md](docs/faq.md) and [docs/troubleshooting.md](docs/troubleshooting.md)
- [docs/orchestration-cards.md](docs/orchestration-cards.md) — the coding
  workflows you can pass to `--workflow`
- [CHANGELOG.md](CHANGELOG.md) — release history
- Agent-oriented: [llms.txt](llms.txt)

## Repository structure

- `src/` — Rust CLI, gateway client, durable-run fold, policy, storage, export,
  and TUI modules.
- `tests/` — integration, replay, policy, and headless UI coverage.
- `scripts/` — live checks and benchmark drivers, including
  `zelda_headless_bench.py` (see [CONTRIBUTING.md](CONTRIBUTING.md)).
- `docs/` — getting started, command/key reference, architecture,
  troubleshooting, FAQ, orchestration cards; plus design notes, reports
  and backlog for contributors.
- `untracked/` — generated benchmark artifacts and logs; not application
  source.

## Development

```sh
cargo test          # unit + headless UI (real pipeline, no pty) + replay
cargo clippy --all-targets
cargo build --release                              # required by TUI benchmark lanes
ACODE_GATEWAY_TOKEN=… python3 scripts/pty_live_smoke.py   # live E2E
```

## License

MIT. See [LICENSE](LICENSE).

## Session companion

Open **Companion settings** from the account menu, or use the Companion drawer's
⚙ button. Enable the companion to show your chosen activity avatar floating beneath
the top-right header controls, over a bounded part of the transcript. It preserves
the transcript's full width, and empty cells around the artwork leave text visible.
**Position** chooses Top right or Bottom right, above
the composer and audio controls. Clicking it opens **Companion**, a separate side
conversation from **Documentation**. The account menu also opens Companion when
the avatar is disabled. Small terminals use a compact
control; **Animate activity** can be turned off for reduced motion.

Choose **Appearance** to open a large, silent preview of all 44 catalog designs.
Try **Watch Halo**, **Watch Wave**, **Watch Hover**, **Watch Rings** or **Watch Eye**
for the new material detail; the original shaded Halo/Hover designs remain separate.
Watch the activity phases cycle, or choose a phase to hold it. **Auto cycle**
resumes the demonstration and **Pause motion** freezes it. **Apply avatar** saves the
appearance; **Cancel** or Esc returns without changing it. Previewing needs no
inference, microphone or speech playback.

Hover leans toward you while listening, waits in a lower, quiet posture, and
bobs with brighter thrusters and sparks while working. Ready breathes gently;
Waiting pulses with sequential indicators. Halo listening rings move inward and
speaking rings move outward. Error and paused speech remain still.

**Offer comments** is off by default. When enabled, meaningful conversation
changes can trigger a short observation through the existing Gateway pool, with
one request at a time and at least 60 seconds between attempts in this TUI process.
Restored history and unchanged/tool-only updates do not trigger comments. Comments
appear in Companion and cannot execute tools, steer the coding task or approve it.

The side conversation's ● microphone records a question into its own editable
draft; press again to transcribe, then ↑ to send. It never submits a coding task.
**Read side replies** and **Speaking voice** configure automatic side speech and
an independent speaking preset (default: main assistant voice). Speech shares the
existing narration queue and device settings. Companion choices are local to this
terminal; entity-owned appearance and voice remain managed by Gateway.

While speech is playing or paused, the bottom histogram and avatar action row
show ‖ Pause or ▶ Resume for the current audio. Message-level playback controls
remain available. These two shared controls never select or start another reply.

## Work with a selected passage

Click assistant text, a table cell or code, then choose **Explain**, **Use as context**
or **Change** above the composer. The selection is quoted into your existing draft;
review it before using the normal send action. Dragging spans wrapped text, and
sentence/paragraph controls refine the selection. Narrow terminals offer **Actions**.
Esc or **Cancel** keeps your draft. Custom user/tool/JSON cards retain ordinary
screen-copy selection. See [selected content](docs/api.md#selected-content).

Explicit files attached to an assistant answer are listed beside that answer, including
file-only results. Tool output containing a serialized JSON object/array is formatted in
details; URL and path links use terminal OSC-8 support.
