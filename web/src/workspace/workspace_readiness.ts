import { publishedWorkflowChoices, type WorkflowDefinition } from "./catalog";
import { CODE_AGENT_INTERFACE, GATEWAY_DEFAULT, reconcileSelection } from "./workflow_selection";

/**
 * When AbstractCode can start a turn (operator 2026-12-12: right after an update, a message typed while
 * the gateway was still answering was refused with "Choose a workflow first."; Try again a moment later
 * worked). One definition, used by the readiness gate over the workspace, by the composer (which holds
 * Send while something is missing) and by every start of a turn (held_start.ts).
 *
 * Ready = signed in, and for this signed-in identity:
 *  1. the catalog's start set has landed (`startSet.for === identity`): the workflows and the gateway
 *     default (`GET /bundles`), the workspace policy and the tool catalog, which a turn's start reads
 *     (use_workspace_catalog.ts: a turn must not go out before the tool choices and the policy are
 *     known), together with the capabilities, the model defaults and this app's workflow list;
 *  2. none of the parts a turn cannot go without is missing (`startSet.missing`, in the gateway's
 *     words): the workflows and the workspace policy always; the tools only when the person has tool
 *     choices of their own to send (without any, nothing about tools is sent with a run). The other
 *     parts (capabilities, model defaults, shared workflows) only change how a turn is sent and say
 *     their own error on the page;
 *  3. for a new conversation (no run yet), the account's default workflow has been read: an answer,
 *     a refusal or a gateway without that route are all settled; a read that got no answer is a
 *     failure (the choice is unknown). An opened conversation continues with its own workflow and
 *     does not need it;
 *  4. the workflow the next turn must use resolves: the person's own choice for a new conversation
 *     (the account's default, or the one saved in this browser), or an opened conversation's own
 *     workflow. When a list that could name it failed for want of an answer (or has not answered,
 *     after Continue anyway) it is a failure that names it (`choiceUnresolved`), never the gateway
 *     default; found nowhere with every list answered is the existing "workflow gone" refusal;
 *  5. a conversation opened from a link or a reload has its last turn read (its workspace and workflow
 *     continue from it);
 *  6. the workflow the next turn uses (the settled selection: selectionForTurn) has its inputs read.
 * A gateway with no default agent workflow and no workflow listed is ready: there is nothing to wait
 * for, and the page says so.
 *
 * Each failure says whether it was for want of an answer (`retry`: asked again by itself) or a
 * refusal (asked again only when the person asks).
 */
export type StartSet = {
  /** The identity whose start set is on screen ("" = none yet, or emptied for a new sign-in). */
  for: string;
  /** The parts a turn may not go without that have no answer on screen, in the gateway's words. */
  missing: string[];
  /** Lists that could name a person's choice whose read got no answer, with nothing kept. */
  unread: string[];
  /** The lines of `missing` that are refusals (401, 403, 404, ...): not asked again by themselves. */
  refused: string[];
};

export type ReadinessInput = {
  connected: boolean;
  identity: string;
  startSet: StartSet;
  /** The person has tool choices of their own (a stored tool layer, or one still to migrate). */
  toolChoices: boolean;
  /** The next turn starts a new conversation (no run yet): only then does the account's default matter. */
  newConversation: boolean;
  account: { status: "loading" | "ok" | "unsupported" | "error"; message?: string; transient?: boolean };
  /** Why the person's own choice cannot be resolved for want of an answer ("" = it can, or it has none). */
  choiceUnresolved: string;
  /** An open conversation's last turn: being read, read, or why it could not be. */
  restore: { reading: boolean; error: string; transient?: boolean };
  /** The workflow the next turn uses (null = none resolved). */
  workflow: { id: string; name: string } | null;
  /** The id of the workflow whose inputs were read (or failed to be read); "" = none yet. */
  schemaFor: string;
  schemaError: string;
  schemaTransient?: boolean;
};

/** What is being waited for, or what failed (`about`: which part, for the gate's actions and Retry). */
export type ReadinessPart = "catalog" | "account" | "choice" | "conversation" | "inputs";

export type Readiness =
  | { state: "signed-out" }
  | { state: "ready" }
  | { state: "waiting"; what: string; about: ReadinessPart }
  /** `retry`: the parts that failed for want of an answer (asked again by themselves). */
  | { state: "failed"; problems: string[]; about: ReadinessPart[]; retry: ReadinessPart[] };

