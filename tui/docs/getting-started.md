# Getting started

From install to your first gateway-hosted agent run.

## Prerequisites

- A running [AbstractGateway](https://github.com/lpalbou/abstractgateway) —
  the control plane that hosts the agent workflows, executes tools, and
  stores durable runs. Locally: `abstractgateway serve` (defaults to
  `http://127.0.0.1:8080`).
- At least one LLM provider the gateway can reach (LM Studio, Ollama, or a
  configured endpoint profile), and at least one catalog workflow
  implementing the `abstractcode.agent.v1` interface — the stock
  `basic-agent` bundle ships with the gateway.
- Rust (2021 edition toolchain) if installing from source.

## Install

```sh
cargo install abstractcode
```

## Connect

On the gateway's own computer, under the gateway's account, there is nothing
to do: `abstractcode` is signed in by that gateway. The gateway keeps a
credential for it in its data folder (`auth/local-terminal.json`, readable by
its account only, accepted from this computer only), found through the local
gateway pointer `~/.abstractframework/gateway.json`. It acts as the account
the gateway names (the built-in admin on a new install).

To use another account, or a gateway on another computer, sign in once:

```sh
abstractcode login --account <name>          # the account as typed in the console's sign-in form
abstractcode login --gateway-url https://gw.example.com --token <your-token>
```

`--account` asks the password without showing it (`--password <value>` for a
script) and saves the gateway's session, which lasts as long as the gateway
says (30 days by default) and ends when the account's password or token
changes. `--token` takes the token from the flag or the environment (it never
prompts). Both are verified against the gateway, and only then saved to
`~/.abstractcode/gateway.json` (mode 0600 on unix). `abstractcode logout`
removes the saved sign-in and ends its session on the gateway it was saved
for; on the gateway's computer the gateway's own sign-in then applies again.
This computer's gateway proves it holds its sign-in before AbstractCode sends
it (at launch and after any lost connection), and AbstractCode never follows a
redirect to another address.
A URL in the environment (`ABSTRACTCODE_GATEWAY_URL`, or the
`ABSTRACTGATEWAY_*` equivalent) overrides the stored URL when set. For the
token: `--token`, then `ABSTRACTCODE_GATEWAY_TOKEN` (a token handed to this
launch, as the gateway's "Open in Terminal" does), then the store, then this
computer's gateway (for the pointer's address only), then
`ABSTRACTGATEWAY_AUTH_TOKEN` / `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN` (a token
variable left in the shell), so a forgotten export never overrides the store.
The stored token goes only to the gateway it was saved for: the stored URL,
or, when none is stored, this computer's gateway (the pointer's URL or the
default), never a URL given by a flag or the environment. `login` reads all
three variables before the store, so a token in any of them replaces it.

Check the connection end to end:

```sh
abstractcode doctor
# [1/3] reachability   ✓ server up (auth enforced)
# [2/3] authentication ✓ ping ok
# [3/3] catalog        ✓ 10 agent workflow(s): basic-agent:81795ea9, …
# Result: HEALTHY
```

`doctor` prints WHICH source provided the URL and token (flag, env, the
login store, or this computer's gateway, and why the gateway's was not used
when it was not) — the antidote to a stale export silently pointing you at the
wrong gateway.

## First run

```sh
abstractcode
```

Type a task and press Enter:

> Create a file named hello.txt containing "hello", then reply DONE.

You will see, live: the agent's reasoning cycles (dim `∴` blocks), tool
cards updating in place (`»` running → `✓`/`✗`), and the final answer
rendered as markdown. When the agent wants to run a mutating tool
(`write_file` here), a **tool approval modal** opens with the exact call and
arguments — press `a` to approve, `d` to deny. The run waits durably on the
gateway until you answer.

## What to know on day one

1. **Type while it works to steer.** Anything you submit during a run is
   folded into the agent's next reasoning cycle as guidance. `Esc Esc`
   cancels the run.
