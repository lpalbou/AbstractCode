/**
 * Automations in AbstractCode (web) — the rules and the page controller.
 *
 * AbstractCode executes nothing: every action is a gateway route
 * (`api/gateway/automations…`), reached through the ui-kit client
 * (`createAutomationsClient`) over the app's authenticated proxy. The
 * presentation rules the other clients share (cadence labels, controls,
 * occurrence chat pairs, error text, the create body) come from the kit;
 * this module owns what is AbstractCode's own:
 *
 * - the client over the proxy (same-origin, CSRF header on mutations);
 * - the create target from the toolbar's workflow choice (the gateway
 *   default agent as `@default` + interface);
 * - the list rows (state as text + icon, what runs NOW only from
 *   `current_occurrence`, the NEXT run only from the gateway's served
 *   `next_run_at` / `next_run_local` via the kit's `nextRunLabel` — round 16:
 *   this app never computes when an automation runs next);
 * - the page controller (full-page polling, commands, discuss, seen, waits).
 *
 * Structure only: nothing here reads model prose.
 */
import { gatewayApiPath } from "@abstractframework/ui-kit";
import {
  activeToggleCommand,
  CONTROL_COMMANDS,
  attentionLabel,
  automationControls,
  createAutomationsClient,
  currentOccurrenceLabel,
  isApiError,
  nextRunLabel,
  triggerSummary,
  type ApiError,
  type AutomationChanges,
  type AutomationCommandType,
  type AutomationDefinition,
  type AutomationSummary,
  type AutomationTarget,
  type AutomationsClient,
  type CommandReceipt,
  type CreateAutomationRequest,
  type CreateAutomationResponse,
  type DiscussResponse,
  type OccurrenceRow,
  type TriggerSourceEntry,
  type MyEmailStatus,
  type SchedulePreview,
  type TriggerSpec,
} from "@abstractframework/ui-kit";

import { isNotesAutomation } from "./notes_work";
import { withServedSummaries } from "./served_summary";
import { csrfHeaders, gatewayRequest } from "./transport";
import { CODE_AGENT_INTERFACE, GATEWAY_DEFAULT } from "./workflow_selection";
import type { WorkflowDefinition } from "./catalog";

/** Poll interval while the Automations view is visible. */
export const AUTOMATIONS_POLL_MS = 30_000;
/** Page size for occurrences (full pages are polled). */
export const AUTOMATIONS_PAGE_LIMIT = 50;
/**
 * Page size for the automation list: the gateway's largest (`GET /automations` takes `limit` up to
 * 200). The sidebar draws every automation, and each page is one computation over all of them on the
 * gateway: 123 automations at 50 a page were three reads one after the other before a card was drawn.
 */
export const AUTOMATIONS_LIST_LIMIT = 200;

/** The kit client over the app's same-origin proxy (CSRF on mutations). */
export function codeAutomationsClient(): AutomationsClient {
  return createAutomationsClient({
    fetch: (url, init) => fetch(url, { ...init, credentials: "same-origin" }),
    baseUrl: "",
    headers: csrfHeaders,
  });
}

/**
 * The gateway console's My email (its Users tab), where a user connects their
 * mailbox (framework backlog 0992). Null when the gateway URL is unknown or
 * not a URL: the form then shows "open My email" as plain text.
 */
export function myEmailConsoleUrl(gatewayUrl: string | null | undefined): string | null {
  const raw = String(gatewayUrl || "").trim();
  if (!raw) return null;
  try {
    const u = new URL(raw);
    if (u.protocol !== "http:" && u.protocol !== "https:") return null;
    return `${u.origin}${u.pathname.replace(/\/+$/, "")}/console#users`;
  } catch {
    return null;
  }
}

/** `capabilities.contracts.common.automations` (discovery contracts). */
export function automationsAvailability(contracts: Record<string, any> | undefined): { available: boolean; reason: string } {
  const auto = contracts?.common?.automations;
  if (auto && typeof auto === "object" && auto.available === true) return { available: true, reason: "" };
  if (auto && typeof auto === "object" && auto.available === false)
    return { available: false, reason: "This gateway has the Automations API turned off." };
  return {
    available: false,
    reason: "This gateway does not advertise the Automations API (capabilities.contracts.common.automations). Update AbstractGateway (0.6.0 or later) to use automations.",
  };
}

