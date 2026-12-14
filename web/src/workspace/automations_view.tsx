import {
  AfModal,
  AfScheduleDialog,
  AutomationWorkflowPicker,
  CONTROL_HINTS,
  DISCUSS_LABEL,
  Icon,
  apiErrorText,
  automationControls,
  automationToolSelection,
  gatewayApiPath,
  occurrenceViews,
  withAutomationTools,
  type ApiError,
  type AutomationCommandType,
  type AutomationEditSection,
  type AutomationHeaderCardProps,
  type AutomationSummary,
  type AutomationTarget,
  type AutomationWorkflowPickerOptions,
  type DiscussResponse,
  type OccurrenceRow,
  type VoicePreferences,
} from "@abstractframework/ui-kit";
import { AutomationView, ChatSendAttempts, WorkspaceBrowser, openGatewayResource, renderAutomationText, type AutomationChatProps, type ChatUnsentCopy, type RunContextReader } from "@abstractframework/panel-chat";
/**
 * Automations in the AbstractCode web app: a sidebar section (every automation of the signed-in
 * gateway user, state as text + icon, what runs now, the next run) and, for the selected one, the
 * same automation conversation as AbstractObserver's and AbstractAssistant's: the kit's
 * `AutomationHeaderCard`, then its runs as panel-chat's `AutomationChat`, plus its folder, browsed
 * through the gateway's run-workspace routes. "New automation" is the kit's `AfScheduleDialog` with
 * the conversation's workflow as target.
 *
 * The list/rows and the page's wiring are hook-free so tests render them in any state;
 * `useAutomations` only subscribes to the controller and polls.
 */
import React, { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { LoadingStatus } from "./loading_status";
import { ArchivedFooter, ArchivedRow, PanelHeader, PausedFooter, panelIds, workspaceLabel } from "./sidebar_panels";
import { AutomationCard } from "./sidebar_cards";
import { LastNotificationLine, failedNotification } from "./last_notification";
import { copy_text } from "../lib/clipboard";

import {
  AUTOMATIONS_POLL_MS,
  AutomationsController,
  codeAutomationsClient,
  discussionNotice,
  proxyAnswerWait,
  toApiError,
  automationSections,
  type AutomationsState,
} from "./automations";
import { proxyGatewayFetch } from "./session_files";
import { useWorkspaceVoice } from "./voice_tools";
import { gatewayRequest, newId } from "./transport";
import { CodeWorkspaceFolders, codeWorkspaceRequest } from "./workspace_folders";
import { AutomationWorkspacesLine, automationWorkspace, withAutomationWorkspace } from "./automation_workspaces";
import type { RunWorkspace } from "./settings_panel";

/**
 * One controller per signed-in identity. While the person's event stream is
 * followed (`stream.following`), the list is read once and then again after
 * each automation event (`stream.epoch`, one read per burst); otherwise it is
 * polled while visible and available.
 */
export function useAutomations(
  identity: string,
  available: boolean,
  stream: { following: boolean; epoch: number; staleAtFollow?: boolean } = { following: false, epoch: 0 },
): { ctl: AutomationsController; state: AutomationsState; nowMs: number } {
  const ctl = useMemo(() => new AutomationsController(codeAutomationsClient(), proxyAnswerWait(newId)), [identity]);
  const state = useSyncExternalStore(
    (fn) => ctl.subscribe(fn),
    () => ctl.state,
  );
  const [visible, setVisible] = useState(() => typeof document === "undefined" || document.visibilityState !== "hidden");
  const [nowMs, setNowMs] = useState(Date.now);
  useEffect(() => {
    if (!visible) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 60_000);
    return () => window.clearInterval(timer);
  }, [visible]);
  useEffect(() => {
    const on = () => setVisible(document.visibilityState !== "hidden");
    document.addEventListener("visibilitychange", on);
    return () => document.removeEventListener("visibilitychange", on);
  }, []);
  useEffect(() => {
    if (!identity || !available || !visible || stream.following) return;
    void ctl.refresh();
    const t = window.setInterval(() => void ctl.refresh(), AUTOMATIONS_POLL_MS);
    return () => window.clearInterval(t);
  }, [ctl, identity, available, visible, stream.following]);
  // The epoch the stream's first catch-up ended on, when the list had already been read (or was being
  // read) by then: that catch-up replays the history up to now, which the list already shows, so only a
  // move past it reads the list again (reading it again re-read the list on every load, one more full
  // computation on the gateway). Unless the list may miss an event (`staleAtFollow`, me_events.ts
  // listStaleAtFollow: the stream went past its start position, or that position is not known): it is
  // read once more (as useRefreshOnEvents does).
  const baseline = useRef<{ ctl: AutomationsController; epoch: number } | null>(null);
  useEffect(() => {
    if (!stream.following) baseline.current = null;
  }, [stream.following]);
  useEffect(() => {
    if (!identity || !available || !stream.following) return;
    const before = baseline.current && baseline.current.ctl === ctl ? { ...baseline.current } : null;
    let delay = 500;
    if (!baseline.current || baseline.current.ctl !== ctl) {
      const read = ctl.state.loaded || ctl.state.loading;
      baseline.current = { ctl, epoch: stream.epoch };
      if (read && !stream.staleAtFollow) return;
      delay = 0;
    } else if (stream.epoch <= baseline.current.epoch) return;
    else baseline.current.epoch = stream.epoch;
    let fired = false;
    const t = window.setTimeout(() => {
      fired = true;
      void ctl.refresh();
    }, delay);
    return () => {
      window.clearTimeout(t);
      // A read cut short is asked again by the next run of this effect.
      if (!fired) baseline.current = before;
    };
  }, [ctl, identity, available, stream.following, stream.epoch]);
  return { ctl, state, nowMs };
}