/** The parts of the catalog's start set a turn may not go without (the labels of their errors). */
export const ESSENTIAL_PARTS = ["Workflows", "Workspace policy", "Tools"] as const;

export const WAITING_FOR_CATALOG = "Reading your workflows, tools and workspace policy from the gateway…";
export const WAITING_FOR_ACCOUNT = "Reading your account's default workflow…";
export const WAITING_FOR_CONVERSATION = "Reading this conversation from the gateway…";
export const TOOLS_NEEDED = "Your tool choices cannot be applied until the gateway lists its tools.";

export function workspaceReadiness(input: ReadinessInput): Readiness {
  if (!input.connected || !input.identity) return { state: "signed-out" };
  if (input.startSet.for !== input.identity) return { state: "waiting", what: WAITING_FOR_CATALOG, about: "catalog" };
  const problems: string[] = [];
  const about: ReadinessPart[] = [];
  const retry: ReadinessPart[] = [];
  const counts = (line: string) => input.toolChoices || !line.startsWith("Tools: ");
  const missing = input.startSet.missing.filter(counts);
  if (missing.length) {
    problems.push(...missing);
    if (missing.some((line) => line.startsWith("Tools: "))) problems.push(TOOLS_NEEDED);
    about.push("catalog");
    if (missing.some((line) => !input.startSet.refused.includes(line))) retry.push("catalog");
  }
  const account = input.newConversation ? input.account : { status: "ok" as const };
  if (account.status === "error" && account.transient) {
    problems.push(`Your account's default workflow: ${account.message || "no answer"}`);
    about.push("account");
    retry.push("account");
  }
  if (input.choiceUnresolved) {
    problems.push(input.choiceUnresolved);
    about.push("choice");
    retry.push("choice");
  }
  if (input.restore.error) {
    problems.push(`This conversation: ${input.restore.error}`);
    about.push("conversation");
    if (input.restore.transient) retry.push("conversation");
  }
  if (problems.length) return { state: "failed", problems, about, retry };
  if (account.status === "loading") return { state: "waiting", what: WAITING_FOR_ACCOUNT, about: "account" };
  if (input.restore.reading) return { state: "waiting", what: WAITING_FOR_CONVERSATION, about: "conversation" };
  if (input.workflow && input.schemaFor !== input.workflow.id)
    return { state: "waiting", what: `Reading the inputs of ${input.workflow.name}…`, about: "inputs" };
  if (input.workflow && input.schemaError)
    return { state: "failed", problems: [`The inputs of ${input.workflow.name}: ${input.schemaError}`], about: ["inputs"], retry: input.schemaTransient ? ["inputs"] : [] };
  return { state: "ready" };
}

/**
 * Why a turn cannot start now, or "" when it can. A start during a wait or after a failure first
 * waits or reads again (held_start.ts); this is said only when that did not help. Never "Choose a
 * workflow first." for a wait.
 */
export function turnNotReady(readiness: Readiness): string {
  if (readiness.state === "waiting")
    return `AbstractCode is not ready yet: ${lowerFirst(readiness.what)} Nothing was sent.`;
  if (readiness.state === "failed")
    return `AbstractCode could not read what a turn needs from the gateway. ${readiness.problems.join(" ")}`;
  return "";
}

function lowerFirst(text: string): string {
  return text ? text[0].toLowerCase() + text.slice(1) : text;
}

/** What the readiness gate shows; null = no gate. `overdue`: the wait has gone unanswered too long. */
export type GateView =
  | { kind: "waiting"; what: string; about: ReadinessPart; overdue: boolean }
  | { kind: "failed"; problems: string[]; about: ReadinessPart[] };

/**
 * The gate covers the first readiness of a sign-in. It does not come back once ready (`latched`),
 * nor, once the person chose Continue anyway (`dismissed`), for anything, wait or failure, until the
 * catalog is emptied for a new sign-in. After that, what is missing is the composer's to say
 * (composerHold).
 */