/** Why the section cannot say whether this gateway has automations: its capabilities read did not answer (Continue anyway). */
export const CAPABILITIES_NOT_ANSWERED = "Could not read the gateway's capabilities: The gateway has not answered yet.";

/**
 * Whether the Automations section lists automations, from the gateway's capabilities read:
 * "checking" while it is being read; "available" / "unavailable" once it answered (the latter with
 * the gateway's reason); "unknown" when it failed, or has not answered and the workspace went on
 * without it (Continue anyway): the list is then read anyway and shown if it answers, and the
 * section says why it cannot tell, with Retry (it used to spin "Loading automations…" for ever, or
 * say the gateway lacks the API when the read had only failed).
 */
export type AutomationsAccess =
  | { kind: "checking" }
  | { kind: "available" }
  | { kind: "unavailable"; reason: string }
  | { kind: "unknown"; reason: string };

export function automationsAccess(options: { contracts: Record<string, any> | undefined; capabilitiesLoading: boolean; capabilitiesError: string; listed: boolean }): AutomationsAccess {
  if (options.capabilitiesError) return { kind: "unknown", reason: options.capabilitiesError };
  if (options.capabilitiesLoading) return options.listed ? { kind: "unknown", reason: CAPABILITIES_NOT_ANSWERED } : { kind: "checking" };
  const served = automationsAvailability(options.contracts);
  return served.available ? { kind: "available" } : { kind: "unavailable", reason: served.reason };
}

/**
 * The create target for the toolbar's choice: the gateway default agent as
 * `{flow_id: "@default", interface}` (resolved by the gateway), else the
 * published workflow as `{bundle_ref, flow_id}`.
 */
export function automationTarget(selection: string, workflow: WorkflowDefinition | null): AutomationTarget | null {
  if (selection === GATEWAY_DEFAULT) return { flow_id: "@default", interface: CODE_AGENT_INTERFACE };
  if (!workflow?.bundleId || !workflow.flowId) return null;
  const ref = workflow.bundleVersion ? `${workflow.bundleId}@${workflow.bundleVersion}` : workflow.bundleId;
  return { bundle_ref: ref, flow_id: workflow.flowId };
}

export type AutomationRowView = {
  id: string;
  title: string;
  cadence: string;
  /** "Run #7 running" — from `current_occurrence` only; null when nothing is in flight. */
  current: string | null;
  next: string;
  attention: string | null;
  legacy: boolean;
};

/** Two facts, two fields (never inferred from `last_occurrence`). */
export function automationRowView(s: AutomationSummary, nowMs: number = Date.now()): AutomationRowView {
  const needs = s.attention.unseen_count > 0 || s.attention.pending_waits > 0;
  return {
    id: s.automation_id,
    title: s.title,
    cadence: triggerSummary(s.trigger, s),
    current: currentOccurrenceLabel(s),
    next: nextRunLabel(s, nowMs),
    attention: needs ? attentionLabel(s) : null,
    legacy: s.legacy === true || s.capabilities.includes("legacy"),
  };
}

/** The list's rows: archived automations are not among them (they sit under the `Archived · N` footer). */
export function visibleAutomations(items: AutomationSummary[]): AutomationSummary[] {
  return items.filter((s) => s.status !== "archived");
}

/**
 * ADR 0048: the rows in the gateway's order, split by the `section` it serves: the active ones,
 * then the paused ones (drawn folded under `Paused · N`). Nothing is sorted or decided here; a
 * gateway that serves no `section` (0.19.0 and earlier) gets every row as today.
 */
export function automationSections(items: AutomationSummary[]): { main: AutomationSummary[]; paused: AutomationSummary[] } {
  const rows = visibleAutomations(items);
  const section = (s: AutomationSummary): unknown => (s as AutomationSummary & { section?: unknown }).section;
  if (!rows.some((s) => typeof section(s) === "string")) return { main: rows, paused: [] };
  return { main: rows.filter((s) => section(s) !== "paused"), paused: rows.filter((s) => section(s) === "paused") };
}