/** The badge's words: "1 waiting for you · 2 new" (the terminal's chip). */
export function attentionBadgeTitle(needsYou: number, newResults: number): string {
  const parts: string[] = [];
  if (needsYou) parts.push(`${needsYou} waiting for you`);
  if (newResults) parts.push(`${newResults} new`);
  return parts.join(" · ");
}

function ErrorLine({ error }: { error: ApiError | null }): React.ReactElement | null {
  if (!error) return null;
  const t = apiErrorText(error);
  return (
    <p className="code-inline-error" role="alert" data-code={error.code}>
      <strong>{t.title}</strong> {t.detail}
    </p>
  );
}

/** The sidebar section: rows + New automation + the `Archived · N` footer (hook-free). */
export function AutomationsSection(props: {
  state: AutomationsState;
  available: { available: boolean; reason: string };
  discovering?: boolean;
  /**
   * The capabilities read failed or did not answer (automationsAccess "unknown"): the reason is
   * `available.reason`, said with Retry (it reads the capabilities and the list again).
   */
  onRetryAccess?(): void;
  createDisabled?: boolean;
  selectedId: string;
  onSelect(id: string): void;
  onNew(): void;
  onRefresh(): void;
  /** The `Archived · N` footer: open state (remembered by the host) and its toggle. */
  archivedOpen?: boolean;
  onToggleArchived?(): void;
  /** Unarchive one automation (the gateway's `automation.unarchive`). */
  onUnarchive?(s: AutomationSummary): void;
  /** The `Paused · N` section (ADR 0048): open state (closed at first) and its toggle. */
  pausedOpen?: boolean;
  onTogglePaused?(): void;
  /** Archive confirmation is owned by the host card. */
  onArchive?(s: AutomationSummary): Promise<unknown>;
  nowMs?: number;
  /** From the person's event stream (backlog 1047): replaces the list's sum when given. */
  attention?: { needsYou: number; newResults: number } | null;
  /** Collapsible panel (sidebar_panels.tsx): open by default. */
  open?: boolean;
  onToggle?(): void;
}): React.ReactElement {
  const open = props.open ?? true;
  const ids = panelIds("automations");
  const st = props.state;
  const { main: rows, paused } = automationSections(st.items);
  const archived = st.archived ?? [];
  const attention = props.attention;
  const waiting = attention
    ? attention.needsYou + attention.newResults
    : st.items.reduce((n, s) => n + s.attention.pending_waits + s.attention.unseen_count, 0);
  const waitingTitle = attention ? attentionBadgeTitle(attention.needsYou, attention.newResults) : `${waiting} waiting`;
  return (
    <section
      className="code-panel code-automations"
      aria-label="Automations"
      data-open={open ? "true" : "false"}
    >
      <PanelHeader
        panel="automations"
        open={open}
        onToggle={() => props.onToggle?.()}
        label={<>Automations{waiting ? <span className="code-auto-badge" data-field="attention-total" title={waitingTitle} aria-label={waitingTitle}>{waiting}</span> : null}</>}
        actions={<span className="code-auto-actions">
          <button className="code-icon-button" aria-label="New automation" title="New automation (choose a workflow and schedule)" disabled={!props.available.available || props.createDisabled} onClick={props.onNew}>
            <Icon name="plus" size={13} />
          </button>
          <button className="code-icon-button" aria-label="Refresh automations" disabled={!props.available.available || st.loading} onClick={props.onRefresh}>
            <Icon name="refresh" size={13} />
          </button>
        </span>}
      />
      <div className="code-auto-rows" id={ids.region} role="region" aria-labelledby={ids.toggle} hidden={!open}>
        {!props.discovering && !props.available.available ? (
          <p className="code-history-empty" role="note" data-unavailable={props.onRetryAccess ? "unknown" : "true"}>
            {props.available.reason}
            {props.onRetryAccess ? (
              <>
                {" "}
                <button type="button" onClick={props.onRetryAccess}>Retry</button>
              </>
            ) : null}
          </p>
        ) : null}
        <ErrorLine error={st.listError} />
        {!st.loaded && (props.discovering || ((props.available.available || props.onRetryAccess) && st.loading)) ? <LoadingStatus>Loading automations…</LoadingStatus> : null}
        {props.available.available && st.loaded && !st.listError && !st.items.length ? (
          <p className="code-history-empty">No automations yet. + lets you choose a workflow and schedule.</p>
        ) : null}
        {rows.map((s) => (
          <React.Fragment key={s.automation_id}>
            <AutomationCard
              summary={s}
              selected={props.selectedId === s.automation_id}
              busy={st.busy}
              nowMs={props.nowMs ?? Date.now()}
              onSelect={() => props.onSelect(s.automation_id)}
              onArchive={props.onArchive ? () => props.onArchive!(s) : undefined}
            />
            {st.rowError?.automationId === s.automation_id ? <ErrorLine error={st.rowError.error} /> : null}
          </React.Fragment>
        ))}
        <PausedFooter count={paused.length ? st.pausedCount ?? paused.length : 0} open={props.pausedOpen === true} onToggle={() => props.onTogglePaused?.()}>
          {paused.map((s) => (
            <li key={s.automation_id} className="code-paused-row">
              <AutomationCard
                summary={s}
                selected={props.selectedId === s.automation_id}
                busy={st.busy}
                nowMs={props.nowMs ?? Date.now()}
                onSelect={() => props.onSelect(s.automation_id)}
                onArchive={props.onArchive ? () => props.onArchive!(s) : undefined}
              />
              {st.rowError?.automationId === s.automation_id ? <ErrorLine error={st.rowError.error} /> : null}
            </li>
          ))}
        </PausedFooter>
        <ArchivedFooter list="automations" count={st.archivedCount} open={props.archivedOpen === true} onToggle={() => props.onToggleArchived?.()}>
          {st.archived === null ? <li><LoadingStatus>Loading archived automations…</LoadingStatus></li> : null}
          {archived.map((s) => (
            <ArchivedRow
              key={s.automation_id}
              id={s.automation_id}
              title={s.title}
              busy={st.busy}
              error={st.rowError?.automationId === s.automation_id ? apiErrorText(st.rowError.error).title : undefined}
              onOpen={() => props.onSelect(s.automation_id)}
              onUnarchive={() => props.onUnarchive?.(s)}
            />
          ))}
        </ArchivedFooter>
      </div>
    </section>
  );
}

