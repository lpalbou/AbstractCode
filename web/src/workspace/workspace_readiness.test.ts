// The readiness gate (operator 2026-12-12): right after an update, a message typed while the gateway was
// still answering was refused with "Could not send this message: Choose a workflow first." The
// composer took it while the catalog's start set (workflows, tool choices, workspace policy) was
// unanswered: the gateway default was still "loading", so no workflow resolved. These pin the one
// definition of "ready" and the rules around it (review 2026-12-12, A1-A13).
import { describe, expect, it } from "vitest";

import type { WorkflowDefinition } from "./catalog";
import { CODE_AGENT_INTERFACE, GATEWAY_DEFAULT } from "./workflow_selection";
import {
  TOOLS_NEEDED,
  appShortcut,
  composerControls,
  listsAfterRunEnd,
  pendingConversationChoice,
  WAITING_FOR_ACCOUNT,
  WAITING_FOR_CATALOG,
  WAITING_FOR_CONVERSATION,
  turnWorkflowChoice,
  choicesForSelection,
  composerHold,
  gateView,
  retryDelay,
  selectionForTurn,
  turnNotReady,
  unresolvedChoice,
  workspaceReadiness,
  type ReadinessInput,
} from "./workspace_readiness";

const ME = '["http://gw","t1","","tester"]';
const BASIC = { id: "private:basic-agent@0.0.5:81795ea9", name: "Basic agent" };
const ready: ReadinessInput = {
  connected: true,
  identity: ME,
  startSet: { for: ME, missing: [], unread: [], refused: [] },
  toolChoices: false,
  newConversation: true,
  account: { status: "ok" },
  choiceUnresolved: "",
  restore: { reading: false, error: "" },
  workflow: BASIC,
  schemaFor: BASIC.id,
  schemaError: "",
};
const at = (changes: Partial<ReadinessInput>) => workspaceReadiness({ ...ready, ...changes });
const set = (missing: string[], unread: string[] = [], refused: string[] = []) => ({ for: ME, missing, unread, refused });