/**
 * The new results the automation list holds: the sum of the count each card shows (its
 * `attention.unseen_count`, as the kit card draws it), over the rows the section draws (active and
 * paused). The Automations badge counts this on every gateway, so the badge and the cards never
 * disagree. It is the gateway's own count, over the whole history (the event stream keeps only 90
 * days or 10,000 events).
 */
export function automationNewResults(items: AutomationSummary[]): number {
  return visibleAutomations(items).reduce((n, s) => n + Math.max(0, Number(s.attention?.unseen_count) || 0), 0);
}

/** `paused_automations_count` of a `GET /automations` page (ADR 0048): the gateway's count of paused automations; null when not served. */
export function pausedAutomationCount(page: unknown): number | null {
  const n = (page as { paused_automations_count?: unknown } | null)?.paused_automations_count;
  return typeof n === "number" && Number.isFinite(n) && n >= 0 ? Math.floor(n) : null;
}

/** `archived_automations` of a `GET /automations` page: the gateway's count of archived automations (it lists them only when asked). */
export function archivedAutomationCount(page: unknown): number {
  const n = (page as { archived_automations?: unknown } | null)?.archived_automations;
  return typeof n === "number" && Number.isFinite(n) && n > 0 ? Math.floor(n) : 0;
}

/**
 * The page's counts leave AbstractNote's automations out: a gateway that serves
 * `failed_automations_count` (0.25.0 and later) lists and counts the `user` kind by default (its
 * `kind` filter, 0.21.0), so its `archived_automations_count` is the footer's as served and the
 * archived listing is not read to count it.
 */
export function automationCountsExcludeNotes(page: unknown): boolean {
  const n = (page as { failed_automations_count?: unknown } | null)?.failed_automations_count;
  return typeof n === "number" && Number.isFinite(n);
}

/**
 * Decision D1: the answer payload follows the wait's `kind`, never its text.
 * Throws for an untyped wait or a payload of the wrong shape (the gateway
 * would refuse it with 422 `invalid_request`).
 */
export function waitAnswerPayload(kind: unknown, payload: Record<string, any>): Record<string, any> {
  if (kind === "ask_user") {
    if (typeof payload.response !== "string") throw new Error("An ask_user wait is answered with {response: string}.");
    return { response: payload.response };
  }
  if (kind === "tool_approval") {
    if (typeof payload.approved !== "boolean") throw new Error("A tool_approval wait is answered with {approved: true|false}.");
    return { approved: payload.approved };
  }
  if (kind === "event") {
    if (!("payload" in payload)) throw new Error("An event wait is answered with {payload}.");
    return { payload: payload.payload };
  }
  throw new Error(`This wait has no known kind (${JSON.stringify(kind)}); open its run to answer it.`);
}

/** The resume command for a wait (`POST /api/gateway/commands`). */
export function waitResumeCommand(commandId: string, runId: string, waitKey: string, payload: Record<string, any>): Record<string, any> {
  return { command_id: commandId, run_id: runId, type: "resume", payload: { wait_key: waitKey, payload }, client_id: "abstractcode-web" };
}

/** What a started discussion is, in words, from the gateway's answer. */
export function discussionNotice(index: number, r: DiscussResponse): string {
  return `Discussion forked from run #${index}. It works in its own workspace ${r.workspace_root}; the automation's files are mounted read-only at ${r.mounted_workspace} for the file tools (shell commands are not sandboxed), and nothing is written back into the automation's session.`;
}

export function toApiError(e: unknown): ApiError {
  if (isApiError(e)) return e;
  const message = e && typeof e === "object" && "message" in e ? String((e as { message: unknown }).message) : String(e);
  return { status: 0, code: "client_error", message };
}