export type AutomationHost = {
  /** Open a gateway session as this app's conversation (a started discussion, a run). */
  openConversation(sessionId: string, runId: string, notice?: string): void;
  /** Open an occurrence run as a conversation (its session is read from the gateway). */
  openRun(runId: string): void;
};

/**
 * The header card's props for the selected automation (null when nothing is open). Edit is this
 * app's Workflow panel (its form, its revision): the card's Edit button and its chips open it, never
 * the card's own dialog.
 */
export function automationHeaderProps(ctl: AutomationsController, onEdit: (automationId: string, section?: AutomationEditSection) => void): AutomationHeaderCardProps | null {
  const d = ctl.state.detail;
  if (!d) return null;
  const id = d.automationId;
  return {
    summary: d.summary,
    ...(d.definition ? { definition: d.definition } : {}),
    occurrences: d.occurrences,
    triggerSources: ctl.state.triggerSources,
    busy: ctl.state.busy,
    previewSchedule: ctl.previewSchedule,
    ...(ctl.state.error ? { error: ctl.state.error } : {}),
    // The card mints one id per user action and reuses it on a transport retry: forwarded, so the
    // gateway answers the retry idempotently.
    onRevise: (changes, expected, meta) => ctl.revise(id, changes, expected, meta?.command_id),
    onCommand: (type, _payload, meta) => ctl.command(id, type as AutomationCommandType, meta?.command_id),
    emailStatus: ctl.state.emailStatus,
    editOpen: false,
    onEditOpenChange: (open, section) => {
      if (open) onEdit(id, section);
    },
    renderText: renderAutomationText,
  };
}

/**
 * The flow's name for a person (the header card's Flow chip): the listed workflow whose
 * `bundle@version:flow` is the target's `workflow_id`, else the same bundle and flow; undefined when
 * the list does not have it (no Flow chip then; the id stays under Details).
 */
