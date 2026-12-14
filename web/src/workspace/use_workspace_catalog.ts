import { sessionActivityFromRuns, type SessionActivity } from "@abstractframework/ui-kit";
import { iterationLimitDefaultFrom, type IterationLimitDefault, sessionToolPolicyCapability, normalizeToolCatalog as kitToolCatalog, toolCatalogWarnings, type SessionToolPolicyCapability, type ToolCatalogItem } from "@abstractframework/ui-kit";
import {
  executableWorkflowsPath,
  gatewayApiPath,
  parseExecutableWorkflows,
  type ExecutableWorkflows,
} from "@abstractframework/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  normalizeWorkflowCatalog,
  normalizeWorkspacePolicy,
  normalizeToolCatalog,
  cutSessionTitle,
  normalizeSessionSummaries,
  withoutNotesSessions,
  type WorkflowDefinition,
  type WorkspacePolicy,
  type ToolSpec,
  type SessionSummary,
} from "./catalog";
import { gatewayRequest, formatError } from "./transport";
import {
  normalizeInputSchema,
  reconcileVisualFlowSchema,
} from "./input_schema";
import { defaultTextRoute } from "./model_discovery";
import {
  STREAMING_LOADING,
  streamingCapability,
  type StreamingCapability,
} from "./stream_replies";
import {
  CODE_AGENT_INTERFACE,
  gatewayDefaultFromEnvelope,
  type GatewayDefaultState,
} from "./workflow_selection";
import { archivedConversationCount, archivedCountExcludesNotes, archivedSessionCount } from "./archived_conversations";
import { gatewaySupportsSessionTitles, RenameTimeout, renameSession as storeSessionTitle, SessionTitleOverrides } from "./session_titles";
import { withoutNotesEntries } from "./notes_work";
import { ESSENTIAL_PARTS, type StartSet } from "./workspace_readiness";
import { transientFailure } from "./deadline";
import { createLatch, labelReadsAtOnce } from "./background_reads";
import {
  CONVERSATIONS_PAGE,
  conversationPage,
  conversationRunsPath,
  fetchConversationRuns,
} from "./conversation_paging";

type CatalogState = {
  workflows: WorkflowDefinition[];
  policy: WorkspacePolicy | null;
  tools: ToolSpec[];
  sessions: SessionSummary[];
  /**
   * AbstractNote's sessions in the same runs page (`notes_work.ts`): never listed, kept only so a
   * link naming one opens it (read-only) on its latest turn.
   */
  notesSessions: SessionSummary[];
  sessionActivity: Record<string, SessionActivity>;
  capabilities: Record<string, any>;
  capabilitiesLoading: boolean;
  /**
   * The chat tool policy (`capabilities.session_tool_policy`, kit `sessionToolPolicyCapability`):
   * null when the gateway does not serve it; `capabilitiesError` says why the read failed.
   */
  sessionToolPolicy: SessionToolPolicyCapability | null;
  capabilitiesError: string;
  /** The gateway stores conversation names (`capabilities.session_titles`, session_titles.ts): Rename is offered. */
  sessionTitles: boolean;
  /**
   * The gateway listed the conversations but could not read their stored names
   * (`session_titles_error` of `GET /runs`): its message when it is a string (at most 200
   * characters), else ""; null when the names were read.
   */
  titlesNotice: string | null;
  /** The same `GET discovery/tools` answer as the kit reads it (ToolModeEditor, planRunTools). */
  toolCatalog: ToolCatalogItem[];
  /** The catalog's warnings in the gateway's words (plugin load failures, MCP). */
  toolWarnings: string[];
  /** Live-reply support (`capabilities.streaming`) for "Stream replies". */
  streaming: StreamingCapability;
  /** The gateway iteration default (`capabilities.agent_limits.max_iterations`); null = not served. */
  iterationLimit: IterationLimitDefault | null;
  /** The workflows, and every answer a turn's start reads (policy, tools, model default, capabilities), are being read. */
  loading: boolean;
  /**
   * Whose start set is on screen, and which part a turn cannot go without has no answer
   * (workspace_readiness.ts). Set when the start set lands; emptied with the catalog (a new identity,
   * a new sign-in). A background refresh keeps it: a part that fails then keeps its earlier answer.
   */
  startSet: StartSet;
  /**
   * The start set being read: the parts not answered yet, and how many times it was asked since it
   * last landed. The readiness gate names them once the wait is long (2026-12-14: a window that said
   * "the gateway has not answered yet" for 20 s could not say which read, nor whether the reads had
   * been started again). Empty once the start set has landed.
   */
  startWait: { pending: string[]; asked: number };
  /** The conversation list is being read (the first read, a refresh, "Load more"). */
  sessionsLoading: boolean;
  sessionsLoaded: boolean;
  errors: string[];
  hasMore: boolean;
  /** The gateway's count of archived conversations (`archived_sessions` of the runs list). */
  archivedSessions: number;
  defaultModel?: { provider: string; model: string };
  /** `default_agent_workflows["abstractcode.agent.v1"]` of the `/bundles` envelope. */
  gatewayDefault: GatewayDefaultState;
  /** The header picker's list: `GET /bundles?executable_for=abstractcode.agent.v1`
   * (the workflows this app can run that the signed-in person may use). */
  executable: { status: "idle" | "loading" | "ready" | "error"; data: ExecutableWorkflows | null; error: string; transient?: boolean };
};
const empty: CatalogState = {
  gatewayDefault: { status: "loading" },
  executable: { status: "idle", data: null, error: "" },
  workflows: [],
  policy: null,
  tools: [],
  sessions: [],
  notesSessions: [],
  sessionActivity: {},
  capabilities: {},
  capabilitiesLoading: true,
  sessionToolPolicy: null,
  capabilitiesError: "",
  sessionTitles: false,
  titlesNotice: null,
  toolCatalog: [],
  toolWarnings: [],
  streaming: STREAMING_LOADING,
  iterationLimit: null,
  loading: false,
  startSet: { for: "", missing: [], unread: [], refused: [] },
  startWait: { pending: [], asked: 0 },
  sessionsLoading: false,
  sessionsLoaded: false,
  errors: [],
  hasMore: false,
  archivedSessions: 0,
};

