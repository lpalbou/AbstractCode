# Troubleshooting

Run `abstractcode doctor` first. It separates the three failures that look
alike from inside the interface: the gateway is unreachable, your credentials
are wrong, or the workflow you asked for is not installed.

## Connection

**"Connection refused" or the client sits at connecting.**
The gateway is not running or is not where the client is looking. Confirm it
directly, then check which URL the client resolved:

```bash
curl -sS http://127.0.0.1:8080/api/health
abstractcode doctor
```

Resolution order is `--gateway-url` (alias `--gateway`), then the environment, then the login store at
`~/.abstractcode/gateway.json` (a saved `http://127.0.0.1:8080` gives way to
the next step), then the local gateway pointer `~/.abstractframework/gateway.json`
that `abstractgateway serve` and the installer write, then
`http://127.0.0.1:8080`. `doctor` prints which one it used, and why a pointer
file was ignored, which is usually the answer when a saved value is shadowing
the one you expect. `abstractcode login` saves a URL only when you give one
(`--gateway-url` or the environment); a login taken from the pointer saves the
token alone, so the client keeps following the gateway to a new port.
The token resolves as `--token`, then `ABSTRACTCODE_GATEWAY_TOKEN` (a token
handed to this launch, as "Open in Terminal" does), then the login store, then
this computer's gateway (for the pointer's address only), then
`ABSTRACTGATEWAY_AUTH_TOKEN` / `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN`, so a token
variable left in the shell never overrides a saved login. The saved token goes
only to the gateway it was saved for: a URL from `--gateway-url` or the
environment that differs from the saved one gets no saved token.

**AbstractCode Web shows "Getting AbstractCode ready" and does not close.**
The app waits for the gateway's first answers (your workflows, tools and workspace policy with the
other start-up reads, your account's default workflow for a new conversation, the conversation you
opened). Right
after a gateway update or restart this can take a while; after five seconds the window says the
gateway is taking longer than usual and offers **Retry**, **Connection settings** and
**Disconnect**; after 20 seconds without an answer it also offers **Continue anyway** (the read goes
on). If it reads "AbstractCode is not ready", a read a message needs failed, quoted there: an
error for want of an answer is asked again by itself, a refusal (403, 404) only on **Retry**. Check
the gateway (`curl -sS http://127.0.0.1:8080/api/health`), then **Retry**. **Continue anyway** closes
the window until you sign in again (the message box then says what is missing), and **New
conversation** leaves a conversation that cannot be read.