describe("what ready means (workspaceReadiness)", () => {
  it("is ready once the start set, the account's default and the workflow's inputs are in", () => {
    expect(at({})).toEqual({ state: "ready" });
  });

  it("signed out is not the gate's business (the connection dialog covers it)", () => {
    expect(at({ connected: false })).toEqual({ state: "signed-out" });
    expect(at({ identity: "" })).toEqual({ state: "signed-out" });
  });

  it("waits for the start set: none yet, emptied for a new sign-in, or another identity's", () => {
    expect(at({ startSet: { for: "", missing: [], unread: [], refused: [] } })).toEqual({ state: "waiting", what: WAITING_FOR_CATALOG, about: "catalog" });
    expect(at({ startSet: { for: '["http://gw","t1","","someone"]', missing: [], unread: [], refused: [] } }).state).toBe("waiting");
    // The state the operator's Enter met: no workflow resolved because nothing had answered yet.
    expect(at({ startSet: { for: "", missing: [], unread: [], refused: [] }, workflow: null, schemaFor: "" }).state).toBe("waiting");
  });

  it("the workflows and the policy, missing, are a failure in the gateway's words; a refusal is not asked again by itself", () => {
    expect(at({ startSet: set(["Workspace policy: HTTP 503"]) })).toEqual({ state: "failed", problems: ["Workspace policy: HTTP 503"], about: ["catalog"], retry: ["catalog"] });
    expect(at({ startSet: set(["Workspace policy: HTTP 403"], [], ["Workspace policy: HTTP 403"]) })).toEqual({ state: "failed", problems: ["Workspace policy: HTTP 403"], about: ["catalog"], retry: [] });
  });

  it("the tools, missing, matter only to a person with tool choices of their own (A5)", () => {
    expect(at({ startSet: set(["Tools: HTTP 500"]) })).toEqual({ state: "ready" });
    expect(at({ startSet: set(["Tools: HTTP 500"]), toolChoices: true })).toEqual({ state: "failed", problems: ["Tools: HTTP 500", TOOLS_NEEDED], about: ["catalog"], retry: ["catalog"] });
  });

  it("waits for the account's default; a refusal or an older gateway is settled; no answer is a failure", () => {
    expect(at({ account: { status: "loading" } })).toEqual({ state: "waiting", what: WAITING_FOR_ACCOUNT, about: "account" });
    expect(at({ account: { status: "error", message: "bad answer" } }).state).toBe("ready");
    expect(at({ account: { status: "unsupported" } }).state).toBe("ready");
    expect(at({ account: { status: "error", message: "HTTP 500", transient: true } })).toEqual({
      state: "failed",
      problems: ["Your account's default workflow: HTTP 500"],
      about: ["account"],
      retry: ["account"],
    });
  });

  it("an opened conversation does not need the account's default (finding 8)", () => {
    expect(at({ newConversation: false, account: { status: "error", message: "HTTP 500", transient: true } })).toEqual({ state: "ready" });
    expect(at({ newConversation: false, account: { status: "loading" } })).toEqual({ state: "ready" });
    // (Its own workflow is what a choice stands for then: turnWorkflowChoice; see below.)
  });


  it("a choice that cannot be resolved for want of an answer is a failure (A1)", () => {
    expect(at({ choiceUnresolved: "Your workflow (catalog:x:y) could not be found: Shared workflows: HTTP 502" })).toEqual({
      state: "failed",
      problems: ["Your workflow (catalog:x:y) could not be found: Shared workflows: HTTP 502"],
      about: ["choice"],
      retry: ["choice"],
    });
  });

  it("waits for an opened conversation's last turn; a failed read is a failure about it, asked again only if for want of an answer (A7, B4)", () => {
    expect(at({ restore: { reading: true, error: "" } })).toEqual({ state: "waiting", what: WAITING_FOR_CONVERSATION, about: "conversation" });
    expect(at({ restore: { reading: false, error: "HTTP 500", transient: true } })).toEqual({ state: "failed", problems: ["This conversation: HTTP 500"], about: ["conversation"], retry: ["conversation"] });
    expect(at({ restore: { reading: false, error: "HTTP 404", transient: false } })).toEqual({ state: "failed", problems: ["This conversation: HTTP 404"], about: ["conversation"], retry: [] });
  });

  it("waits for the workflow's inputs, even in the render before their read is marked as loading", () => {
    expect(at({ schemaFor: "" })).toEqual({ state: "waiting", what: "Reading the inputs of Basic agent…", about: "inputs" });
    expect(at({ schemaFor: "private:other" }).state).toBe("waiting");
    expect(at({ schemaError: "404" })).toEqual({ state: "failed", problems: ["The inputs of Basic agent: 404"], about: ["inputs"], retry: [] });
    expect(at({ schemaError: "502", schemaTransient: true })).toMatchObject({ retry: ["inputs"] });
  });

  it("a gateway with no workflow at all is ready: nothing more will come, the page says so", () => {
    expect(at({ workflow: null, schemaFor: "" })).toEqual({ state: "ready" });
  });

  it("failures are all said at once, before any wait", () => {
    const both = at({ startSet: set(["Workflows: HTTP 502"]), restore: { reading: false, error: "x", transient: true }, account: { status: "loading" } });
    expect(both).toEqual({ state: "failed", problems: ["Workflows: HTTP 502", "This conversation: x"], about: ["catalog", "conversation"], retry: ["catalog", "conversation"] });
  });
});

describe("what a start says when it cannot go (turnNotReady)", () => {
  it("never 'Choose a workflow first.', never 'send it again'", () => {
    const waiting = turnNotReady(at({ startSet: { for: "", missing: [], unread: [], refused: [] }, workflow: null }));
    expect(waiting).toBe("AbstractCode is not ready yet: reading your workflows, tools and workspace policy from the gateway… Nothing was sent.");
    expect(waiting).not.toMatch(/Choose a workflow|send it again/);
    expect(turnNotReady(at({ startSet: set(["Workflows: boom"]) }))).toBe("AbstractCode could not read what a turn needs from the gateway. Workflows: boom");
    expect(turnNotReady(at({}))).toBe("");
    expect(turnNotReady({ state: "signed-out" })).toBe("");
  });
});