/** Newest first, merged by run id with the rows already loaded. */
export function mergeOccurrences(loaded: OccurrenceRow[], page: OccurrenceRow[]): OccurrenceRow[] {
  const byId = new Map<string, OccurrenceRow>();
  for (const r of loaded) byId.set(r.run_id, r);
  for (const r of page) byId.set(r.run_id, r);
  return Array.from(byId.values()).sort((a, b) => b.index - a.index);
}

export type AutomationDetailState = {
  automationId: string;
  summary: AutomationSummary;
  definition: AutomationDefinition | null;
  occurrences: OccurrenceRow[];
  nextCursor: string | null;
};

export type AutomationsState = {
  items: AutomationSummary[];
  loaded: boolean;
  loading: boolean;
  listError: ApiError | null;
  error: ApiError | null;
  /** The gateway's count of archived automations (`archived_automations`), for the `Archived · N` footer. */
  archivedCount: number;
  /** The gateway's `paused_automations_count` (ADR 0048), for the `Paused · N` footer; null when not served. */
  pausedCount: number | null;
  /** The archived automations (`GET /automations?status=archived`); null until the footer is opened. */
  archived: AutomationSummary[] | null;
  selectedId: string;
  detail: AutomationDetailState | null;
  triggerSources: TriggerSourceEntry[];
  busy: boolean;
  notice: string;
  /**
   * `GET /me/email`, re-read with every list refresh. `null` = unknown (not
   * read yet, or the gateway refused/failed): the kit form then says "Email
   * isn't set up — open My email" and offers no email option.
   */
  emailStatus: MyEmailStatus | null;
  /** Why the last Active switch flip from a sidebar card failed (cleared by the next flip or list read). */
  rowError: { automationId: string; error: ApiError } | null;
};

export const INITIAL_AUTOMATIONS_STATE: AutomationsState = {
  items: [],
  loaded: false,
  loading: false,
  listError: null,
  error: null,
  archivedCount: 0,
  pausedCount: null,
  archived: null,
  selectedId: "",
  detail: null,
  triggerSources: [],
  busy: false,
  notice: "",
  emailStatus: null,
  rowError: null,
};

/** How a wait is answered: the gateway's resume command on the waiting run. */
export type AnswerWait = (runId: string, waitKey: string, payload: Record<string, any>) => Promise<void>;

export function proxyAnswerWait(mint: () => string): AnswerWait {
  return async (runId, waitKey, payload) => {
    await gatewayRequest(gatewayApiPath("commands"), {
      method: "POST",
      body: JSON.stringify(waitResumeCommand(mint(), runId, waitKey, payload)),
    });
  };
}

/**
 * The Automations view's state machine, UI-free (React subscribes). Panel
 * callbacks REJECT with an `ApiError` so the kit panel shows it.
 */
export class AutomationsController {
  state: AutomationsState = { ...INITIAL_AUTOMATIONS_STATE };
  private listeners = new Set<() => void>();
  private listSeq = 0;
  private detailSeq = 0;
  private sourcesLoaded = false;

  /** Every summary read through it has its served schedule block made total (`served_summary.ts`). */
  private readonly client: AutomationsClient;

  /** `followupsMs`: re-reads after a command (the gateway applies it moments later). */
  constructor(
    client: AutomationsClient,
    private readonly answerWaitVia: AnswerWait,
    private readonly followupsMs: number[] = [1500, 4000],
  ) {
    this.client = withServedSummaries(client);
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  }

  private set(patch: Partial<AutomationsState>): void {
    this.state = { ...this.state, ...patch };
    for (const fn of this.listeners) fn();
  }

  /** Every page of `GET /automations` (v1 has no change cursor); archived ones only with `status: "archived"`. */
  async listAll(status?: "archived"): Promise<AutomationSummary[]> {
    return (await this.listPages(status)).items;
  }