export function gateView(readiness: Readiness, options: { latched: boolean; dismissed: boolean; overdue?: boolean }): GateView | null {
  if (options.latched || options.dismissed) return null;
  if (readiness.state === "waiting") return { kind: "waiting", what: readiness.what, about: readiness.about, overdue: Boolean(options.overdue) };
  if (readiness.state === "failed") return { kind: "failed", problems: readiness.problems, about: readiness.about };
  return null;
}

/** What the composer says while Send waits; `failed`: a failure; `retry`: the note offers Retry (a failure, or a wait gone unanswered too long). */
export type ComposerHold = { text: string; failed: boolean; retry: boolean };

/**
 * Without the gate (after the first readiness, or after Continue anyway), anything missing holds the
 * composer's Send and Enter with what is being read or what failed; typing goes on, and nothing is a
 * red error. A running conversation is never held (guidance and answers do not start a turn).
 */
export function composerHold(readiness: Readiness, options: { gateShown: boolean; active: boolean; overdue?: boolean }): ComposerHold | null {
  if (options.gateShown || options.active) return null;
  if (readiness.state === "waiting") return { text: readiness.what, failed: false, retry: Boolean(options.overdue) };
  if (readiness.state === "failed") return { text: readiness.problems.join(" "), failed: true, retry: true };
  return null;
}

/**
 * The composer's controls. Busy while a run is under way or starting, while Send is held for
 * readiness, or while a start waits for it (`heldStart`). Steering only for a run under way. Stop
 * for a run under way or starting, and for a start that waits (it cancels that start); never for a
 * plain hold, where there is nothing to stop.
 */
export function composerControls(options: {
  locked: boolean;
  stoppingStart: boolean;
  hold: ComposerHold | null;
  heldStart: boolean;
  sending: boolean;
  paused: boolean;
}): { busy: boolean; busyLabel: string; steer: boolean; stop: boolean } {
  const holding = Boolean(options.hold) || options.heldStart;
  const running = options.locked && !options.stoppingStart;
  return {
    busy: running || holding,
    busyLabel: options.heldStart || (holding && !running) ? "Waiting…" : options.sending ? "Starting…" : options.paused ? "Paused" : "Working…",
    steer: running && !options.heldStart,
    stop: running || options.heldStart,
  };
}

/** The app's global keyboard shortcuts; none while the readiness gate is up. */
export function appShortcut(event: { key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean }, gateUp: boolean): "search" | "new-conversation" | null {
  if (gateUp || !(event.metaKey || event.ctrlKey)) return null;
  const key = event.key.toLowerCase();
  if (key === "k") return "search";
  if (key === "n" && event.shiftKey) return "new-conversation";
  return null;
}

/**
 * Whether a run's end reads the lists again (the conversation list, and the start set when nothing
 * is being read). Every run this page started does, however fast it was, and every run seen under
 * way. The one that does not is a run already over when the conversation opened on page load: the
 * first load lists the conversations itself (reading it again read the whole start set twice).
 */
export function listsAfterRunEnd(options: {
  terminal: boolean;
  runId: string;
  startedHere: boolean;
  seenLive: boolean;
  openedOnLoad: boolean;
  /** The first load (or a later read) is in flight. */
  loading: boolean;
}): "none" | "conversations" | "all" {
  if (!options.terminal || !options.runId) return "none";
  if (!options.startedHere && !options.seenLive && options.openedOnLoad) return "none";
  return options.loading ? "conversations" : "all";
}

/** The delay before the automatic Retry after `attempt` failed ones: 2 s, 4 s, 8 s, then 15 s. */
export function retryDelay(attempt: number): number {
  return Math.min(2000 * 2 ** Math.max(0, attempt), 15_000);
}

/**
 * The workflows a person's own choice is looked for in: this app's workflow list when the gateway
 * gave one (`GET /bundles?executable_for=…`, exactly as given); otherwise the agent workflows of the
 * full listing (`GET /bundles`), one version per bundle as new runs see them (publishedWorkflowChoices),
 * plus each private copy that a shared copy of the same bundle hides there (a private account value,
 * "bundle:flow", names the private copy). The gateway still decides at the start whether this person
 * may run it.
 */