describe("when the gate shows (gateView)", () => {
  const loading = at({ startSet: { for: "", missing: [], unread: [], refused: [] } });
  const failed = at({ startSet: set(["Workflows: 500"]) });

  it("covers the first wait (late or not) and a failure", () => {
    expect(gateView(loading, { latched: false, dismissed: false })).toEqual({ kind: "waiting", what: WAITING_FOR_CATALOG, about: "catalog", overdue: false });
    expect(gateView(loading, { latched: false, dismissed: false, overdue: true })).toMatchObject({ kind: "waiting", overdue: true });
    expect(gateView(failed, { latched: false, dismissed: false })).toEqual({ kind: "failed", problems: ["Workflows: 500"], about: ["catalog"] });
  });

  it("not once ready was reached for this start set (a refresh, another workflow's inputs)", () => {
    expect(gateView(at({ schemaFor: "" }), { latched: true, dismissed: false })).toBeNull();
    expect(gateView(failed, { latched: true, dismissed: false })).toBeNull();
  });

  it("Continue anyway closes it for everything, a wait as much as a failure (C1, C2)", () => {
    expect(gateView(failed, { latched: false, dismissed: true })).toBeNull();
    expect(gateView(loading, { latched: false, dismissed: true })).toBeNull();
  });

  it("never when ready or signed out", () => {
    expect(gateView({ state: "ready" }, { latched: false, dismissed: false })).toBeNull();
    expect(gateView({ state: "signed-out" }, { latched: false, dismissed: false })).toBeNull();
  });
});

describe("without the gate, anything missing holds Send (composerHold, A3)", () => {
  const conversation = at({ restore: { reading: true, error: "" } });
  it("says what is being read, or what failed", () => {
    expect(composerHold(conversation, { gateShown: false, active: false })).toEqual({ text: WAITING_FOR_CONVERSATION, failed: false, retry: false });
    expect(composerHold(at({ schemaFor: "" }), { gateShown: false, active: false })).toEqual({ text: "Reading the inputs of Basic agent…", failed: false, retry: false });
    expect(composerHold(at({ startSet: set(["Workflows: x"]) }), { gateShown: false, active: false })).toEqual({ text: "Workflows: x", failed: true, retry: true });
  });
  it("a wait gone unanswered too long offers Retry too (round 3)", () => {
    expect(composerHold(conversation, { gateShown: false, active: false, overdue: true })).toEqual({ text: WAITING_FOR_CONVERSATION, failed: false, retry: true });
  });
  it("not under the gate, not while a run is under way (guidance starts no turn), not when ready", () => {
    expect(composerHold(conversation, { gateShown: true, active: false })).toBeNull();
    expect(composerHold(conversation, { gateShown: false, active: true })).toBeNull();
    expect(composerHold(at({}), { gateShown: false, active: false })).toBeNull();
  });
});

describe("the composer's controls (composerControls)", () => {
  const base = { locked: false, stoppingStart: false, hold: null, heldStart: false, sending: false, paused: false };
  const hold = { text: WAITING_FOR_CONVERSATION, failed: false };
  it("a hold: busy, 'Waiting…', nothing to stop or steer", () => {
    expect(composerControls({ ...base, hold })).toEqual({ busy: true, busyLabel: "Waiting…", steer: false, stop: false });
  });
  it("a run under way keeps Stop and steering, held or not (B1, B14)", () => {
    expect(composerControls({ ...base, locked: true })).toEqual({ busy: true, busyLabel: "Working…", steer: true, stop: true });
    expect(composerControls({ ...base, locked: true, sending: true, hold })).toMatchObject({ busyLabel: "Starting…", steer: true, stop: true });
  });
  it("a start that waits for readiness can be stopped (it cancels that start), not steered", () => {
    expect(composerControls({ ...base, heldStart: true })).toEqual({ busy: true, busyLabel: "Waiting…", steer: false, stop: true });
  });
  it("idle: not busy", () => {
    expect(composerControls(base).busy).toBe(false);
  });
});

describe("the app's shortcuts (appShortcut, A13)", () => {
  const key = (k: string, extra: Partial<{ metaKey: boolean; ctrlKey: boolean; shiftKey: boolean }> = {}) => ({ key: k, metaKey: false, ctrlKey: true, shiftKey: false, ...extra });
  it("none while the gate is up", () => {
    expect(appShortcut(key("N", { shiftKey: true }), true)).toBeNull();
    expect(appShortcut(key("k"), true)).toBeNull();
  });
  it("search and new conversation otherwise", () => {
    expect(appShortcut(key("N", { shiftKey: true }), false)).toBe("new-conversation");
    expect(appShortcut(key("k", { ctrlKey: false, metaKey: true }), false)).toBe("search");
    expect(appShortcut(key("n"), false)).toBeNull();
    expect(appShortcut({ key: "k", metaKey: false, ctrlKey: false, shiftKey: false }, false)).toBeNull();
  });
});