  /**
   * Every page of one listing, without AbstractNote's own automations ("Process my notes",
   * "Reflect on my notes", "Consolidate my notes": Notes' background work, `notes_work.ts`).
   * The served paused count is lowered by the Notes automations the listing held paused, so the
   * `Paused · N` footer counts the rows it folds.
   */
  private async listPages(status?: "archived"): Promise<{ items: AutomationSummary[]; archivedCount: number; pausedCount: number | null; countsByKind: boolean }> {
    const out: AutomationSummary[] = [];
    let cursor: string | undefined;
    let archivedCount = 0;
    let pausedCount: number | null = null;
    let countsByKind = false;
    let notesPaused = 0;
    for (let guard = 0; guard < 200; guard += 1) {
      const page = await this.client.listAutomations({ ...(status ? { status } : {}), ...(cursor ? { cursor } : {}), limit: AUTOMATIONS_LIST_LIMIT });
      if (!cursor) {
        archivedCount = archivedAutomationCount(page);
        pausedCount = pausedAutomationCount(page);
        countsByKind = automationCountsExcludeNotes(page);
      }
      for (const item of page.items) {
        if (!isNotesAutomation(item)) out.push(item);
        else if (item.status === "paused") notesPaused += 1;
      }
      if (!page.next_cursor)
        return { items: out, archivedCount, pausedCount: pausedCount === null ? null : Math.max(0, pausedCount - notesPaused), countsByKind };
      cursor = page.next_cursor;
    }
    throw new Error("GET /api/gateway/automations kept returning next_cursor after 200 pages.");
  }

  /**
   * The `Archived · N` count without Notes' automations. The gateway counts every archived
   * automation and lists them only when asked, so when it counts any, the archived listing is read
   * (the same pages the footer shows) and counted here; it is kept when the footer is open.
   */
  private async archivedWithoutNotes(servedCount: number): Promise<{ count: number; items: AutomationSummary[] | null }> {
    if (servedCount <= 0) return { count: 0, items: null };
    const { items } = await this.listPages("archived");
    return { count: items.length, items };
  }

  /** The `Archived · N` footer opened: list the archived automations (re-read on every refresh from then on). */
  async loadArchived(): Promise<void> {
    try {
      const { items } = await this.listPages("archived");
      this.set({ archived: items });
    } catch (e) {
      this.set({ archived: this.state.archived ?? [], listError: toApiError(e) });
    }
  }

  /**
   * `POST /automations/schedule-preview` (round 16): the gateway's words, next run and time zone
   * for a trigger, nothing stored — the schedule dialog and the Edit form show them verbatim.
   */
  readonly previewSchedule = (trigger: TriggerSpec): Promise<SchedulePreview> => this.client.previewSchedule(trigger);

  /** `GET /me/email` → `state.emailStatus` (null when it cannot be read; never an automations error). */
  async loadEmailStatus(): Promise<void> {
    try {
      const status = await this.client.getMyEmail();
      this.set({ emailStatus: status && typeof status === "object" ? status : null });
    } catch {
      this.set({ emailStatus: null });
    }
  }

  /**
   * The list, drawn as soon as its page is in; then the `Archived · N` count where the gateway's
   * may count Notes' automations (a gateway older than 0.25.0: the archived listing is read and
   * counted here), the archived rows again while their footer is open, and the open automation.
   */
  async refresh(): Promise<void> {
    const seq = ++this.listSeq;
    this.set({ loading: true });
    let listed: Awaited<ReturnType<AutomationsController["listPages"]>>;
    try {
      listed = await this.listPages();
    } catch (e) {
      if (seq !== this.listSeq) return;
      this.set({ loading: false, loaded: true, listError: toApiError(e) });
      return;
    }
    if (seq !== this.listSeq) return;
    const { items, archivedCount: servedArchived, pausedCount, countsByKind } = listed;
    void this.loadEmailStatus();
    const detail = this.state.detail;
    const fresh = detail ? items.find((s) => s.automation_id === detail.automationId) : undefined;
    const footerOpen = this.state.archived !== null;
    // Read the archived listing only to count it without Notes' automations, or for an open footer.
    const readArchived = servedArchived > 0 && (!countsByKind || footerOpen);
    this.set({
      items,
      // A count that may hold Notes' automations is not shown until it is counted (no "5" then "3").
      archivedCount: countsByKind || servedArchived <= 0 ? servedArchived : this.state.archivedCount,
      pausedCount,
      loaded: true,
      loading: false,
      listError: null,
      ...(footerOpen && servedArchived <= 0 ? { archived: [] } : {}),
      ...(detail && fresh ? { detail: { ...detail, summary: fresh } } : {}),
    });
    await Promise.all([
      readArchived
        ? this.listPages("archived").then(
            (archived) => {
              if (seq !== this.listSeq) return;
              this.set({ archivedCount: countsByKind ? servedArchived : archived.items.length, ...(this.state.archived !== null ? { archived: archived.items } : {}) });
            },
            (e) => {
              // The list itself loaded: it stays, with the archived read's error and the served count.
              if (seq !== this.listSeq) return;
              this.set({ archivedCount: servedArchived, listError: toApiError(e) });
            },
          )
        : undefined,
      detail
        ? this.reloadDetail(detail.automationId).catch((e) => {
            if (seq === this.listSeq) this.set({ listError: toApiError(e) });
          })
        : undefined,
    ]);
  }