export function choicesForSelection(appList: readonly WorkflowDefinition[] | null, workflows: readonly WorkflowDefinition[]): readonly WorkflowDefinition[] {
  if (appList) return appList;
  const agent = (rows: readonly WorkflowDefinition[]) => rows.filter((workflow) => workflow.interfaces.includes(CODE_AGENT_INTERFACE));
  const published = agent(publishedWorkflowChoices(workflows));
  const shadowed = agent(publishedWorkflowChoices(workflows.filter((workflow) => (workflow.registryScope ?? "private") === "private")))
    .filter((workflow) => !published.some((other) => other.id === workflow.id));
  return [...published, ...shadowed];
}

/**
 * Why the person's own choice cannot be resolved for want of an answer, or "". A choice that a
 * list which did answer does not hold is gone (the gateway default applies, as before); one that
 * only an unanswered list could hold is unknown.
 */
export function unresolvedChoice(options: {
  /** The account's value ("bundle:flow", "catalog:bundle:flow"), or the selection saved in this browser; "" = none of their own. */
  choice: string;
  resolved: boolean;
  unread: readonly string[];
}): string {
  if (!options.choice || options.choice === GATEWAY_DEFAULT || options.resolved || !options.unread.length) return "";
  return `Your workflow (${options.choice}) could not be found: ${options.unread.join(" ")}`;
}

/**
 * The opened conversation's own workflow, read and not applied yet by its effect (`seenKey`: the key
 * the effect applied last), with the key to apply. Undefined choice = nothing to apply.
 */
export function pendingConversationChoice(options: {
  sessionId: string;
  runId: string;
  /** conversationSelection(...) once the conversation's last turn is read (undefined before). */
  choice: string | undefined;
  seenKey: string;
}): { key: string; choice: string | undefined } {
  const key = options.runId && options.choice ? `${options.sessionId}|${options.runId}|${options.choice}` : "";
  return { key, choice: key && key !== options.seenKey ? options.choice : undefined };
}

/**
 * The selection the next turn uses, as the effects in app.tsx will settle it: an opened conversation's
 * own workflow once its last turn is read (`conversation`: read, not applied yet), the account's default
 * for a fresh conversation once it is read (`accountPending`), then a saved selection the lists no
 * longer hold replaced by a valid one (reconcileSelection) once the lists are known. Computed while
 * rendering, so a start between an answer landing and those effects running never sends a stale
 * selection (or none: "Choose a workflow first." while the gateway has a default).
 */
export function selectionForTurn(options: {
  selection: string;
  preferred: string;
  accountPending: boolean;
  /** The opened conversation's workflow, read and not applied yet (undefined = nothing to apply). */
  conversation?: string;
  /** The catalog's lists are this identity's and the choices are known (not being read again). */
  listed: boolean;
  visible: readonly WorkflowDefinition[];
  workflows: readonly WorkflowDefinition[];
  runId: string;
}): string {
  let next = options.selection;
  if (options.conversation && options.runId) next = options.conversation;
  else if (options.accountPending && !options.runId && options.visible.length) next = options.preferred;
  if (options.listed && options.workflows.length)
    next = reconcileSelection({
      selection: next,
      preferred: options.preferred,
      visible: options.visible,
      workflows: options.workflows,
      runId: options.runId,
    });
  return next;
}

/**
 * The workflow the next turn must use, whether it is found in the lists on screen, and the lists
 * that could have named it but got no answer (review round 4, W1). A new conversation: the person's own choice,
 * looked for in this app's list, the full listing and the shared list. An opened conversation: its
 * own workflow, looked for in the full listing (always answered once listed) and the shared list.
 * Feeds `choiceUnresolved`: never the gateway default while a list that could name it got no answer.
 */
export function turnWorkflowChoice(options: {
  runId: string;
  /** An opened conversation's last turn is read and its workflow is not in the lists on screen. */
  conversationUnresolved: boolean;
  conversationWorkflow: string;
  ownChoice: string;
  ownChoiceFound: boolean;
  unread: readonly string[];
}): { choice: string; found: boolean; unread: string[] } {
  if (options.runId) {
    const shared = (lines: readonly string[]) => lines.filter((line) => line.startsWith("Shared workflows"));
    return {
      choice: options.conversationUnresolved ? options.conversationWorkflow : "",
      found: !options.conversationUnresolved,
      unread: shared(options.unread),
    };
  }
  return { choice: options.ownChoice, found: options.ownChoiceFound, unread: [...options.unread] };
}
