# API and integration points

AbstractCode has no server of its own. Both clients integrate through
[AbstractGateway](https://github.com/lpalbou/abstractgateway), over plain HTTP
and Server-Sent Events, and that gateway surface is the contract to program
against.

## Command-line surface

The terminal client is the scriptable entry point.

```bash
abstractcode                              # launch the interface
abstractcode exec "<prompt>" [OPTIONS]    # headless one-shot run, prints events
abstractcode login --account <NAME>       # sign in with an account and its password (asked)
abstractcode login --token <TOKEN>        # sign in with a gateway token
abstractcode logout                       # remove the saved sign-in
abstractcode doctor [OPTIONS]             # diagnose the gateway connection
abstractcode --caps                       # print the terminal capability report
```

`abstractcode --help` prints the full option list. The two that matter most for
integration:

- `exec` runs a prompt to completion without an interface and streams events to
  stdout, which is what bench harnesses and orchestrating agents consume. Its
  exit code reflects the run's terminal status.
- `doctor` is the supported way to assert an environment is wired correctly
  before running anything else.

Configuration resolves in a fixed order — explicit flag, then its legacy
environment alias, then the login store at `~/.abstractcode/gateway.json`, then
the local gateway pointer `~/.abstractframework/gateway.json`, then the default
`http://127.0.0.1:8080`. The token resolves as `--token`, then
`ABSTRACTCODE_GATEWAY_TOKEN` (a token handed to this launch), then the login
store (a token or a session), only for the URL it was saved for (with no
stored URL, only for the pointer's or the default URL), then this computer's
gateway (its local credential, for the pointer's URL only), then
`ABSTRACTGATEWAY_AUTH_TOKEN` / `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN` (a token
variable left in the shell). On the gateway's own computer and account, a
plain `abstractcode` therefore needs no sign-in step. `doctor` prints which source won. `login` saves a
gateway URL only when you give one (flag or environment), so a login never
stops the client following the pointer.

## Library surface

The terminal client also builds as a Rust library:

```toml
[dependencies]
abstractcode = "0.15"
```

```rust
use abstractcode::gateway::GatewayClient;
```

`GatewayClient` is the gateway transport — starting runs, streaming the ledger,
and submitting durable commands. The interface modules above it are internal and
change freely between releases; treat the crate's library surface as
unstable while the project is pre-alpha.

## Gateway surface

Both clients use the same endpoints. This is the integration contract:

| Purpose | Shape |
|---|---|
| Start a run | `POST` a run request with the workflow (or `@default` plus the agent interface), prompt, and options; the response names the resolved workflow and, from AbstractGateway 0.21.0, the iteration limit it applied (`limits`) |
| Stream a run | `GET` the run's ledger stream as SSE (`event: step`, terminated by `event: done`); with streaming on, `llm.delta` / `llm.delta_end` frames carry live reply text |
| Resolve a wait | `POST` a durable command — approve, reject, or answer |
| Steer a run | `POST` a guidance command against the live run |
| Pause / cancel | `POST` the corresponding durable command |
| Session history | `GET` the session's history bundle for replay |
| Conversations | `GET` root runs per session (with per-turn tool totals and the `archived_sessions` count); `POST` a session's archive or unarchive |
| Automations | `GET`, create, `PATCH` (a new revision, guarded by `expected_revision`) and the lifecycle commands — pause, resume, run now, stop, archive, unarchive; `GET` the archived list with its `archived_automations` count |
| Your event stream | `GET /me/events?after=` (catch-up pages) and `GET /me/events/stream` (SSE, resumed with `Last-Event-ID`) for the attention chip and badge; HTTP 404 on a gateway without it |
| Entities and mentions | `GET /entities` for the `@` list (the entities this account may see); `POST /sessions/{id}/mentions` with `{entity, text, mention_index, repeat_of, mention_id}`, one call per mentioned entity; the entity's answer comes back as a turn of the session |
| Who answered | every turn the clients show carries `author` (`{kind: "entity" \| "agent" \| "person", name, entity_id, identity_ref, avatar}`, nulls kept): session turns, history, the replay view, a run, and each live reply frame |
| Voice | `GET` the gateway's default voice routes; `POST` a reply's text for streamed speech, and recorded audio for transcription |
| Discovery | `GET` the available workflows (with the gateway's default agent workflow), providers, models, tools, skills, and capabilities such as live replies |
| Workspace files | `GET` a run's workspace location, a folder listing, and file content (with `Range`) |
| About | `GET` the gateway's AbstractFramework and package versions |

Two properties follow from the gateway owning all of this, and both are relied
on by the clients:

- **Commands are durable and idempotent by id.** A command survives a client
  disconnect, and re-submitting one does not double-apply it. This is why a
  wait raised in one client can be resolved in another.
- **The ledger is the record.** Rendering is a replay of it. A client that
  reconnects mid-run recovers the full state by replaying the ledger rather
  than by holding state across the gap.

The archive routes and the default voice routes need AbstractGateway 0.13.0 or
later. See the gateway's own documentation for exact paths, payload schemas, and
authentication modes; it owns those definitions, and pinning them here would
guarantee drift.

### Mentions

Both clients follow the same rules when a message carries `@` mentions (what you see
is in [getting started](getting-started.md#mentioning-an-entity)):

- A mention is a chip picked from the `@` list; neither client reads `@` out of the
  message text.
- The message starts its turn with `mentions` on the run start: the chips' slugs in
  chip order, each once, the conversation's agent as the reserved slug `agent` (no
  chips, no key; a gateway that predates it ignores it). Entities without `agent`:
  the gateway starts no agent run and answers `agent: "not_addressed"` with the
  `turn_id` of the person's turn it recorded; the clients show no reply under way,
  and the recorded turn carries `agent_addressed: false` (on its run, in the history
  and in the replay view), so a reopened conversation reads the same. With `agent`
  among them, the agent answers only the part meant for it, or says nothing, and an
  empty reply shows no bubble or line. (In the terminal, a message that is only one
  entity chip opens that entity's visit instead.) Then the clients ask each entity once,
  in pick order (`mention_index`), each call after the previous one returned, so a
  later entity reads the earlier answers. A session asks one message's entities at a
  time.
- `repeat_of` names the person's own turn that carries the same words (the agent's
  run, or the recorded turn's `turn_id` when the agent was not addressed), so the words
  are shown once; `mention_id` is `<message>:<entity>:<mention_index>`, so resending
  a message after a lost answer gets each entity's first answer back, never a second
  one. Answers are ordered by when they came (`updated_at`).
- `409 in_another_conversation` (and the entity's other `409` refusals): the sentence
  is shown and the next entity is asked. `404 entity_not_found`: "cannot be mentioned
  here", the next entity is asked. `503 entity_cannot_answer` or any other failure:
  the sentence is shown, the asking stops, and the message goes back to the composer
  with only the entities not answered. Sending those same words again asks only them,
  with the same `repeat_of` and their first `mention_index`, and starts no new turn.
- A plain `404` or `405` without a code means the gateway has no mention route: the
  clients say "This gateway does not offer mentions yet." and offer no names.

## Workflow contract

A run names a workflow bundle, or asks for the gateway's default agent workflow
(see [`workflows.md`](workflows.md#the-gateway-default)). Agents exposed to
AbstractCode implement the `abstractcode.agent.v1` interface, described in
[`workflows.md`](workflows.md). Workflow-driven interface events — status lines,
messages, and tool-execution cards — are described in [`ui_events.md`](ui_events.md).

## Browser integration

The browser client is published as `@abstractframework/code` and also runs as a
served application:

```bash
npx @abstractframework/code            # http://127.0.0.1:3002
npx @abstractframework/code --gateway-url http://127.0.0.1:8080
```

See [`web.md`](web.md) for its configuration surface and
[`deployment-web.md`](deployment-web.md) for hosting it.