export function workflowNameOf(workflowId: string | null | undefined, workflows: ReadonlyArray<{ name?: string; bundleId?: string; bundleVersion?: string; flowId: string }>): string | undefined {
  const id = String(workflowId || "").trim();
  const at = id.indexOf("@");
  const colon = id.lastIndexOf(":");
  if (at <= 0 || colon <= at) return undefined;
  const bundle = id.slice(0, at);
  const version = id.slice(at + 1, colon);
  const flow = id.slice(colon + 1);
  const exact = workflows.find((w) => w.bundleId === bundle && w.bundleVersion === version && w.flowId === flow);
  return (exact ?? workflows.find((w) => w.bundleId === bundle && w.flowId === flow))?.name || undefined;
}

/** What a run was given (the task footer's Context), read through this app's proxy. */
const RUN_CONTEXT: RunContextReader = {
  input_data: (runId) => gatewayRequest(gatewayApiPath(`runs/${encodeURIComponent(runId)}/input_data`)),
  run: (runId) => gatewayRequest(gatewayApiPath(`runs/${encodeURIComponent(runId)}`)),
};

/**
 * Starts a discussion of run #index and opens it as this app's conversation, in place. `requestId`:
 * the same for a retry of the same request, so the gateway answers it once.
 */
export function discussRun(ctl: AutomationsController, host: AutomationHost, id: string, index: number, prompt: string, requestId?: string): Promise<DiscussResponse> {
  return ctl.discuss(id, index, prompt, requestId).then((r) => {
    host.openConversation(r.session_id, r.run_id, discussionNotice(index, r));
    return r;
  });
}

/**
 * The runs as the shared chat thread (panel-chat `AutomationChat`), wired to this app; null when
 * nothing is open. "Talk about its latest run" (`onTalk`) and the earlier pages are the page's own.
 */
export function automationChatProps(ctl: AutomationsController): Omit<AutomationChatProps, "onTalk" | "onLoadEarlier"> & { canLoadEarlier: boolean } | null {
  const d = ctl.state.detail;
  if (!d) return null;
  const id = d.automationId;
  return {
    summary: d.summary,
    occurrences: d.occurrences,
    fetchGateway: proxyGatewayFetch,
    readRunContext: RUN_CONTEXT,
    onAnswerWait: (runId, waitKey, payload) => ctl.answerWait(runId, waitKey, payload as Record<string, any>),
    onSeen: (cursor) => ctl.seen(id, cursor),
    canLoadEarlier: Boolean(d.nextCursor),
  };
}

const chatRest = ({ canLoadEarlier: _more, ...rest }: NonNullable<ReturnType<typeof automationChatProps>>) => rest;

/** Re-list the folder whenever a run starts, moves or finishes (its files change then). */
export function folderRefreshKey(s: { occurrence_count: number; last_occurrence?: { index: number; status: string; finished_at?: string }; current_occurrence?: { index: number; status: string } | null }): string {
  const last = s.last_occurrence;
  const cur = s.current_occurrence;
  return [s.occurrence_count, last ? `${last.index}:${last.status}:${last.finished_at ?? ""}` : "", cur ? `${cur.index}:${cur.status}` : ""].join("|");
}

/** The folder pane's title: the automation's own folder, or one run's. */
export function folderTitle(automationId: string, runId: string, occurrences: Array<{ run_id: string; index: number }>): string {
  if (runId === automationId) return "Automation folder";
  const row = occurrences.find((o) => o.run_id === runId);
  return row ? `Run #${row.index} folder` : "Run folder";
}

const runLine = (row: Pick<OccurrenceRow, "index">) => `Run #${row.index}`;

/**
 * This app's actions on one run, in its task's footer (`AutomationChat` `renderRunActions`):
 * Discuss this run, its folder, the run as a conversation, its ledger. Hook-free.
 */