  async select(automationId: string): Promise<void> {
    const id = automationId.trim();
    const seq = ++this.detailSeq;
    if (!id) {
      this.set({ selectedId: "", detail: null });
      return;
    }
    // Never show the previous automation's panel while this one loads.
    this.set({ selectedId: id, notice: "", error: null, ...(this.state.detail?.automationId !== id ? { detail: null } : {}) });
    try {
      const [detail, page] = await Promise.all([this.client.getAutomation(id), this.client.listOccurrences(id, { limit: AUTOMATIONS_PAGE_LIMIT })]);
      if (seq !== this.detailSeq) return;
      const listed = this.state.items.find((s) => s.automation_id === id);
      this.set({
        detail: { automationId: id, summary: listed ?? detail.summary, definition: detail.definition, occurrences: mergeOccurrences([], page.items), nextCursor: page.next_cursor },
      });
      if (!this.sourcesLoaded) {
        const res = await this.client.listTriggerSources();
        this.sourcesLoaded = true;
        this.set({ triggerSources: res.items });
      }
    } catch (e) {
      if (seq !== this.detailSeq) return;
      this.set({ error: toApiError(e) });
    }
  }

  private async reloadDetail(id: string): Promise<void> {
    const [detail, page] = await Promise.all([this.client.getAutomation(id), this.client.listOccurrences(id, { limit: AUTOMATIONS_PAGE_LIMIT })]);
    const cur = this.state.detail;
    if (!cur || cur.automationId !== id) return;
    const listed = this.state.items.find((s) => s.automation_id === id);
    this.set({
      detail: {
        ...cur,
        summary: listed ?? detail.summary,
        definition: detail.definition,
        occurrences: mergeOccurrences(cur.occurrences, page.items),
        // Keep the older-page cursor once pages beyond the first are loaded.
        nextCursor: cur.occurrences.length > page.items.length ? cur.nextCursor : page.next_cursor,
      },
    });
  }

  async loadMore(): Promise<void> {
    const d = this.state.detail;
    if (!d || !d.nextCursor) return;
    try {
      const page = await this.client.listOccurrences(d.automationId, { cursor: d.nextCursor, limit: AUTOMATIONS_PAGE_LIMIT });
      const cur = this.state.detail;
      if (!cur || cur.automationId !== d.automationId) return;
      this.set({ detail: { ...cur, occurrences: mergeOccurrences(cur.occurrences, page.items), nextCursor: page.next_cursor } });
    } catch (e) {
      this.set({ error: toApiError(e) });
    }
  }

  private async afterChange(): Promise<void> {
    await this.refresh();
    for (const ms of this.followupsMs) setTimeout(() => void this.refresh(), ms);
  }

  private async busyCall<T>(fn: () => Promise<T>): Promise<T> {
    this.set({ busy: true });
    try {
      const out = await fn();
      await this.afterChange();
      return out;
    } catch (e) {
      throw toApiError(e);
    } finally {
      this.set({ busy: false });
    }
  }

  /** `POST /automations/{id}/commands`. Rejects with ApiError. */
  command(id: string, type: AutomationCommandType, commandId?: string): Promise<CommandReceipt> {
    return this.busyCall(() => this.client.sendAutomationCommand(id, { type, ...(commandId ? { command_id: commandId } : {}) }));
  }