2. **Sessions are durable and server-side.** Each conversation has a session
   id (shown in the header); the gateway replays prior turns into new runs.
   Launching starts a **fresh** session; continuity is explicit — `--resume`
   (or `--continue`) reopens the gateway's newest session, `--session <id>` opens a named
   one, and `/sessions` switches in-app (and archives). `/new` starts a fresh session
   mid-flight. When you reopen a session whose run is still active, the app
   reattaches to it automatically.
3. **Pick your agent and route.** `/workflow` starts with **Gateway default →
   name @version** — the workflow the gateway's operator chose, and what a
   new install uses. Keep it and a change on the gateway applies to your next
   turn; pick a named workflow below it to pin that one. The transcript says
   which workflow each turn ran ("running Basic agent @0.0.3 (gateway
   default)"). If the gateway has no default and you have not picked one, the
   app says so and asks you to pick. `/model` lists providers and models
   (leave it on "gateway default" to use the server's routing), then the
   reasoning effort, then — only when the gateway reports the chosen model can
   use it — **MTP** (multi-token prediction): Inherit, Off, or a native draft
   depth. For any other model the picker ends after the reasoning step and the
   transcript says why ("<model> cannot use MTP", or "MTP support unknown:
   <error>"). The current choice is pre-selected; `Esc` keeps it. `/mtp` opens
   the MTP step for the current route either way. All these choices persist across
   launches.
   **Streamed replies:** when the gateway streams, the reply appears under the
   transcript as the model writes it and the recorded reply replaces it when
   the call completes. `/stream` picks **Gateway default** (what a new install
   uses), **On** or **Off**; the header shows the choice when it is not the
   default.
4. **Where files land.** Under the gateway's default (server-managed)
   workspace policy, tools execute in the gateway's workspace root or a
   managed per-session folder — the app tells you this at startup. To make
   the gateway honor client workspace paths (`--workspace`), its operator
   allows client workspace scope in the gateway console's workspace
   settings (trusted/local setups). `/files` shows the run's workspace — the full path,
   the machine it is on, and a preview of any file. When the gateway runs on
   another machine, the app does not send your local folder (it would name a
   path on the gateway host); the agent works in a gateway-side session
   folder, and `--workspace <path>` names a folder on the gateway host. The
   gateway itself says whether you are on its machine (from your first run);
   if it sees your folder through a shared mount, `/workspace send always`
   sends it anyway.
5. **Themes.** `/theme` opens a live-preview picker over the 26 built-in
   AbstractTUI themes; `Ctrl+T` cycles. Your pick persists.

6. **Instruments.** Declare your model's context window once —
   `/context 262k` — and the footer meter becomes `ctx used/window (%)`
   (warns at 75%). `/gpu` toggles a gateway-host GPU meter, and
   `/resources` (alias `/host`) opens the gateway host's memory +
   resident-model panel — with model unload/lock and a context
   estimate — and feeds a footer `mem NN%` segment (on gateways that
   declare the `host_state` contract). If your
   terminal ever gets externally cleared (Cmd+K), `Ctrl+L` (or
   `/redraw`) repaints everything, and the screen also heals itself at
   the next focus round-trip (click away and back).

## Working with entities

If your gateway hosts summoned entities, type `@` and pick one: a message
that is only that chip opens a durable **visit** (`/entities` lists the
roster with identity cards; `Enter` there does the same). The visit gets its
own transcript and a header chip; `Alt+E` cycles focus between the agent and
open visits, and everything you submit under entity focus is that visit's
next turn. A chip among other words is a **mention**. The `@` list starts
with the conversation's agent, under its workflow's name: with entity chips
only, the agent stays out of the message (no agent run starts and the status
line shows no spinner); pick the agent too and your message starts the agent's
turn, and the agent answers only the part meant for it (or says nothing).
Either way each mentioned entity then answers in the conversation, in order,
under its own name (`● Castor · entity`), and the agent's answer reads
`✦ basic-agent · agent`. Until an entity answers, its bubble at the end of the
transcript reads `● Castor · entity  answering •··`; the answer takes its place
and a refusal removes it. The message you sent shows its chips, and your words
show once before the answers. While a reply runs, a message steers it, chips or
not. Mentions need AbstractGateway 0.21.0.

Two honesty rules to know up front: entity turns are **non-interruptible**
and stream **no mid-turn progress** (both server-side boundaries — the app
shows elapsed time, never a fake spinner of activity). Typing during a turn
holds one draft and auto-sends it when the turn parks. `/end` closes the
visit — the entity's reflection runs server-side, and a visit that woke a
sleeping entity restores the sleep. To hand work over *without* a visit,
`/task <name> <title>` leaves it on the entity's desk; pickup happens at the
entity's own boundary.

## Permissions

Tired of approving every `read_file`? `/permissions <read|write|all>` sets
the persisted auto-approval level: `read` auto-approves only proven
read-only tools (the default; read-only `git` commands are proven and
approved server-side by the runtime's refiner), `write` adds workspace
file mutations, and
`all` auto-approves everything — **including arbitrary shell commands and
network egress**. Use `all` deliberately, on gateways you trust with the
workspace they expose; it is sticky per session and seeds new sessions.
Per-tool pins (`p` in `/tools`) override the level in both directions: pin
`auto` to lift one tool above the level, pin `ask` to force a prompt below
it — pins gate even at `all`, and gateway-disabled tools never run.

At launch, `--permissions <read|write|all>` sets the level and
`--require-approval <names>` pins tools to ask, for that launch only — in
the app as in `exec`. Neither is saved (`/permissions` saves a level), and a
notice at startup says what is in force.

## Headless one-shots

For scripts and CI:

```sh
abstractcode exec "List the files in the workspace and summarize them" \
  --permissions all --timeout 300
```

Events print as they fold; the final answer prints under an `answer` rule.
Exit codes: 0 completed, 1 failed, 2 usage/config error (including a saved
workflow that is no longer on the gateway), 124 timeout, 130 cancelled.
`--stream on` prints the reply as the model writes it, on lines starting `✎`,
and does not print it again under the `answer` rule. Without a
raised `--permissions` level, mutating tools are denied with an explanation
the agent sees (it will finish as best it can without them);
`--require-approval <names>` gates specific tools even at `all`. Ask-user
waits receive an honest "no interactive user is present" response.

## Exporting transcripts

`/export` writes the current agent conversation to a file, serving two
goals in one command: **archival** — bare `/export` (or `/export md`)
produces a readable markdown document mirroring the transcript as shown,
auto-named in your working directory; and **training** — `/export jsonl`
produces SFT-ready JSONL (OpenAI chat schema, one self-contained training
example per completed turn; failed/unanswered turns are skipped and
counted, so every line is a clean user→assistant pair for SFT or CPT
pipelines). Add `--details` to include reasoning cycles and full tool
cards, and an explicit path to choose the destination
(`/export jsonl --details data/run1.jsonl`; tildes are not expanded, and
the parent directory must already exist). Exports never overwrite an
existing file. A transcript whose older items were dropped from view is
disclosed honestly per format: the markdown header says so; JSONL stays
schema-pure (no header line), so the on-screen notice carries the
warning — the earliest turns are missing from every line's prefix. Full
format spec in [api.md](api.md#transcript-export-export).

## Attaching files

Three ways to hand the agent a file:

- **Drag & drop** — drop a file from Finder (or any file manager) onto
  the terminal window: it attaches directly as a chip above the composer
  (nothing lands in your draft). `Ctrl+O` undoes a drop — the chip goes
  away and the pasted path text appears in the composer instead.
- **`/attach <path>`** — accepts `~`, quotes, escaped spaces, `file://`
  URLs, and relative paths. Bare `/attach` opens a file browser (type to
  filter, `Enter` descends/picks, `Space` marks several); with chips
  already staged it opens the pending manager instead.
- **`exec --attach <path>`** — headless parity (repeatable; any upload
  failure exits 1 before the run starts).

The chips row is interactive: **click a file's name** to preview it,
**click the `×`** to unstage it. Preview opens the file itself — a
scrolling, line-numbered view for text documents, the picture for PNG
and JPEG. **`/attach preview <path>`** works on any file, staged or not;
inside the pending manager, `p` (or `Enter`) previews the chip under the
cursor and `x` removes it.

A picture in the conversation opens the same way: **click the picture**
(or its title) and it fills the terminal, drawn as large as it fits.
That covers the image a sent attachment shows and a picture a run
produced. `Esc` or `Enter` closes it.

Chips upload at SEND time and ride the run as `context.attachments`.
Text-like files inline straight into the model's context (up to 120 KB
each, server-side); PDFs extract on demand; images need a
vision-capable model route; other binaries the agent can list but
usually not read — the attach notice tells you which. An upload failure
blocks the send and keeps your chips (fix and resend; already-uploaded
siblings are reused, never duplicated). Session uploads are permanent
on the gateway: removing a chip before sending is the moment to change
your mind. Details in [api.md](api.md#attachments-attach-drag--drop-exec---attach).

## Voice

`Ctrl+P` reads the latest reply aloud, sentence by sentence as the
gateway synthesises it; `Esc` stops it. `Ctrl+R` records from your
microphone, `Ctrl+R` again transcribes it into the composer. `/voice`
shows which engines the gateway uses by default ("Gateway default ·
supertonic / supertonic-3"), lets you pick this computer's speaker and
microphone (each with a Test), and switches **Read aloud** for every new
reply. Audio plays and records through AbstractVoice on this computer: it
comes with `pip install abstractframework` (and the framework installer);
otherwise start with `--voice-python <path>`. Details
in [api.md](api.md#voice-voice-speak-dictate).

## Settings, conversations and automations

`/settings` opens the settings panels — Activity, Files, Model, Workflow,
Workspace, Tools, Skills, Voice — like the right rail of AbstractCode in the
browser: `←`/`→` changes panel, `Enter` changes a row, `d` puts it back to
**Gateway default**. `/activity` opens the work of this conversation, one
group per model step. The Workflow panel also holds **Default for new
conversations**: your account's choice, kept by the gateway for the
Assistant, the browser and this terminal (first choice **Gateway default
(<name>)**, as the gateway words it). `/sessions` lists your conversations as
`Oct 2 · 2 turns · 7 tools`; `/` searches them by title or id; `a` archives one (nothing is deleted — it moves
under **Archived · N**, where `u` brings it back). In `/automations` each
card reads the gateway's words, `↻ Every 24 hours (UTC) · last 3 h ago`, and `next in 20 h` with its
**Active** switch; `g` Run now, `x` Stop, `e` Edit (the same panels, bound to
the automation: each change is saved as a new revision), `a` Archive. Inside
one, a header panel and a Details panel sit above its runs, shown as a table
beside the selected run's output (Markdown; `l` lists its artifacts;
`PgUp`/`PgDn` and the mouse wheel scroll it), and `Ctrl+P` reads the selected
run's reply aloud. When an automation waits
for you (an approval, a question, a result you have not seen), the status
line says so (**1 waiting for you**, **Automations · 2 new**, from your event
stream on the gateway; **Automations · N waiting** on an older gateway);
`Enter` on an empty prompt opens the automation that waits.
`/workspace` opens this conversation's workspaces: **Use my default**, or
your own rows with Read-only / Read & write / Refused, stored on the
conversation by the gateway. `/automation` (**New automation**) walks
through the Code web's seven sections: **What** (workflow and task), **When** (**Repeat** every N
minutes/hours/days in UTC, **Daily**, **Weekly**, **Monthly**, **Once at…** —
the last four on your account's time zone, with the gateway's own sentence and
first run — or **When an email arrives** when your mailbox is connected),
**Context**, **Tools** (every tool starts deselected: **Select all**, a box
per toolset, or a click on each tool), **Workspaces**, **Mailbox** and
**Title and limits**. A calendar automation's card reads the gateway's words, e.g.
`↻ Every day at 08:00 (Europe/Paris)`. Details in
[api.md](api.md#settings-panels-settings) and
[api.md](api.md#workspaces-workspace). Archiving and **Archived · N**
need AbstractGateway 0.13.0 or later.

## Where to next

- [architecture.md](architecture.md) — how the client works (threading, the
  ledger fold, the gateway contract)
- [api.md](api.md) — every command, key binding, and CLI option
- [faq.md](faq.md) · [troubleshooting.md](troubleshooting.md)
