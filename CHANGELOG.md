# Changelog

All notable changes to AbstractCode will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [web 0.18.2] - 2026-12-14

- The window that waits for the gateway says what it is waiting for once the wait is long: "Not answered
  yet: Tools, Capabilities." names the reads of the start set that have no answer, and "Asked 3 times."
  says when those reads were started again. Before, a window that had waited 20 s could not say which
  read was late, nor whether it had been asked again.

## [web 0.18.1] - 2026-12-14

Takes AbstractUIC panel-chat 0.9.19 and ui-kit 0.9.34 (the floors are raised).

- A message that could not be sent is still **Not sent**, with **Retry**, after you open an
  automation or another conversation and come back (before, opening an automation lost it); the same
  for a "Talk about its latest run" message on an automation's page. Another account never sees it.
- A message deleted from its **Not sent** bubble, put back in the box with **Edit**, or sent by
  **Retry** is never kept in the note above the message box when you leave a conversation that was
  never started (the app now reads this from the chat instead of guessing it from the page).
- The **Show** / **Hide** choice for earlier errors is kept as before, per account in this browser
  (its stored value is converted once).
- On a short window the automation page's message box starts at one line, beside its send button,
  and the runs keep more of the height; a run's own buttons (**Discuss this run**, **Files**, **Open
  run**, **Ledger**) are 44 px targets on a touch screen.

## [web 0.18.0] - 2026-12-14

Takes AbstractUIC panel-chat 0.9.18 and ui-kit 0.9.33 (the floors are raised).

- An automation's page is the same automation conversation as in AbstractObserver and
  AbstractAssistant: the kit's header card (title and state, **Active**, **Run now** or **Stop
  current**, **Edit**, **Details**, **Archive…**, the parameters as chips, the flow named as your
  workflow list names it), then its runs as a chat (AbstractUIC's automation page, the same in the three apps). A run's
  footer gives its attempts ("Failed after 3 attempts") and its run id in the tooltip. The automation's folder (short name, **Open
  folder**, **Copy path**), its **Workspaces** line and a failed **Email result** are one line under
  the card. Each run's task ends with **Context**, **Discuss this run** (a dialog asks your first
  message), **Files**, **Open run** and **Ledger**. The runs scroll on their own and always keep most
  of the height: when the full header would leave them less than 55% of the page, the header is one
  row (Back, title, state, **Controls**) and the card opens over the runs. The folder opens in a
  dialog. **Edit** opens the **Agent** panel; a chip opens it at that field. The box at the bottom
  opens a discussion of the latest run (its **Retry** is the same request, for the same run). The
  **Occurrences** fold and the folder's fold are gone; the `abstractcode.automation.panels` key is no
  longer read.
- Earlier errors are hidden in the chats: on an automation's page, earlier failed runs with their
  tasks, including the ones you have not seen yet. One line at the top of the thread says how many,
  and how many of them are new ("28 failed runs hidden, 6 new · Show"), with **Show** / **Hide**. The
  newest run always shows. The choice is shared by the conversation and the automation pages and
  kept for your account in this browser (`abstractcode.chat_view.v1:<account>`), hidden by default.
  The **N new** figures count the results you have not seen, failed runs included; hidden failed
  runs count as seen once the line that counts them has been on your screen (the line keeps saying
  "N new" until you leave the automation).