/** The start set's reads, in the order their answers are used (index 3, the capabilities, is shown as soon as it lands). */
/** What a read not answered yet says once the person chose Continue anyway. */
const NOT_ANSWERED = "The gateway has not answered yet.";
/** A shared catalog the gateway does not serve (an answer, not a failure). */
const notServed = (reason: any) => [403, 404, 501].includes(reason?.status);
/** What each start read is, in the readiness gate's words (START_PATHS order). */
export const START_LABELS = ["Workflows", "Workspace policy", "Tools", "Capabilities", "Shared workflows", "Gateway defaults", "This app's workflows"];
const START_PATHS = [
  "bundles?all_versions=true&include_drafts=false",
  "workspace/policy",
  "discovery/tools",
  "discovery/capabilities",
  "workflow-catalog?scope=tenant",
  "config/capability-defaults",
  executableWorkflowsPath(CODE_AGENT_INTERFACE),
];

export function capabilityContracts(value: any): Record<string, any> {
  const contracts = value?.capabilities?.contracts ?? value?.contracts ?? value;
  return contracts && typeof contracts === "object" && !Array.isArray(contracts)
    ? contracts
    : {};
}

/** The catalog's fields from `GET discovery/capabilities`, or from why that read failed. */
function capabilityFields(value: any, failure?: string) {
  return {
    capabilities: capabilityContracts(value),
    capabilitiesLoading: false,
    sessionToolPolicy: sessionToolPolicyCapability(value),
    capabilitiesError: failure ? `Could not read the gateway's capabilities: ${failure}` : "",
    // A failed read keeps what the gateway said last (a passing 502 must not close an open editor).
    ...(failure ? {} : { sessionTitles: gatewaySupportsSessionTitles(value) }),
    streaming: streamingCapability(value, failure),
    iterationLimit: iterationLimitDefaultFrom(value),
  };
}

/** The name the gateway lists is the one asked for (the gateway trims, joins spaces and cuts to 120). */
function sameName(listed: string | undefined, asked: string): boolean {
  const norm = (name: string) => cutSessionTitle(name.replace(/\s+/g, " ").trim());
  return norm(listed || "") === norm(asked);
}

/** A runs page without one session's rows (the shape of the page kept). */
export function withoutSession(runs: unknown, sessionId: string): unknown {
  const keep = (rows: unknown[]) => rows.filter((row) => String((row as any)?.session_id ?? (row as any)?.sessionId ?? "") !== sessionId);
  if (Array.isArray(runs)) return keep(runs);
  const body = (runs || {}) as Record<string, unknown>;
  return {
    ...body,
    ...(Array.isArray(body.items) ? { items: keep(body.items) } : {}),
    ...(Array.isArray(body.runs) ? { runs: keep(body.runs) } : {}),
  };
}

