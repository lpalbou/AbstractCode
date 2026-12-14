# AbstractCode Web

Browser version 0.18.2 names, in the window that waits for the gateway, the reads that have not answered yet once the wait is long. Version 0.18.1 keeps a **Not sent** message when you open an automation or another conversation and come back. Version 0.18.0 hides earlier errors in every chat behind one line with **Show**, shows two round buttons while you scroll (beginning, latest), keeps a message that could not be sent in the conversation as **Not sent** with **Retry**, and shows an automation as the same automation conversation as AbstractObserver and AbstractAssistant (see [Errors, jump buttons and messages that could not be sent](#errors-jump-buttons-and-messages-that-could-not-be-sent)). Version 0.17.2 no longer downloads the event history at load on AbstractGateway 0.30.0 and later, and its Automations header counts what the cards show. Version 0.17.1 draws the sidebar's cards sooner (the reads a page needs go first, the automations are read in one request) and gives the Conversations and Automations headers their band back. Version 0.17.0 waits until it is ready before it lets you write: right after an update or a sign-in, a window with a spinning ring says what is being read from the gateway, and a message can no longer be refused with "Choose a workflow first." (see [Working in the interface](#working-in-the-interface)). Version 0.16.6 shows the sidebar's new-conversation row as its title alone, one line high. Version 0.16.5 signs you back in on its own when, under the gateway, AbstractCode's sign-in has ended while the page was open (see [When the app's sign-in ends](deployment-web.md#when-the-apps-sign-in-ends)). Version 0.16.4 lets you rename a conversation from its card (a gateway that stores names; see [Renaming a conversation](#renaming-a-conversation)). Version 0.16.3 asks you to sign in again in the Automations list when your gateway sign-in has ended. Version 0.16.2 shows a picture attached to a message as a thumbnail; clicking it opens the picture at its actual size. Version 0.16.1 keeps turns addressed only to entities silent for the agent, including after you reopen the conversation. Confirmed question-resolution badges show the recorded notice; clicking one opens its notice details. Private entries reveal no title.
AbstractCode Web is a gateway-authenticated workspace for coding agents and registered workflows. The browser observes durable runs; it does not execute models, workflow nodes, or tools locally.

Start with [getting started](getting-started.md). For hosting and authentication, see [web deployment](deployment-web.md).

Archiving a conversation, the **Archived · N** lines and the gateway's default voice routes in **Voice** need AbstractGateway 0.13.0 or later. `@` mentions, the author on every reply and the gateway's iteration default need AbstractGateway 0.21.0. [Renaming a conversation](#renaming-a-conversation) needs AbstractGateway 0.24.0 or newer (it advertises `session_titles` in `GET /api/gateway/discovery/capabilities`): with an older gateway no rename is offered.

## Working in the interface

- **Conversations** restores gateway sessions and history. Search by the conversation's name, its first message or its session ID. The list shows 25 conversations; **Load more conversations** adds the next 25. A conversation is named by the name you gave it (see [Renaming a conversation](#renaming-a-conversation)), else by its first message (**Untitled conversation** when that is unknown), never by its session ID; the sidebar, the header and **Archived · N** show the same name. AbstractNote's own work (capturing, filing and processing your notes, any session whose first turn runs an `abstractnote` workflow) is not a conversation and is not listed or found by search; opened from a link, such a session can be read but not continued, and the app says so. Whether a session is Notes' work is decided by its first turn, so a conversation stays listed whatever a later turn runs; for the same reason the workflow picker does not offer AbstractNote's flows ("Ask your notes").
- **The right panel** is a vertical rail at the right edge of the window with one icon per subject — **Activity**, **Files**, **Model**, **Agent**, **Workspace** and **Voice**. Clicking an icon opens its panel beside the rail; clicking it again (or the panel's collapse arrow) folds the panel back to the icons. The rail always stays; it is the only way into the panels (the header has no settings button).

| Panel | What it shows |
|---|---|
| Activity | The run as the transcript shows it — model steps, tool calls, approvals — in foldable groups, one per agent iteration, the newest open. A finished run's answer and the assistant's "message" rows appear whole, rendered like the chat's messages (bold, lists, code, links), folded to about five lines; **Show more** unfolds it and **Show less** folds it back. Expanding a row shows its run ID and raw records. Each command call shows, first in its detail, the sandbox it ran under, from the run ledger: `Sandbox: macOS sandbox-exec · 3 workspaces enforced` (the kind the gateway recorded and the number of workspaces it enforced, listed below with their mode: this run's folder, each allowed workspace Read-only or Read & write, each refused one, and the count of built-in protected folders), or `Sandbox: none — refused` when the host had no sandbox and the command did not run. For an automation: one group per run (newest first, the latest open); opening a group reads that run's steps from the gateway. |
| Files | The conversation's private workspace: name, size, generated date (relative; the exact time on hover) and a download icon per file. Click a file to preview it. Generated outputs and attachments are listed below, with the same rows. |
| Model | Compact Provider and Model controls. **Reasoning & speed** keeps reasoning and MTP options on demand; **Limits & streaming** holds the context token limit, **Stream replies** (conversations only) and the [**Iteration limit**](#iteration-limit); an automation shows it as **Limits**. |
| Agent | The conversation's workflow, folded tool categories with category and individual **Off / Ask / Auto**, skills, and optional instructions. Unavailable tools have their own disclosure. The default workflow for new chats is separate and stored on the account. For an automation, the same tab edits its definition and settings. |
| Workspace | The run folder and a concise shared folder chooser. **Use my default** inherits account workspaces; allowed folders appear once, blocked folders are folded, and permission details are available from the information button. **My default workspaces** opens the account settings. |
| Voice | Engines, output device and volume, microphone, read aloud and voice latency. |

Model, Agent and Workspace are bound to what is selected in the sidebar. Each starts with a line saying what it edits — **Conversation** and its title, or **Automation**, its title and its revision. Voice preferences apply to this app for your account, independently of the selected conversation or automation. Model and voice selectors read **Gateway default** until you override it; an override shows only while it is set, and choosing the default again removes it.

With an **automation** selected, Model, Agent and Workspace edit its saved definition in place. Typed fields save when you pause, pickers at once, the workflow form in Agent with its **Save**; every change is saved through the gateway as a new revision, the revision shown on every panel updates, and changes apply from the next run. The automation header's **Edit** opens its **Agent** panel. If someone else changed the automation meanwhile, the save is refused and the latest revision is shown.

The **Workflow** picker lists workflows authorized by the gateway for `abstractcode.agent.v1`. **Gateway default** follows the default the operator configured; selecting a named workflow pins the conversation to that workflow. Below it, **Default for new conversations** is the workflow every new conversation starts with: **Gateway default (name)** first (the gateway's words, the same as the Assistant and the console), then the workflows you may run. It is kept by the gateway for your account (`GET`/`PUT /api/gateway/accounts/me/preferences`, gateway 0.13.1 and later), so the Assistant, the console's Accounts → Preferences and every browser share it; a change applies at once ("Saved.", or "Not saved." and the gateway's sentence). Scheduling uses the account's effective time zone, inherited from the Gateway when unset; time zone is not a routine workflow control. A workflow this browser remembered before is moved to your account once (when your account has none yet) and then forgotten by the browser. With a gateway older than 0.13.1 the row is not shown and the conversation picker's choice is remembered in this browser, as before. Unset settings preserve workflow defaults. When skills are unavailable, **Skills** shows the gateway's explanation. See [workflows](workflows.md#the-gateway-default).

**Files** shows the conversation's private workspace on the gateway, where the agent reads and writes, once, as its short name — the full path is its tooltip — with **Open folder** (only on the gateway's own machine) and **Copy path** icons. Click a file to preview it with the shared viewer: Markdown rendered, code and JSON in the shared code viewer (highlighted; JSON pretty-printed), images and PDFs shown, audio in the shared waveform player (play, pause, seek), other text as text; HTML and SVG show as source. Text previews read at most the first 1 MiB and say so; Markdown images load only from the workspace. The preview header has the file's size and date, **Attach** (adds it to your next message), **Download** and close. Gateway admins also have **Gateway files (admin)**: the gateway's own files, browsed and attached the same way.

**Voice** uses compact shared controls. Click a **Text → speech** or **Speech → text** route to choose its engine, model and voice; **Use gateway default** clears an override. **Output** offers the speaker device, a **Test** chime and reply volume. **Microphone** offers an input device and a three-second recording/playback test, input level, spoken language and capture mode. **Replies** controls automatic reading of new replies and voice latency when supported. Information buttons explain browser limits and optional controls. These choices belong to this app in your browser for your account; they do not edit an automation or the Gateway defaults.

The panel width is resizable on wide screens (drag the panel's left edge, or focus it and use the arrow keys) and remembered with the open panel. The upper-right **About** widget is the shared AbstractFramework About: the app name and version, the AbstractFramework and AbstractGateway versions the connected gateway reports (or why one is missing), links (website, source, docs, issues, feedback, contact) and the author/licence line — no package list. See [Responsive layout](#responsive-layout).

The standard upper-right controls remain available: **Docs assistant** (book icon), **Appearance** (the theme), **About** and the account widget, whose dot shows the gateway connection. There is no status line at the bottom of the window: the conversation's workflow is in **Agent**, a run's ID in **Activity**. Next to the conversation's title, **⋯** holds **Archive** (see [Archiving a conversation](#archiving-a-conversation)). The Docs assistant is the same chat as the gateway console and the other apps: it answers from AbstractCode's llms.txt (this app serves it at `/llms.txt`; the gateway reads it at `GET /api/gateway/docs/corpus?app=code`) through the gateway's docs-qa workflow, in its own gateway session; it does not inherit the conversation’s settings or attachments. You can attach files to a question, the answer streams when the gateway's **Streamed replies** setting is on, each message has **Copy**, and the icon at the top starts a new conversation. Closing its drawer preserves its conversation. It uses the same shared drawer as the Gateway and other apps, with the composer pinned to the bottom.

MTP depth is independent of reasoning. Leave it on **Gateway default** to follow workflow and
execution-host defaults, choose **Off** to send an explicit `false`, or request an advertised
depth. **Off** and the depths appear only when the gateway says the selected model supports
MTP; otherwise the control is disabled and says why. Changing the provider or the model puts
reasoning and MTP back on **Gateway default**, and a saved level or depth the current model
cannot use is never sent. The check reads the model the run will actually use: an automation is
checked against its own workflow's model, and if the gateway does not describe the model within
10 seconds the turn is sent without an MTP depth (an explicit **Off** and the reasoning level
stay). An explicit depth sets `require_acceleration`
so the host must honor it or report an error. The browser saves this preference locally and
sends it as `_runtime.speculation`; it does not load models, download heads, or change the
shared Core default. Fresh Core configurations use depth 2 only for compatible models.

## Responsive layout

AbstractCode Web works on phones, tablets, laptop windows and wide screens, and re-flows as you resize the window.

| Width | Layout |
|---|---|
| 1024 px and wider | Conversations and automations stay in a docked left sidebar. The right rail's panel opens beside the conversation (the conversation narrows); its width is resizable and remembered. |
| 768–1023 px | Conversation navigation opens from the menu button. The rail stays at the right edge; its panel floats over the conversation with a dimmed backdrop. |
| Below 768 px | Same as tablets; the floating panel takes the width left of the rail. |

- **Touch controls.** The rail icons, the **⋯** menus and every panel button are at least 44 px; the resize edge widens for touch.
- **Keyboard.** Up/Down, Home and End move between rail icons; Enter or Space opens one. On a floating panel, Escape folds it and returns focus to its icon. A dialog or dropdown above it handles Escape first. The resize edge takes Left/Right (Shift for bigger steps), Home and End.
- **On-screen keyboard.** The panel content scrolls within the remaining height.
- **Appearance.** The upper-right appearance widget contains theme and text-size controls. Rows and paths wrap; nothing scrolls sideways.
- **Conversation navigation.** The sidebar menu closes when you open a rail panel, keeping one navigation surface in front of the conversation.

### Navigation panels

The sidebar holds two stacking drawers, **Conversations** above **Automations**, both full width. Cards have 8 px gaps and 12 px side insets. Conversation unread marks use the Gateway's account-wide read ledger: consuming loaded content clears the same revision in other clients, while a later answer remains unread. Failed acknowledgments retain the mark. Each header has a fold control, **+** and refresh; the Conversations **+** starts a new conversation (also ⇧⌘N). Both headers always stay visible:

| Automations | Conversations | Layout |
|---|---|---|
| closed | closed | The two header rows at the top. |
| open | closed | Automations fills the remaining space below the collapsed Conversations header. |
| closed | open | Conversations fills the space above the Automations header, which sits mid-height. |
| open | open | An even split; the Automations header stays mid-height. |

The Automations header's badge counts what waits for you. On a gateway with your event stream
(`/api/gateway/me/events`, read through this app's proxy) it is the approvals and questions waiting
for you plus the automation results you have not seen (its tooltip says "1 waiting for you · 2 new");
the stream's live tail stays open while the tab is visible and resumes with `Last-Event-ID`, a hidden
tab reads it once a minute, and the automation list is re-read after each automation event instead
of every 30 seconds. On a gateway without the stream the badge is the list's `pending_waits +
unseen_count` sum, read every 30 seconds while the tab is visible.

Each list scrolls inside its own drawer. Fold choices are remembered in this browser (`abstractcode.sidebar.panels`). On a short landscape phone screen the whole drawer scrolls instead. The current workspace is shown in the **Workspace** panel and in **Files**.

At the end of each list a quiet line **Archived · N** appears when the gateway reports archived items (N is the gateway's count: `archived_automations` of `GET /automations`, `archived_sessions` of `GET /runs?root_only=true`; no line at 0). Click it to show the archived automations or conversations inline, each with **Unarchive** (an automation comes back paused, with its history; a conversation comes back to the list). Clicking an archived item's name opens it. Whether each line is open is remembered in this browser (`abstractcode.sidebar.archived`). Archived items never appear among the live rows.

#### Archiving a conversation

Every conversation card has a **⋯** (shown on hover or focus with a mouse, always on touch; always on the open conversation), and so does the conversation's title in the header. Choose **Archive** and confirm in place: "Archive this conversation? It stays searchable and auditable; it just leaves this list." The app calls `POST /api/gateway/sessions/{session_id}/archive`; nothing is deleted (runs, ledger and files stay on the gateway, and AbstractObserver keeps showing the runs, marked **Archived**). The conversation leaves the list and appears under **Archived · N**, where **Unarchive** brings it back. Archiving the open conversation opens the next one in the list (or the previous one; a new conversation when it was the last). A refusal from the gateway is shown under the confirmation as a sentence.

#### Renaming a conversation

Next to a card's archive icon, the pencil **Rename** (shown on hover or keyboard focus, always on touch) turns the name into a text box; so does **F2** on a focused card. A click or double-click on a name opens the conversation, as always; clicking the conversation that is already open keeps what you are writing, the queued turns and the attachments. The open conversation is renamed from its card the same way, and the header follows. The box holds the current name (cut to 120 characters), selected: type the new one (at most 120 characters) and press **Enter**. **Escape**, or clicking elsewhere, keeps the old name. An unchanged name sends nothing. An empty name removes yours: the conversation is named by its first message again. While you search, the conversation you are renaming stays in the list until you are done, even if its new name no longer matches.

The app calls `PUT /api/gateway/sessions/{session_id}/title` with `{"title": "..."}`. The new name shows at once and the box waits (read-only) for the gateway; you can go on elsewhere meanwhile, and the app never takes your cursor back. The name then shows as the gateway stored it (on one line, at most 120 characters). Renaming changes neither the order of the list nor the conversation's date. The name is kept by the gateway, so it is the same after a reload, in another browser and on another device (another device's rename shows on the next refresh of the list, never over a name you are typing). The header shows the same name, also for a conversation opened from **Archived · N**. If the gateway refuses (the conversation is gone, you may not rename it, the gateway cannot store it, or the network fails), the previous name comes back, the box stays open with what you typed, and the reason is shown under that card as a sentence (an error page from a proxy is reduced to its status). Each card has its own message: a refusal of another card never replaces it. If the refusal lands while you are elsewhere, the box stays open until you go back to it: press **Enter** to try again, or **Escape** (or click elsewhere) to leave it. The message goes when you leave the box, when a later rename of that conversation succeeds, or when you sign in as someone else; a refusal that arrives after you left the box, or after the conversation left the list (archived), is not shown. If the gateway does not answer within 15 seconds, the app reads the conversation list once: if the name was stored after all, it shows and no message stays; otherwise the message says the gateway did not answer. If the gateway lists the conversations but cannot read their stored names, the sidebar says "Conversation names could not be loaded" once (with the gateway's sentence, at most 200 characters, when it gives one), the conversations are named by their first messages, and renaming stays available.

A conversation card shows its title on one line, then `Oct 2 · 2 turns · 7 tools`: the date of the latest turn, the number of turns and, when there were any, the tool calls across them. The tool figure comes from the gateway (`GET /api/gateway/runs?include_metrics=true`, each turn's total including its sub-runs); with a gateway that does not report it, the card shows no tool figure.

An automation card shows its name on its own line, **waiting for you** while an approval or question is pending, then two quiet lines: `↻ every 24 h · last 3 h ago`, and `next in 20 h` with the **Active** switch right-aligned on that line (relative times rounded down, no year or seconds; `last never` before the first run, `running now` while a run executes, `waiting since 5 min` while a run waits for you; the second line holds only the switch when nothing is scheduled).

### Automation page

An automation's page is the same automation conversation as in AbstractObserver and AbstractAssistant: the kit's header card, then its runs as a chat (each run's task as your message, its answer as the assistant's). Under **Back to the conversation**:

- The header card: the title and its state, then **Active**, **Run now** (or **Stop current** while a run is in progress), **Edit**, **Details** and **Archive…**, then the automation's parameters as chips (task, flow, schedule, next run, memory, model, tools, results). **Edit** opens the **Agent** panel on the automation; a chip opens it at that field, with the focus on it.
- One line of this app's: a failed **Email result**, the automation's folder as a short name with **Open folder** and **Copy path**, and its **Workspaces** with the icon that opens the **Workspace** panel. **Open folder** (or a run's **Files**) shows the folder in a dialog.
- The runs, which scroll on their own; the header stays in place and the runs always keep most of the height: when the full header would leave them less than 55% of the page (a short or narrow window), the header is one row (**Back**, the title, its state and **Controls**) and **Controls** opens the full card over the runs (**Escape** or **Hide controls** closes it). Earlier runs load from **Earlier runs** or by scrolling to the top. Each run's task ends with **Run #N**, **Context**, **Discuss this run** (a dialog asks your first message), **Files** (that run's folder), **Open run** (the run as a conversation) and **Ledger** (its JSON in a new tab). A question or approval of a run is asked in the thread. The box at the bottom talks about the latest run: it opens a discussion of it as a conversation; **Retry** on a message that could not be sent there is the same request, for the same run.

### Errors, jump buttons and messages that could not be sent

In every chat (the conversation, an automation's page, the Docs drawer):

- Earlier errors are hidden: on an automation's page, earlier failed runs and their tasks, the ones you have not seen included. One line at the top of the thread says how many, and how many of them are new ("28 failed runs hidden, 6 new · Show"); **Show** shows them and **Hide** hides them again. The newest run, and an error that answers the message you just sent, always show. The choice is the same for the conversation and the automation pages, and is kept for your account in this browser (`localStorage`, key `abstractcode.chat_view.v1:<account>`). The **N new** figure of the Automations header and of each automation card counts the results you have not seen, failed runs included; hidden failed runs count as seen once the line that counts them has been on your screen, and the line keeps saying "N new" until you leave the automation.
- While you scroll, two round buttons go to the beginning or to the latest message; they go away a moment after you stop. On a wide thread they sit one above the other in a margin kept free at its right edge, so they never cover a message; on a narrow one (a phone, the Docs drawer) side by side in a band at the bottom.
- A message that could not be sent (the gateway refused it or did not answer) stays in the conversation as your message marked **Not sent**, with the reason, **Retry** (sends it again, once), **Edit** (puts it back in the message box) and **Delete**. It stays with the conversation and the account it was written in, also when you open another conversation or an automation and come back; another account never sees it. A message that waits for the workspace is not a failure (see below), nor is one you cancelled. **Retry** leaves what you typed since in the message box. A message the gateway accepted after you opened another conversation was sent: a quiet note says so, with **Open that conversation**. If you opened another conversation before the gateway refused it, the refusal is said where you are, in the note above the message box, with the words, **Open that conversation**, **Copy** and **Put in the message box**; and if you leave a conversation that was never started while it holds a message not sent, the words move to that note (such a conversation has no card to come back to), once per message, and not if you deleted it from its bubble. A spoken message is sent the same way (refused, it is **Not sent** with **Retry**); said while the workspace is being read, it waits for it like any held message, and if it still cannot go, its words come back to the message box with the reason.

### Switches

Every setting that is either on or off is a switch named after what it controls: **Run queued turns**, each automation's **Active**, and one switch per skill in **Skills**. A switch that is on is highlighted with a check mark and a bold label; off is plain; a switch that cannot change right now is dimmed and says why (for example "Connect to a gateway first." or "A run is in progress." — next to the switch on touch screens, in its tooltip with a mouse). A switch applies at once; there is nothing to save. One-shot actions such as **Pause**, **Resume**, **Conclude**, **Revoke** and read-aloud playback stay buttons.

## Connections

A browser lets all its tabs together hold only six connections to one address. Code's live streams (the conversation's view, its live-reply tail, and the attention tail) are long-lived, so a tab you are not looking at keeps none of them: they close when the tab is hidden and reopen when it is visible again, resuming from the last event each stream delivered. A run has one stream per tab. Short requests, such as answering a permission, are never queued behind a hidden tab's streams.

## Stream replies

For a conversation, **Model → Limits & streaming → Stream replies** shows the assistant's reply while the model writes it, instead of only when it is complete. Choose:

- **Gateway default** (the default): the gateway operator's setting decides. When the gateway reports it, the option reads **Gateway default (on)** or **Gateway default (off)**.
- **On** or **Off**: your choice for every new turn, whatever the gateway default.

The choice is remembered in this browser for your account and applies to the next turn. It is sent as `_runtime.stream` (`true` for On, `false` for Off, nothing for Gateway default); no other run setting changes. Off is always sent, so a gateway whose default is on never streams your replies against your choice.

Messages use the shared chat look of AbstractUIC, the same as the web Assistant: a compact card with the speaker's name, the time and the copy and read-aloud buttons. While the run works on a reply, three dots rise in turn where the reply will appear; they stop when the run waits for you, is paused or ends.

While a reply streams, a live assistant bubble grows as text arrives (redrawn a few times per second); a sub-agent's live reply is labelled with its step. Images in assistant messages load only from this app's own address, such as files in the conversation's workspace; other images appear as links. When the model call ends, the complete message replaces the live text. If the call fails or is cancelled, the bubble becomes a short note saying so. If the connection drops, the live text disappears and comes back from the gateway when the page reconnects; nothing is shown twice. When the gateway runs a call without streaming (for example a call that must return structured output), the transcript shows a one-line note saying why, and the reply appears when it is complete.

The setting is available only when the gateway advertises live replies. Otherwise it stays visible but disabled, with the reason ("not supported by this gateway", or why the gateway's capabilities could not be read), and replies appear when they are complete. If you had chosen On, the conversation also shows one note: "Streaming is on in your settings but this gateway does not support live replies".

If the gateway sends a live update the app cannot read, the transcript shows one note for that model call, the update is skipped, and the run keeps going: the complete reply still arrives.

## Iteration limit

**Model → Limits & streaming → Iteration limit** caps how many steps the agent may take before it stops. Empty, it names what applies: **Gateway default (N)** when the gateway reports its iteration default (AbstractGateway 0.21.0), **Workflow default** when it reports none and always for an automation, whose scheduled runs never use the gateway default, and plain **Gateway default** on an older gateway. A value that is not a whole number of 1 or more says so; past 200 a warning line shows, never a refusal; **Use default** clears it. A set value is sent as `input_data._limits.max_iterations`. After a start the field says which limit that run got ("Last run: 12 iterations (gateway default).").

## Running and supervising work

For an agent, type a task and press Enter; Shift+Enter inserts a newline. For a structured workflow, configure its required inputs and select **Run workflow**. Text, structured JSON results, and workflow messages appear in the transcript.

Until AbstractCode has what a message needs, a window over the page says what it is reading: your workflows, tools and workspace policy, then (for a new conversation) your account's default workflow, the conversation you opened and the selected workflow's inputs. Nothing behind it can be typed into, sent or reached with a keyboard shortcut; it closes once its reads have answered or failed, and on a computer with a mouse the message box then has the focus. It covers the first load after each sign-in; a refresh of the lists never brings it back and keeps the previous answers in use until the new ones land. After five seconds it says "The gateway is taking longer than usual to answer." and offers **Retry**, **Connection settings** and **Disconnect**, and **New conversation** when it is waiting for the conversation you opened. While it waits for the first reads it then also names the ones without an answer ("Not answered yet: Tools, Capabilities.") and says when they were started again ("Asked 3 times."). After 20 seconds without an answer it says the gateway has not answered yet and also offers **Continue anyway**; the read goes on and its answer is used when it lands. When a read a message cannot go without fails (your workflows, the workspace policy, your tools when you have tool choices, the list your workflow is in, your account's default workflow for a new conversation, the conversation you opened), the window names it in the gateway's words. An error for want of an answer is asked again by itself (after 2, 4 and 8 seconds, then every 15 seconds; only the part that failed, never while the tab is hidden); a refusal such as 403 or 404 only when you press **Retry**, which asks at once without reloading the page. **Continue anyway** closes the window until you sign in again, whatever it was waiting for: a read that has not answered then counts as failed, the app stays usable, and while something a message needs is missing, **Send** waits and the message box says what, with **Retry**. The other reads (capabilities, model defaults, shared workflows, this app's workflow list) do not hold the window when they fail: a message goes as it would after that failure (for example without live replies when the capabilities could not be read, even with **Stream replies** on). Their errors appear under **Some gateway information could not be loaded** (this app's workflow list says its own next to the workflow picker; a shared catalog the gateway does not serve is not an error). The workflow a message must use is never replaced by the gateway default because its list got no answer. Later, a short wait (another conversation's last turn, another workflow's inputs) also holds **Send**, with a small ring and what is being read next to the message box; typing goes on. A message started while the app waits (a queued turn, the microphone, Run workflow) is sent only in the conversation it was written in; **Stop** or the note's **Cancel** cancels it and puts its words back in the box (it is not shown **Not sent**), and text you type meanwhile stays in the box; if it still cannot go once the wait is over, it is shown **Not sent** with the reason and **Retry**. If you opened another conversation meanwhile, it is not sent: a note quotes the whole message until you dismiss it or sign out, with **Copy** and **Put in the message box**. Signing out cancels a waiting message and keeps nothing of it. When a refresh gets no answer, what was shown stays, your chosen workflow included.

To bring an entity into the conversation (AbstractGateway 0.21.0), type `@` and pick it from the list of entities your account can see; it becomes a chip. The list starts with the conversation's agent, under its workflow name. With entity chips only, the agent stays out of the message: your words are kept as a turn of the conversation, no agent reply starts and no working dots show. Pick the agent too and your message starts its turn as usual: the agent answers only the part meant for it, or says nothing. Then each picked entity answers in turn, in the order you picked them: while its answer is on its way, a bubble at the end of the conversation shows its name, "answering" and moving dots, and the answer takes its place once the current reply has ended, under its name, its orb and an "entity" tag. Your words show once before the answers; the agent's replies carry its workflow name and an "agent" tag. A refused mention's bubble goes at once and the refusal is said above the message box. If an entity cannot answer, the message goes back into the box with only the entities that did not answer: send it again unchanged to ask only those. In the message you sent, a named entity shows as a chip, with its card on hover (its orb, its name and what it is doing now); a turn reopened later shows the plain words. See [Mentioning an entity](getting-started.md#mentioning-an-entity) for every case.

Answer questions in their dedicated cards. A tool approval shows what the tool will do (the full arguments are under **Review full tool arguments (JSON)**) and offers three choices: **Deny** refuses the request; **Allow** allows that tool for the rest of this conversation; **Allow All** allows every tool for the rest of this conversation. Both allows are stored on the gateway for this session only (AbstractGateway 0.16.0 or later, `capabilities.session_tool_policy`), so later calls run without asking in every client of the conversation; they never change your tool settings in Agent → Tools. On a gateway without the session tool policy, Allow covers the request shown and the card says so. Gateway and workflow policy determine which operations need a decision. Saving the allow before it answers has no time limit: a pending permission is a durable wait, so the card shows "Allowing…" for as long as the gateway takes, and shows a failure line with the reason (and Try again) only when the gateway or the network really refuses.

An event-driven workflow stays attached while waiting for its trigger. Its wait card can also submit an explicit JSON event through the gateway's durable command path. Messages and status updates emitted by workflow nodes are replayable. See the [UI event contract](ui_events.md).

Use **Pause**, **Resume**, **Conclude**, or **Stop** to supervise an active run. Commands are requests, not optimistic lifecycle changes: the display follows confirmed gateway state. Guidance is consumed at supported workflow boundaries. **Queue next turn** keeps a local queue for this conversation. With **Run queued turns** on, each queued turn starts when the current run ends; off, the turns wait (**Run next** starts one). A failure or cancellation switches the queue off for explicit review. Switching conversations or signing out clears it. Unsent drafts and queued turns do not survive reload.

## Automations

The **Automations** section of the sidebar lists the gateway's automations —
the same ones the Assistant, the Observer and the terminal show — as cards,
except AbstractNote's own automations ("Process my notes", "Reflect on my notes",
"Consolidate my notes": those whose workflow is in the `abstractnote` bundle), which
are Notes' background work and are left out of the list and of its `Paused · N` and
`Archived · N` counts (the Conversations `Archived · N` leaves Notes' sessions out the same way)
(see [Navigation panels](#navigation-panels)). **+** creates
one with its own workflow picker, initially set to the conversation's workflow. Selecting one opens its page (see
[Automation page](#automation-page)): the header card (state, **Active**, **Run now** or **Stop current**, **Edit**,
**Details**, **Archive…** and the parameters as chips, behind **Controls** when the window is short), this app's line
with the folder and the workspaces, then the runs as a chat with their questions and approvals. **Discuss this run**
opens the fork as a conversation here. See [Automations](automations.md).

The number next to the **Automations** title counts the questions and approvals waiting on you
and the new results: the new results are the sum of the counts the cards show, on every gateway. On a gateway that
has `me/waits` (AbstractGateway 0.30.0 and later) the app reads the waiting questions and approvals from it
at load and does not download the event history; with an older gateway it reads the history as
before. When the gateway's capabilities cannot be read (the read fails, or never answers and you
chose Continue anyway), the section says so with **Retry**, and still lists the automations if the
gateway answers their list.

## Workspaces and authorization

The gateway owns the workspaces, tool availability and approval enforcement, on three levels (the kit `WorkspaceChooser` shows each with the same words as the console, Flow, Observer and the AbstractAssistant):

- **The gateway** (the admin): the *eligible* workspaces — a posture, **Deny everything, allow listed workspaces** or **Allow everything, refuse listed workspaces** (everything else at one default mode), and workspaces each capped at **Read & write**, **Read-only** or **Refused**. Nobody below can reach outside it or raise a cap.
- **Your default** (**My default workspaces**, under the panel): your own subset among the eligible workspaces, with the same two postures and modes; **Follow the gateway policy** = exactly what the gateway allows. Each change is one `PUT /api/gateway/workspace/policy/me`.
- **This conversation** (the **Workspace** panel): the workspaces this conversation uses, starting from your default. Each change is one `PUT /api/gateway/sessions/{session_id}/workspaces`; the gateway stores the choice on the session, so every app opening the conversation sees it. **Use my default** goes back to your default.

The panel shows, top to bottom: the gateway's line ("Gateway: Allow everything, refuse listed workspaces (rw) · /archive (ro)"), **Use my default**, the posture, each workspace with Read & write / Read-only / Refused and a remove button (a mode above the gateway's cap is disabled, with the tooltip "The gateway allows this workspace read-only"), **Add a workspace path**, and the effective line, verbatim from the gateway (for example "Deny everything, allow listed workspaces · /Users/me/Pictures (rw) · /Users/me/Documents (ro)"). There is no Save button. A change the gateway refuses (a path outside the eligible workspaces, a mode above a cap) shows the gateway's sentence with "Not saved." and nothing changes.

Each conversation also has its private workspace (**Current workspace session-…** at the top of the panel): created by the gateway, always Read & write, where relative paths are written.

An automation keeps its own workspaces in its definition (`input_data.workspace`, the same `{posture, default_mode, folders}` a one-off run sends, saved as a new revision); what they mean is the gateway's answer for them (`POST /api/gateway/workspace/effective/me`). Until you change them the automation uses your default (**Use my default** returns to that). Conversation turns send no workspace list: the gateway applies this conversation's workspaces (else your default, else the gateway's) at every run start and refuses anything outside the eligible workspaces. Continuing an agent conversation restores its gateway-returned workspace instead of silently creating a different one.

Shared workflow restoration uses the gateway's verified public selection: registry scope, bundle ID, version, and flow ID. When the version a conversation recorded is no longer available but the same workflow is loaded in another version, the conversation continues with the loaded version (from the other registry, the shared catalog or the private one, when only that copy is left) and a line above it says so ("This conversation started with a version of … that is no longer available. It continues with the version available now, so its next answers may differ."). Only when the workflow itself is gone is the next turn refused: "The workflow this conversation used is no longer available, so it cannot be continued here. Start a new conversation to keep working."

A turn sends exactly what you attached to it. Reopening a conversation restores its workflow fields (its request text, tool choices, limits) into the form, never a run's context, attachments or media; switching to another conversation or starting a new one resets the form to the workflow's defaults, so nothing from one conversation rides into the first turn of another.

Credentials are exchanged through the app server for HttpOnly session cookies. Gateway requests stay same-origin and mutations include the app's CSRF token. Appearance and non-secret settings may be saved locally; transcripts and run state are loaded from the gateway.

## Optional voice

When the gateway advertises configured speech capabilities, the composer offers dictation, from the first message of a new conversation on, and each reply has a speaker button. The microphone is press to talk, like Space in the terminal client: hold it (or Space/Enter while it is focused) while you speak, and release to send what you said, after anything already typed. A quick tap records nothing and reminds you to hold. When the gateway refuses it, it is your message marked **Not sent** with **Retry**, like a typed one; when it cannot be sent now (another message is being sent, or a run you cannot add to) the words go to the message box; said while the workspace is being read, it waits for it (see [Running and supervising work](#running-and-supervising-work)). While it works the composer shows "Recording… 3 s", then "Transcribing… 12 s · faster-whisper / large-v3" (the route: your override, else the gateway default). A recording that is too short, silent or fails says so in a sentence. Transcription speed is the route's: faster-whisper large-v3 runs on the CPU of a Mac (about 25 s for a 4 s sentence, 9 s with the spoken language named); a smaller model such as `small` takes 1–2 s. A reply's speaker reads it aloud, with pause and resume; while a reply plays, the composer shows **Stop spoken reply**. The composer has no speaker button of its own.

Recording and playback happen in the browser; transcription and synthesis use the gateway's durable media endpoints. Microphone access requires permission and a secure context (HTTPS or localhost). No speech model runs in the browser.

## Opening the app from another computer over http

You can open AbstractCode from another computer at the gateway's plain http address, for example `http://<host>:8080/apps/code/` on your LAN or over Tailscale. Conversations, automations, files and copy buttons work there: when the browser withholds the clipboard, **Copy** uses the browser's copy command and says "Copied" or "Copy failed — select and copy". Browsers offer the microphone and camera only on https or on the computer itself, so over plain http the dictation button stays off and says: "This page is loaded over http, so voice and camera is unavailable — open it over https (for example through tailscale serve; the gateway console's Network page explains how) or on the gateway's own computer." To use voice from another computer, open the app through an https address such as `tailscale serve` or your own HTTPS reverse proxy (see [Web deployment](deployment-web.md#reverse-proxies-and-https)).

## Development and build

```bash
cd web
npm ci
npm run dev   # set the Gateway URL in the interface, or ABSTRACTCODE_GATEWAY_URL
```

Open `http://127.0.0.1:3002`. Vite and the packaged server provide the same connection and authenticated proxy routes.

```bash
npm run build
npm start -- --gateway-url http://127.0.0.1:8080
```

The build writes `web/dist/`. Serve it with the packaged server, not as a bare static site: connection/session middleware is part of the application.

## Shared chat integration

The app shell lives in `web/src/workspace/`. The reusable conversation view, wait controls, replay/stream controller, and React hook live in AbstractUIC's `@abstractframework/panel-chat` package. The controller accepts a transport; it does not own URLs, authentication, workspace policy, or browser storage. Other applications can reuse the chat inside a tab or observer without adopting Code's shell. See [architecture](architecture.md).

The terminal and browser share the gateway contract, not identical interfaces. Terminal slash commands, specialized memory/operator panels, and headless workflows remain terminal-specific. Voice depends on the gateway and browser. There is no offline execution mode.

## Differences from the terminal client

The browser client does not offer every terminal control. It does not expose review/verifier rounds, gating or prompt-cache settings, dedicated goal/entity-memory views, or GPU/resource/cache administration. Registered workflows can still implement those behaviors, but their generic input and activity surfaces are not substitutes for the specialized terminal controls.

Project instructions are not automatically read from the browser's local filesystem. Agent workflows can receive additional instructions manually; any automatic workspace discovery must happen through authorized gateway execution. Transcript export is Markdown, not the terminal's detailed/SFT JSONL export. Attachments support upload, removal, and download, but not the terminal's local-path browser. Tool permissions offer explicit per-tool choices rather than tier shortcuts. The prompt queue is not durable across reloads.

Settings keep explanations behind themed information buttons: hover for 0.2 seconds or focus the button with the keyboard. Errors and save refusals remain visible.

The **Docs assistant** shows a speaker on assistant replies when speech is configured. Click it to read the reply aloud, pause or resume. Closing the drawer stops playback.


## Avatar conversation view

Choose **Avatar** in the conversation header for a second view over the same work. Code always
opens on **Conversation**; Avatar lasts for the current visit.
The avatar shows activity and, under it, one live line: the latest thing the assistant
reports while it works, replaced as soon as something new arrives (nothing cycles). Click
it to read it in full, then **Reply to this** to answer it or **Latest** to follow again.
The findings it reports (facts or evidence it established) accumulate in a
**Findings** panel beside the avatar, or a sheet you open with **Findings** on a phone; open
one to see the results it came from. The answer appears once, as a message, with Markdown,
links, files and structured results like the conversation.
**Conversation** restores the ordinary chat and technical details. Switching views
preserves the current draft and attachments.

While work continues, type or speak naturally to guide it. **Reply to this** on the live line pins a
specific public update as context. Sending a correction makes it available to the
assistant; the assistant's later response shows whether it adopted the correction.
Questions use their displayed answer controls. Permission requests require an explicit
choice; an ordinary message or silence grants no permission.

Essential questions keep waiting. A clarification may state a two-to-five minute
answer deadline and what will happen without an answer. **Conversation cues** controls
visual and audio alerts independently for questions, permission requests and completion.
Audio alerts default off. Voice narration uses the existing voice preference;
reading history or editing a reply silences automatic narration. Talk with the composer's
microphone (talking stops a reply that is being read aloud); play or pause a reply (and the live
line) with its own play button, and stop it with the X in the composer, without stopping the task. The avatar shows the speaking pose only while the reply is audible.

Public updates require a run started in Avatar mode and a backend supporting the public
conversation protocol. Switching an already active legacy run changes its presentation;
it does not manufacture missing updates. Tool details remain available in the ordinary
view. Public updates describe the assistant's communicated conclusions, not private
reasoning, and source references establish provenance rather than proof of correctness.