  /**
   * The Active switch (card or header): pause an active automation, resume a paused one (kit
   * `activeToggleCommand`). A failure is kept in `rowError` for the card and rethrown.
   */
  async toggleActive(s: Pick<AutomationSummary, "automation_id" | "status">, commandId?: string): Promise<CommandReceipt> {
    this.set({ rowError: null });
    try {
      return await this.command(s.automation_id, activeToggleCommand(s) as AutomationCommandType, commandId);
    } catch (e) {
      const error = toApiError(e);
      this.set({ rowError: { automationId: s.automation_id, error } });
      throw error;
    }
  }

  /**
   * Unarchive (the `Archived · N` footer): the gateway's `automation.unarchive` command (the kit's
   * `unarchive` control). A failure is kept in `rowError` for that row and rethrown.
   */
  async unarchive(id: string, commandId?: string): Promise<CommandReceipt> {
    this.set({ rowError: null });
    try {
      return await this.command(id, CONTROL_COMMANDS.unarchive as AutomationCommandType, commandId);
    } catch (e) {
      const error = toApiError(e);
      this.set({ rowError: { automationId: id, error } });
      throw error;
    }
  }

  /** `PATCH /automations/{id}` with `expected_revision`. Rejects with ApiError. */
  revise(id: string, changes: AutomationChanges, expectedRevision: number | null, commandId?: string): Promise<CommandReceipt> {
    return this.busyCall(() =>
      this.client.reviseAutomation(id, { changes, ...(expectedRevision !== null ? { expected_revision: expectedRevision } : {}), ...(commandId ? { command_id: commandId } : {}) }),
    );
  }

  /** `POST /automations` → the new automation is selected. Rejects with ApiError. */
  async create(body: CreateAutomationRequest): Promise<CreateAutomationResponse> {
    this.set({ busy: true, error: null });
    try {
      const created = await this.client.createAutomation(body);
      this.set({ notice: `Automation created: ${created.summary.title}.` });
      await this.refresh();
      await this.select(created.automation_id);
      for (const ms of this.followupsMs) setTimeout(() => void this.refresh(), ms);
      return created;
    } catch (e) {
      throw toApiError(e);
    } finally {
      this.set({ busy: false });
    }
  }

  /** `POST /automations/{id}/discuss` → the new session (the host opens it). */
  async discuss(id: string, occurrenceIndex: number, prompt: string, requestId?: string): Promise<DiscussResponse> {
    this.set({ busy: true });
    try {
      const r = await this.client.discuss(id, { occurrence_index: occurrenceIndex, prompt, ...(requestId ? { request_id: requestId } : {}) });
      this.set({ notice: discussionNotice(occurrenceIndex, r) });
      return r;
    } catch (e) {
      throw toApiError(e);
    } finally {
      this.set({ busy: false });
    }
  }

  /** `POST /automations/{id}/seen` with the LAST DISPLAYED item's cursor. */
  async seen(id: string, cursor: string): Promise<void> {
    try {
      await this.client.markSeen(id, cursor);
    } catch (e) {
      throw toApiError(e);
    }
  }

  /** Answer an occurrence's wait through the gateway's resume command. */
  answerWait(runId: string, waitKey: string, payload: Record<string, any>): Promise<void> {
    return this.busyCall(async () => {
      const wait = (this.state.detail?.occurrences || []).flatMap((o) => o.waits).find((w) => w.run_id === runId && w.wait_key === waitKey);
      if (!wait) throw new Error(`No loaded wait ${waitKey} on run ${runId}; reload the automation.`);
      await this.answerWaitVia(runId, waitKey, waitAnswerPayload(wait.kind, payload));
    });
  }

  /** Row controls from the kit rule (the panel shows the full set). */
  rowControls(s: AutomationSummary) {
    return automationControls(s, [], this.state.busy);
  }

  reportError(e: unknown): void {
    this.set({ error: toApiError(e) });
  }

  clearNotice(): void {
    this.set({ notice: "", error: null });
  }
}