export function AutomationRunActions(props: {
  row: OccurrenceRow;
  /** The automation allows a discussion now (the kit's `discuss` control). */
  discussEnabled: boolean;
  onDiscuss(index: number): void;
  /** Shows the run's folder; absent = no folder button (the gateway serves no folder for it, or the pane cannot be shown). */
  onBrowse?(runId: string): void;
  onOpenRun(runId: string): void;
  onOpenLedger(row: OccurrenceRow): void;
}): React.ReactElement {
  const { row } = props;
  const finished = occurrenceViews([row])[0]?.canDiscuss === true;
  const discussWhy = !props.discussEnabled ? "Not available now." : !finished ? "Available once this run finishes." : "";
  return (
    <>
      <button
        type="button"
        className="pc-auto-foot__action"
        data-action="discuss"
        disabled={Boolean(discussWhy)}
        title={discussWhy ? `${discussWhy}\n${CONTROL_HINTS.discuss}` : CONTROL_HINTS.discuss}
        aria-label={`${DISCUSS_LABEL} · ${runLine(row)}`}
        onClick={() => props.onDiscuss(row.index)}
      >
        {DISCUSS_LABEL}
      </button>
      {row.workspace_url && props.onBrowse ? (
        <button type="button" className="pc-auto-foot__action" data-action="open-workspace" title="Browse this run's folder" aria-label={`Files · ${runLine(row)}`} onClick={() => props.onBrowse?.(row.run_id)}>
          Files
        </button>
      ) : null}
      <button type="button" className="pc-auto-foot__action" data-action="open-run" title="Open this run as a conversation" aria-label={`Open run · ${runLine(row)}`} onClick={() => props.onOpenRun(row.run_id)}>
        Open run
      </button>
      <button type="button" className="pc-auto-foot__action" data-action="open-ledger-json" title="The run's ledger as JSON, in a new tab" aria-label={`Ledger · ${runLine(row)}`} onClick={() => props.onOpenLedger(row)}>
        Ledger
      </button>
    </>
  );
}

/**
 * "Discuss this run": the first message of a new conversation forked at run #index (the kit's
 * modal). It starts once the person writes it; a refusal stays in the dialog with the words.
 */
export function DiscussRunDialog(props: { index: number | null; busy: boolean; onClose(): void; onStart(index: number, prompt: string, requestId: string): Promise<unknown> }): React.ReactElement | null {
  const [prompt, setPrompt] = useState("");
  const [error, setError] = useState<ApiError | null>(null);
  const [starting, setStarting] = useState(false);
  // One request id per request (run and words): a retry after a refusal or a lost answer reuses it.
  const request = useRef({ key: "", id: "" });
  useEffect(() => {
    setPrompt("");
    setError(null);
  }, [props.index]);
  const index = props.index;
  if (index === null) return null;
  const start = () => {
    const text = prompt.trim();
    if (!text || starting) return;
    const key = `${index}:${text}`;
    if (request.current.key !== key) request.current = { key, id: newId() };
    setStarting(true);
    setError(null);
    props.onStart(index, text, request.current.id).then(
      () => {
        request.current = { key: "", id: "" };
        props.onClose();
      },
      (e) => setError(toApiError(e)),
    ).finally(() => setStarting(false));
  };
  const why = error ? apiErrorText(error) : null;
  return (
    <AfModal
      open
      onClose={props.onClose}
      size="narrow"
      className="code-discuss-dialog"
      title={`${DISCUSS_LABEL} · Run #${index}`}
      footer={
        <>
          <button type="button" className="code-subtle-button" data-action="discuss-cancel" onClick={props.onClose}>
            Cancel
          </button>
          <button type="button" className="code-primary-button" data-action="discuss-submit" disabled={!prompt.trim() || starting || props.busy} onClick={start}>
            {starting ? "Starting…" : "Start discussion"}
          </button>
        </>
      }
    >
      <p className="code-field-help">
        Starts a new conversation from run #{index} with the automation's whole history (runs 1–{index}). It works in its own folder; the automation's files can be read but not changed (by the file tools; shell commands are not sandboxed), and nothing is written back into the automation.
      </p>
      <textarea
        className="code-discuss-dialog__prompt"
        aria-label="Your message"
        placeholder="Ask about this result…"
        rows={4}
        data-af-autofocus=""
        value={prompt}
        onChange={(e) => setPrompt(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            start();
          }
        }}
      />
      {why ? (
        <p className="code-inline-error" role="alert" data-code={error?.code}>
          <strong>{why.title}</strong> {why.detail}
        </p>
      ) : null}
    </AfModal>
  );
}

/**
 * This app's facts under the header card: the failed last Email result, the automation's folder
 * (its short name, open and copy; never the full path on screen) and its Workspaces line (with the
 * icon that opens the Workspace panel). Nothing when there is none.
 */