describe("what a run's end reads again (listsAfterRunEnd, B7, finding 12)", () => {
  const base = { terminal: true, runId: "r", startedHere: false, seenLive: false, openedOnLoad: false, loading: false };
  it("a run this page started, however fast, and a run seen under way: the lists", () => {
    expect(listsAfterRunEnd({ ...base, startedHere: true, openedOnLoad: true })).toBe("all");
    expect(listsAfterRunEnd({ ...base, seenLive: true, openedOnLoad: true })).toBe("all");
    expect(listsAfterRunEnd({ ...base })).toBe("all");
  });
  it("only the conversation list while something is being read", () => {
    expect(listsAfterRunEnd({ ...base, startedHere: true, loading: true })).toBe("conversations");
  });
  it("nothing for a run already over when the page opened on it, nor before the end", () => {
    expect(listsAfterRunEnd({ ...base, openedOnLoad: true })).toBe("none");
    expect(listsAfterRunEnd({ ...base, terminal: false, startedHere: true })).toBe("none");
  });
});

describe("the opened conversation's own workflow, read and not applied yet (pendingConversationChoice, A4)", () => {
  it("applies until its effect has seen it", () => {
    const first = pendingConversationChoice({ sessionId: "s", runId: "r", choice: "private:basic", seenKey: "" });
    expect(first).toEqual({ key: "s|r|private:basic", choice: "private:basic" });
    expect(pendingConversationChoice({ sessionId: "s", runId: "r", choice: "private:basic", seenKey: first.key }).choice).toBeUndefined();
    expect(pendingConversationChoice({ sessionId: "s", runId: "", choice: "private:basic", seenKey: "" })).toEqual({ key: "", choice: undefined });
  });
});

describe("the automatic Retry's delays (retryDelay, A11)", () => {
  it("2 s, 4 s, 8 s, then 15 s", () => {
    expect([0, 1, 2, 3, 4, 10].map(retryDelay)).toEqual([2000, 4000, 8000, 15000, 15000, 15000]);
  });
});

const workflow = (id: string, extra: Partial<WorkflowDefinition> = {}): WorkflowDefinition => {
  const [, rest] = id.split(":", 2);
  const [bundle, flow] = [rest.split("@")[0], id.split(":").pop() as string];
  return { id, workflowId: id.slice(id.indexOf(":") + 1), bundleId: bundle, bundleVersion: (rest.split("@")[1] || "").split(":")[0], flowId: flow, name: bundle, description: "", interfaces: [CODE_AGENT_INTERFACE], registryScope: "private", isPreferredVersion: true, ...extra };
};

describe("where a person's own choice is looked for (choicesForSelection, A1)", () => {
  const basic = workflow("private:basic-agent@0.0.5:81795ea9");
  const coder = workflow("private:coder@1.0.0:main");
  const coderOld = workflow("private:coder@0.9.0:main", { isPreferredVersion: false });
  const notAgent = workflow("private:notes@1.0.0:drain", { interfaces: [] });
  it("this app's list when the gateway gave one", () => {
    expect(choicesForSelection([coder], [basic, coder])).toEqual([coder]);
  });
  it("else the agent workflows of the full listing, one version per bundle", () => {
    const found = choicesForSelection(null, [basic, coderOld, coder, notAgent]).map((w) => w.id);
    expect(found.sort()).toEqual([basic.id, coder.id].sort());
  });
  it("and the private copy a shared copy of the same bundle hides (a private account value names it)", () => {
    const shared = workflow("tenant_catalog:coder@2.0.0:main", { registryScope: "tenant_catalog" });
    const found = choicesForSelection(null, [coder, shared]).map((w) => w.id);
    expect(found.sort()).toEqual([coder.id, shared.id].sort());
  });
});

describe("a choice that cannot be resolved for want of an answer (unresolvedChoice)", () => {
  it("only when the person has a choice, it was not found, and a list got no answer", () => {
    expect(unresolvedChoice({ choice: "catalog:x:y", resolved: false, unread: ["Shared workflows: HTTP 502"] })).toBe("Your workflow (catalog:x:y) could not be found: Shared workflows: HTTP 502");
    expect(unresolvedChoice({ choice: "catalog:x:y", resolved: true, unread: ["Shared workflows: HTTP 502"] })).toBe("");
    // Every list answered and none holds it: it is gone; the gateway default applies, as before.
    expect(unresolvedChoice({ choice: "catalog:x:y", resolved: false, unread: [] })).toBe("");
    expect(unresolvedChoice({ choice: "", resolved: false, unread: ["x"] })).toBe("");
    expect(unresolvedChoice({ choice: GATEWAY_DEFAULT, resolved: false, unread: ["x"] })).toBe("");
  });
});