/**
 * `background`: the reads nothing on screen waits for may go (background_reads.ts). Until then the
 * `Archived · N` count waits; the list and its labels do not.
 */
export function useWorkspaceCatalog(identity: string, onAuthError: () => void, background = true) {
  const [state, setState] = useState<CatalogState>(empty);
  const backgroundLatch = useRef(createLatch());
  const backgroundRef = useRef(background);
  backgroundRef.current = background;
  useEffect(() => {
    if (background) backgroundLatch.current.open();
    else backgroundLatch.current.close();
  }, [background]);
  // Conversations shown (not runs): CONVERSATIONS_PAGE, "Load more" adds CONVERSATIONS_PAGE.
  const visible = useRef(CONVERSATIONS_PAGE);
  const generation = useRef(0);
  const pending = useRef<AbortController>();
  // The start set's last answers (a retry reads only what failed and keeps the rest), and the parts
  // without an answer, with whether that was for want of one.
  const lastResults = useRef<Array<PromiseSettledResult<any> | undefined> | null>(null);
  /** How many times the start set was asked since it last landed (CatalogState.startWait). */
  const startAsked = useRef(0);
  // Continue anyway: the start set is applied before all its reads settled (settleNow).
  const forced = useRef(false);
  const failedParts = useRef<Array<{ index: number; transient: boolean }>>([]);
  // The conversation list alone ("Load more") has its own generation: it never discards the
  // workflows/tools half of a refresh, and a newer list always wins over an older one.
  const listGeneration = useRef(0);
  const listPending = useRef<AbortController>();
  const inputCache = useRef<{
    identity: string;
    values: Record<string, unknown>;
  }>({ identity: "", values: {} });
  // Names this client set, over the listed ones until a later list shows them (session_titles.ts),
  // and the last runs page, to show a name change (or its refusal) without reading the list again.
  const titles = useRef(new SessionTitleOverrides());
  const lastRuns = useRef<unknown>(null);
  const fetchRuns = useCallback(
    (signal: AbortSignal) =>
      fetchConversationRuns(
        (runLimit) =>
          gatewayRequest(gatewayApiPath(conversationRunsPath(runLimit)), {
            signal,
          }),
        visible.current,
      ),
    [],
  );
  const pageOf = (runs: any) =>
    conversationPage(
      titles.current.apply(normalizeSessionSummaries(runs, inputCache.current.values)),
      visible.current,
    );
  // Run summaries intentionally omit user input. Hydrate the SHOWN conversations' labels through
  // the authorized input endpoint, two at a time while the wait screen is up and four once it has gone
  // (labelReadsAtOnce: the list reads and the start set keep the browser's other connections to the
  // gateway, background_reads.ts), with an identity-local cache. The cards are drawn before: each label fills in when its answer lands.
  const hydrateLabels = useCallback(
    async (runs: any, listGen: number, signal: AbortSignal) => {
      const stale = () => listGeneration.current !== listGen || signal.aborted;
      const missing = pageOf(runs).sessions.filter(
        (item) => !item.prompt && !(item.firstRunId in inputCache.current.values),
      );
      for (let index = 0, width = labelReadsAtOnce(backgroundRef.current); index < missing.length; index += width, width = labelReadsAtOnce(backgroundRef.current)) {
        if (stale()) return;
        await Promise.all(
          missing.slice(index, index + width).map(async (item) => {
            try {
              const input = await gatewayRequest(
                gatewayApiPath(`runs/${encodeURIComponent(item.firstRunId)}/input_data`),
                { signal },
              );
              if (!stale()) inputCache.current.values[item.firstRunId] = input;
            } catch (reason: any) {
              if (!signal.aborted && reason?.status === 401) onAuthError();
              // A missing/forbidden old run must not hide the conversation itself.
            }
          }),
        );
        if (stale()) return;
        setState((previous) => ({ ...previous, sessions: pageOf(runs).sessions }));
      }
    },
    [onAuthError],
  );
  /**
   * The conversation list, shown as soon as it lands; then its `Archived · N` count (one more
   * listing, read once the list is on screen) and the shown conversations' labels.
   */
  const listConversations = useCallback(
    async (listGen: number, signal: AbortSignal) => {
      let runs: any;
      try {
        runs = await fetchRuns(signal);
      } catch (reason: any) {
        if (signal.aborted || listGeneration.current !== listGen) return;
        if (reason?.status === 401) onAuthError();
        setState((s) => ({
          ...s,
          sessionsLoading: false,
          errors: [...s.errors.filter((e) => !e.startsWith("Conversations: ")), `Conversations: ${formatError(reason)}`],
        }));
        return;
      }
      if (listGeneration.current !== listGen) return;
      titles.current.landed(listGen);
      lastRuns.current = runs;
      const page = pageOf(runs);
      const titlesError = runs?.session_titles_error;
      setState((s) => ({
        ...s,
        titlesNotice: titlesError ? (typeof titlesError.message === "string" ? Array.from(titlesError.message.trim()).slice(0, 200).join("") : "") : null,
        sessionsLoading: false,
        sessions: page.sessions,
        notesSessions: normalizeSessionSummaries(runs, {}, { purpose: "notes" }),
        sessionActivity: sessionActivityFromRuns(withoutNotesSessions(runs)),
        sessionsLoaded: true,
        hasMore: page.hasMore,
        // A gateway that counts conversations only: its count, with the list.
        ...(archivedCountExcludesNotes(runs) ? { archivedSessions: archivedSessionCount(runs) } : {}),
        errors: s.errors.filter((e) => !e.startsWith("Conversations: ")),
      }));
      if (archivedCountExcludesNotes(runs)) {
        await hydrateLabels(runs, listGen, signal);
        return;
      }
      const count = () =>
        archivedConversationCount(runs, gatewayRequest, signal).then(
          (archivedSessions) => {
            if (listGeneration.current === listGen) setState((s) => ({ ...s, archivedSessions }));
          },
          () => {
            /* aborted: the newer list reads its own count */
          },
        );
      // The count is a footer: on the first load it waits for the background reads
      // (background_reads.ts), and the list does not wait for it.
      const latch = backgroundLatch.current;
      if (!latch.isOpen)
        void latch.wait().then(() => {
          if (!signal.aborted && listGeneration.current === listGen) return count();
        });
      await Promise.all([latch.isOpen ? count() : undefined, hydrateLabels(runs, listGen, signal)]);
    },
    [fetchRuns, hydrateLabels, onAuthError],
  );
  /** "Load more": refetches the conversation list only (the rest of the catalog stays on screen). */
  const loadConversations = useCallback(async () => {
    if (!identity) return;
    const listGen = ++listGeneration.current;
    listPending.current?.abort();
    const abort = new AbortController();
    listPending.current = abort;
    setState((s) => ({ ...s, sessionsLoading: true }));
    await listConversations(listGen, abort.signal);
  }, [identity, listConversations]);
  /**
   * `GET discovery/capabilities`, shown as soon as it lands (the capabilities wait for nothing else),
   * for the load `gen`; a newer load wins. Its answer clears an earlier "Capabilities: ..." error (one
   * that did not answer before Continue anyway). Rejects with the read's failure, after showing it.
   */
  const readCapabilities = useCallback((gen: number, signal?: AbortSignal) => {
    const show = (fields: ReturnType<typeof capabilityFields>) => {
      if (generation.current !== gen) return;
      setState((s) => ({ ...s, ...fields, errors: fields.capabilitiesError ? s.errors : s.errors.filter((e) => !e.startsWith("Capabilities: ")) }));
    };
    return gatewayRequest(gatewayApiPath("discovery/capabilities"), { signal }).then(
      (value) => {
        show(capabilityFields(value));
        return value;
      },
      (reason) => {
        if (!signal?.aborted) show(capabilityFields(undefined, formatError(reason)));
        throw reason;
      },
    );
  }, []);
  const refresh = useCallback(async () => {
    const gen = ++generation.current;
    const listGen = ++listGeneration.current;
    listPending.current?.abort();
    pending.current?.abort();
    const abort = new AbortController();
    pending.current = abort;
    if (inputCache.current.identity !== identity) {
      inputCache.current = { identity, values: {} };
      titles.current.clear();
      lastRuns.current = null;
    }
    if (!identity) {
      startAsked.current = 0;
      setState(empty);
      return;
    }
    const asked = ++startAsked.current;
    setState((s) => ({ ...s, loading: true, sessionsLoading: true, capabilitiesLoading: true, errors: [], executable: { ...s.executable, status: "loading", error: "" }, startWait: { pending: START_LABELS, asked } }));
    // No read of the start set is cut short: one that the gateway is slow to answer keeps running and
    // is used when it lands; the readiness gate says it is late (deadline.ts OVERDUE_AFTER_MS).
    const request = (path: string) => gatewayRequest(gatewayApiPath(path), { signal: abort.signal });
    // Each part is shown once its own answers are in (CODE-WEB-LOAD-PROFILE 2026-11-10, §4): the
    // conversations and the capabilities (the automations) wait for nothing else. The workflows,
    // the picker and the gateway default wait for every answer a turn's start reads (policy, tools,
    // model default, capabilities): a turn sent before those would go without the person's tool
    // choices.
    const listed = listConversations(listGen, abort.signal);
    const capabilities = readCapabilities(gen, abort.signal);
    // In START_PATHS order (a retry reads them by index). The answers are applied once all seven have
    // settled (answered or failed): they arrive within about half a second of each other, and a
    // refresh keeps the previous answers in use until then. "Continue anyway" applies them before
    // (settleNow): a read not answered yet then counts as a failed one, and its answer is applied
    // when it lands.
    const results: Array<PromiseSettledResult<any> | undefined> = START_PATHS.map(() => undefined);
    lastResults.current = results;
    forced.current = false;
    const settle = (index: number, item: PromiseSettledResult<any>) => {
      if (generation.current !== gen) return;
      results[index] = item;
      if (item.status === "rejected" && item.reason?.status === 401) onAuthError();
      if (forced.current || results.every(Boolean)) land(results);
      else setState((s) => ({ ...s, startWait: { ...s.startWait, pending: START_LABELS.filter((_, i) => !results[i]) } }));
    };
    await Promise.all(
      [
        request("bundles?all_versions=true&include_drafts=false"),
        request("workspace/policy"),
        request("discovery/tools"),
        capabilities,
        request("workflow-catalog?scope=tenant"),
        request("config/capability-defaults"),
        request(executableWorkflowsPath(CODE_AGENT_INTERFACE)),
      ].map((read, index) =>
        read.then(
          (value) => settle(index, { status: "fulfilled", value }),
          (reason) => settle(index, { status: "rejected", reason }),
        ),
      ),
    );
    await listed;
  }, [identity, onAuthError, listConversations, readCapabilities]);
  /**
   * The start set's answers, on screen. A part whose read fails in a later read for want of an
   * answer (no answer, 5xx) keeps the answer on screen, as the capabilities do: a passing 502 must
   * not take the workflows, this app's workflow list, the policy or the tools away from an open page.
   * A refusal (401, 403, ...) is an answer and replaces it. Every failure is listed in `errors`.
   */
  const land = useCallback((settled: Array<PromiseSettledResult<any> | undefined>) => {
    lastResults.current = settled;
    startAsked.current = 0;
    // A read not answered yet (only after Continue anyway) counts as a failed one.
    const result = settled.map((item): PromiseSettledResult<any> => item ?? { status: "rejected", reason: new Error(NOT_ANSWERED) });
    const value = (i: number): any =>
      result[i].status === "fulfilled" ? (result[i] as PromiseFulfilledResult<any>).value : undefined;
    /** Why part `i` has no usable answer ("" = it has one, or is still being read), and whether that is worth asking again. */
    const failure = (i: number): { text: string; transient: boolean } => {
      const item = result[i];
      if (item.status === "rejected") return { text: formatError(item.reason), transient: transientFailure(item.reason) };
      return { text: "", transient: false };
    };
    const errors: string[] = [];
    result.forEach((item, index) => {
      if (item.status !== "rejected") return;
      if (index === 4 && notServed(item.reason)) return;
      // The picker says its own error (next to the control).
      if (index === 6) return;
      errors.push(
        `${["Workflows", "Workspace policy", "Tools", "Capabilities", "Shared workflows", "Gateway defaults"][index]}: ${formatError(item.reason)}`,
      );
    });
    // A policy answer that is not one (200 with null) is the missing policy it stands for.
    const policyFailure = failure(1);
    if (result[1] && !policyFailure.text && (!value(1) || typeof value(1) !== "object")) {
      policyFailure.text = "the gateway answered without a workspace policy";
      policyFailure.transient = true;
      errors.push(`Workspace policy: ${policyFailure.text}`);
    }
    let toolCatalog: ToolCatalogItem[] = [];
    const toolsFailure = failure(2);
    if (result[2]?.status === "fulfilled") {
      try {
        toolCatalog = kitToolCatalog(value(2));
      } catch (reason) {
        errors.push(`Tools: ${formatError(reason)}`);
        toolsFailure.text = formatError(reason);
      }
    }
    let executable: CatalogState["executable"];
    if (result[6].status === "rejected")
      executable = { status: "error", data: null, error: `Workflows for this app: ${formatError((result[6] as PromiseRejectedResult).reason)}`, transient: transientFailure((result[6] as PromiseRejectedResult).reason) };
    else {
      try {
        executable = { status: "ready", data: withoutNotesEntries(parseExecutableWorkflows(value(6), CODE_AGENT_INTERFACE)), error: "", transient: false };
      } catch (reason: any) {
        // A gateway that does not filter per app is said, never papered over.
        executable = { status: "error", data: null, error: String(reason?.message || reason), transient: false };
      }
    }
    const sharedFailure = failure(4);
    // The parts to read again: those without an answer, and whether that is for want of one.
    failedParts.current = [0, 1, 2, 4, 5, 6]
      .map((index) => ({ index, why: index === 1 ? policyFailure : index === 2 ? toolsFailure : failure(index) }))
      .filter(({ index, why }) => why.text && !(index === 4 && notServed((result[4] as any).reason)))
      // A read not answered yet is still in flight: asked again only when the person asks.
      .map(({ index, why }) => ({ index, transient: why.transient && Boolean(settled[index]) }));
    setState((previous) => {
      const shown = previous.startSet.for === identity;
      const had = (part: string) =>
        shown && !previous.startSet.missing.some((line) => line.startsWith(`${part}: `));
      const missing: string[] = [];
      const refused: string[] = [];
      const part = <T,>(name: (typeof ESSENTIAL_PARTS)[number], why: { text: string; transient: boolean }, fresh: () => T, kept: T): T => {
        if (!why.text) return fresh();
        if (why.transient && had(name)) return kept;
        missing.push(`${name}: ${why.text}`);
        if (!why.transient) refused.push(`${name}: ${why.text}`);
        return fresh();
      };
      const listing = part("Workflows", failure(0), () => ({ workflows: normalizeWorkflowCatalog(value(0), value(4)), gatewayDefault: gatewayDefaultFromEnvelope(value(0)) }), { workflows: previous.workflows, gatewayDefault: previous.gatewayDefault });
      const policy = part("Workspace policy", policyFailure, () => (value(1) && typeof value(1) === "object" ? normalizeWorkspacePolicy(value(1)) : null), previous.policy);
      const tools = part("Tools", toolsFailure, () => ({ tools: normalizeToolCatalog(value(2)), toolCatalog, toolWarnings: toolCatalogWarnings(value(2)) }), { tools: previous.tools, toolCatalog: previous.toolCatalog, toolWarnings: previous.toolWarnings });
      // This app's workflow list (the picker, and where an account's or a saved choice is found).
      let appList = executable;
      if (executable.status === "error" && executable.transient && shown && previous.executable.data) {
        appList = { status: "ready", data: previous.executable.data, error: "", transient: false };
        errors.push(executable.error);
      }
      // Lists whose read failed for want of an answer, with nothing kept: a person's own choice
      // that only they could name cannot be resolved (workspace_readiness.ts).
      const unread: string[] = [];
      if (appList.status === "error" && appList.transient) unread.push(appList.error);
      if (sharedFailure.text && sharedFailure.transient) unread.push(`Shared workflows: ${sharedFailure.text}`);
      return {
        ...previous,
        executable: appList,
        ...listing,
        policy,
        ...tools,
        defaultModel: failure(5).text && failure(5).transient && shown ? previous.defaultModel : defaultTextRoute(value(5)),
        loading: false,
        startSet: { for: identity, missing, unread, refused },
        startWait: { pending: [], asked: 0 },
        // The conversation list says its own error whenever it lands (listConversations).
        errors: [...errors, ...previous.errors.filter((e) => e.startsWith("Conversations: "))],
      };
    });
  }, [identity]);
  /**
   * Read again only the parts of the start set that have no answer (the readiness gate's Retry):
   * not the whole start set, not the conversation list. `onlyTransient`: only those that failed for
   * want of an answer (the automatic Retry; a refusal is asked again only when the person asks).
   * A full load superseding it wins.
   */
  const retryStartSet = useCallback(async (onlyTransient: boolean) => {
    const previous = lastResults.current;
    const parts = failedParts.current.filter((part) => !onlyTransient || part.transient).map((part) => part.index);
    if (!identity || !previous || !parts.length) return;
    const gen = generation.current;
    const signal = pending.current?.signal;
    const fresh = await Promise.allSettled(parts.map((index) => gatewayRequest(gatewayApiPath(START_PATHS[index]), { signal })));
    if (generation.current !== gen || lastResults.current !== previous) return;
    parts.forEach((index, at) => {
      previous[index] = fresh[at];
      if (fresh[at].status === "rejected" && (fresh[at] as PromiseRejectedResult).reason?.status === 401) onAuthError();
    });
    land(previous);
  }, [identity, land, onAuthError]);
  useEffect(() => {
    // A new identity starts again at one page of conversations.
    visible.current = CONVERSATIONS_PAGE;
    setState(empty);
    void refresh();
    return () => {
      generation.current += 1;
      listGeneration.current += 1;
      pending.current?.abort();
      listPending.current?.abort();
    };
  }, [refresh]);
  const loadMore = useCallback(() => {
    visible.current += CONVERSATIONS_PAGE;
    void loadConversations();
  }, [loadConversations]);
  /** Archived (round 6): drop it from the shown list and count it now; the list reload confirms. */
  const forgetSession = useCallback((sessionId: string) => {
    // The last runs page too: it is what a rename answer redraws the list from.
    if (lastRuns.current) lastRuns.current = withoutSession(lastRuns.current, sessionId);
    setState((s) => ({
      ...s,
      sessions: s.sessions.filter((item) => item.sessionId !== sessionId),
      archivedSessions: s.archivedSessions + 1,
    }));
    void loadConversations();
  }, [loadConversations]);
  /**
   * Rename (or, with "", clear the name of) a conversation: shown at once, the gateway's normalised
   * name once it answers, the previous name again if it refuses (the rejection is the caller's to
   * show). Only the name changes: the order and the "updated" times stay the list's.
   */
  const renameSession = useCallback(async (sessionId: string, title: string) => {
    const show = () =>
      setState((s) => ({ ...s, sessions: lastRuns.current ? pageOf(lastRuns.current).sessions : titles.current.apply(s.sessions) }));
    const turn = titles.current.begin(sessionId, title, listGeneration.current);
    show();
    let stored: Awaited<ReturnType<typeof storeSessionTitle>>;
    try {
      stored = await storeSessionTitle(sessionId, title, gatewayRequest);
    } catch (reason: any) {
      titles.current.refused(sessionId, turn);
      show();
      if (reason?.status === 401) onAuthError();
      if (reason instanceof RenameTimeout) {
        // The gateway may have stored it anyway: read the list once, and if the name is there it was
        // not refused after all.
        await loadConversations();
        const listed = lastRuns.current ? normalizeSessionSummaries(lastRuns.current).find((item) => item.sessionId === sessionId) : undefined;
        if (listed && sameName(listed.title, title)) return;
      }
      throw reason;
    }
    titles.current.stored(sessionId, turn, stored.title, listGeneration.current);
    show();
  }, [onAuthError, loadConversations]); // eslint-disable-line react-hooks/exhaustive-deps
  /** The Automations section's Retry when the capabilities failed or did not answer: that read again. */
  const refreshCapabilities = useCallback(async () => {
    if (!identity) return;
    await readCapabilities(generation.current, pending.current?.signal).catch((reason: any) => {
      if (reason?.status === 401) onAuthError();
    });
  }, [identity, onAuthError, readCapabilities]);
  /** Continue anyway: apply the start set now; a read not answered yet counts as a failed one. */
  const settleNow = useCallback(() => {
    if (!identity || !lastResults.current || forced.current) return;
    forced.current = true;
    land(lastResults.current);
  }, [identity, land]);
  return { ...state, refresh, retryStartSet, refreshCapabilities, settleNow, refreshSessions: loadConversations, loadMore, forgetSession, renameSession };
}