- Every chat (the conversation, an automation's page, the Docs drawer) shows two round buttons at the
  bottom right while you scroll, to go to the beginning or to the latest message.
- A message that could not be sent stays in the conversation, marked **Not sent** with the reason,
  **Retry** (sends it once more; what you typed since stays in the box), **Edit** and **Delete**,
  instead of the red "Could not send this message" line under the box. It stays with the
  conversation and the account it was written in: another account never sees it (it is still there
  if the same account signs back in on that page). A message the gateway accepted after you opened
  another conversation was sent: a quiet note says so, with **Open that conversation**. If
  you opened another conversation before the refusal came, it is said where you are, in the note
  above the message box (with **Open that conversation**); if you leave a conversation that was never
  started while it holds one, its words move to that note (once per message, never one you deleted).
  Unchanged: a message waiting for the
  workspace is held, not failed; **Stop** or **Cancel** on it puts its words back in the box; one
  dropped because you opened another conversation is quoted in its note and never sent. A spoken
  message is sent the same way: refused, it is **Not sent** with **Retry** (said while the workspace is
  being read, it waits as before and, if it still cannot go, its words come back to the box with the
  reason).
- Only your **Stop** stops a reply that is starting: signing out, or opening an automation, while a
  message is starting no longer cancels its run (the conversation shows the turn when you come
  back). A **Stop** pressed while a message was starting is still finished after a reload, by the
  page of the account that pressed it, and never by another account's.
- The conversation, the Docs drawer and the session cards come from the installed AbstractUIC
  packages instead of copies under `web/src/vendor/` (removed with `npm run sync:conversation`,
  `sync:sessions`, `sync:docs` and the build's snapshot check): the app no longer ships the chat
  twice.

## [web 0.17.2] - 2026-12-13

- No download of the event history on a gateway that has `me/waits` (AbstractGateway
  0.30.0 and later): at load the app asks it for the questions and approvals still waiting on you, and follows
  the event stream from there. Before, every load read the whole retained history (up to ten
  requests of 1,000 events) to work them out. With an older gateway the history is read as before.
- The "N new" figure of the Automations header is the sum of the counts the automation cards show,
  as the gateway reports them, on every gateway: the header and the cards no longer disagree. On an
  account with a long history it can be larger than before: the history the app used to count from
  keeps only 90 days or 10,000 events.
- When the gateway's capabilities cannot be read (the read fails, or never answers and you chose
  Continue anyway), the Automations section says so, with **Retry**, instead of "Loading
  automations…" for good; the automations are still listed if the gateway answers their list.

## [web 0.17.1] - 2026-12-12

- The sidebar's cards appear sooner. Over plain HTTP the browser opens six connections to the
  gateway, and at load the app asked for about twelve things at once: reads that nothing on screen
  waits for (the event history, the read marks, the voice defaults, the card labels) took
  connections ahead of the automation list and the selected workflow's inputs. Those background
  reads now start once the workspace is ready. Against a gateway answering every request in one
  second, the automation cards are drawn after 2.4 s instead of 7.4 s and the wait window closes
  after 3.3 s instead of 4.3 s; a load sends 30 requests instead of 38.
- The automations are read in one request instead of three pages one after the other, and the
  cards are drawn as soon as it answers. The archived automations and the archived conversations
  are no longer listed a second time only to be counted (gateways 0.25.0 and 0.21.0 and later
  already send the counts).
- The lists are read again when the event stream starts only if something happened during the
  load: the app asks where the stream stands before it reads the lists (AbstractGateway 0.29.0
  and later answer `me/events?limit=0`; with an older gateway the lists are read once more, as
  before).
- A conversation's unread dot shows only once its read mark has been read: no dot appears and
  disappears while the page loads.
- The **Conversations** and **Automations** headers of the sidebar are a band again, brighter
  than the cards beneath in the dark themes and a visible shade in the light ones, open and
  folded. Their titles and count keep a contrast of at least 4.5:1 on it in every theme.

## [web 0.17.0] - 2026-12-12

- AbstractCode waits until it is ready before it lets you write. Right after an update or a sign-in,
  a message sent before the gateway had answered with your workflows, tools and workspace policy was
  refused with "Could not send this message: Choose a workflow first.", although the gateway has a
  default agent and Try again worked a moment later. Now a window with a spinning ring says what the
  app is reading from the gateway (your workflows, tools and workspace policy, your account's default
  workflow for a new conversation, the conversation you opened and its workflow's inputs), over the
  blurred page, and nothing behind it can be typed into, sent or reached with a shortcut until it is
  done. It covers the first load after each sign-in; a refresh of the lists never brings it back.
- When the gateway is slow, the window says "The gateway is taking longer than usual to answer."
  after five seconds and offers **Retry**, **Connection settings** and **Disconnect**, and
  **New conversation** when it is waiting for the conversation you opened. After 20 seconds without
  an answer it says the gateway has not answered yet and also offers **Continue anyway**; the read is
  not cut, and the app goes on as soon as the answer comes.
- The window closes once all its reads have answered or failed (they come within about half a second
  of each other). When one a message cannot go without fails (your workflows, the workspace policy,
  your tools when you have tool choices, or the list your workflow is in), the window says which, in
  the gateway's words. An error for want of an answer (the gateway's own trouble, or no connection) is asked again by itself
  after 2, 4 and 8 seconds, then every 15 seconds, only for the part that failed and never while the
  tab is hidden; a refusal (for example 403 or 404) is asked again only when you press **Retry**.
  **Retry** asks at once, without reloading the page.
- **Continue anyway** closes the window until you sign in again, whatever it was waiting for. The app
  stays usable; if something a message needs is still missing, **Send** waits and the message box
  says what, with **Retry** for an error or for a read that has gone 20 seconds without an answer.
- The other reads (capabilities, model defaults, shared workflows, this app's workflow list) do not
  hold the window when they fail, and after **Continue anyway** a read that has not answered counts
  as failed: a message then goes as it would after that failure (for example without live replies
  when the capabilities could not be read, even with **Stream replies** on). The workflow a message
  must use is never replaced by the gateway default because its list got no answer: the window, or
  later the message box, says which workflow could not be found.
- Later short waits (another conversation's last turn, another workflow's inputs) no longer show a
  red error when you press Enter: **Send** waits, with a small ring and what is being read next to
  the message box, and you can keep typing. A message started while the app waits (a queued turn,
  the microphone, Run workflow) is sent only in the conversation it was written in: if you opened
  another one meanwhile, it is not sent, and a note quotes the whole message and stays until you
  dismiss it or sign out, with **Copy** and **Put in the message box**. **Stop** or the note's
  **Cancel** cancels such a message while it waits and puts its words back in the message box,
  without an error; signing out cancels it and keeps nothing of it. Text you type while it waits
  stays in the box when it goes.
- A message goes to the workflow you chose. Your account's default workflow is found even when the
  gateway's list of this app's workflows does not answer; if your choice could only be found in a
  list that did not answer, the window says so instead of sending to the gateway default. A saved
  workflow the gateway no longer lists falls back to your default at once, a conversation you
  reopen continues with its own workflow from its first message, and the workflow saved in this
  browser keeps applying while its move to your account has not been accepted (if the gateway then
  refuses it, the page stops using it at once, as the stored choice does).
- An opened conversation no longer waits for your account's default workflow, which only chooses
  the workflow of a new conversation.
- Tools that cannot be read stop a message only when you have tool choices of your own; the window
  then says why.
- When the gateway lists workflows but none is its default, the page says so and asks you to choose
  one in Agent, instead of "Register a workflow with AbstractGateway to get started."
- A refresh of the lists that gets no answer (for example while the gateway restarts) keeps your
  workflows, this app's workflow list, your workspace policy and your tools on screen, and your
  chosen workflow with them; before, the next message could go to another workflow or be refused
  with "Workspace policy is unavailable". A refusal (401, 403) is not kept over.
- Reloading on a finished conversation reads the gateway's workflows, tools and policy once
  instead of twice. A run you start still refreshes the lists when it ends, however fast it was.
- When the window closes, the message box has the focus (not on touch screens, where it would open
  the keyboard).
- CI has a separate job that runs the readiness gate's browser test (`web/e2e/readiness_gate.spec.ts`)
  after the web build.

## [web 0.16.6] - 2026-12-09

- The sidebar's **New conversation** row is its title alone, one line high: no "Ready when you
  are" line and no empty space below the title.

## [web 0.16.5] - 2026-12-09

- Served by the gateway (`/apps/code/`), AbstractCode keeps its own sign-in, separate from the
  console's. When that sign-in ends while the page is open (for example after a password change
  or when its lifetime runs out), the app now reloads once and the gateway console signs it in
  again, bringing you back to the conversation you had open, instead of the Automations list
  saying "Sign in to the gateway to manage automations. Open Code from the gateway console to
  sign in." while the console is signed in.
- While a message is typed but not sent (or turns are queued, files are uploading, or an
  automation edit is not saved yet), the app does not reload: a notice at the top says the sign-in
  has ended and offers **Sign in again**.
- **Disconnect** in the account menu stays signed out: the app does not sign itself in again
  after you disconnect, in this tab or another; a notice says so and offers **Sign in again**.
- A kept conversation is reopened only when the same account signs back in.

## [web 0.16.4] - 2026-11-25

- Rename a conversation: the pencil next to a card's archive icon or F2 on a focused card turns
  the name into a text box; Enter keeps the new name, Escape or a click elsewhere keeps the old
  one, and an empty name brings back the first message. The name is stored by the gateway
  (`PUT /api/gateway/sessions/{session_id}/title`), so it is the same after a reload, in another
  browser and on another device; the sidebar, the header (also for a conversation opened from
  **Archived · N**), **Archived · N** and search use it. While the gateway answers, the box waits
  read-only and the app never takes the cursor from where you went; a refusal brings the previous
  name back, keeps what you typed (the box stays open until you go back to it and press Escape or
  click elsewhere) and is said under that card only, until you leave the box or a later rename of it
  succeeds; a refusal arriving after you left the box, or after the conversation was archived, is not
  shown. With no answer within 15 seconds the app reads the list once: a name that was stored
  anyway shows, with no message. A conversation being renamed stays listed during a search. Clicking the
  conversation that is already open keeps the draft, the queued turns and the attachments. If the
  gateway cannot read the stored names, the sidebar says so once. Offered only with AbstractGateway
  0.24.0 or newer (`capabilities.session_titles`); with an older gateway nothing changes. A gateway
  error page (HTML) is shown as its status only, for archive too. Built on
  `@abstractframework/ui-kit` 0.9.30 (the shared card's rename).

## [web 0.16.3] - 2026-11-24

- When your sign-in to the gateway has ended (for example after the admin password was changed
  in another window), the Automations list says "Sign in to the gateway to manage automations."
  with the gateway's own sentence, instead of "The gateway gave an unexpected answer". Open
  AbstractCode again from the gateway console to sign in; a gateway with no automations shows the
  empty list as before. Built on `@abstractframework/ui-kit` 0.9.29.

## [web 0.16.2] - 2026-11-18

- A picture attached to a message shows as a thumbnail instead of a file chip; it loads as it
  scrolls into view. Clicking it opens the preview at the picture's actual size, and a picture
  larger than the window scrolls inside the preview. Built on `@abstractframework/panel-chat` 0.9.15.

## [web 0.16.1] - 2026-11-14

- Each pending entity reply shows one set of working dots in its message body.
- A reopened turn addressed only to entities keeps the agent silent. The conversation no longer
  waits for an agent reply or adds an empty-answer notice to that turn.
- Shared reply badges show confirmed question resolutions and open their notice details;
  private titles stay hidden. Replies awaiting their first words show working dots.

## [terminal 0.15.0] - 2026-11-10

Built on AbstractTUI 0.8.0. `@` mentions and the answer's author need
AbstractGateway 0.21.0; with an older gateway `@` says "This gateway does not
offer mentions yet." once and every answer reads "assistant" as before.

### Added

- **Mentions read in the transcript as they were typed** (operator round 6, 2026-11-11): a message you sent shows
  its `@` chips in its card, styled as in the box (a chip that cannot be placed keeps its words, and a `[#SEAM]`
  line says so; a reopened conversation shows the plain words). While a mentioned entity's answer is on its way, a
  bubble at the end of the transcript names it ("● Castor · entity  answering •··", the dots moving); its answer
  takes its place, a refusal removes it, and nothing shows above the box. Your words show once before the
  answers, in a reopened conversation too.
- **`@` mentions an entity from the conversation.** Typing `@` lists the
  entities this account may see; a pick is one chip, which Backspace removes
  whole, and a typed `@name` that was not picked is plain text, sent as typed.
  A message that is only one chip opens that entity's conversation (a visit). Any other
  message starts the agent's turn, then each picked entity is asked in order,
  the next once the previous answered; an entity picked twice is asked once,
  and a conversation asks one message's entities at a time. Each answer is a
  turn of the conversation, so a reopened conversation shows your words once
  with each answer after them. "Castor is in another conversation.", "Castor
  cannot be mentioned here." and the gateway's other refusals are shown and the
  next entity is asked. "Castor cannot answer: …" or a failed call stops the
  asking and puts the message back in the box with only the entities not
  answered as chips; Enter on it unchanged asks only those, without starting a
  new turn. Each mention carries its own id, so an entity whose answer was lost
  on the way is never asked twice: the gateway returns the answer it already
  gave. Under an entity's focus, or inside a slash command, the chips ask no
  one and a notice says so.
- **The agent leaves what you ask an entity to that entity.** A message with
  `@` chips starts its turn with the names it holds (`mentions` on
  `POST /runs/start`, in chip order, each once). When the agent is among them,
  it answers only the part meant for it, or says nothing: the turn then ends
  with your words and the entities' answers, with no "without a readable final
  answer" line. An answer that arrives late still shows. The agent can stay
  silent with an AbstractAgent newer than 0.6.0; an older gateway ignores the
  key.
- **A message to entities only does not reach the agent; `@` names the agent
  too.** The `@` list starts with the conversation's agent, under its
  workflow's name. A message whose chips name entities and not the agent
  starts no agent run: the gateway records your words as a turn of the
  conversation, the status line shows no spinner and no "without a readable
  final answer" line follows; the entities answer as before, and a
  reopened conversation reads the same. Pick the agent's chip as well to ask
  the agent too; a message without chips goes to the agent as before.
  The agent's chip is sent as `agent` in `mentions`, in chip order; it needs
  an AbstractGateway 0.21.0 that routes mentions this way.
- **Every answer names its author** when the gateway gives one: the answer rule
  reads `✦ basic-agent · agent` for the agent (on the streaming reply, on the
  final answer and from the history on reopen) and `● Castor · entity` for an
  entity, the mark in the entity's own colour. The Markdown export uses the
  same name, and the SFT export never takes an entity's reply as the agent's
  answer.

### Changed

- **No informational line above the box** (operator 2026-11-10 23:02): neither "Castor will read this conversation's history." nor "The agent stays out of this message." shows any more; refusals and outcomes still do, and what they described is unchanged.
- **One automation reads as panels.** The header panel (the Active switch,
  the schedule with the last and next run, what runs now and what waits for
  you) sits beside the Details panel (runs and revision, context, tools,
  workflow, folder). Below, the runs are a table, newest first under the waits
  that need you (#, status in its colour, when, tick), and the selected row has
  its own panel: the run's output as Markdown, its artifacts folded to
  "5 artifacts — l lists them", then its task. `PgUp`/`PgDn`/`Home`/`End`
  scroll that panel; every other key works as before. The key hints are two
  rows: the automation's keys, then the selected row's. Narrow and short
  terminals stack the panels without frames and put the details at the end of
  the output.
- **AbstractTUI 0.8.0** (was 0.7.1). The mouse wheel scrolls a dialog's content
  wherever the pointer is, and a click in a text field moves the cursor there.
  A click outside an ordinary dialog closes it, as before; the tool approval,
  the agent question and the "Disconnect this terminal?" confirmation stay open
  until you answer them (`Esc` still sets an approval or a question aside), and
  the wheel over them never scrolls the conversation behind.
- A conversation without a known first message is called "Untitled
  conversation", never "Conversation" followed by part of its session ID.

### Fixed

- **A mention chip that does not match its words never stops the send.** A chip whose marker
  did not expand to its "@name" (or met a name with accented letters or emoji) could crash the
  send; it now stays as plain words and one faint seam line says so.

- **The mouse wheel scrolls one automation, and every screen that windows its
  content.** Over the runs it scrolls the runs, anywhere else the selected
  run's output, three rows a notch, so a long reply can be read to its end. The
  automations list, the New automation steps, the workspace screen, an
  automation's or a run's folder, `/status`, `/mcp` and `/resources`, the file
  preview, and the entities roster and card scroll with the wheel too; the rows
  of `/status` and `/mcp` past their window are reachable with the arrow and
  page keys.
- `/sessions` and `--resume` leave AbstractNote's own work out: a session whose
  first turn runs an AbstractNote workflow (a note captured from the watch or
  the web) is no longer listed or reopened, and AbstractNote's automations
  ("Process my notes", "Reflect on my notes", "Consolidate my notes") leave the
  automations list and its counts.

## [web 0.16.0] - 2026-11-10

### Changed (web, relock)

- Relocked on the published kit: `@abstractframework/ui-kit` ^0.9.28 and `@abstractframework/panel-chat` ^0.9.13 from npm; the `src/vendor` snapshots re-synced from them (`check_vendor_sources` passes on the registry install).
- **An `@` mention is a chip inside the sentence** (operator, second test round 2026-11-10): picking a name puts it where the typed `@cas` was ("Hi @Castor how are you doing ?"), with the entity's orb or the agent's mark, no ×; deleting it in the text removes the mention. The words sent carry each chip as "@Name". Needs `@abstractframework/panel-chat` 0.9.13 (published; `src/vendor/abstractchat` and `src/vendor/abstractdocs` are synced from it; 0.9.13 also draws the chip in the sent message bubble).
- **A sent message keeps its chips**: a named entity shows as a chip in the message, with its card on hover (its orb, its name and what it is doing: "Castor is in a conversation.", "Pollux is asleep."). The agent's chip has no card, and a turn reopened later shows the plain words. Needs `@abstractframework/panel-chat` 0.9.13 (`src/vendor/abstractchat` and `src/vendor/abstractdocs` are synced from it).

The first npm release since web 0.15.6 (prepared as 0.15.21, released as 0.16.0): it also carries the local
builds 0.15.7 to 0.15.20 listed below.
Built on the published AbstractUIC kit, `@abstractframework/ui-kit` 0.9.27 and `@abstractframework/panel-chat`
0.9.11. `@` mentions, the reply's author, the agent leaving an entity's part to it and the gateway's iteration
default need AbstractGateway 0.21.0; with an older gateway `@` says "This gateway does not offer mentions yet."
once and replies carry no author.

### Added

- **`@` mentions an entity from Code's chat.** Typing `@` lists the entities this account may see; a pick is a
  chip (a typed `@name` that was not picked stays plain text), and an entity you name reads the conversation's
  history before it answers. On send, the message starts its turn as before, then each picked entity
  is asked in order, the next once the previous answered; an entity picked twice is asked once. While an
  entity's answer is on its way, a bubble at the end of the conversation shows its name, "answering" and moving
  dots, and nothing about it shows above the box. Each answer is a turn of the conversation, so it reads the same
  after a reload; it appears once the current reply has ended and takes the bubble's place. "Castor is in another
  conversation." and an entity this account cannot mention ("cannot be mentioned here", then no longer offered)
  are said at once, that entity's bubble goes, and the next one is asked; when an entity
  cannot answer, the asking stops and the message goes back into the box with only the entities that did not
  answer: sending the same words again asks only those, starts no new turn, and never asks an entity twice. Stop
  during the mentions says who was not asked ("Stopped before asking Hypnos."). A guided message asks its names
  once the guidance is in; a queued message carries them to its turn.
- **Every reply names its author.** The left bubble shows the agent's workflow name with an "agent" tag, or the
  entity's name, its orb and an "entity" tag, from the first words of a live reply on. Without an author (an
  older gateway) the bubble is unchanged.
- **The agent leaves what you ask an entity to that entity.** A message with `@` chips starts its turn with the
  names it holds (`mentions` on `POST /runs/start`, in the order picked, each once; a queued message too). When
  the agent is among them, it answers only the part meant for it, or says nothing: the conversation then shows
  your words and the entities' answers, with no empty reply. The agent can stay silent with an AbstractAgent
  newer than 0.6.0; an older gateway ignores the key.
- **A message to entities only does not reach the agent; `@` names the agent too.** The `@` list starts with the
  conversation's agent, under its workflow's name (for example "Basic agent"). A message whose chips name
  entities and not the agent starts no agent run: the gateway records your words as a turn of the conversation,
  and there is no spinner and no reply to wait for; the entities answer as before, and the conversation reads the same after a reload.
  Pick `@Basic agent` as well to ask the agent too; a message without chips goes to the agent as before. While a
  reply is running, a message still guides it. No line above the box announces any of this. The agent's chip is sent as
  `agent` in `mentions`, in the order picked; it needs an AbstractGateway 0.21.0 that routes mentions this way.

### Changed

- **"Iteration limit" moved to Model → Limits & streaming**, as the shared kit control. It is the row after
  "Context token limit" and "Stream replies" (automations: "Limits"); Agent's "Instructions & limits" is now
  "Instructions". Empty, it names what applies: "Gateway default (N)" when the gateway reports its iteration
  default (AbstractGateway 0.21.0), "Workflow default" when it reports none and always for an automation
  (scheduled runs never use the gateway default), "Gateway default" on an older gateway. A value that is not a whole number of 1 or more says so, past 200 a warning line shows, and "Use
  default" clears it. A set value is still sent as `input_data._limits.max_iterations`; after a start the field
  says which limit that run got ("Last run: 12 iterations (gateway default).").
- `web/package.json` requires `@abstractframework/ui-kit` ^0.9.27 and `@abstractframework/panel-chat` ^0.9.11,
  installed from npm. The conversation, the session cards and the Docs drawer stay vendored under
  `web/src/vendor/`, now built from those published versions, and `npm run build` refuses a snapshot whose
  recorded sources differ from the installed packages.
- **The first screen shows each part as soon as its own answers are in.** The conversations appear when their
  list arrives and the automations when the gateway's capabilities do; the workflows still wait for every answer
  a turn's start reads (policy, tools, model default, capabilities). The `Archived · N` count is read after the
  list is on screen, without turn metrics; the event stream's first catch-up no longer reads the conversation
  list a second time; and a list reload no longer shows "Discovering your workflows…" (load profile 2026-11-10).

### Fixed

- A conversation that opens on an entity's answer continues with its newest agent turn's workflow, instead of
  saying its workflow is no longer available.
- Your words show once before the entities' answers, however many entities you named, a message to entities
  only included (a mention turn shown alone keeps its question).
- A mention sent while a run is working (guidance, or the Avatar view's message to the running turn) is
  answered, instead of being refused with "That earlier message is not one of your own turns in this
  conversation".
- A mention is answered once, even when sent again after its answer was lost on the way back (a timeout, a
  dropped connection): the gateway returns the answer the entity already gave.
- A chip picked while a send is in flight stays, Enter waits while the `@` list loads, a name already picked is
  not offered again, and the list spans the box on a phone.

## [web 0.15.20] - 2026-11-08 (local build, not published)

- `@entity` mentions from the composer: a structured chip summons the entity into this conversation through the gateway's session mention route; the answering entity, agent or person is named on every left bubble from the turn's `author` (Entity session, e95562c).
- Model → Limits & streaming: "Iteration limit", the kit's shared `IterationLimitField`; the applied source ("Gateway default (N)") is shown from the run's `limits` (c6ed096 + the remainder carried in e95562c).
- Kit: ui-kit 0.9.26 and panel-chat 0.9.9 vendored from the local packs (`--no-save`; the lockfile follows the publish).

## [web 0.15.19] - 2026-11-08 (local build, not published)

Built on AbstractUIC 0.10.17 (`@abstractframework/panel-chat` 0.9.9, `@abstractframework/ui-kit` 0.9.25), vendored
from local packs (installed with `--no-save`: the floors and the lockfile follow the kit publish).

### Changed

- **The run status always says what the gateway last said about the run.** While the page cannot reach the gateway it
  keeps that status unchanged ("Working", "Approval needed", …) with a muted "as of 12:21:34" after it; it never reads
  "Reconnecting" or "Disconnected".
- **Not reaching the gateway is one notice, with Retry now and Stop retrying.** The banner says "Can't reach the
  gateway: <reason>. Retrying…". Stop retrying pauses the attempts ("Not retrying. Retry now to reconnect."); Retry now
  reconnects at once and reads the conversation again. The page still retries on its own until stopped, backing off to
  every 30 seconds. The composer says "Can't reach the gateway; your message can be sent when it is back.", and the
  sidebar no longer adds its own "Failed to fetch" line.

## [web 0.15.18] - 2026-11-08 (local build, not published)

Built on AbstractUIC 0.10.16 (`@abstractframework/panel-chat` 0.9.8, `@abstractframework/ui-kit` 0.9.25), vendored
from local packs (installed with `--no-save`: the floors and the lockfile follow the kit publish).

### Fixed

- **A conversation comes back by itself after the app server or the gateway restarts** (backlog 1163). The page gave
  up after about three seconds and said "Disconnected": a restart under an open page left it stale, and an approval
  raised afterwards appeared only in the tray. It now keeps reconnecting while the run is live (backing off to one
  attempt every 30 seconds), reads the whole conversation again on each reconnection, and shows a question or an
  approval raised meanwhile within seconds of the server's return, with no reload. On the test gateway: the approval
  card appeared 2.4 s after the app server came back and 0.3 s after the gateway came back; before, never.
- **The page says what is happening meanwhile.** The run status bar reads "Reconnecting" with the reason, and the
  composer says "Reconnecting to this conversation. You can send again as soon as it is back." while sending is off.

## [web 0.15.17] - 2026-11-08 (local build, not published)

### Changed

- **Sidebar row titles are regular weight**, conversations and automations alike, the selected row too; the selected
  row keeps its tint and hairline.
- **A conversation's turn count is the real one when the gateway knows it.** A gateway that sends `session_totals`
  (`{<session_id>: {"turns": N}}`) with its run listing gets the exact count, with no "≥". A conversation only partly
  on the listing page shows no tool count (a sum over some of its turns would be no value); one wholly on the page
  keeps its exact tool count. An older gateway without `session_totals` still gets the "≥" lower bound.

## [web 0.15.16] - 2026-11-08 (local build, not published)

Built on AbstractUIC 0.10.15 (`@abstractframework/panel-chat` 0.9.7, `@abstractframework/ui-kit` 0.9.25), vendored
from local packs (installed with `--no-save`: the floors and the lockfile follow the kit publish).

### Fixed

- **A workflow waiting for an event says so again, and you can send the event by hand.** Since the conversation reads
  the gateway's replay view (web 0.13.0), a run parked on an event with no question read "Working", and the
  "Waiting for an event" card with "Event data (JSON)" and "Send event" was gone. Both are back.
- **A turn that ends with its tools shows its figures again** ("1 tool · 1 file changed", tokens, time), under its
  tool group: they used to ride only on a written reply.

### Tests

- The "live thinking" browser check feeds the replay view (what Code reads since 0.13.0) instead of the old ledger
  bundle; its assertions are unchanged. The whole `workspace.spec.ts` (18 checks) passes on the test gateway.

## [web 0.15.15] - 2026-11-08 (local build, not published)

Same AbstractUIC as web 0.15.14 (0.10.13).

### Changed

- **The sidebar's section headers have a colour each** (operator 2026-11-08: "at least use some colors for the
  headers"): Conversations in the theme's information blue, Automations in the amber "Needs you" already uses; the
  count beside Automations wears the same amber. Light and dark themes.
- **The symbols are back on every row** (operator: "put them back"): a conversation reads its chat icon and turn count,
  its wrench and tool-call count (when there are any) and its clock and time, exactly as the shared card draws them
  (a count the gateway gives as a lower bound keeps its "≥", "At least N turns" for screen readers); an automation
  reads its runs, schedule and next-run symbols, "Needs you" and its new-results count. The words 0.15.13 and 0.15.14
  had put in their place are gone. Only the automation's schedule keeps its compact form, beside the same clock
  ("Daily 08:00", "Every 30 min", "Weekdays 09:00"). The line wraps rather than cutting anything.

## [web 0.15.14] - 2026-11-08 (local build, not published)

Same AbstractUIC as web 0.15.13 (0.10.13).

### Changed

- **An automation's schedule always fits its sidebar row.** The row shows a compact form built from the recorded
  rule's fields ("Daily 08:00", "Every 8 h", "Weekly Mon, Thu 09:00", "Monthly 1st 07:00", "Every 2 min"); its time
  zone and bounds stay in the details. Nothing inside a row's details line is ever cut with "…": a part that still
  does not fit (the schedule first, then a conversation's tool count, then the next run time) leaves the line whole
  and is named in the row's tooltip; everything stays in the conversation or automation details.
- With a mouse, a row's archive button appears over the row's right edge on hover instead of reserving its width on
  every row.

### Tests

- The Code browser tests that still looked for the cards of before (`.code-session`, the card "⋯" archive menu, the
  2 px open-card frame, "Archived" without the "Paused" footer beside it, a 75 % wide message, the "Queue" button
  without typed words) now follow today's rows and composer with the same intent.

## [web 0.15.13] - 2026-11-08 (local build, not published)

Same AbstractUIC as web 0.15.12 (0.10.13). The sidebar's own styles only; the shared cards are unchanged.

### Changed

- **Quieter Conversations and Automations lists** (operator 2026-11-08: "I am not a huge fan of the design"). The
  cards become list rows: no frame or tinted background per card, one rhythm (8 px rows, 12 px sides, 2 px between
  rows), one type scale (names 13 px medium, details 12 px muted), every row the same height. The open conversation
  is a soft tone with a hairline. The section headers are a light label row instead of a raised band.
- **Details in words, on one line:** "3 turns · just now"; for an automation "7 runs · next 21h · Every day at 08:00
  (Europe/Paris)", where the schedule's words end in "…" in a narrow sidebar (hover shows the whole rule). While an
  automation needs you, "Needs you" takes the place of the next run time. The state marker and the new-results count
  share one column at the right edge.
- **A long name is never cut silently:** it wraps to two lines; beyond that it ends in "…" and the whole name shows in
  the tooltip on hover and on keyboard focus.

## [web 0.15.12] - 2026-11-08 (local build, not published)

Same AbstractUIC as web 0.15.11 (0.10.13: `@abstractframework/panel-chat` 0.9.6, `@abstractframework/ui-kit` 0.9.24).

### Fixed

- **Sending again drops an old stop at once.** A Stop remembered from before a reload is dropped the moment you send
  again in that conversation, before the new message leaves, so your new reply can never be taken for the one you
  stopped. (Before, it was dropped only when the gateway answered the new start, and could cancel the new reply.)
- **The remembered stop looks from the moment you sent.** A reply the gateway created between your Send and your Stop
  (more than 1 s before the Stop, on a slow start) is now found and stopped after a reload.
- **An unmatched stop is never dropped silently.** When no reply is found for a remembered stop, the conversation says
  "The stop you pressed before the reload could not be matched to a reply; if a reply appears here, stop it."
- The choice shown when several replies match uses the kit's buttons, names each reply by its time and its number
  ("1 of 2"), and no longer says "runs".

### Corrected (web 0.15.11 overclaimed)

- "A Stop remembered across a reload never cancels the wrong run" was too strong. The exact rule: after a reload, Code
  cancels a reply only when exactly one unfinished reply of that conversation started between 1 s before your Send
  and 60 s after your Stop; when several do, it asks you. Known limit: a reply started in ANOTHER browser tab of the
  same conversation inside that window counts as a match too, so it can be the one stopped.

## [web 0.15.11] - 2026-11-08 (local build, not published)

Built on AbstractUIC 0.10.13 (`@abstractframework/panel-chat` 0.9.6, `@abstractframework/ui-kit` 0.9.24), vendored
from local packs; the floors and the lockfile follow the kit publish. Same gateways as web 0.15.10.

### Fixed

- **Stop while the second message of a conversation is starting.** The message vanished and the top bar kept the
  previous answer's "Completed". Now "Stopping…" stays until the run of THIS message is shown stopped, and the
  message stays on screen meanwhile.
- **A Stop remembered across a reload never cancels the wrong run.** The next page cancels a run only when exactly one
  unfinished run of that conversation started at the moment you pressed Stop (from 1 s before to 60 s after). When
  none is listed yet it waits (90 s at most); when several match, it cancels nothing and the conversation shows them,
  with one Stop button each, so you choose. Starting a new message in that conversation drops the old stop. A start
  that the network cut (no answer, page still open) is not guessed later: Code says it cannot tell whether a reply
  began.
- **No background requests from a hidden tab.** The tab's retry for a remembered stop pauses while the tab is hidden.
- **Turning Read aloud off also closes the player of a paused reply.**

### Corrected (web 0.15.10 overclaimed)

- "The message box is cleared … and the run the gateway returns is stopped the moment it arrives" held only in a new
  conversation; the second message of a conversation was broken (fixed above).
- "A stopped start never keeps running unseen" was not true: a stop remembered across a reload could match another
  run first and miss its own. Now it cancels only a single exact match, asks you when several match, and still cannot
  act when the tab is closed before the gateway answers.
- "Leaves no audio player running" was not true for a paused reply (fixed above); a reply that is already speaking
  still finishes first.

## [web 0.15.10] - 2026-11-08 (local build, not published)

Built on AbstractUIC 0.10.12 (`@abstractframework/panel-chat` 0.9.5, `@abstractframework/ui-kit` 0.9.23), vendored
from local packs; the floors and the lockfile follow the kit publish. Same gateways as web 0.15.9.

### Fixed

- **Stop answers at once, even while the run is starting.** On a slow gateway a Stop pressed right after Send looked
  ignored for seconds. Now the top bar says "Stopping…" at once, the message box is cleared and back to the
  microphone and Send, and the run the gateway returns is stopped the moment it arrives ("Stopped").
- **A stopped start never keeps running unseen.** If you reload, or open another conversation, before the gateway has
  answered, Code still stops that run: this tab remembers the stop until it is done.
- **No "Stop" tooltip over the Send button after a stop.**
- **Turning Read aloud off** no longer speaks a reply that was still loading, and leaves no audio player running.
- **Read aloud on a phone or tablet:** a tap keeps the reply player ready, so the next reply is spoken.
- **The speaker Test's failure message in Safari** suggests Re-open audio, not another output.

### Known limits

- Headphones connected while the model is thinking: Safari cannot start the reply by itself; Code says "Audio
  playback is paused by the browser. Press Play to try again."
- The macOS output switched less than 30 s after your last click or key press: the next reply may be silent with no
  message. Press Play (after 30 s of silence) or pick Re-open audio in Voice settings.
- A saved speaker that is no longer connected: replies play on the system default output without saying so.
- A stop is remembered for this browser tab only: closing the tab before the gateway answers leaves that run going.
- "Request cancelled." is still shown inside your own message after a stop.

## [web 0.15.9] - 2026-11-08 (local build, not published)

Built on AbstractUIC 0.10.11 (`@abstractframework/panel-chat` 0.9.4, `@abstractframework/ui-kit` 0.9.22), vendored
from local packs; the floors and the lockfile follow the kit publish. Same gateways as web 0.15.8.

### Fixed

- **Stop pressed right after sending the first message of a new conversation stops it.** It showed "Could not
  stop the run: No workflow run is loaded" and the reply arrived anyway: the run did not exist yet. Now a Stop
  before the gateway has started the run starts nothing; a Stop while it is starting stops the run as soon as the
  gateway returns it ("Stopped" at the top, the message box back to the microphone and Send).
- **Play and Re-open audio start the sound inside your click** (Safari only lets a page start sound there), and
  Code keeps at most one audio player open, only while Read aloud is on; turning Read aloud off releases it.
- **The speaker Test says so when the chime did not finish** instead of "Chime played", and never waits forever.

### Known limits

- Headphones connected while the model is thinking: Safari cannot start the reply by itself; after 1.5 s Code
  says "Audio playback is paused by the browser. Press Play to try again."
- The macOS output switched less than 30 s after your last click or key press: the next reply may be silent with
  no message. Press Play (after 30 s of silence) or pick **Re-open audio** in Voice settings.

## [web 0.15.8] - 2026-11-07 (local build, not published)

Built on AbstractUIC 0.10.10 (`@abstractframework/panel-chat` 0.9.3, `@abstractframework/ui-kit` 0.9.21), vendored
from local packs; the floors and the lockfile follow the kit publish. Same gateways as web 0.15.7.

### Fixed

- **After Stop the message box is back to normal**: the microphone and Send, nothing else. "Stopped" is shown
  in the run status at the top of the conversation, not in the message box.
- **Read aloud keeps working when the sound output changes** (Safari, Bluetooth headphones). Replies and the
  speaker Test could stay silent until the macOS output was switched away and back: the page kept one audio
  player for its whole life. Code now opens a new one after a device change, when Play is pressed on a reply
  that did not start or after 30 seconds of silence, and when you pick **Re-open audio**. With Read aloud on,
  your clicks and key presses keep the player ready so the next reply is spoken. When Safari holds a reply
  back, Code says so instead of showing a Play button that does nothing.
- **Settings → Output device can always be changed.** It offers "Follow the system output (default)", your
  speakers where the browser can switch them (Chrome, Edge), and "Re-open audio". Safari says it follows the
  output chosen in macOS Sound settings.

## [web 0.15.7] - 2026-11-07

Same gateways and AbstractUIC floor as web 0.15.6.

### Fixed

- **A permission click waits as long as it takes.** Allow and Allow All save the session's tool policy
  before they answer the request, and that save was given up after 15 seconds with "the gateway did not
  answer". A pending permission is a durable wait: no timer fails it any more. While the save is in
  flight the card says "Allowing…"; if the gateway really refuses (an error, a refused connection) the
  card still shows the reason and Try again.
- **Code keeps fewer connections open, so other requests never queue behind its streams.** A browser
  lets a page hold only six connections to one address, shared by every tab, and Code kept its live
  streams open in tabs nobody was looking at; a click could then wait for a free connection. A tab you
  are not looking at now keeps none of Code's conversation streams and reopens them, at the same
  point, when you come back (nothing lost, nothing shown twice). A run never has two streams open in a tab.

## [web 0.15.6] - 2026-11-07

Needs AbstractUIC 0.10.8 (`@abstractframework/panel-chat` 0.9.1: the shared message look and the working
dots). The vendored chat snapshot is regenerated from it; the `^0.9.0` floor and the lockfile move to 0.9.1
once it is on npm. Same gateways as web 0.15.5.

### Changed

- **A finished run's answer shows whole in the Activity panel, as Markdown.** The "run finished", "subflow finished"
  and "message" rows used to flatten the answer to one line and cut it at 110 characters, so bold and
  lists arrived as raw `**` and `-`. The row now carries the whole answer and renders it with the chat's
  Markdown (bold, lists, code, safe links; no raw HTML; remote images stay links), folded to about five lines
  with a fade. **Show more** unfolds it, **Show less** folds it back; the button says which, and works with
  the keyboard. Other rows keep their one-line detail.
- **Messages look the same as in the web Assistant.** Code no longer restyles the chat's messages: the
  shared AbstractUIC message is a compact card with the speaker's name, the time in the interface font (no
  longer monospace), the read-aloud and copy buttons, and no avatar tile. Your message is a tinted bubble
  on the right.

### Added

- **Three dots while the assistant works.** While the run works on a reply (or a send is starting), three
  dots rise in turn where the reply will appear, like the desktop Assistant's. They stop when the run waits
  for you, a timer or an event, is paused or ends, and stand still when the system asks for reduced motion.

### Removed

- **The status line at the bottom of the window** ("Connected · workflow · Run … · theme"). The connection
  is the account widget's dot (upper right), the theme is in **Appearance** there, the workflow in
  **Agent**, and a run's ID in **Activity** (expand a row). The conversation gets the freed height, on a
  phone too.

## [web 0.15.5] - 2026-11-07

On AbstractUIC 0.10.7 (`@abstractframework/panel-chat` ^0.9.0, floor raised from ^0.8.2). Same gateways as
web 0.15.4.

### Changed

- **A tool approval offers three choices: Deny, Allow and Allow All.** Deny refuses the request. Allow allows
  that tool for the rest of this conversation; Allow All allows every tool for the rest of this conversation.
  Both are kept on the gateway for this session only and never change your tool settings in Agent → Tools
  (operator 2026-11-07: "it NEVER changes the default of abstractcode, it only changes the permissions for a
  session"). "Allow once", "Allow for this chat", "Allow all <toolset> tools for this chat", "Allow all enabled
  tools", "More" and the paragraphs about what the broader choices allow are gone; the card keeps its title,
  what the tool will do and **Review full tool arguments (JSON)**.

### Fixed

- **Allow and Allow All never hang on a gateway that does not answer.** Storing the choice for the session waits at
  most 15 seconds; then the card says the gateway did not answer, and you can try again or Deny.

### Removed

- **"Allow all enabled tools" and its "Auto: every enabled tool · this browser · Revoke" line.** The card no
  longer turns every enabled tool to Auto in this browser's tool settings (backlog 0006, closed by the
  operator's decision).

## [web 0.15.4] - 2026-11-07

On AbstractUIC 0.10.5 (`@abstractframework/ui-kit` ^0.9.18, floor raised from ^0.9.16). Same gateways
as web 0.15.3.

### Fixed

- **A reasoning level or MTP setting the model cannot use is never sent.** A saved "MTP depth 2"
  used to be sent with every turn, even after switching to a model without MTP, and the gateway
  refused each run. Before a turn or a new automation is sent, Code now reads what the model that
  run will use supports, and leaves out a level or depth it does not. An automation is checked
  against the model of the workflow it runs, not the conversation's. If the gateway has not
  described the model after 10 seconds, the turn is sent without an MTP depth (an explicit Off and
  the reasoning level are kept), so a slow answer never holds up a turn.
- **Changing the model resets reasoning and MTP.** In the **Model** panel, picking another provider
  or model puts reasoning and MTP back on **Gateway default** (the shared picker from ui-kit
  0.9.18). MTP depths, and Off, are offered only when the gateway says the selected model supports
  MTP; otherwise the control is disabled and says why.

### Changed

- **Code always opens on the Conversation view.** Choosing **Avatar** lasts for the current visit;
  the next visit opens on **Conversation** again. Your attention cue choices are still remembered.

## [web 0.15.3] - 2026-11-07

Same dependencies and gateways as web 0.15.2. No gateway change is needed.

### Fixed

- **AbstractNote's own work is no longer listed among your conversations and automations.** Notes
  files and processes your notes in sessions and automations of its own. Those sessions (a note
  captured from the watch or the web, showing as "Conversation note-wat…" with two tools) are no
  longer in **Conversations**, and search no longer finds them. Notes' automations ("Process my
  notes", "Reflect on my notes", "Consolidate my notes") are no longer in **Automations**, and the
  `Paused · N` and `Archived · N` counts (of both lists) no longer count them. Opened from a link,
  such a session can be read, with a note that it is part of Notes' background work, but it cannot
  be continued from AbstractCode. The rule is what the session's first turn runs (any AbstractNote
  workflow), never which app created it, so a conversation stays a conversation whatever a later
  turn runs. For the same reason, AbstractNote's "Ask your notes" is no longer offered in the
  workflow picker: a conversation started with it would have left the list after its first answer.
- **An older conversation continues when its workflow was updated.** A conversation recorded on a
  version that is no longer available showed "This conversation's exact workflow version is
  unavailable…" and refused to send. It now continues with the available version of the same
  workflow (from the shared catalog when only that copy is left), and a line above it says so in
  plain words until you choose another workflow. The refusal remains only when the workflow
  itself is gone, and it now says so plainly: "The workflow this conversation used is no longer
  available, so it cannot be continued here. Start a new conversation to keep working."
- **Conversations are never named by their session ID.** A conversation whose first message is not
  known is called **Untitled conversation** in the list, the archived list and its header.

## [web 0.15.2] - 2026-11-07

On `@abstractframework/ui-kit` ^0.9.16 (AbstractUIC 0.10.3). Works with the same gateways as web 0.15.1.

### Fixed

- **The avatar moves smoothly while it rests.** In the Avatar view, a finished or waiting avatar was
  redrawn only 6 to 10 times per second and looked jerky; it now moves at 24 frames per second, like a
  speaking one. The small avatar shown beside a question or an approval is drawn at its real size,
  which costs much less. The picture itself is unchanged.

## [web 0.15.1] - 2026-11-07

On AbstractUIC `@abstractframework/ui-kit` ^0.9.15 and `@abstractframework/panel-chat` ^0.8.2.
Works with the same gateways as web 0.15.0.

### Fixed

- **The new conversation is visibly selected.** Before its first message, the **New conversation**
  card in the sidebar is highlighted like any open conversation, so you can see where you are.
- **The Avatar view uses the composer's microphone and the message's play button.** The duplicate
  **Talk** button and the separate pause and silence controls under the avatar are gone; you talk
  with the composer's microphone and play or pause a reply from its own button, as in the
  conversation view (the X in the composer stops it). Talking stops a reply that is being read
  aloud, so the assistant never talks over you. The avatar uses the Watch Hover design (it was
  Halo), and the answer no longer carries a coloured side border.
- **The avatar speaks only while you can hear it.** It shows the speaking pose while audio is
  actually playing, not while a reply is still being prepared or while the browser holds the
  sound back. When the browser blocks the sound, the app says so ("Audio playback is paused by the
  browser. Press Play to try again.") instead of staying silent.
- **Play after the browser paused the sound resumes the same audio** instead of preparing the
  reply again.

### Changed

- The read-aloud rule (which reply is spoken by itself) comes from the shared AbstractUIC package
  instead of a copy kept in this app, so every AbstractFramework app behaves the same.

## [web 0.15.0] - 2026-11-04

On AbstractUIC `@abstractframework/ui-kit` ^0.9.14 and `@abstractframework/panel-chat` ^0.8.1.
Needs AbstractGateway 0.20.0 for the live line, Findings and the `Paused · N` section; with an older
gateway every update shows as progress and automations are listed without sections.

### Changed

- **Avatar view: one live line and a Findings panel (web).** Under the avatar, one line shows the latest
  thing the assistant reports while it works, replaced as soon as something new arrives; click it to
  read it in full, then **Reply to this** or **Latest** (back to following). The findings it reports
  (facts or evidence it established) accumulate in a **Findings** panel beside the avatar, a sheet
  opened with **Findings** on a phone; each opens to the results it came from. The answer appears
  once, as a message. The rolling captions and the in-view Conversation history are gone. Needs the producer-typed public
  updates of AbstractAgent (`kind`) and AbstractRuntime (`update_kind`); older updates are shown as
  progress. Shared conversation bundle re-synced from AbstractUIC panel-chat.
- **Web automations: the active ones first, the paused ones under `Paused · N`.** The sidebar draws
  the gateway's order (most recent activity first) and keeps the paused automations behind a quiet
  `Paused · N` row above `Archived · N`, which opens them as the same cards (framework ADR 0048).
  With a gateway that does not serve sections (0.19.0 and earlier) the list is drawn as before.

## [terminal 0.14.0] - 2026-11-04

### Added

- **Terminal automations: the paused ones under `Paused · N`.** `/automations` lists the active ones
  in the gateway's order, then a `Paused · N` line that Enter opens (the same cards), then
  `Archived · N`. With a gateway that does not serve sections the list is drawn as before.

### Changed

- Terminal: Companion and Documentation questions, and automatic comments, include the
  newest whole turns of the loaded conversation up to 50,000 tokens, estimated
  as characters / 4: the same rule the Gateway applies when it replays a
  session (previously the newest 24,000 characters). Messages are never shortened and there is no
  message-count limit; a newest turn larger than the window is included whole.
  When older messages are left out, the snapshot starts with a note that counts
  them, and the drawer shows the same count beside your question.
- Terminal: automatic comments are shown whole (previously shortened at 800 characters).
- Terminal: the companion looks at you with its eyes only; designs without eyes no longer lean toward the
  pointer (AbstractAvatar 0.1.1).

### Fixed

- **Terminal: automation runs no longer appear as conversations.** The `/sessions` board, `--resume` and
  the `Archived · N` rows now ask the gateway for conversations only (`session_kind=chat,discussion`, the
  runtime's attribution tag, the same filter the Assistant sends); an automation's runs stay under
  `/automations`.

## [terminal 0.13.1] - 2026-11-02

### Fixed

- Terminal: release binaries for every platform (macOS, Linux, Windows) on the GitHub release; no code change since 0.13.0.

## [web 0.14.0] - 2026-11-02

On AbstractUIC 0.9.0 (`@abstractframework/ui-kit` ^0.9.12, `@abstractframework/panel-chat` ^0.7.0, `@abstractframework/app-server` ^0.1.13).
Needs AbstractGateway 0.19.0: unread markers read the gateway's shared read receipts (`/api/gateway/me/session-reads`), and
the Avatar view's public updates come from the 0.19.0 runtime stack. With an older gateway the sidebar reports that
shared read state is unavailable.

### Added

- **Avatar conversation view.** Choose **Avatar** in the conversation header for a second view over the same work: the
  avatar shows activity, short subtitles carry the assistant's public updates (discoveries, choices, questions), and
  **Conversation history** opens the full public exchanges and the final answer. **Reply to this** pins one update as
  context for a correction; permission requests explain the action, its destinations and the assistant's stated reason,
  with Deny / Allow once and **Review details** for the technical view. **Conversation cues** turn visual and audio
  alerts on or off for questions, permission requests and completion (audio off by default). Switching views keeps the
  draft and attachments. Public updates need a run started in Avatar mode on a gateway that serves the public
  conversation protocol; see [docs/web.md](docs/web.md).

### Changed

- The chat composer is the shared rounded multiline composer in both Conversation and Avatar
  modes (AbstractUIC panel-chat 0.7.0): Attach, voice tools, Stop and the circular Send sit in
  one box; Enter sends, Shift+Enter adds a line. The Docs assistant drawer is the shared
  AbstractUIC component (vendored like the conversation), so its composer and footer match every app.
- **Settings are compact**: Model, one Agent panel (workflow, tools and skills, with folded tool categories and
  Off / Ask / Auto per category and per tool) and a quieter Workspace panel; short labels carry their help in
  tooltips. The Voice panel is simpler, and an automation's Model panel names what applies to background work.
- **The sidebar uses the shared session and automation cards**: conversations first, unread and needs-your-attention
  states on each card, automation cards in the Watch layout, and the shared automation replay panel.
- Messages show their files with the shared attachment previews; archive controls are compact; the account menu is
  the kit's single account widget.
- An automation is paused and resumed from its header; the sidebar cards no longer carry the switch.
- The account time zone is no longer edited in Code's settings. The schedule line still names it; change it in the
  gateway console's Accounts → Preferences.
- On phones (under 480 px) the header shows only the button that switches to the other view (Conversation or Avatar),
  so Docs, Theme, About and the account menu stay on screen.

### Fixed

- Opening a conversation clears its existing unread history even when the latest answer was already read and older
  turns load later. Read markers use durable gateway receipts shared across clients; opening a historical turn keeps
  the outcomes you have not seen yet.
- Sidebar cards have more space and attachment previews fit their media.
- **The automation header names its folder in words** (ADR 0043): "Workspace · This automation's folder" instead of the
  folder's generated id, and a conversation's folder reads "This conversation's folder". The path is only in the copy
  action; a folder you chose keeps its own name. The sidebar's Workspace row follows the same rule.
- **Read aloud no longer speaks a session's existing messages when it is opened, reloaded or switched to.** A reply is
  spoken by itself only when its run was seen in progress in the open conversation.

## [terminal 0.13.0] - 2026-11-02

Needs AbstractTUI 0.7.1 with its `avatar` feature (AbstractAvatar 0.1.0). The full list is in
[tui/CHANGELOG.md](tui/CHANGELOG.md#0130---2026-11-02).

### Added

- Terminal: an optional session **companion** (six shared avatar designs from AbstractAvatar) floats beneath the header
  controls without narrowing the transcript; it shows listening, waiting, working and error poses, offers bounded
  change-driven comments and a side conversation, and has its own speech preferences. Placement (top right / bottom
  right) and the design are saved; Appearance previews the phases live.
- Terminal: select assistant prose, table cells or code and stage **Explain**, **Use as context** or **Change** in the
  draft; nothing is sent automatically.
- Terminal: **Docs** in the header asks the gateway's documentation workflow in a separate conversation; Docs, Theme,
  About and the account menu (connection status, copy user id, disconnect) sit at the header's right end, and Tools,
  Skills and MCP are grouped under one Tools menu.

### Changed

- Terminal: the Tools dialog folds its categories and shows Off / Ask / Auto per tool and per category; the Skills
  picker is larger, scrolls with the mouse and gives descriptions a readable pane. Voice settings can hold held-Space
  messages for review before sending.
- Terminal: speech stops at session boundaries, and a new submission interrupts the previous narration; the playback
  control sits beside the speaking meter.
- Terminal: `/sessions` loads without ledger metrics, so its rows show date and turns but no longer a tool count.

### Fixed

- Terminal avatar overlays preserve transcript text outside the procedural shape. Reconnect completion handling drains
  final ledger records and reconciles canonical output, so a completed answer is not left hidden inside a reasoning
  cycle.

## [web 0.13.3] - 2026-10-28

On AbstractUIC 0.8.4 (`@abstractframework/ui-kit` ^0.9.5, `@abstractframework/panel-chat` ^0.6.4, `@abstractframework/app-server` ^0.1.13).

### Fixed

- From the kit, in the conversation (`WorkflowChat`) and an automation's discussion (`automations_view.tsx`): a message's stamp carries the date when it is not from today ("Yesterday · 10:52 PM", "Oct 21 · 10:52 PM"; the full date on hover), the speaker stays on every assistant message while the voice is available (disabled with its reason while a reply is still being written), and the "files changed" chip opens the same structured detail as the tokens, tools and time chips (AbstractUIC backlog 0064, the message footer spec).

## [web 0.13.2] - 2026-10-28

On AbstractUIC 0.8.3 (`@abstractframework/ui-kit` ^0.9.5, `@abstractframework/panel-chat` ^0.6.3, `@abstractframework/app-server` ^0.1.13).

### Fixed

- Voice → Engines names the voice you chose instead of its id: a cloned voice read "qwen3-tts · Qwen/Qwen3-TTS-12Hz-1.7B-Base · 250b665e…", it now reads "… · Sisko" (ui-kit 0.9.5 reads the name from the voice catalog; AbstractFramework ADR 0043); a voice the gateway no longer lists reads "a saved voice" there and "Saved voice (not listed)" in the voice picker.
- From the kit: a reply's speaker and copy buttons are the kit's always-visible toolbar (this app's local CSS override is removed); the speaker shows a spinner only while the first audio is generated, then Pause, and Play when paused; the speech model list shows each model once; under a cloned voice, a line names the model it is always spoken with.

## [web 0.13.1] - 2026-10-28

On AbstractUIC 0.8.2 (`@abstractframework/ui-kit` ^0.9.4, `@abstractframework/panel-chat` ^0.6.2, `@abstractframework/app-server` ^0.1.13).

### Fixed

- A conversation reopened in the browser shows every turn again (web 0.13.0 showed only the last one): panel-chat 0.6.2 reads the earlier turns' views (AbstractUIC backlog 0058).
- Choosing a voice in the Voice panel plays it (when the gateway speaks): the panel hands the kit a `previewVoice` that synthesizes on the session's media run, so trying voices adds nothing to the conversation (`POST runs/{run}/voice/tts` with a 25 s limit, then the audio artifact), through the app's proxy.
- From the kit: the voice picker lists each Qwen3-TTS voice once; "Create a voice" and "Manage voices" are styled; the tool approval card makes "Allow once" its primary and keeps one visible scope line (the full sentences behind "What the broader choices allow"); a gateway that does not answer reads "Gateway … did not answer" instead of "Session rejected"; one duration format in the chat, and a tool time that includes an approval wait says so; tool-row badges and the model picker's "Custom" are no longer cut.

## [web 0.13.0] - 2026-10-28

The chat and the Activity panel render from AbstractGateway's replay view (`GET runs/{id}/view` and its stream, gateway 0.17.0) through `@abstractframework/panel-chat` ^0.6.0 (AbstractUIC 0.8.0): one reconstruction of the run, the runtime's, instead of this browser's fold of the ledger (framework backlog 0993, AbstractRuntime 0854). On an older gateway the app keeps its ledger fold, unchanged.

### Changed

- The workflow transport offers the replay view (`replayView`, over the app's authenticated proxy). Opening a conversation reads the view and follows its stream; it no longer reads the history bundle or ledger pages, or polls the run every 2 s. Measured on a 2,997-record run: 3 requests and 1.2 MB instead of 509 requests and 5.6 MB.
- Activity reads the view's activities (`activity_rows_from_view`): one row per node execution as the runtime folded it (waits closed, tool calls matched, approvals answered by any client), plus "run finished" / "subflow finished" for each completed run; questions, messages and event waits show the view's own text. Checked row by row against the ledger rows on all 15 AbstractRuntime conformance cases; the differences that remain are listed with their reason in `web/src/lib/activity_rows_parity_expected.ts` (what the view does not carry: a finished timer's deadline and resume node, a child run's output, a step's raw payload; what it fixes: a delegation left "waiting" after a cancel, an unresolved `$slim`, an Agent's structured-output call shown as its own step). The status bar's model phase comes from the view's progress. The ledger rows remain for a gateway without the view.

### Known

- Whether the gateway serves the view is asked once per page load (the transport keeps the answer): after a gateway upgrade to 0.17.0, reload the page to switch to the view.

## [terminal 0.12.0] - 2026-10-28

Needs AbstractTUI 0.7.0.

### Changed

- Terminal: the header's workflow name, provider/model and gateway (with its connection light) are clickable — they open the workflow picker, the model picker and the `/status` connection modal. The status bar's middle shows the workspace path (opens the conversation's authorised workspaces) and the session id (opens the Sessions modal); its right end is the theme selector (opens the theme dropdown). `Tab` to the header or the status bar, `←`/`→` between its widgets, `Enter` or `Space` opens.
- Terminal: the folder moved from the header to the status bar's middle, beside the session id. The session id, the theme, the attention chip and the workspace path stay longest; the instruments give way first, each whole or not at all.

### Removed

- Terminal: the mouse wheel over the closed theme name no longer steps to the next theme (open the dropdown, or `Ctrl+T`).

## [web 0.12.0] - 2026-10-28

The web app is now composed from the AbstractFramework UI kit: `@abstractframework/ui-kit` ^0.9.2 and `@abstractframework/panel-chat` ^0.5.0 (AbstractUIC 0.7.0). The chat tool policy, the voice library and the live attention badge need AbstractGateway 0.16.0 (and `/api/gateway/me/events`); on an older gateway each says what it does instead.

### Added

- Settings → Voice → **Create a voice**: design a voice from a description or clone one from a recording, through the gateway's voice library (`POST voice/design`, `POST voice/clones`); a refusal (shared store, engine missing) shows the gateway's own sentence.
- **Allow for this chat** and **Allow all <toolset> tools for this chat** on a tool approval store the grant on the gateway for this conversation (the session tool policy, `capabilities.session_tool_policy`): later calls of every run of the chat run without a gate, from every client. On a gateway without it the button reads **Allow for this run** (this browser only), and a failed capability read says why.

### Changed

- Tools: each tool is **Off**, **Ask** or **Auto** (the kit's `ToolModeEditor`). Auto tools are sent in `_runtime.tool_policy.auto_approve_tools`, so the gateway runs them with no client open and no approval gate; Ask tools in `require_approval_tools`; Off tools outside `allowed_tools`. With no choice nothing is sent and the gateway's grant applies — the app no longer sends every enabled tool as `require_approval_tools`. **Behaviour change:** the former **Permissions** setting (default / read / write / all) and the per-tool picker are migrated once into these choices, and the Tools panel says so until dismissed. **Allow all enabled tools** on an approval sets the enabled tools to Auto in this browser.
- The model picker (provider, model, reasoning, MTP depth) is the kit's `ProviderModelPicker`, in the Model panel and in workflow inputs.
- Voice uses the kit: the microphone is `AfVoiceMicButton` (**Hold to talk** / **Tap to talk**, "Recording — release to send", the live level), voice defaults and preferences come from `useVoiceDefaults` / `useVoicePreferences` (shared across tabs).
- The app shell uses the kit's top-bar actions (identity menu, About, Appearance) and drawer system (the right rail's panels, and the Docs assistant as a drawer panel).
- The composer's attachments, steer / queue and the transcript export (the conversation toolbar) are the kit's; the Files panel's **Export conversation** button is gone.
- The Automations header badge follows your event stream (approvals and
  questions waiting for you + automation results not seen; live tail while the
  tab is visible, one catch-up a minute when hidden), and the automation list
  is re-read after automation events instead of every 30 seconds; a gateway
  without the stream keeps the list's sum and the 30 s poll.

### Removed

- App code the kit now provides (net about 1,700 lines) (tool picker, multi-select, attachment uploads, composer attachments, about rows, tool permissions, dead runtime helpers) and their CSS.

## [terminal 0.11.0] - 2026-10-28

The live attention chip needs AbstractGateway with your event stream (`/api/gateway/me/events`); on an older gateway it keeps the automation list's count and its poll.

### Changed

- Terminal: the header's top right shows the gateway you are connected to (cut to 28 columns), beside its connection orb, where the session id was. The session id moves to the status bar's right end (tail-kept, at most 15 columns, omitted below 30 columns); the gateway is no longer repeated there. When the gateway is down, the status bar's right end gives the session id and the reason.
- Terminal: tool rows lead with what the call does: `execute_command` reads **run command**, `read_file` **read file**, `fetch_url` **fetch page**, `web_search` **search web** (and the other built-in tools likewise; any other tool's name with spaces for underscores). An open tool card keeps the raw name beside the title, `run command  (execute_command) · ok`.
- Terminal: a tool result shaped like a size report (`du`-style lines such as `114.1 GB  models`, at least two of them) gets a one-line digest above its output, `result: 3 locations · largest untracked/models (114.1 GB)`; any other output is shown as before, and the full result stays below the digest.

- Terminal: the status-line attention chip follows your event stream on the
  gateway (`/me/events` catch-up, SSE while you are at the terminal, one
  catch-up a minute otherwise): **N waiting for you** · **Automations · M new**;
  the 15 s automation-list poll is kept only for a gateway without the stream.

## [terminal 0.10.0 / web 0.11.2] - 2026-10-15

Requires AbstractGateway with `schedule@2`, the served schedule fields and `POST /api/gateway/automations/schedule-preview` (round 16) and `@abstractframework/ui-kit` 0.8.7 for calendar schedules; the automations list and an automation's screen also read an older gateway (see Fixed).

### Added

- tui: the transcript reads as turns — your message as a tinted card, each reasoning cycle a collapsible panel folded to one row (its first words, tool calls counted by status, `∴ N words`, duration, tokens; a click opens it), JSON tool output laid out; **hold Space to talk** (on by default; `/voice space off`): hold, speak, release to send; the theme dropdown in the status bar; `Ctrl+P` pauses and resumes a spoken reply, `▶` / `‖` on each message reads that one, Read aloud narrates each cycle as it lands; speaking and dictation from the first message of a session (the session's media run); the folder line — see [tui/CHANGELOG.md](tui/CHANGELOG.md).
- Web and tui: an automation whose last **Email result** failed says so on its card and in its header — the gateway's `last_notification.text` verbatim ("Email result failed — <sentence>") and how long ago, in the kit's error pill on the web, as a third card line and a header line in the terminal. Nothing shows for a sent, queued or absent notice, so the line goes away once a later send succeeds. Needs AbstractGateway with `last_notification` on automation summaries (round 16); an older gateway shows nothing.
- Web: calendar schedules. The schedule dialog's **When** offers **Repeat** (fixed UTC interval, as before), **Daily**, **Weekly** (day chips that show their state), **Monthly** (day 1–31 or the last day) at a time of day, and **Once at**; every schedule is written as `schedule@2`. For every schedule (Repeat with its bounds too) the line under **When** is the gateway's own sentence; for Daily, Weekly, Monthly and Once the time zone reads "in Europe/Paris (your account's time zone)" with **Change in preferences** (opens Settings → Workflow). An automation's Workflow settings edit its calendar rule, keeping its time zone and limits.
- Web: Settings → Workflow → **Time zone**, your account's time zone kept by the gateway (`PUT /api/gateway/accounts/me/preferences` `{time_zone}`): the kit picker over the gateway's IANA list, **Gateway default (<zone>)** first, one PUT at once ("Saved." / "Not saved." + the gateway's sentence).
- tui: the same calendar schedules in `/schedule` and in an automation's Edit panel — see [tui/CHANGELOG.md](tui/CHANGELOG.md).
- tui: the status line shows **Automations · N waiting** while an automation waits for you — N is the Code web's Automations header badge (`attention.pending_waits + attention.unseen_count` summed over `GET /api/gateway/automations`). `Enter` on an empty prompt, or a click on it, opens the automation that waits (a pending approval or question first, else unseen results). It is read at start and when the gateway comes back, then every 15 s only while something waits or an active automation asks before each tool call; otherwise nothing polls.
- tui: Workflow → **Default for new conversations**, your account's default workflow kept by the gateway (`GET`/`PUT /api/gateway/accounts/me/preferences`), the same row as the web: **Gateway default (name)** first, verbatim from the gateway, then the workflows you may run; one PUT per change ("Saved." / "Not saved." + the gateway's sentence; the previous choice stays shown on a refusal). A fresh conversation, `/new` and `abstractcode exec` without `--workflow` start on it; `/workflow` then changes only this conversation. The workflow this computer remembered is uploaded once when the account has none, then removed here. With a gateway older than 0.13.1 the panel says so and `/workflow` keeps saving the choice on this computer, as before.
- tui: `/sessions` **Search conversations** — `/` then typing filters the cards on the title and the id, like the web; `Esc` clears the search before closing.
- tui: `Ctrl+P` in an automation (`/automations <id>`) reads the selected run's reply aloud through the automation's run, like the web; again = stop.
- tui: `/schedule` is the Code web's dialog in seven steps with its words — **What** (a workflow picker on `GET /bundles?executable_for=abstractcode.agent.v1`, **Gateway default** first, and the task), **When** (Repeat, Daily, Weekly, Monthly, Once at… — each worded by the gateway — or **When an email arrives** with the kit's filters, check interval and batch size), **Context** (+ **Max growing context (tokens)**), **Tools** (the `/tools` rows, starting from the conversation's tools), **Workspaces**, **Mailbox** (**Email result**, **Recipients**) and **Title and limits**. The email choices are offered only when `GET /api/gateway/me/email` says the mailbox is usable ("Connect a mailbox first — open My email" otherwise).
- tui: an automation's **Edit** (Workflow panel) changes **Stop after this many runs** / **Stop at (UTC)**, an email automation's check interval, **Email result** and its **Recipients** — one revision each.

### Changed

- tui: sessions come from the gateway only (`/sessions`, `--resume`; no local recent list or saved last session), the queue lives in memory for the app's lifetime (kept across session switches, printed at quit) and `/goal` belongs to the session on the gateway (`session_queues` / `session_goals` / `recent_sessions` leave `prefs.json`); a saved voice device that is missing or will not open is replaced by the system default — see [tui/CHANGELOG.md](tui/CHANGELOG.md).
- Web: the microphone is **press to talk**, like Space in the terminal client: hold it while you speak and release to send what you said (after anything already typed); a quick tap records nothing and says to hold. Dictation now works from the first message of a new conversation (it transcribes on the session's media run, as the terminal client and Observer do).
- Web: dependencies after `npm audit` — DOMPurify 3.4.17 (bundled into the app; GHSA-p98j-92pf-mc4p, GHSA-6688-9rhm-gjv2), source-map-js 1.2.2 (build tooling; GHSA-68fv-2mgg-jv7q) and the test runner vitest 5.0.4 (tinypool GHSA-5gmw-xhrv-c9v3 / GHSA-85c8-ppgw-ccpr, @vitest/mocker GHSA-82fw-gwwq-j7x9); `npm audit` reports no vulnerability.
- tui: **behaviour change** — `/automation` now creates an automation; it used to open the list, which is `/automations` (or `/autos`); `/schedule` is kept as an alias for this release.
- tui: an automation's **Edit** panel offers only its definition's sections (**Sections (1–5)**: Task and schedule, Model and limits, Workspaces, Tools, Skills — named, highlighted, clickable), scrolls with the keys and the wheel so Mailbox and Title and limits are always reachable, and changes **Max growing context (tokens)** (one revision); `o` **Open as chat** (or `Enter` on a run) reads an automation's runs as a read-only conversation in the transcript view. `Esc` in an automation's Edit goes back to the automation (it used to close everything).
- tui: `/automation [task]` opens **New automation** (`/schedule`, its old name, stays a silent alias for this release; `/automation` no longer opens the list — `/automations` does). Its **Task** is a multiline editor (the composer's widget: `Enter`/`Ctrl+J` newline, a visible **Continue** button); its **Tools** step starts with every tool deselected and **Use workflow default tools** off, with **Select all** / **Unselect all**, a state box per toolset (`[x]` all · `[ ]` none · `[~]` some) that toggles its tools, wheel and page-key scrolling, click-to-toggle, and the focus staying on the line you toggle. The web dialog's Tools section is unchanged (it starts from the conversation's tools) — see [tui/CHANGELOG.md](tui/CHANGELOG.md).
- Web: automation rows, the header and Run now's hint show the gateway's served next run (`next_run_local`, cut to "2026-10-09 07:30 Europe/Paris", plus the relative time to `next_run_at`) and every schedule's `schedule_rule_text` (cards read "Every 30 minutes (UTC) · last 3 h ago"); the app no longer reads `next_fire_at` or computes a next run.
- tui: an automation created in the terminal carries the workflow's real inputs, built like the web's: the workflow's input schema defaults, then the conversation's provider/model, reasoning, stream setting, iteration and token limits, tools and skills (never its workspace or approval policy), checked against the schema before the POST (the check's sentence otherwise). Before, only the task was sent.

### Fixed

- tui: the answer is no longer shown twice when the model answered without a tool call (the last cycle's words were shown as a folded cycle row and again as the answer).
- Web: pressing the greyed-out microphone of a conversation without a run reported "Voice recording is not supported in this browser". Browsers deliver pointer presses to disabled buttons, so the press itself now checks; with dictation available before the first run the button is no longer off there.
- tui + web: the automations list works again with a gateway that does not serve the round-16 schedule fields (AbstractGateway 0.13.x serves only `next_fire_at`): the terminal said "The automations could not be read: automation summary: `time_zone` is missing or not a string" and showed no automation. `next_run_at`, `next_run_local`, `time_zone`, `schedule_text` and `schedule_rule_text` are optional on read — a missing or non-text one never fails the list: the schedule reads "—" and the next run is the gateway's `next_fire_at`, shown in UTC (e.g. "2026-10-10 19:53 UTC"). A served value is always shown as served.
- tui: **New automation** works end to end on the released AbstractGateway 0.13.1 again (it showed "The gateway rejected the request as malformed. Method Not Allowed" twice and refused **Continue**): the round-16 schedule API is probed once per session; without it the When line reads "Not available on this gateway (needs AbstractGateway 0.14).", Daily/Weekly/Monthly are marked `needs 0.14` and refused with that sentence, Repeat and Once at… are created as `schedule@1`, and Continue always works — see [tui/CHANGELOG.md](tui/CHANGELOG.md).
- tui: `Esc` in a **New automation** step goes back to the previous step with its values kept (it closed the whole dialog); on the first step it closes, asking "Discard this new automation?" first when something was entered.
- tui: the empty chat's logo is no longer drawn while any overlay (modal, rail, dialog, `/stance`) is open — it showed around and through the Automations overlay.
- tui: automation actions (`space` Active, `g` Run now, `x` Stop, `a` Archive, `u` Unarchive) and revision saves show a pending state on their row (`[…] Active` · "Pausing…", `…` · "Saving…") until the gateway's state shows the change, then the result; input for them is ignored meanwhile.

## [terminal 0.9.1 / web 0.11.1] - 2026-10-08

### Added

- Web: Workflow → **Default for new conversations**, your account's default workflow kept by the gateway (AbstractGateway 0.13.1+, `GET`/`PUT /api/gateway/accounts/me/preferences`), shared with the Assistant, the console's Accounts → Preferences and every browser. **Gateway default (name)** first, verbatim from the gateway, then the workflows you may run; a change is one PUT at once ("Saved." / "Not saved." + the gateway's sentence); a choice that no longer runs shows the gateway's reason. The conversation picker now changes only this conversation. A workflow this browser remembered is uploaded once when the account has none, then removed from this browser's preferences. With a gateway older than 0.13.1 the row is hidden and the picker's choice stays in this browser, as before.
- tui: **Workspaces** — `/workspace` shows this conversation's workspaces with the kit chooser's words (Gateway line, **Use my default**, posture, Read-only / Read & write / Refused per workspace, **Add a workspace path**, the effective line, **My default workspaces**); each change is one `PUT /api/gateway/sessions/{id}/workspaces` (or `/workspace/policy/me`), a refusal reads "<the gateway's sentence> Not saved.".
- tui: `/schedule` has visible **Workspaces** (stored as `input_data.workspace`) and **Title and limits** steps; an automation's Workspace panel uses the same chooser (one revision per change).
- tui: the command sandbox — tool cards show the gateway's state (**Sandboxed to this run's workspaces**), and each command in the transcript, `/details` and Activity shows `Sandbox: <kind> · N workspaces enforced` / `Sandbox: none — refused` from the ledger.

### Changed

- Web: CI: `npm run check:lock` (also a CI step, before `npm ci`) fails when `package-lock.json` lags `package.json` or resolves an `@abstractframework/*` dependency below its floor, in another major.minor or from a local tarball; `--latest` also catches a published patch the lock has not taken. The lock now resolves `@abstractframework/app-server` 0.1.12 (floor `^0.1.12`). See [CONTRIBUTING](CONTRIBUTING.md#lockfile-check).
- tui: interactive runs no longer send `workspace_access_mode` / `workspace_allowed_paths`; the access-mode modal is replaced by the Workspace panel. Headless `exec` is unchanged.

## [terminal 0.9.0 / web 0.11.0] - 2026-10-05

Requires the AbstractGateway round-11 workspace model (`/api/gateway/sessions/{id}/workspaces`, `/api/gateway/workspace/policy/me`, `POST /api/gateway/workspace/effective/me`) and `@abstractframework/ui-kit` 0.8.3.

Requires AbstractGateway 0.13.0 or later for archiving conversations, the
**Archived · N** lists and the gateway's default voice routes. The web client
builds against `@abstractframework/ui-kit` ^0.8.0 and
`@abstractframework/panel-chat` ^0.4.0.

### Added

- web: the command sandbox (AbstractGateway round 12). **Tools**: the process-spawning tools show the gateway's state on their card (`sandboxed` / `sandbox` of `GET /api/gateway/discovery/tools`, verbatim: **Sandboxed to this run's workspaces**, or the refused / unsandboxed state), with the gateway's `command_sandbox.sentence` in the kit tooltip; no state is ever derived in the app. **Activity** (and the transcript's tool cards): each command call shows one line first in its detail — `Sandbox: macOS sandbox-exec · 4 workspaces enforced` or `Sandbox: none — refused` — and the enforced paths, from the ledger's `output.sandbox`. Needs `@abstractframework/ui-kit` 0.8.5 (tool state badge) and `@abstractframework/panel-chat` 0.4.1 (the sandbox line).
- web: the **Docs assistant** (book icon in the top bar) is the kit's shared `DocsAssistantDrawer`, the same chat as the gateway console and the other apps: your question on the right, the answer on the left with Markdown, code, JSON and links, copy, attachments, live streaming, an icon-only New conversation and close. It answers from AbstractCode's llms.txt (served by this app at `/llms.txt`, read by the gateway at `docs/corpus?app=code`) through the gateway's docs-qa workflow, replacing the basic-agent run over bundled guide pages.
- web: **Archive** a conversation from its card's **⋯** or from the **⋯** next to its title in the header, with an inline confirmation ("Archive this conversation? It stays searchable and auditable; it just leaves this list."). It calls `POST /api/gateway/sessions/{id}/archive` (nothing is deleted); the conversation moves under **Archived · N** with **Unarchive**, and archiving the open conversation opens the next one.
- web: a quiet **Archived · N** line at the end of each sidebar list (automations and conversations) shows the archived items inline, each with **Unarchive**; N is the gateway's count (`archived_automations`, `archived_sessions`), the line is absent at 0 and its open state is remembered.
- web: the right panel is a vertical rail at the right edge with **Activity**, **Files**, **Model**, **Workflow**, **Workspace**, **Tools**, **Skills** and **Voice**; a click opens the panel beside the rail (docked and resizable from 1024 px, the width remembered; floating below), the open icon folds it back.
- web: the settings panels follow the selection. A conversation shows its run settings; an automation shows its definition in the same panels, and each change is saved through the gateway as a new revision (`PATCH /automations/{id}` with `expected_revision`), the revision shown on every panel. Everything reads **Gateway default** until overridden. The automation header's **Edit** opens its **Workflow** panel.
- web: **Voice** panel — Engines ("Gateway default · supertonic / supertonic-3", read from `GET /api/gateway/voice/defaults`, with **Change**), output device with **Test**, reply volume, microphone with a live level meter and **Test** (3 s recorded and played back), spoken language, input level, **Read aloud** and voice latency.
- web: the automation page has its own header: title, **Active** switch, timing line, **waiting for you** badge, the workspace as a short name with Open folder / Copy path icons, and **Run now**, **Stop**, **Edit**, **Archive** (inline confirmation).
- tui: **settings panels** — `/settings [panel]` opens Activity, Files, Model, Workflow, Workspace, Tools, Skills and Voice, bound to the conversation or to an automation's definition (each change saved as a new revision, "Revision N"); `/activity` groups the work per model step (per run for an automation).
- tui: **Archive** a conversation from the `/sessions` board or with `/archive` (inline confirmation, `POST /sessions/{id}/archive`); **Archived · N** with **Unarchive** for conversations and automations.
- tui: **voice** — `Ctrl+P` / `/speak` reads the latest reply aloud through the gateway's streaming voice route, sentence by sentence (`Esc` stops); `Ctrl+R` / `/dictate` dictates into the composer with the gateway's default speech-to-text route; **Read aloud** speaks each new reply; `/voice` shows the gateway's default routes, output and input devices with Tests and a level meter, volume, language and latency. Audio plays and records on this computer through AbstractVoice (`--voice-python <PATH>`); see `tui/docs/api.md`.

### Changed

- Automation settings: the gateway's `workspace: {"configured": false}` (an automation that follows your default workspaces at each run) shows as **Use my default** in the Workspace panel; before, it was read as a stored choice.
- **New automation**: the kit dialog (ui-kit 0.8.5) has a visible **Workspaces** section after Tools. It holds the run-level chooser, and its value is stored in the definition as `target.input_data.workspace` (absent = **Use my default**). The dialog has no **Advanced** disclosure: **Title and limits** is a visible section. The automation header shows **Workspaces: <summary>** (the gateway's dry-run summary) and a **Change workspaces** icon that opens the rail's Workspace panel on that automation.
- Fixed: on an automation, choosing **Use my default** in the Workspace panel left the list the gateway had derived from the old choice in the definition. That list narrowed the account default, and the gateway refused the revision. The list now goes with the payload; a list stored without a payload (round 9) stays.
- web: the **Workspace** panel shows THIS conversation's workspaces (the kit `WorkspaceChooser`, session level, the same words as the gateway console, Flow, Observer and the AbstractAssistant): "Gateway: <the admin's eligible workspaces>" on top, **Use my default**, the posture ("Deny everything, allow listed workspaces" / "Allow everything, refuse listed workspaces"), each workspace with Read-only / Read & write / Refused (a mode above the gateway's cap disabled with its tooltip), **Add a workspace path**, and the effective line verbatim. Each change is one `PUT /api/gateway/sessions/{id}/workspaces`: the gateway stores the choice on the session, so every app opening the conversation sees it; **Use my default** sends `{configured: false}`. A refusal shows the gateway's sentence with "Not saved.". **Current workspace session-…** (the private workspace) stays on top.
- web: **My default workspaces** (under the panel) opens your account's default (`PUT /api/gateway/workspace/policy/me`), what every conversation starts from; **Follow the gateway policy** returns to the gateway's.
- web: an automation's **Workspace** panel stores its workspaces in its definition as `input_data.workspace` (`{posture, default_mode, folders}`, a new revision; replaces a stored `workspace_allowed_paths` list when you change it); what they mean is the gateway's dry run (`POST /api/gateway/workspace/effective/me`). **Use my default** removes it.
- web: a gateway refusal answered as `{"detail": {"reason", "message", "path"}}` is shown as its `message` sentence, not as JSON.
- web: the admin-only Files source is called **Gateway files (admin)** (there is no shared workspace any more).
- web: the sidebar's Automations and Conversations sections are two stacking full-width drawers. Both headers stay visible; with Automations open the Conversations header sits mid-height, and each list scrolls inside its own drawer. Fold state is remembered.
- web: conversation cards read the title, then `Oct 2 · 2 turns · 7 tools` (the tool figure only when above zero; the gateway's per-turn total from `GET /runs?include_metrics=true`).
- web: automation cards show the name on its own line, **waiting for you** while an approval is pending, then two quiet lines: `↻ every 24 h · last 3 h ago` and `next in 20 h` with the **Active** switch right-aligned.
- web: **Activity** shows model steps, tool calls and approvals in foldable groups, one per iteration (one per run for an automation), the newest open. A finished timer wait no longer reads "Waiting for you"; a group says "Waiting for you" only when a question or an approval waits on you.
- web: **Files** rows show name, size, generated date and a download icon; a click previews the file in the shared viewer (Markdown, code and JSON, images, PDF, audio in the shared waveform player, text). The workspace path shows once, as a short name with Open folder / Copy path icons.
- web: composer dictation starts on a tap and stops on the next tap (or records while held), uses the microphone chosen in **Voice**, shows "Recording… 3 s" then "Transcribing… 12 s · faster-whisper / large-v3", and explains in a sentence when nothing was heard, the recording was too short or transcription failed (also after 180 s without an answer).
- web: **About** is the shared AbstractFramework About: app name and version, AbstractFramework and AbstractGateway versions (from `GET /api/gateway/about`), links and the licence line.
- web: workspace access modes read in plain words ("This workspace only", "Workspace and allowed paths"); a generated output without a filename reads as its type ("PNG image").
- web: requires `@abstractframework/ui-kit` ^0.8.0 and `@abstractframework/panel-chat` ^0.3.1.
- tui: `/sessions` cards read `Oct 2 · 2 turns · 7 tools`; `/automations` cards read `↻ every 24 h · last 3 h ago` / `next in 20 h` with the **Active** switch, and offer Run now / Stop / Edit / Archive (inline confirmation) like the web client.
- tui: `tui/assets/automation_controls.json` matches the kit's (Unarchive label and hint, result-email wording).

### Removed

- web: the access-mode select, the workspace-root field, the "additional allowed paths" text area and the client-scope notice (the gateway no longer has access modes or client scope overrides). Turns no longer send `workspace_access_mode` or `workspace_allowed_paths`; saving an automation's settings removes a stored `workspace_access_mode`.
- web: the unmounted legacy UI (`src/ui/app.tsx`, never imported by the app) and the old access-mode / allowed-paths / ignored-paths scope fields in `lib/storage.ts`, `lib/gateway_client.ts` and the workflow-input builder.
- web: the horizontal **Workspace & settings** drawer (replaced by the rail), the sidebar's **Show archived** switch (replaced by **Archived · N**), and the header's gear button (the rail icons open the panels).
- web: the composer's speaker button; each reply keeps its own speaker, and **Stop spoken reply** stays while a reply plays.

### Fixed

- web: the Voice panel named the engines "Gateway default · openai" whatever the gateway routed to; it shows the gateway's actual default routes.

## [web 0.10.3] - 2026-10-03

- Conversations and automation answers share narration controls, with an animated loading spinner, incremental audio playback and immediate cancellation. Automation answers use the central panel width.

- User and automation-trigger cards use 75% of the available width, align to the right, and keep normal left-aligned text.

- Web navigation uses one **Workspace & settings** drawer with six shared tabs: Activity, Files, Model & behavior, Tools & skills, Workspace, and Voice. The standard upper-right appearance, About and connection controls remain available, alongside a docs-grounded Code assistant. Workflow inputs, generated outputs, voice controls remain available within those categories. The drawer supports desktop, tablet and phone layouts, touch controls, independent content scrolling and keyboard navigation.

- Automation creation and editing include a workflow picker. The scheduling form uses a compact responsive layout with visible email-recipient controls and persistent action buttons. Automation views identify their own workflow and hide conversation-only controls.

- Automation creation and editing include the shared searchable tool dropdown, with explicit empty selections and workflow defaults. Sidebar refreshes preserve rows and show loading text only before the initial load.

- Browser automation creation preserves the selected model, tool selection and workflow settings. Automation workspaces and approval policy remain separate from the conversation.

## [web 0.10.2] - 2026-10-02

- Configure the growing-context token budget at automation creation and editing (default 50,000); the field is shown only for Growing context.
- Email result delivers every completed result to the selected Recipients without changing email-tool permissions.
- Conversations and automations show accurate loading messages with spinners.

## [web 0.10.1] - 2026-10-02

### Changed

- **Web sidebar: New conversation is a "+" in the Conversations header.** The large "+ New conversation" button
  at the top of the sidebar is removed; the "+" sits beside the Conversations refresh button. ⇧⌘N and the
  "Search conversations" row are unchanged; the Automations header keeps its "+" and refresh.
- **Web run header: no duplicated text.** The "AGENT · running <workflow> (gateway default)" text beside the
  workflow picker is removed (the picker already names the workflow); a workflow that could not be resolved is
  still reported there. The "Gateway default ⌄" model control is now a settings (gear) icon that opens the same
  Run settings; its tooltip names the model.

### Fixed

- **Web: live model progress is shown at phone width.** The run strip's "Prefill · 2,560 / 17,110 tokens (15%)"
  / "Generating · 46 tokens · 38 tok/s" line was hidden on narrow screens with the rest of the strip's detail; a
  live model phase now stays visible there (the static detail is still hidden). Desktop behaviour is unchanged:
  the phase line comes from the gateway's `abstract.progress` records, including those of a subflow's run.
- **Web Activity panel: a subflow finishing no longer reads as the run finishing.** The terminal row of a child
  run is titled "subflow finished"; "run finished" is kept for the conversation's own run.
- Test: the run strip and the Activity llm row are rendered through the real session controller from a fake
  child-run ledger stream (prefill tokens done / total with %, decode tokens and tok/s), red when the phase line
  is removed.

## [web 0.10.0] - 2026-10-01

### Changed

- **Release:** a `web-v*` tag now also gets a GitHub release page carrying its CHANGELOG section
  (job `github-release-web`), like the terminal client's tag and the framework's other packages.
  The page for `web-v0.9.0` was created by hand.
- **Web sidebar: Automations and Conversations headers are panel headers, and no list is cut off.** Each header is
  a full-width 44 px row with the same background as the "New conversation" button: the arrow and the name on
  the left, the section's buttons (+ for automations, refresh) on the right. Click, Enter or Space folds the
  section; the choice is still remembered in this browser. The items sit below on the plain sidebar background.
  Both sections now grow to their full length and the sidebar scrolls them as one list (docked, overlay and phone
  drawer), with the Workspace and Settings rows kept at the bottom; in 0.9.0 the automations list was capped
  and its fourth row was hidden under the Conversations header.
- **Web: the toolbar's workflow picker lists only what this app can run for you.** "Show all workflows" is
  removed. The picker is the kit's `WorkflowPicker` (ui-kit, unreleased): "Gateway default", then **Shared**
  (workflows your admin made available) and **Mine** (your own), each with its version in small text. The list
  is the gateway's answer to `GET /api/gateway/bundles?executable_for=abstractcode.agent.v1`; a gateway that does
  not filter per app is reported next to the picker. An old saved "show all" preference is ignored.

### Fixed

- **Web: a new conversation never carries another conversation's attachments.** Opening a
  conversation restored its last run's workflow fields into the form — including the agent's
  `context`, which held that turn's attachments and media — and the form kept them when
  "New conversation" started a fresh session, so the first turn of the new conversation sent the
  old screenshot along with its question and the model answered about it (2026-10-01). Now a
  conversation switch resets the form to the workflow's defaults, a run's `context`,
  `messages`, `attachments` and `media` are never restored into the form, and a turn's run input
  carries exactly the attachments added to that turn (`restoreWorkflowFields`, `buildWorkflowInput`;
  tests red on removal).

## [terminal 0.8.0 / web 0.9.0] - 2026-10-01

### Changed
- **Web: requires `@abstractframework/ui-kit` 0.4.0.** The switches, the http fallbacks and the phone layout build on
  the kit's `AfSwitch`, `randomId()` and `insecureContextReason()`.
- **Terminal: on/off rows use one marker.** `/tools` and `/skills` show `[x] name` in the accent colour and bold
  when on, `[ ] name` in plain text when off, and `[-] name — reason` dimmed when the row cannot change (a tool
  disabled on this gateway, a skill the gateway blocks). Space switches the selected row; the key hints say
  "space switch". The workspace access mode, a choice of one, shows `(•)` / `( )`.
- **Terminal: automations have an "Active" switch instead of pause/resume.** In `/automations` each row starts
  with its Active marker, and one automation shows `[x] Active — runs on its schedule` or
  `[ ] Active — paused: scheduled runs are skipped (Run now still works)`. Space switches it (`p` still works);
  the switch sends `automation.pause` or `automation.resume`. When it cannot change it says why: legacy
  schedule, archived, ended, a command in flight, or the change not permitted. The confirmation describes the new
  state: "Active is off: scheduled runs are skipped." / "Active is on: it runs on its schedule."
- **TUI assets:** `tui/assets/automation_controls.json` is again byte-identical to the kit's (ui-kit 0.4.0: the
  `active` label and hint, and "Connect a mailbox first — open My email").
- **Web sidebar: the Workspace row, the two lists as panels, 25 conversations per page.**
  - The Workspace row at the bottom of the sidebar keeps the folder name on one line, shortened with "…", and
    never runs under the arrow; the full path shows on hover.
  - Automations and Conversations each sit on their own panel background (light and dark), with the heading
    inside the panel; collapsing a panel and the remembered state work as before.
  - The conversation list shows 25 conversations and "Load more conversations" adds 25 (counted in
    conversations, not turns); it reloads only the list.
- **Web: phones and tablets use the whole screen.** On a phone the automation detail, the approval card, the
  workspace panel and the conversation list now reach the edges of the screen (16 px margins or less) instead of
  sitting in boxes inside boxes:
  - The automation detail is one flat page: each fact sits on one line with its label ("When  every 24 hours"),
    paths and identifiers take a full line as plain text, and the definition, each occurrence, its transcript and
    the folder are separated by thin lines rather than drawn as cards.
  - The approval card is part of the conversation (no frame around it); a long tool argument such as a file path
    wraps instead of scrolling inside its own box.
  - The workspace panel shows the conversation's folder path once, at reading size.
  - The navigation drawer takes the full width on phones and scrolls as one list (Automations, then
    Conversations), rather than one small scrolling area per list. Tablets keep the narrower drawer, also as one
    list.
  - On tablets the automation detail shows two columns only when both are at least about 360 px wide; otherwise it
    uses the phone layout.
- **Web: larger text.** On touch screens (phones and tablets) reading, helper and toolbar text is 14 px and body
  text 15 px; dates, counts and badges stay at 12 px. On desktops nothing is smaller than 12 px, and helper text
  and labels are 13 px. Your font size setting still scales everything.
- **Web: on/off settings are switches labelled by what they control.** Every setting that is either on or
  off uses the kit's switch (ui-kit 0.4.0): highlighted with a check mark and bold label when on, plain when
  off, and dimmed with the reason when it cannot change right now. It applies at once; there is nothing to
  save.
  - Toolbar: "Show all workflows" (shown as "All" on phones). While no gateway is connected or a run is in
    progress, the reason ("Connect to a gateway first." / "A run is in progress.") shows next to the switch on
    touch screens; with a mouse it is the switch's tooltip.
  - Composer queue: "Run queued turns" replaces the "Pause queue" / "Resume queue" button.
  - Automations: each automation's "Active" switch replaces the Pause / Resume buttons (on = runs on its
    schedule, off = paused). Once the automation ended, is archived or is a legacy schedule, the switch shows
    why it cannot change. The sidebar's "Show archived" filter is a switch too.
  - Run settings: each skill is a switch named after the skill. A skill the gateway blocks stays listed, with
    the gateway's reason. While Run settings are locked, the skill switches point at the panel's notice
    instead of repeating it under every row. Tools and "Email me the result" in Schedule a task follow the kit's switches.
  - One-shot actions stay buttons: pausing or resuming the running run, Conclude, Revoke, and the spoken-reply
    playback control.
- **Tests:** `src/ui/state_toggles.test.ts` runs the kit's `findVerbToggleLabels` check over every source
  file, and `src/workspace/state_switches.test.tsx` checks each switch in both states.
  `e2e/state_toggles.shots.mjs` captures the switch surfaces at desktop, tablet and phone widths, in light
  and dark, and records any label above 15 px or heavier than 600.

### Added
- **Web: folding lists in the automation detail.** "Occurrences" and the folder ("Automation folder", or "Run #N
  folder") have a header you can click or tap to fold the list away and give the rest of the detail the room.
  Both start open and your choice is remembered in this browser (`localStorage` key
  `abstractcode.automation.panels`).

### Fixed
- **Web:** the backdrop behind the workspace panel on narrow windows is no longer a second "Close workspace
  inspector" button for screen readers; the panel's own close button is the one control with that name.
- **Web: works over plain http from another machine.** Opening AbstractCode at `http://<host>:8080/apps/code/` from a
  laptop (LAN or Tailscale) stopped at "crypto.randomUUID is not a function": browsers offer that function only on
  https or localhost. Ids come from the kit's `randomId()`. Copy buttons fall back to the browser's copy command
  and say "Copied" or "Copy failed — select and copy". Over plain http the dictation button stays off and says:
  "This page is loaded over http, so voice and camera is unavailable — open it over https (for example through
  tailscale serve; the gateway console's Network page explains how) or on the gateway's own computer." On https or
  localhost in a browser without the microphone API it says "Voice and camera are not supported in this browser
  (getUserMedia unavailable)." The web
  manifest is requested with the app's session cookie
  (`crossorigin="use-credentials"`), so the gateway no longer answers it with 401.

## [web 0.8.0] - 2026-09-30

### Added
- **Web: responsive layout.** AbstractCode Web adapts to phones (portrait and landscape), tablets, laptop
  windows of any width and very wide screens, and re-flows as you resize the window. Windows 1440 px and wider
  keep three docked panes (conversations, conversation, workspace) and the familiar desktop look.
  - Below 1024 px the conversation sidebar and the workspace inspector open as drawers from the header
    (close them with Escape, the backdrop or their close button). From 1024 to 1439 px the sidebar stays docked
    and the workspace inspector opens as an overlay; back at 1440 px and wider it returns docked if you left it
    open. One Escape closes one layer.
  - The toolbar wraps on narrow windows and becomes a single row on phones; icon-only buttons keep their
    names for assistive technologies.
  - Dialogs (sign-in, Schedule a task, appearance, About) become bottom sheets on phones and in phone
    landscape, with their actions always visible.
  - Phone landscape uses one thin row of chrome and a compact composer so the conversation keeps the height.
  - The composer adapts to its width: on phones its icons sit on one row and the destination, Stop and Send on
    the next. While the on-screen keyboard is up, the header, toolbar, run strip and status bar step aside and
    the message field is limited to 30 % of the visible height.
  - Touch devices get 44 px targets and 16 px text fields (iOS does not zoom when you focus a field); keyboard
    shortcut hints are hidden and file actions show without hover.
  - The layout fits the visible viewport and the safe areas of notched phones, and pinch zoom is allowed.
  - The automation detail switches between one and two columns according to the room it has.
- **Web: collapsible sidebar panels.** "Automations" and "Conversations" in the left navigation (docked sidebar,
  tablet overlay and phone drawer) are collapsible. Click a section header to fold or unfold it; its "+" and
  refresh buttons keep their own action. Open panels share the height and scroll independently; a folded panel
  gives its space to the other. Both start open, and your choice is remembered in this browser
  (`localStorage` key `abstractcode.sidebar.panels`).
- **e2e: `e2e/responsive.screens.mjs`**, a screens module that drives sign-in, conversation, approval,
  automations, the Schedule a task dialog, automation detail, workspace, settings, About and the collapsed
  sidebar against the fixture gateway, for screenshot and layout checks at several screen sizes.

### Changed
- **Web: requires `@abstractframework/ui-kit` 0.3.2 and `@abstractframework/panel-chat` 0.2.1**, which provide
  the responsive tokens, sheets, drawers and touch sizes the app builds on.

### Fixed
- **Web:** the sign-in screen makes no voice-catalog request before you are signed in.

## [web 0.7.0] - 2026-09-30

### Added
- **Web: email automations** (framework backlog 0992 WP6). The New automation dialog (the kit's
  `AfScheduleDialog`, `@abstractframework/ui-kit` 0.2.0) offers **When an email arrives** (typed filters:
  from these addresses / domains, sent to these addresses, subject contains, attachments; the check interval,
  hourly by default for a model, never under 60 s, with the rule shown; at most N emails per run), **Email me
  the result** (`notify.channels`) and **May send email without asking to: Only me / Me and these addresses**
  (`policy.email_allowed_recipients`). The app reads `GET /api/gateway/me/email` with every list refresh and
  when the dialog opens; without a usable account the options are off and the dialog says "Email isn't set up
  — open My email", which opens the gateway console's Users tab (`<gateway>/console#users`) in a new tab. The
  automation panel's Edit form and Definition card show the same fields.
- **e2e: `e2e/email_automations.spec.ts`** against the fixture gateway run with the email branches: the
  not-set-up state, and an email-triggered automation created from the dialog whose stored definition carries
  the filters and allowed recipients (a fixture account stored with `test: false`, pointing at a refused
  loopback port; `example.test` addresses only). Its third test (Email me the result) needs AbstractGateway 0.8.0,
  which accepts `notify` in `POST /api/gateway/automations`.

### Changed
- **Web: requires `@abstractframework/ui-kit` 0.2.0 and `@abstractframework/panel-chat` 0.1.21.** The email
  options need AbstractGateway 0.8.0 or later (per-user email).
- **TUI assets:** `tui/assets/automation_controls.json` is again byte-identical to the kit's (it gained the
  `email` wording section; the terminal client does not use it yet).

## [web 0.6.2] - 2026-09-29

### Fixed
- **Web: the approval gate is the same in every client.** A conversation whose run was parked on the
  agent loop's tool approval (the root run waits on `subworkflow:<child>`, the child asks) showed the gate
  only in the client that started the turn; a browser opening the same conversation afterwards showed
  "Running a tool write_file", a Steer composer and no Allow/Deny while the run waited. Requires
  `@abstractframework/panel-chat` 0.1.20, which rebuilds the gate from durable state (the child's waiting
  record and its `GET /runs/{child}` wait) and never lets the root's delegation wait displace it; the
  transcript's tool row for a parked batch now reads "Approval needed" instead of "Running" (the ledger's
  `$slim` pointer on the waiting record).
- **e2e: two devices, one gate.** `e2e/approval_sync.spec.ts` starts the fixture's new "Delegated tool
  approval" flow (root → subflow → write_file) in one browser context and opens the conversation in a second
  one: both show the card, "Approval needed" and a waiting composer; a Deny in the second settles the run in
  the first.

## [web 0.6.1] - 2026-09-28

### Changed
- **Web: requires `@abstractframework/ui-kit` 0.1.16 or later.** The automation panel then shows AbstractUIC's
  shared control hints: every control carries a tooltip and an accessible description, and Run now's says it
  runs once now, that the next scheduled run keeps its time, that it does not count toward a run limit and that
  it works while paused, with the next scheduled time.

## [terminal 0.7.1] - 2026-09-28

### Added
- **Terminal: Run now says what it does.** `/automations` (the list and one automation) shows "g run now:
  Run it once now, without waiting for the schedule; the next scheduled run keeps its time." under the key
  hints, and `/help` says the same. The text is AbstractUIC's shared control hint (vendored as
  `tui/assets/automation_controls.json`, a byte-identical copy of the kit's file), the same as the Observer,
  the Assistant and the browser panel.

### Fixed
- **Terminal: a refused credential is reported as "not signed in".** At launch
  the client asks the gateway first. On a 401 or 403 it exits (code 1) before
  opening the screen and prints the gateway, the HTTP status, whether a token
  was sent, and how to sign in: on the gateway's computer
  `abstractgateway apps tui-command code` (a one-use line that opens the client
  signed in, with no token to handle), or `abstractcode login --token <value>`.
  A gateway that does not answer within 3 seconds does not hold up the launch.
  While the app runs, a refused credential (for example after a gateway restart
  ends a sign-in handed over by the gateway) shows "not signed in" in the
  header, the status strip and the status card; the client stops reloading the
  workflow catalog and the history, and reloads them once the gateway accepts
  it again.
- **Terminal: the login store is private from creation.** `abstractcode login`
  writes `~/.abstractcode/gateway.json` as a new 0600 file in the same folder,
  fsyncs it and renames it over the store: it is never readable by others, and
  a symlink at that path is replaced, never written through.

## [terminal 0.7.0 / web 0.6.0] - 2026-09-28

### Added
- **Web: served by the gateway at `/apps/code/`** (AbstractGateway 0.7.0 or later). The web server follows the
  shared app-server contract (`@abstractframework/app-server`): the identity
  header `X-AbstractFramework-App: code; mount=1`, `<base href>` and the base
  path in the page, every asset and API call relative to it, session cookies
  at `Path=/apps/code/`, and the browser's real address for the gateway. The
  gateway's console **Apps** page opens it with one sign-in. See
  [docs/deployment-web.md](docs/deployment-web.md).
- **Web: launch flags.** `--gateway-url` (aliases `--gateway`, `--url`),
  `--port`, `--host`, `--help`. Without a gateway URL the server follows the
  local gateway pointer `~/.abstractframework/gateway.json`. `PORT`, `HOST`
  and `ABSTRACTCODE_GATEWAY_URL` remain as legacy aliases.
- **Terminal: the local gateway pointer.** Without `--gateway-url`, the
  environment or a saved login, the terminal client connects to the gateway
  named by `~/.abstractframework/gateway.json`, written by the installer and
  by `abstractgateway serve` from AbstractGateway 0.7.0 (a loopback URL,
  schema 1, a regular file owned by you that no other user can write, at
  most 64 KiB, checked on the opened file; anything else is ignored with one
  notice). A saved `http://127.0.0.1:8080` gives way to the pointer.

- **Automations in both clients.** Create, manage and answer gateway
  automations (AbstractGateway 0.6.0 and later) from AbstractCode, with the
  same behaviour as the Assistant and the Observer. See
  [docs/automations.md](docs/automations.md).
  - **Terminal:** `/automations [id]` lists them (state as text + icon —
    "Active ▶", "Paused ⏸" —, what runs now, the next run, attention; archived
    ones hidden until `h`) and opens one: its folder (`w` browses it), the waits
    that need you (`y`/`n` for tool approvals, Enter for questions and events),
    its runs as chat pairs, pause/resume (`p`), run now (`g`), stop current
    (`x`), revise (`e`), archive (`a`, twice) and Discuss (`d`), which switches
    the session to the new discussion. `/schedule [task]` creates one from the
    current workflow in four steps (task, when, context, tools).
  - **Web:** an **Automations** section in the sidebar (state, now, next,
    attention, **Show archived**), **+** to create one with the toolbar's
    workflow (the shared schedule dialog), and a page per automation with the
    shared automation panel and its **Automation folder**. **Discuss** opens the
    fork as a conversation in the app.
  - What runs now comes only from the gateway's `current_occurrence` and the
    next run only from `next_fire_at`; archiving hides and stops an automation
    and keeps its history.

### Changed

- **Terminal: `--gateway-url` is the documented flag** for the gateway address,
  as in every AbstractFramework app; `--gateway` keeps working as an alias.
  `--help` and the docs label the environment variables as legacy aliases of
  `--gateway-url` and `--token`.
- **Terminal: the conversation history comes from the gateway only.** The
  client no longer sends its own copy (`context.messages`), which was capped
  at 40 messages / 24,000 characters and dropped the oldest turns without
  saying so. With AbstractGateway 0.7.0 the gateway replays the newest whole
  turns up to 50,000 tokens and records it in the run (ADR-0026);
  AbstractGateway 0.6.0 replays with its own older limits.
- **Terminal: `abstractcode login` saves a gateway URL only when you give
  one** (`--gateway-url`, its legacy environment alias, or the login already
  saved), so a login no longer stops the client following the local gateway
  pointer to a new port.
- **Web: the conversation history comes from the gateway only.** The legacy
  REPL view no longer sends the local transcript as `context.messages` (it
  sent the last 200 messages when "Use context" was on); it asks the gateway
  to replay the session (`use_session_history`), as the workspace view and
  the terminal client do. The "Use context" setting is removed (the gateway's
  replay is the one history control) and dropped from saved settings. A
  follow-up in a Discuss session no longer gets HTTP 400 there. The
  workspace view's input builder no longer accepts a client history at all.
- **Web: the web server listens on `127.0.0.1` by default** (it was every
  interface). Use `--host 0.0.0.0` to accept other machines directly (the
  server then prints a warning that it is exposed beyond this machine), or let
  the gateway serve it at `/apps/code/`.
- **Web: shared components.** Automation state labels (word + icon), the
  automation folder and the conversation's Files list (the shared workspace
  browser; files open in a new tab as text or download, never as active
  content), tool approvals and questions (the shared interaction cards), and
  automation ledger/artifact links (opened through the app's own proxy) come
  from the shared kit.
- **Web:** requires `@abstractframework/ui-kit` 0.1.14 and
  `@abstractframework/panel-chat` 0.1.19, and adds one runtime dependency,
  `@abstractframework/app-server` 0.1.11.

### Security

- **Web:** with `@abstractframework/app-server` 0.1.11, the sign-in proxy
  accepts a browser-supplied Gateway URL only from a browser on this machine:
  a loopback address **and** a loopback host name, so a page from another site
  whose name resolves to `127.0.0.1` (DNS rebinding) is refused.

## [terminal 0.6.0 / web 0.5.0] - 2026-09-26

### Added

- **Web: Stream replies.** Settings → Model & behavior → **Stream replies**
  (Gateway default / On / Off; default Gateway default) shows the reply as
  the model writes it: a live bubble grows and is replaced by the complete
  message when the model call ends. It sets `_runtime.stream` on the next
  run (nothing for Gateway default, so the gateway's own setting decides).
  Off is always sent, so a gateway default of on never overrides it.
  When the gateway does not advertise live replies, the setting is shown
  disabled with the reason, and a saved On adds one note to the
  conversation. A call the gateway could not stream gets a one-line note.
  A malformed live update is reported once per model call and skipped; the
  run keeps streaming and the complete reply still arrives. Images in
  assistant messages load only from the app's own address (workspace
  files); others are links. Requires `@abstractframework/panel-chat` 0.1.17
  and a gateway that sends live reply events.
- **Web: "Gateway default" workflow.** The toolbar's workflow list starts
  with **Gateway default → name @version**, the coding agent your gateway's
  operator set. Choosing it is remembered as "the gateway default", so a
  change made on the gateway applies to your next new turn; the gateway
  resolves it when the turn starts, and the toolbar then shows what it
  started ("running Coder @0.1.0 (gateway default)"). A fresh browser uses
  it. The list shows coding agents; **Show all workflows** lists the rest.
  Your choice is remembered per account. A conversation whose last run the
  gateway started from its default keeps following it on every turn, on
  any device; one started with a specific workflow keeps that workflow.
  When the gateway's default does not declare the coding-agent interface,
  the toolbar says so.
- **Web: the Files tab shows the conversation's workspace.** Full path with a
  copy button, "on the gateway host <name>" when the browser is elsewhere,
  **Open folder** when the browser is on the gateway's machine, folders with
  sizes and dates, refresh, an explicit note for a partial listing, and a
  preview pane (Markdown, JSON, images, HTML as source, text; download for
  other files). Text previews show at most the first 1 MiB and say so;
  Markdown previews show images only from the conversation's workspace
  (other images become links). Any file can be attached to the next
  message; the gateway's size limit is checked before the file is read.
  Admins keep the operator's shared folder as **Shared workspace (admin)**.
- **Web: About dialog.** The header's About button shows AbstractCode's
  version, the AbstractFramework website, author and links (website,
  source, documentation, report an issue, give feedback), plus the
  AbstractFramework and package versions the connected gateway reports, or
  "Gateway: unavailable (HTTP <status>)" when it cannot. Requires
  `@abstractframework/ui-kit` 0.1.12.
- **Web: an empty Skills tab explains itself.** It shows the gateway's
  reasons in full, the skill shelf location and its source, instead of
  "This gateway has no skills available."
- **Terminal: streamed replies.** `/stream` (Gateway default / On / Off),
  `--stream on|off|default`, and `exec --stream on`, which prints the reply
  live on lines starting `✎` and does not print it again at the end. Off is
  always sent; On is sent only to a gateway that advertises live replies.
- **Terminal: `/files`** browses and previews the run's workspace on the
  gateway host, with its absolute path and host; `c` copies a path, `r`
  refreshes, and `o` shows the workspace folder in your file manager when the
  gateway is on this machine and allows it.
- **Terminal: `/about`** (also `/version`), `/skills` explanations for an
  empty shelf, and MTP as the last step of `/model`.

See [`tui/CHANGELOG.md`](tui/CHANGELOG.md) for the terminal client's full
entries.

### Changed

- Terminal: `/model` asks about MTP only for a model that can use it; otherwise the picker ends after the reasoning step and the transcript says why (`/mtp` still sets it).
- **Web app server** sets `X-Forwarded-For` to the address of the
  connection it received on every call it makes to the gateway (API,
  live streams, status check, sign-in, sign-out), overwriting any incoming
  value and dropping `Forwarded` / `X-Real-IP`; a connection without a
  known address is refused. Each of those requests also carries
  `X-AbstractFramework-App-Proxy: code` (a browser-supplied value is
  dropped).
- **Web: dependency floors** `@abstractframework/ui-kit` ^0.1.12 and
  `@abstractframework/panel-chat` ^0.1.17.
- **Terminal: the default workflow is the gateway's.** `/workflow` starts
  with **Gateway default → name @version** and `--workflow default` selects
  it; the client no longer falls back to a workflow of its own. When the
  gateway has no default and you have picked none, the client asks you to
  pick. `exec` with a saved workflow that is gone exits 2.
- **Terminal: a remote gateway is not sent your local folder** as the
  workspace. `/workspace send auto|always|never` (saved as
  `send_local_workspace`) overrides this, for example for a shared mount.

## [terminal 0.5.1 / web 0.4.2] - 2026-09-23

Terminal client `abstractcode` 0.5.1 (tag `v0.5.1`) and browser client
`@abstractframework/code` 0.4.2 (tag `web-v0.4.2`).

### Added

- **Native-MTP request controls.** Browser Settings and the terminal's `/mtp`
  command (alias `/speculation`) and `--mtp` flag choose inherit, explicit Off,
  or a requested speculative-decoding depth. The pickers are driven by the
  gateway's advertised capabilities, show readiness and unavailable saved
  choices, and never load or download a model. Preferences and run requests
  keep an explicit Off distinct from inherit.
- **Web: drag-and-drop and paste files into the chat composer.** Files dropped
  on the conversation or pasted into the message field (screenshots included)
  attach like picked files. Each file appears as a chip in the composer:
  "Waiting" / "Uploading" (three uploads at a time), then name and size. A file
  over the gateway's `maxAttachmentBytes` is refused on its chip before any
  upload, with both sizes named; a gateway failure shows the gateway's reason
  with Retry. Chips are keyboard-focusable with labelled Remove buttons, and a
  live region announces the attachment count. The composer stays usable while
  files upload; starting a turn while a chip is still uploading, refused or
  failed is refused with the reason, and uploads survive a run starting or
  finishing mid-upload.
- **Web: the Activity tab names each step.** Started / waiting / completed
  records of one step collapse into a single row whose status advances, and
  `abstract.progress` / `abstract.status` records fold into the row of the step
  that emitted them instead of becoming rows of their own. Rows read like
  `llm · mlx · <model>` with tokens in/out, cache state, duration and tool-call
  count; `tools · web_search ×3` with an argument preview; `subflow · agent
  loop` with its task; `wait · delay 3 s`; `ask · your input`; and
  `run finished`. Expanding a row still shows the raw JSON of every record it
  collapsed.
- **Web: the run strip shows the model's phase.** When the provider reports it
  (AbstractCore `abstract.progress` records with `kind: "llm"`), the run strip
  reads `Prefill · 2,100 / 5,642 tokens (37%)` while the prompt is processed
  (or `Prefill · 5,642 tokens` without a measured position) and
  `Generating · 120 tokens · 157 tok/s` once tokens stream. Without phase
  records the strip renders exactly as before.
- **Web: message stat chips open a detail panel.** The tokens / tools / time
  chips under an assistant message open a structured panel on hover or focus:
  prompt-cache reuse per call, context growth, time-to-first-token and
  generation rates, speculative-decoding acceptance, tool time with the slowest
  batch and failure classes, and per-call tables for multi-call turns. Values
  the stack did not report read "not reported".
- Web: reusable AbstractUIC workflow chat for agent and registered Flow
  workflows (questions, event waits, status messages, structured final
  results), gateway skill selection, local next-turn queues with cancellation
  safety, optional gateway-backed dictation and read-aloud, and responsive
  layouts.
- Web: `npm run test:e2e` runs a Playwright end-to-end suite against a
  disposable local gateway fixture (`web/e2e/gateway_fixture.py`); browsers are
  installed separately with `npx playwright install`. `npm test` stays a
  browser-free unit suite.

### Changed

- Web: the browser opens a modular AbstractUIC-themed workspace with shared
  gateway sign-in, durable conversation history, workflow inputs,
  file/artifact inspection, and explicit approval controls. Generic Flow
  inputs are kept separate from agent-only settings.
- Web: Stop shows the ledger-derived stop state where the Stop button was:
  "Stopping…" → "Stopped", or the gateway's own report such as
  "Stop forced at 10 s: inference killed".
- Web: the shared components install from npm as
  `@abstractframework/panel-chat` `^0.1.16` and `@abstractframework/ui-kit`
  `^0.1.10`; building `web/` needs only the npm registry.
- Web: `npm run dev` uses the same gateway session proxy as the packaged
  server (`bin/server.js`), so development and production share one sign-in
  and CSRF flow. The development-only `/api` proxy to port 8081 is removed;
  set `ABSTRACTCODE_GATEWAY_URL` instead.

### Fixed

- Web: with a standing permission ("Permissions: all", or per-tool Allow) a
  covered tool batch no longer flashes "Approval needed" while it runs; the
  browser answers the gateway's parked approval automatically and shows the
  batch as running tools. Batches outside the permission still show the
  approval card, and after Revoke the next batch asks again.

### Security

- Web: browser login and gateway mutations validate request origin and Fetch
  Metadata before forwarding. Login requires JSON, and browser destination
  changes require a loopback peer and hostname unless explicitly enabled with
  `ABSTRACTCODE_ALLOW_REMOTE_BROWSER_GATEWAY_CONFIG=1`.

## [terminal 0.5.0 / web 0.4.0, 0.4.1] - 2026-08-31

### Security

- The browser client's bundled HTML sanitizer is updated to DOMPurify 3.4.14,
  which carries fixes for mutation-XSS via re-contextualization and for an
  `IN_PLACE` hook leaving a detached subtree executable. The dependency is no
  longer pinned to an exact version, so it can take future patches, and an
  override collapses the copy nested inside `monaco-editor` onto the same
  patched version.
- Build-toolchain dependencies are updated; `npm audit` reports no advisories
  at any severity. These never shipped to users — the published package
  contains only a bundle and a server on Node builtins — but they run on
  contributor machines and in CI.

### Changed

- The published browser package declares no runtime dependencies. It ships a
  self-contained bundle and a server that uses only Node builtins, so
  installing it no longer downloads React, Monaco and the rest of the build
  toolchain.
- Release binaries ship a `SHA256SUMS` file and build provenance, verifiable
  with `gh attestation verify`.

### Added

- Terminal client written in Rust, published to crates.io as `abstractcode` and
  installed with `cargo install abstractcode`. It lives in `tui/` and renders
  with [AbstractTUI](https://github.com/lpalbou/AbstractTUI): live reasoning
  cycles, tool cards that update in place, durable pause/cancel/resume,
  mid-run steering, file attachments, session history replay, and 26 themes.
- Prebuilt binaries for macOS (Apple silicon and Intel), Linux (x86-64 and
  ARM64), and Windows, attached to each release.

### Changed

- **AbstractCode is now a Rust terminal client plus a browser client.** The two
  ship independently: `v<version>` releases the terminal client, and
  `web-v<version>` releases `@abstractframework/code` to npm.
- The browser client consumes the shared AbstractUIC components as published
  npm packages rather than through path aliases into a sibling checkout, so
  `web/` builds from its own directory with no other repository present.
- Preferences moved to `~/.abstractcode/prefs.json`, beside the existing login
  store. `ABSTRACTCODE_PREFS_FILE` overrides the location.
- The browser client moves to 0.4.0, the first version released under the
  `web-v<version>` tag.

### Removed

- **The Python implementation of AbstractCode.** The terminal client replaces
  it. Version 0.3.8 remains installable from PyPI and tag `v0.3.8` marks its
  source; the implementation stays in this repository's history.
- `abstractcode flow`, `abstractcode gateway`, and `abstractcode workflow`
  subcommands. Workflow selection is now `--workflow <bundle[:flow]>`, and
  installing bundles is a gateway-side operation.

### Fixed

- The browser client's gateway-configuration guard decides local from the
  connection peer instead of the `Host` header, which a remote client could
  set to claim it was local.
- The shared component stylesheet is imported explicitly, restoring styling for
  the agent-cycles panel.

### Migration

- `pip install abstractcode` → `cargo install abstractcode`.
- Preferences from a pre-rename build are read once from
  `~/.abstractcode-tui/prefs.json` and saved forward automatically.
- Credentials in `~/.abstractcode/gateway.json` are unchanged.

## [0.3.9] - 2026-06-03

### Changed
- Raised AbstractFramework dependency floors to Core `>=2.13.32`, Runtime `>=0.4.27`, Agent `>=0.3.11`, and Flow `>=0.3.18`.
- Aligned the web package release version with the Python package.

## [0.3.8] - 2026-05-31

### Changed
- Raised AbstractFramework dependency floors to Core `>=2.13.31`, Runtime `>=0.4.26`, Agent `>=0.3.10`, and Flow `>=0.3.17`.
- Aligned the web package release version with the Python package.

### Fixed
- Hosted web mode now follows the Gateway URL/session policy used by Flow so remote browser clients cannot turn the app into a user-directed Gateway proxy.

## [0.3.7] - 2026-05-29

### Changed
- Raised AbstractFramework dependency floors to the current released Core, Runtime, Agent, and Flow versions.
- Aligned the web package release version with the Python package so one release tag publishes both surfaces.
- Updated the workflow agent contract wording for provider pins to match the provider-text/provider taxonomy.

### Fixed
- Added the dedicated web favicon asset referenced by the browser host.
- Expanded CI/release coverage so Python and web package gates run before publishing.

## [0.3.1] - 2026-02-04

### Added
- **Workflow-driven UI events (network-safe)**:
  - Workflows can emit `Emit Event(name="abstract.message")` to show a message/notification in AbstractCode.
  - Workflows can emit `Emit Event(name="abstract.tool_execution")` and `Emit Event(name="abstract.tool_result")` to render tool-call + tool-result UX blocks (without requiring actual tool execution).
  - `WAIT_EVENT` can carry a `prompt` so workflows can do durable ask+wait under `WaitReason.EVENT` (useful for thin clients); AbstractCode will prompt and resume.
  - `abstract.status` payload supports `duration` (seconds): default `-1` (sticky), `> 0` auto-clears unless superseded.
  - Tool event payloads can be a **single object or a list** (e.g., wire `LLM Call.tool_calls` / `Tool Calls.results` directly into an `Emit Event`).
  - Backward compatibility: `abstractcode.*` remains a deprecated alias accepted by existing hosts.
- **Documentation refresh for public release**: clearer user-facing docs (`docs/getting-started.md`, `docs/architecture.md`, `docs/cli.md`, `docs/api.md`, `docs/faq.md`) plus `SECURITY.md`, `CONTRIBUTING.md`, and `ACKNOWLEDGMENTS.md`.

### Fixed
- Align package version metadata and `abstractcode.__version__`.
- `/help` now shows the correct `/gpu [status|on|off]` usage.

## [0.3.0] - 2026-02-03

### Added
- **Workflow Agent Support** (`abstractcode/workflow_agent.py`): Run VisualFlow workflows as first-class agents via `abstractcode --agent <flow_id|flow_name|/path/to/flow.json>`
  - `abstractcode.agent.v1` interface contract requires host-configurable `provider`/`model`/`tools` start pins (in addition to `prompt`/`response`)
  - Workflows can emit `Emit Event(name="abstract.status")` to update TUI footer status text in real time
  - `On Flow End.meta` (and optional `scratchpad`/`success`) surfaced as assistant-message metadata (`workflow_meta`, `workflow_scratchpad`, `workflow_success`)
  - File-backed persistence support for durable workflow execution
  - Documented in README with usage examples
- **MCP (Model Context Protocol) Integration**: Connect to remote MCP servers for tool execution
  - `/mcp` command to configure and manage MCP server connections
  - `/executor` command to set default tool executor (local vs remote MCP server, session-persistent)
  - Automatic tool synchronization from MCP servers
  - Spinner feedback for remote MCP tool calls
  - Support for stdio-based MCP servers
  - MCP tools integrated into native tool allowlist
- **Enhanced History Commands**:
  - `/history copy` command to copy full conversation history to clipboard
- **Collapsible Thought/Tool Blocks**: Tool-using iterations now render **Thought** and **Tool Call** as **click-to-toggle** blocks (collapsed by default) with high-signal one-line summary always visible
- **Spinner Shimmer**: Status bar spinner text has subtle **reflect/shimmer** highlight traversing the entire text so "still working" is obvious without re-rendering scrollback
- **`/logs provider --no-tool-defs`**: Optionally replace provider request `tools` array (full tool definitions) with array of tool names for compact sharing/debugging
- **Terminal Markdown Module** (`abstractcode/terminal_markdown.py`): Dedicated module for rendering Markdown in terminal with newline unescaping
- **New Test Coverage**:
  - Workflow agent tests (`test_workflow_agent.py`)
  - MCP remote tool execution tests (`test_remote_mcp_tool_execution.py`, `test_remote_mcp_tool_execution_stdio.py`)
  - Repeat guardrail tests (`test_repeat_guardrail_write_file_content.py`)
  - Tool examples toggle tests (`test_tools_examples_toggle.py`)
  - History copy tests (`test_history_copy_full_to_clipboard.py`)
  - Executor command tests (`test_executor_command.py`, `test_executor_real_logic.py`)
  - Spinner shimmer tests (`test_fullscreen_ui_spinner_shimmer.py`)
  - Log provider tests (`test_log_provider_no_tool_defs.py`, `test_log_provider_tool_calls_anthropic.py`)
  - Answer markdown tests (`test_answer_markdown_newline_unescape.py`)

### Changed
- **`/clear`**: Now clears the screen (UI output) in addition to clearing in-memory conversation context
- **`/memorize`**: Renamed from memory-note command to **Memorize** (consistent UX term) to avoid ambiguity with span tagging
- **`/recall`**: Richer filtering and rehydration controls:
  - Added `--tags-mode all|any`, repeatable `--user NAME`, and repeatable `--location LOC`
  - Repeating `--tag k=v` now builds multi-value tags (e.g. `--tag person=alice --tag person=bob`)
  - `--into-context` now also rehydrates matching `memory_note` spans as synthetic system message (`[MEMORY NOTE] ...`)
- **Logging Commands**: Replaced legacy `/context` + `/llm` with `/logs runtime` + `/logs provider` (no backward compatibility)
  - `/logs provider` now reads from durable ledger and includes **all LLM provider calls in current session** (across runs) unless `--run` is used
  - `/logs provider` renders OpenAI/LMS-style "Received request … Generated prediction …" blocks (no truncation)
  - `/logs runtime ... copy` and `/logs provider ... copy` now accept `copy` as trailing token and copy without rendering
- **Verifier (Review) Mode**: Now enabled by default to prevent premature "stops" when model returns incomplete prose without tool calls
  - Added `--no-review` to disable (not recommended)
  - Default `--review-max-rounds` increased to 3
- **Tool Prompt Examples**: Now **off by default** to avoid large token overhead; use `/tools examples on` to enable
- **Output Versioning**: FullScreenUI now uses output versioning and caching for improved render performance
- **Scrolling Behavior**: Enhanced scrolling in FullScreenUI with better page up/down and smooth scroll support

### Fixed
- **Spinner Shimmer Sweep**: Status bar spinner shimmer now traverses **entire** spinner text (previously capped to first ~10 visible characters)
- **Tool Result Visibility**: Increased default tool observation preview to **1000 characters** (was 120) so small-but-critical outputs (e.g. exit codes, working directories) not silently truncated in UI
- **ANSWER Newline Rendering**: Unescape literal `\n` / `\r\n` sequences into real line breaks before terminal Markdown rendering, so multi-line answers display correctly
- **Web Search Reliability**: Added `ddgs>=9.10.0` as dependency so default `web_search` tool works without manual installs
- **Native Tools Prompt Accounting**: ReactShell token estimation now excludes full `Tools (session)` Active Memory catalog for **native-tool models**, matching prompt actually sent to OpenAI-compatible servers (e.g. LMStudio)
- **LLM-Call Payload Observability**: `/logs provider` shows verbatim provider request/response (`_provider_request` + `raw_response`), `/logs runtime` shows durable runtime step trace for LLM/tool calls
- **`/logs provider` Tool-Call Detection**: Best-effort tool-call summary now detects Anthropic `tool_use` blocks in addition to OpenAI-style `tool_calls`
- **Repeat Guardrail**: Reset duplicate-tool-call caches on **new runs** and **/cancel**, block `write_file` calls missing `content` to prevent repeated 0‑byte file writes
- **File Tool CWD Injection**: File tools (read/write/edit) no longer inject `cwd` into UI preview, preventing confusion when relative paths shown
- **Async Run Controls**: Improved async handling for pause/resume/cancel controls
- **Flow CLI Entry Validation**: Added required entry inputs validation in CLI flow commands

### Removed
- **`/new`, `/reset`**: Removed alias commands (identical to `/clear`). Use `/clear`
- **Legacy `/context`, `/llm`**: Removed in favor of `/logs runtime` and `/logs provider`

### Technical Details
- **44 commits**, **30 files changed**: 8,731 insertions, 756 deletions
- New modules: `workflow_agent.py` (721 lines), `terminal_markdown.py` (168 lines)
- 15 new test files covering workflow agents, MCP integration, repeat guardrails, and UI enhancements
- AbstractCore dependency updated to include `[tools]` extras for web search reliability
- Enhanced ReactShell with MCP client management, executor configuration, and improved token estimation

### Migration Notes
- Legacy `/context` and `/llm` commands removed; use `/logs runtime` and `/logs provider` instead
- Tool prompt examples now off by default; enable with `/tools examples on` if needed
- Verifier (review) mode now enabled by default; disable with `--no-review` if unwanted

## [0.2.0] - 2025-12-17

### Initial Release

AbstractCode is an interactive terminal CLI for multi-agent agentic coding, providing a clean and powerful interface for AI-assisted development workflows.

#### Core Features

**Interactive Terminal Interface**
- Full-screen terminal UI built with prompt_toolkit featuring scrollable output, ANSI color support, and mouse interaction
- Clean command-line interface with slash-prefixed commands (`/help`, `/status`, `/task`, etc.)
- Real-time status bar showing provider, model, and context token usage
- Animated spinner with visual feedback during agent reasoning
- Multi-line input support with command history and autocomplete

**Multi-Agent Support**
- React agent with thought-action-observation reasoning loops
- CodeAct agent with Python code execution capabilities
- Configurable iteration limits (default: 25) and context tokens (default: 32768)
- Multiple LLM provider support (Ollama, OpenAI, and more via AbstractCore)
- Dynamic model selection with per-provider configuration

**Built-in Tool Suite**
- `list_files` - Find and list files using glob patterns
- `search_files` - Search file contents with regex patterns
- `read_file` - Read files with optional line range selection
- `write_file` - Write to files with automatic directory creation
- `edit_file` - Edit files using regex or line-based replacements
- `execute_command` - Execute shell commands with security gating
- `web_search` - Search the web via DuckDuckGo (no API key required)
- `fetch_url` - Fetch and process web content

**State Management & Persistence**
- Durable file-backed state with JSON storage (`~/.abstractcode/state.json`)
- Directory-based stores for run, ledger, and snapshot persistence
- Session resumption with conversation history restoration
- Named snapshots for saving and loading specific run states
- Optional in-memory mode for ephemeral sessions

**Security & Safety**
- Interactive tool approval with detailed argument preview
- Per-tool approval flow with yes/no/all/edit/quit options
- Argument editing in JSON format before execution
- Double-confirmation required for shell command execution
- Session-based "approve all" mode with persistence
- Optional auto-approve mode for non-interactive use

**Context & Memory Management**
- Conversation history tracking with `/history` command
- Memory usage breakdown by component (`/memory` command)
- Intelligent conversation compaction with three modes:
  - Light compression (minimal reduction)
  - Standard compression (balanced approach)
  - Heavy compression (aggressive reduction)
- Configurable message preservation for recent context
- Focus-based summarization to maintain topic coherence

**Configuration & Customization**
- Persistent configuration file (`*.config.json`) for saved settings
- Environment variables for default agent type, state file location, and limits
- CLI arguments for provider, model, iterations, tokens, and behavior
- Runtime commands for adjusting max tokens, max messages, and auto-approve
- Color output with `NO_COLOR` environment variable support

**Interactive Commands**

Task Management:
- `/task <description>` - Start a new task
- `/resume` - Resume the last saved or waiting run
- `/clear` (aliases: `/reset`, `/new`) - Clear memory and start fresh

Information & Status:
- `/help` - Display all available commands
- `/tools` - List available tools with descriptions
- `/status` - Show current run ID, workflow, status, and waiting reason
- `/history [N]` - Display recent conversation history
- `/memory` - Show token usage breakdown

Configuration:
- `/auto-accept [on|off]` - Toggle auto-approve for tool execution
- `/max-tokens [N]` - Show or set maximum context tokens (-1 for auto-detection)
- `/max-messages [N]` - Show or set maximum history messages
- `/compact [mode] [--preserve N]` - Compress conversation with configurable preservation

Snapshots:
- `/snapshot save <name>` - Save current run state as named snapshot
- `/snapshot load <name>` - Load a saved snapshot by name
- `/snapshot list` - List all available snapshots

**Keyboard & Mouse Controls**
- Enter - Submit input
- Up/Down arrows - Navigate command history or completion menu
- Page Up/Page Down - Scroll output area
- Home/End - Jump to top or bottom of output
- Ctrl+Up/Ctrl+Down - Smooth scroll output
- Ctrl+L - Clear output area
- Ctrl+C/Ctrl+D - Exit application
- Mouse wheel - Scroll output area
- Mouse click - Position cursor in input

**Technical Architecture**
- Thread-safe multi-threaded design with worker, spinner, and render threads
- Atomic ANSI parsing with cached snapshots to prevent race conditions
- Integration with AbstractCore for LLM capabilities
- Integration with AbstractRuntime for workflow orchestration
- Integration with AbstractAgent for agent implementations
- Efficient lazy imports for fast `--help` response time
- Graceful error handling with state preservation on interruption

#### Dependencies

**Required:**
- `prompt_toolkit>=3.0.0` - Terminal UI framework

**Implicit (from AbstractCore/AbstractRuntime/AbstractAgent):**
- AbstractCore for LLM provider abstraction
- AbstractRuntime for workflow and state management
- AbstractAgent for React and CodeAct agent implementations

#### Installation

```bash
pip install abstractcode
```

#### Quick Start

```bash
# Start with default settings (Ollama + qwen3:1.7b)
abstractcode

# Use a specific provider and model
abstractcode --provider openai --model gpt-4o-mini

# Use CodeAct agent with auto-approve
abstractcode --agent codeact --auto-approve

# Disable state persistence
abstractcode --no-state

# Set custom iteration and token limits
abstractcode --max-iterations 50 --max-tokens 64000
```

#### Example Session

```bash
$ abstractcode
AbstractCode v0.2.0 | Provider: ollama | Model: qwen3:1.7b

> Create a Python script that analyzes a CSV file

🤖 Thinking: I'll create a CSV analysis script using pandas...

🔧 Tool: write_file
   File: analyze_csv.py
   [Approve] (y/n/all/edit/quit): y

✓ File written successfully

🤖 The script has been created. Would you like me to test it?

> yes, test it with a sample CSV

[Agent continues working...]

Commands: /help | /status | /tools | /history | /clear
```

---

## Versioning Notes

- **0.2.0**: Initial public release with full feature set
- **0.1.0**: Internal development version

---

[0.2.0]: https://github.com/lpalbou/abstractcode/releases/tag/v0.2.0