export function AutomationFacts(props: {
  summary: AutomationSummary;
  nowMs: number;
  /** The automation's "Workspaces: <summary>" line (R13.2). */
  workspaces?: React.ReactNode;
  onEditWorkspaces?(): void;
  onOpenFolder(): void;
  /** Copies the folder's full path; resolves true when it reached the clipboard. */
  onCopyPath(path: string): Promise<boolean>;
}): React.ReactElement | null {
  const s = props.summary;
  const path = s.workspace_root || "";
  const [copied, setCopied] = useState<{ path: string; ok: boolean } | null>(null);
  useEffect(() => setCopied(null), [s.automation_id]);
  const notification = failedNotification(s);
  if (!path && !props.workspaces && !notification) return null;
  return (
    <div className="code-auto-facts" data-automation-id={s.automation_id}>
      <LastNotificationLine summary={s} nowMs={props.nowMs} className="code-auto-facts__notif" />
      {path ? (
        <div className="code-auto-facts__row" data-field="workspace">
          <span className="code-auto-facts__label">Workspace</span>
          <span className="code-auto-facts__folder">{workspaceLabel(path)}</span>
          <button type="button" className="code-icon-button" data-action="open-folder" aria-label="Open folder" title="Open folder" onClick={props.onOpenFolder}>
            <Icon name="folder" size={15} />
          </button>
          <button
            type="button"
            className="code-icon-button"
            data-action="copy-path"
            aria-label="Copy path"
            title="Copy path"
            onClick={() =>
              void props.onCopyPath(path).then(
                (ok) => setCopied({ path, ok }),
                () => setCopied({ path, ok: false }),
              )
            }
          >
            <Icon name="copy" size={15} />
          </button>
          {copied?.path === path ? (
            <span className={`code-auto-facts__result is-${copied.ok ? "ok" : "error"}`} role={copied.ok ? "status" : "alert"} data-field="copy-result">
              {copied.ok ? "Path copied." : "The browser refused the clipboard."}
            </span>
          ) : null}
        </div>
      ) : null}
      {props.workspaces ? (
        <div className="code-auto-facts__row" data-section="workspaces">
          {props.workspaces}
          {props.onEditWorkspaces ? (
            <button type="button" className="code-icon-button" data-action="edit-workspaces" aria-label="Change workspaces" title="Change workspaces" onClick={props.onEditWorkspaces}>
              <Icon name="edit" size={15} />
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

/**
 * The main area for the selected automation: panel-chat's `AutomationView`, the same automation page
 * as AbstractObserver's and AbstractAssistant's (the kit's header card and this app's facts, then the
 * runs as the page's one scroll surface, which always keep most of the height: the kit makes the
 * header one row with Controls when it would leave them less). This app adds Back, its notes, its
 * facts line, the per-run actions, the Discuss dialog and the folder dialog.
 */
export function AutomationMain(props: {
  ctl: AutomationsController;
  host: AutomationHost;
  voiceCapability?: Record<string, any>;
  voicePreferences?: VoicePreferences;
  enabled: boolean;
  onClose(): void;
  /** The header's Edit and its chips (with the chip's section): open the settings panel on this automation. */
  onEdit(automationId: string, section?: AutomationEditSection): void;
  /** Opens the rail's Workspace panel bound to this automation (its workspaces; a change saves a revision). */
  onEditWorkspaces?(automationId: string): void;
  /** The flow's name for a person (the header's Flow chip); absent = no Flow chip. */
  workflowName?: string;
  /** Earlier failed runs shown (the account's choice, shared with the conversation); hidden by default. */
  showErrors?: boolean;
  onShowErrorsChange?(show: boolean): void;
  /** The "Not sent" talk messages kept by the app (panel-chat `initialUnsent` / `onUnsentChange`, under the automation's id). */
  initialUnsent?: readonly ChatUnsentCopy[];
  onUnsentChange?(list: ChatUnsentCopy[], conversation: string): void;
  /** The talk attempts, held by the app beside the unsent messages (so a Retry after leaving the page is the same request); absent: the page's own. */
  talks?: ChatSendAttempts<number>;
  nowMs?: number;
}): React.ReactElement {
  const ctl = props.ctl;
  const st = ctl.state;
  const d = st.detail;
  const automationId = d?.automationId ?? "";
  const nowMs = props.nowMs ?? Date.now();
  // The folder dialog: the automation's own folder ("") or one run's; closed = null.
  const [folder, setFolder] = useState<{ automationId: string; runId: string } | null>(null);
  const folderRun = folder && folder.automationId === automationId && automationId ? folder.runId || automationId : "";
  const [discussAt, setDiscussAt] = useState<{ automationId: string; index: number } | null>(null);
  const [earlier, setEarlier] = useState(false);
  const [voiceError, setVoiceError] = useState("");
  // "Talk about its latest run": a Retry is the same request (the run it was written for, the first id).
  const ownTalks = useRef(new ChatSendAttempts<number>(newId));
  const talks = { current: props.talks ?? ownTalks.current };
  const voice = useWorkspaceVoice({
    scope: automationId,
    runId: props.enabled ? automationId : "",
    sessionId: automationId,
    capability: props.voiceCapability || {},
    preferences: props.voicePreferences || {},
    // Replies are read aloud here; nothing records (the composer only starts a discussion: no
    // microphone is offered there).
    onError: setVoiceError,
  });
  useEffect(() => setVoiceError(""), [automationId]);
  const header = automationHeaderProps(ctl, props.onEdit);
  const chatProps = automationChatProps(ctl);
  const messageProps: AutomationChatProps["messageProps"] = {
    ...(voice.tts_supported ? { onSpeakToggle: (message) => void voice.toggle_tts(String(message.id || message.content), message.content) } : {}),
    getSpeakState: (message) => (voice.tts_playback.key === String(message.id || message.content) ? voice.tts_playback.status : "idle"),
  };
  const discussEnabled = d ? automationControls(d.summary, d.occurrences, st.busy).discuss.enabled : false;
  const openFolder = (runId: string) => setFolder({ automationId, runId });
  const back = (
    <button className="code-subtle-button code-auto-back" onClick={props.onClose} aria-label="Back to the conversation" title="Back to the conversation">
      <Icon name="chevronRight" size={14} className="code-auto-back__icon" /> <span>Back to the conversation</span>
    </button>
  );
  const notes =
    voice.tts_playback.status !== "idle" || st.notice || voiceError ? (
      <>
        {voice.tts_playback.status !== "idle" ? (
          <button type="button" className="code-subtle-button" onClick={voice.stop_tts}>Stop spoken reply</button>
        ) : null}
        {st.notice ? (
          <p className="code-field-help" role="status">
            {st.notice}
          </p>
        ) : null}
        {voiceError ? <p className="code-inline-error" role="alert">{voiceError}</p> : null}
      </>
    ) : null;
  return (
    <main
      className="code-conversation code-automation-main"
      id="code-conversation"
      tabIndex={-1}
      aria-label="Automation"
      // A confirmation the card asks (Archive…) is always brought into view, also in the opened card.
      onClickCapture={(e) => {
        const main = e.currentTarget;
        if (!(e.target as Element | null)?.closest?.('[data-action="archive"]')) return;
        window.requestAnimationFrame(() => main.querySelector(".af-auto__confirm")?.scrollIntoView({ block: "nearest" }));
      }}
    >
      {!d || !header || !chatProps ? (
        <>
          <div className="code-auto-main-head">
            {back}
            {notes}
          </div>
          {st.error ? <ErrorLine error={st.error} /> : <LoadingStatus>Loading automation…</LoadingStatus>}
        </>
      ) : (
        <>
          <AutomationView
            className="code-automation-view"
            start={back}
            notes={notes}
            header={{ ...header, ...(props.workflowName ? { workflowName: props.workflowName } : {}), nowMs }}
            facts={
              <AutomationFacts
                summary={d.summary}
                nowMs={nowMs}
                workspaces={d.definition ? <AutomationWorkspacesLine request={codeWorkspaceRequest} connected={props.enabled} value={automationWorkspace(d.definition)} refreshKey={d.summary.revision ?? ""} /> : null}
                onEditWorkspaces={props.onEditWorkspaces ? () => props.onEditWorkspaces?.(d.automationId) : undefined}
                onOpenFolder={() => openFolder("")}
                onCopyPath={copy_text}
              />
            }
            chat={{
              ...chatRest(chatProps),
              ...(chatProps.canLoadEarlier
                ? {
                    onLoadEarlier: () => {
                      setEarlier(true);
                      void ctl.loadMore().finally(() => setEarlier(false));
                    },
                    loadingEarlier: earlier,
                  }
                : {}),
              onTalk: (text, index) => {
                const first = talks.current.attempt(d.automationId, text, index);
                return discussRun(ctl, props.host, d.automationId, first.data, text, first.requestId).then((r) => {
                  talks.current.done(first.key);
                  return r;
                });
              },
              ...(props.initialUnsent ? { initialUnsent: props.initialUnsent } : {}),
              onUnsentChange: (list, conversation) => {
                // A talk message that left the list (deleted, put back in the box) lets go of its attempt.
                talks.current.retain((key) => JSON.parse(key)[0] !== conversation || list.some((c) => ChatSendAttempts.keyOf(conversation, c.text) === key));
                props.onUnsentChange?.(list, conversation);
              },
              nowMs,
              messageProps,
              showErrors: props.showErrors === true,
              ...(props.onShowErrorsChange ? { onShowErrorsChange: props.onShowErrorsChange } : {}),
              renderRunActions: (row) => (
                <AutomationRunActions
                  row={row}
                  discussEnabled={discussEnabled}
                  onDiscuss={(index) => setDiscussAt({ automationId: d.automationId, index })}
                  {...(props.enabled ? { onBrowse: openFolder } : {})}
                  onOpenRun={props.host.openRun}
                  onOpenLedger={(r) => void openGatewayResource(proxyGatewayFetch, r.ledger_url, { name: `run-${r.run_id}-ledger.json` }).catch((e) => ctl.reportError(e))}
                />
              ),
            }}
          />
          {props.enabled && folderRun ? (
            <AfModal open size="wide" className="code-auto-folder-dialog" title={folderTitle(d.automationId, folderRun, d.occurrences)} onClose={() => setFolder(null)}>
              <WorkspaceBrowser
                className="code-auto-folder"
                fetchGateway={proxyGatewayFetch}
                runId={folderRun}
                title={folderTitle(d.automationId, folderRun, d.occurrences)}
                refreshKey={folderRefreshKey(d.summary)}
              />
            </AfModal>
          ) : null}
          <DiscussRunDialog
            index={discussAt?.automationId === d.automationId ? discussAt.index : null}
            busy={st.busy}
            onClose={() => setDiscussAt(null)}
            onStart={(index, prompt, requestId) => discussRun(ctl, props.host, d.automationId, index, prompt, requestId)}
          />
        </>
      )}
    </main>
  );
}

/** "New automation": the kit dialog with the conversation's workflow as target. */
export function NewAutomationDialog(props: {
  open: boolean;
  onClose(): void;
  target: AutomationTarget | null;
  buildInput?(prompt: string, target?: AutomationTarget): Record<string, any> | Promise<Record<string, any>>;
  workflowPickerOptions?: AutomationWorkflowPickerOptions;
  availableTools?: string[];
  initialTools?: string[] | null;
  workflowLabel: string;
  initialPrompt: string;
  ctl: AutomationsController;
  onCreated(id: string): void;
  /** Opens the gateway console's My email ("Email isn't set up — open My email"). */
  onOpenMyEmail?: () => void;
  /** Opens Settings → Workflow, where the account's time zone is chosen (the dialog only shows it). */
  onOpenPreferences?: () => void;
  /** Signed in to the gateway (the Workspaces section reads the gateway's dry run). */
  connected?: boolean;
}): React.ReactElement | null {
  const [error, setError] = useState<ApiError | undefined>();
  // Workspaces (R13.2): this new automation's own workspaces; null = "Use my default".
  const [workspace, setWorkspace] = useState<RunWorkspace | null>(null);
  useEffect(() => { if (!props.open) setWorkspace(null); }, [props.open]);
  const [preparing, setPreparing] = useState(false);
  const submitting = useRef(false);
  const [chosenTarget, setChosenTarget] = useState<AutomationTarget>();
  useEffect(() => { if (!props.open) setChosenTarget(undefined); }, [props.open]);
  useEffect(() => {
    if (!props.open) return;
    setError(undefined);
    // Fresh email status each time the dialog opens (the user may have just connected their mailbox).
    void props.ctl.loadEmailStatus();
  }, [props.open]);
  return (
    <AfScheduleDialog
      open={props.open}
      onClose={props.onClose}
      target={chosenTarget || props.target}
      availableTools={props.availableTools}
      initialTools={chosenTarget ? null : props.initialTools}
      workflowPicker={
        props.workflowPickerOptions && (chosenTarget || props.target) ? <AutomationWorkflowPicker
          target={(chosenTarget || props.target)!} options={props.workflowPickerOptions} onChange={setChosenTarget} /> : <p className="code-field-help" data-field="target">
          {props.target ? `Initially uses ${props.workflowLabel}. Choose the workflow in this form.` : "Choose a workflow in Agent first."}
        </p>
      }
      initialPrompt={props.initialPrompt}
      workspaces={<CodeWorkspaceFolders connected={props.connected !== false} automation={{ value: workspace, onChange: setWorkspace }} idPrefix="code-new-automation-workspace" />}
      emailStatus={props.ctl.state.emailStatus}
      onOpenMyEmail={props.onOpenMyEmail}
      previewSchedule={props.ctl.previewSchedule}
      onOpenPreferences={props.onOpenPreferences}
      busy={props.ctl.state.busy || preparing}
      error={error}
      onSubmit={async (body) => {
        if (submitting.current) return;
        submitting.current = true;
        setPreparing(true);
        try {
          const built = await props.buildInput?.(String(body.target.input_data?.prompt || ""), chosenTarget);
          const tooled = built && props.availableTools !== undefined ? withAutomationTools(built, automationToolSelection(body.target.input_data)) : built;
          // The Workspaces section's value rides the definition (target.input_data.workspace).
          const input = withAutomationWorkspace(tooled || body.target.input_data, workspace);
          const created = await props.ctl.create({ ...body, target: { ...body.target, input_data: input } });
          props.onCreated(created.automation_id);
          props.onClose();
          return created;
        } catch (e) {
          setError(toApiError(e));
          throw e;
        } finally {
          submitting.current = false;
          setPreparing(false);
        }
      }}
    />
  );
}