/**
 * Calls `refresh` (the conversation list and the read marks) 500 ms after the person's event
 * stream moves (backlog 1047). The stream's first catch-up after sign-in replays the history up to now,
 * which the catalog's startup list, asked before, already shows: the cursor that catch-up ends on is
 * the baseline, and only a move past it reads the list again (CODE-WEB-LOAD-PROFILE 2026-11-10, §3.3:
 * reading it again for the catch-up cost one more runs listing, archived listing and session-reads
 * read on every load). `staleAtFollow` (me_events.ts listStaleAtFollow): the catch-up went past the
 * stream's head read before the lists, or that head is not known; the list is then read once more at
 * follow start, so an event recorded during the load is never left unshown until the next one.
 */
export function useRefreshOnEvents(identity: string, cursor: number, following: boolean, refresh: () => void, staleAtFollow = false): void {
  const listed = useRef<{ identity: string; cursor: number | null; atFollow: boolean }>({ identity, cursor: null, atFollow: false });
  useEffect(() => {
    if (listed.current.identity !== identity) listed.current = { identity, cursor: null, atFollow: false };
    const seen = listed.current;
    if (seen.cursor === null) {
      if (!following) return;
      seen.cursor = cursor;
      seen.atFollow = staleAtFollow;
    }
    if (!seen.atFollow && cursor <= seen.cursor) return;
    const timer = setTimeout(() => {
      seen.cursor = Math.max(seen.cursor ?? 0, cursor);
      seen.atFollow = false;
      refresh();
    }, seen.atFollow ? 0 : 500);
    return () => clearTimeout(timer);
  }, [identity, cursor, following, refresh, staleAtFollow]);
}