**The microphone button is off and says "This page is loaded over http, so voice and camera is unavailable".**
You opened AbstractCode Web from another computer at a plain http address
(for example `http://<host>:8080/apps/code/`). Browsers offer the microphone
and camera only on https or on the computer itself; everything else works.
Open the app through an https address (for example with `tailscale serve`;
the gateway console's Network page explains how) or on the gateway's own
computer. See [Opening the app from another computer over http](web.md#opening-the-app-from-another-computer-over-http).

**The browser app says "Sign in to the gateway to manage automations. Open Code from the gateway console to sign in." while the console is signed in.**
AbstractCode served at `/apps/code/` has its own sign-in, separate from the
console's, and it has ended (for example after a password change). Web 0.16.5
and later reload once and sign in again through the console on their own; with
an unsent message the app shows **Sign in again** instead. With an older
version, reload the page or open AbstractCode again from the console's **Apps**
page. See [When the app's sign-in ends](deployment-web.md#when-the-apps-sign-in-ends).

**`not signed in to <gateway>` at launch, or "not signed in" in the app.**
The gateway is running and reachable but refuses this client's credential:
none is saved, the saved token was rotated, or the saved session has ended
(the message then says "your sign-in … has ended"). When the message names an
environment variable, the token in that variable was refused. On the
gateway's own computer the message also says why the gateway's own sign-in
was not used (no local gateway pointer, a credential file other users can
open, one written for another address, …). Sign in with
`abstractcode login --account <name>` or `abstractcode login --token <value>`,
and `abstractcode doctor` shows what is used. Retrying does not help, so the
app does not retry.

**401 or 403 from a remote gateway.**
The token is missing, expired, or belongs to a different gateway. Re-verify and
re-persist it:

```bash
abstractcode login --gateway-url https://gateway.example.com --token <TOKEN>
```

`login` checks the credentials before writing them, so a failure here is about
the credentials rather than the file.

**The browser client refuses to change the Gateway URL.**
By design, when the request does not arrive from loopback. The interface can
only reconfigure the gateway for a local connection; otherwise the
server-configured URL wins. Set
`ABSTRACTCODE_ALLOW_REMOTE_BROWSER_GATEWAY_CONFIG=1` behind your own access
control to permit it. Behind a reverse proxy, see [`web.md`](web.md) — every
peer is the proxy there, so loopback proves nothing.

## Runs

**A run stops and nothing happens.**
It is waiting for you. Approval-gated tools pause until you approve or reject,
and an agent can also ask a question. Look for the pending card in the
transcript. Because waits are durable, you can also answer from the other
client.

**The attention count does not change after I answer.**
On a gateway with your event stream the count follows `attention.seen`; give it
a moment, or press `r` in `/automations` (terminal) or reload the list
(browser). On a gateway without the stream (`/api/gateway/me/events` answers
404) the count is the automation list's sum, read every 15 seconds in the
terminal (only while something can change it) and every 30 seconds in a visible
browser tab; update AbstractGateway for the live count.

**A run seems stuck with no pending prompt.**
Check the run on the gateway rather than trusting the client's view — server
truth is authoritative. `/history` replays what the ledger actually recorded.

**The client disconnected but the run mattered.**
It kept running. Reattach:

```bash
abstractcode --resume
```

**The workflow is not found.**
The bundle is not installed on that gateway. `doctor` lists what is available.
Pick one that is, or use the gateway default (`--workflow default`, or
**Gateway default** at the top of the workflow list). A headless `exec` whose
saved workflow is gone exits with code 2 rather than running another agent.

**"no default agent workflow".**
You have not picked a workflow and the gateway has no usable default for
`abstractcode.agent.v1`; the message quotes the gateway's reason when it gives
one. Pick a workflow from the list (or `--workflow bundle:flow`), or ask the
gateway's operator to set its default agent workflow. The browser shows "gateway
does not report a default agent workflow" when the gateway's workflow list
carries no default at all; update AbstractGateway to get the **Gateway
default** entry.

**Replies appear only when they are complete.**
Streaming is off for this run, or the gateway does not support live replies.
Check the **Stream replies** setting (browser) or `/stream` (terminal). When the
gateway does not advertise live replies, the setting is shown disabled with the
reason, and a saved On adds one note to the conversation. A one-line
"unavailable" note on a single model call means the gateway ran that call
without streaming (for example, a call that must return structured output); the
reply still arrives when the call completes. See [`web.md`](web.md#stream-replies).

## Conversations and voice

**Archive is refused, or no Archived · N line appears.**
Archiving conversations and the archived lists use the gateway's archive
routes (`POST /sessions/{id}/archive`, `archived_sessions`,
`archived_automations`). Update AbstractGateway to 0.13.0 or later; until then
the refusal is shown under the confirmation and the lists show no
**Archived · N** line. Nothing is deleted either way.

**"Shared read state unavailable (HTTP 404)" under Conversations.**
The browser client keeps unread markers in the gateway's shared read receipts
(`GET`/`POST /api/gateway/me/session-reads`). Update AbstractGateway to 0.19.0
or later; until then conversations open normally but show no unread markers.

**Voice does not show the gateway's engines as "Gateway default · provider / model".**
The clients read the default routes from `GET /api/gateway/voice/defaults`,
which AbstractGateway 0.13.0 and later provide. Update the gateway, or choose
an engine with **Change** (`/voice` in the terminal).

## Workspace files

**The Files panel or `/files` reports HTTP 404.**
The gateway does not offer workspace browsing. Update AbstractGateway; the run
itself is unaffected.

**There is no Open folder button, or `o` does nothing.**
Opening the folder happens on the gateway's machine, so it is offered only when
the gateway says you are on that machine and allows it (the open action is
admin-only). Otherwise the client shows the absolute path with "on the gateway
host <name>" and a copy action.

**The browser client answers HTTP 400 "Cannot determine the client address of
this connection".**
The app server could not read the address of the incoming connection, which it
must forward to the gateway. Connect to the app server directly or through a
reverse proxy that opens a normal TCP connection to it.

## Terminal

**No colour, broken box drawing, or a garbled layout.**
Ask the client what it detected:

```bash
abstractcode --caps
```

That reports the capabilities it resolved for your terminal. `Ctrl+L` or
`/redraw` recovers a screen corrupted by another program writing over it.

**`Shift+Enter` does not insert a newline.**
It depends on the kitty keyboard protocol, which not every terminal supports.
`Ctrl+J` always works, and the composer hint names the best available chord for
your terminal.

**Selection or copy does nothing.**
Terminals differ in what they permit. The client falls back to the host
clipboard where OSC 52 is not honoured; holding Shift or Option while dragging
hands selection to the terminal itself instead.

## Building and installing

**`cargo install abstractcode` fails on an old toolchain.**
The crate declares Rust 1.87 as its minimum. Run `rustup update`.

**The browser client fails to build after a dependency change.**
Reinstall from the lockfile rather than the manifest:

```bash
cd web && npm ci
```

If the failure mentions an `@abstractframework/*` package resolving outside
`web/`, `npm test` will name it: `dependency_hygiene.test.ts` fails when a build
config points at another checkout instead of the published package.

## Preferences

**Your theme or model choice did not persist.**
Preferences live in `~/.abstractcode/prefs.json`. Set
`ABSTRACTCODE_PREFS_FILE` to relocate it. An existing
`~/.abstractcode-tui/prefs.json` is read once and saved forward to the current
path.