describe("the selection a turn uses (selectionForTurn)", () => {
  const listed = workflow("private:basic-agent@0.0.5:81795ea9");
  const other = workflow("private:coder@1.0.0:main");
  const base = { selection: GATEWAY_DEFAULT, preferred: GATEWAY_DEFAULT, accountPending: false, listed: true, visible: [listed, other], workflows: [listed, other], runId: "" };

  it("a saved workflow the gateway no longer lists falls back at once, never to 'none' (A10)", () => {
    expect(selectionForTurn({ ...base, selection: "private:gone@0.1.0:x" })).toBe(GATEWAY_DEFAULT);
    expect(selectionForTurn({ ...base, selection: "private:gone@0.1.0:x", preferred: other.id })).toBe(other.id);
  });

  it("the account's default, read and not applied yet, is what a fresh conversation sends", () => {
    expect(selectionForTurn({ ...base, accountPending: true, preferred: other.id })).toBe(other.id);
    expect(selectionForTurn({ ...base, accountPending: true, preferred: other.id, runId: "run-1" })).toBe(GATEWAY_DEFAULT);
  });

  it("an opened conversation's own workflow, read and not applied yet, is what its next turn sends (A4)", () => {
    expect(selectionForTurn({ ...base, runId: "run-1", conversation: listed.id, selection: other.id })).toBe(listed.id);
    // Applied (undefined): the person's later pick stands.
    expect(selectionForTurn({ ...base, runId: "run-1", conversation: undefined, selection: other.id })).toBe(other.id);
  });

  it("never changes a choice while the choices are being read again (A2)", () => {
    expect(selectionForTurn({ ...base, selection: "private:gone@0.1.0:x", listed: false })).toBe("private:gone@0.1.0:x");
    expect(selectionForTurn({ ...base, selection: other.id, visible: [], listed: false })).toBe(other.id);
  });
});

describe("the workflow a turn must use, for any turn (turnWorkflowChoice, review rounds 4 and 6)", () => {
  it("an opened conversation on a shared workflow whose list got no answer: a failure that names it, never the default", () => {
    const choice = turnWorkflowChoice({ runId: "run-s", conversationUnresolved: true, conversationWorkflow: "shared-coder@2.0.0:main", ownChoice: "", ownChoiceFound: true, unread: ["Shared workflows: The gateway has not answered yet.", "Workflows for this app: HTTP 502"] });
    expect(choice).toEqual({ choice: "shared-coder@2.0.0:main", found: false, unread: ["Shared workflows: The gateway has not answered yet."] });
    const why = unresolvedChoice({ choice: choice.choice, resolved: choice.found, unread: choice.unread });
    expect(why).toBe("Your workflow (shared-coder@2.0.0:main) could not be found: Shared workflows: The gateway has not answered yet.");
    expect(at({ newConversation: false, choiceUnresolved: why })).toMatchObject({ state: "failed", about: ["choice"] });
  });
  it("every list answered and still not found: no failure here (the existing 'workflow gone' refusal applies)", () => {
    const choice = turnWorkflowChoice({ runId: "run-s", conversationUnresolved: true, conversationWorkflow: "x", ownChoice: "", ownChoiceFound: true, unread: [] });
    expect(unresolvedChoice({ choice: choice.choice, resolved: choice.found, unread: choice.unread })).toBe("");
  });
  it("only the shared list can name an opened conversation's workflow; a new conversation uses every list", () => {
    expect(turnWorkflowChoice({ runId: "run-s", conversationUnresolved: true, conversationWorkflow: "x", ownChoice: "", ownChoiceFound: true, unread: ["Workflows for this app: HTTP 502"] }).unread).toEqual([]);
    expect(turnWorkflowChoice({ runId: "", conversationUnresolved: false, conversationWorkflow: "", ownChoice: "catalog:x:y", ownChoiceFound: false, unread: ["Shared workflows: HTTP 502"] })).toEqual({ choice: "catalog:x:y", found: false, unread: ["Shared workflows: HTTP 502"] });
  });
});