export async function fetchWorkflowSchema(
  workflow: WorkflowDefinition,
  signal?: AbortSignal,
): Promise<Record<string, any> | undefined> {
  if (workflow.inputSchema) return normalizeInputSchema(workflow.inputSchema);
  if (!workflow.bundleId) return undefined;
  const bundle = encodeURIComponent(workflow.bundleId);
  const flow = encodeURIComponent(workflow.flowId);
  const path =
    workflow.registryScope === "tenant_catalog" && workflow.bundleVersion
      ? gatewayApiPath(`workflow-catalog/${bundle}/versions/${encodeURIComponent(workflow.bundleVersion)}/flows/${flow}/input_schema?scope=tenant`)
      : gatewayApiPath(`bundles/${bundle}/flows/${flow}/input_schema${workflow.bundleVersion ? `?bundle_version=${encodeURIComponent(workflow.bundleVersion)}` : ""}`);
  const data = await gatewayRequest(path, { signal });
  const schema = normalizeInputSchema(data);
  if (
    !schema ||
    data?.native_loop_factory ||
    data?.version !== 1 ||
    !Array.isArray(data?.inputs) ||
    !data?.input_data_schema ||
    !Array.isArray(schema.required) ||
    !schema.required.length
  )
    return schema;

  // Do not guess which fields are optional by their names, nor require a
  // Gateway upgrade for normal chat. Read author intent from the same selected
  // bundle/version/registry via the existing authenticated authoring endpoint.
  const version = workflow.bundleVersion || data.bundle_version;
  if (!version)
    throw new Error(
      "The Gateway did not identify the workflow version. Refresh workflows and retry.",
    );
  const selected = {
    bundle_id: workflow.bundleId,
    bundle_version: version,
    flow_id: workflow.flowId,
  };
  const assertSelection = (response: any) => {
    for (const [key, expected] of Object.entries(selected))
      if (response?.[key] !== expected)
        throw new Error(
          "The Gateway returned inputs for a different workflow version. Refresh workflows and retry.",
        );
    if (
      workflow.registryScope === "tenant_catalog" &&
      response?.registry_scope !== "tenant_catalog"
    )
      throw new Error(
        "The Gateway returned inputs from a different workflow registry. Refresh workflows and retry.",
      );
  };
  assertSelection(data);
  const sourcePath =
    workflow.registryScope === "tenant_catalog"
      ? gatewayApiPath(`workflow-catalog/${bundle}/versions/${encodeURIComponent(version)}/flows/${flow}?scope=tenant`)
      : gatewayApiPath(`bundles/${bundle}/flows/${flow}?bundle_version=${encodeURIComponent(version)}`);
  const source = await gatewayRequest(sourcePath, { signal });
  assertSelection(source);
  return reconcileVisualFlowSchema(schema, source.flow);
}
