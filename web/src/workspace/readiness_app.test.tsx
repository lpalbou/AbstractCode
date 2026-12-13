// The readiness gate in the app itself (review 2026-12-12, 7.i): this package has no DOM library, so the
// whole workspace is rendered on the server, as its first frame, with the connection, the catalog and the
// account's default workflow mocked. What the first frame shows is what a person sees before any
// answer lands: whether the gate covers the workspace, what it says, and that the app behind it is
// inert. (What follows, the latch, the hold of Send, the automatic Retry, is in readiness_gate_hook.test.ts
// and the Playwright spec e2e/readiness_gate.spec.ts.)
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { parseExecutableWorkflows } from "@abstractframework/ui-kit";
import { normalizeWorkflowCatalog, normalizeWorkspacePolicy } from "./catalog";
import { CODE_AGENT_INTERFACE, gatewayDefaultFromEnvelope } from "./workflow_selection";

const ME = JSON.stringify(["http://gw", "t1", "", "tester"]);
const AGENT = CODE_AGENT_INTERFACE;
const ITEMS = [
  { bundle_id: "basic-agent", bundle_version: "0.0.5", registry_scope: "private", is_published: true, owner: { kind: "gateway" }, shipped: true, latest_published_version: "0.0.5", entrypoints: [{ flow_id: "81795ea9", name: "Basic agent", interfaces: [AGENT] }] },
  { bundle_id: "coder", bundle_version: "1.0.0", registry_scope: "private", is_published: true, owner: { kind: "gateway" }, shipped: true, latest_published_version: "1.0.0", entrypoints: [{ flow_id: "main", name: "Coder", interfaces: [AGENT] }] },
];
const BUNDLES = { items: ITEMS, default_agent_workflows: { [AGENT]: { bundle_id: "basic-agent", bundle_version: "0.0.5", flow_id: "81795ea9", registry_scope: "private", name: "Basic agent" } } };

const fake = vi.hoisted(() => ({ connected: true, catalog: {} as Record<string, unknown>, account: { status: "loading" } as Record<string, unknown>, latched: false, running: "" }));

// A browser's globals, enough for the first frame (no effect runs on the server).
const store = new Map<string, string>();
const g = globalThis as any;
g.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k), key: () => null, length: 0 };
g.window = { location: { hash: "", pathname: "/", search: "", href: "http://code.test/" }, matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }), addEventListener() {}, removeEventListener() {}, history: { replaceState() {} }, setTimeout, clearTimeout, localStorage: g.localStorage };
g.document = { cookie: "", documentElement: { classList: { add() {}, remove() {} } }, querySelector: () => null };
g.matchMedia = g.window.matchMedia;

vi.mock("react", async (original) => {
  const react = await original<any>();
  // Stores read with useSyncExternalStore have no server snapshot of their own: the client one is it.
  const useSyncExternalStore = (subscribe: any, get: any, server?: any) => react.useSyncExternalStore(subscribe, get, server ?? get);
  return { ...react, default: { ...react, useSyncExternalStore }, useSyncExternalStore };
});
vi.mock("@abstractframework/ui-kit", async (original) => ({
  ...(await original<any>()),
  useGatewayConnection: () => ({
    status: fake.connected ? { ok: true, has_session: true, gateway_url: "http://gw", gateway: { principal: { user_id: "tester", tenant_id: "t1" } } } : null,
    phase: fake.connected ? "connected" : "disconnected",
    connected: fake.connected,
    modalOpen: false,
    signingOut: false,
    signOutError: null,
    openModal() {},
    refresh: async () => {},
    signOut: async () => true,
    modalProps: { isOpen: false, onClose() {}, blocking: true, onStatusChange() {} },
  }),
}));
vi.mock("./use_workspace_catalog", async (original) => ({
  ...(await original<any>()),
  useWorkspaceCatalog: () => fake.catalog,
}));
// `running`: the open run (its id) is under way, as the session's view says.
vi.mock("@abstractframework/panel-chat", async (original) => {
  const chat = await original<any>();
  return {
    ...chat,
    useWorkflowSession: (options: any) => {
      const session = chat.useWorkflowSession(options);
      if (!fake.running) return session;
      return { ...session, snapshot: { ...session.snapshot, loading: false, status: "running", run: { run_id: fake.running, status: "running", session_id: "acode-1" } } };
    },
  };
});
// `latched`: the first readiness was reached earlier (the gate's own hook is tested in readiness_gate_hook.test.ts).
vi.mock("./readiness_gate", async (original) => {
  const gate = await original<any>();
  return {
    ...gate,
    useReadinessGate: (...args: any[]) =>
      fake.latched ? { view: null, slow: false, attempting: false, retryNow() {}, dismiss() {} } : gate.useReadinessGate(...args),
  };
});
vi.mock("./account_preferences", async (original) => ({
  ...(await original<any>()),
  useAccountWorkflow: () => ({ state: fake.account, save: async () => null, saveTimeZone: async () => null, reload: async () => {} }),
}));

const { CodeWorkspace } = await import("./app");

function catalog(changes: Record<string, unknown> = {}): Record<string, unknown> {
  const fn = async () => {};
  return {
    workflows: [], policy: null, tools: [], sessions: [], notesSessions: [], sessionActivity: {}, capabilities: {}, capabilitiesLoading: false,
    sessionToolPolicy: null, capabilitiesError: "", sessionTitles: false, titlesNotice: null, toolCatalog: [], toolWarnings: [],
    streaming: { state: "loading" }, iterationLimit: null, loading: true, sessionsLoading: true, sessionsLoaded: false, errors: [], hasMore: false,
    archivedSessions: 0, gatewayDefault: { status: "loading" }, executable: { status: "loading", data: null, error: "" },
    startSet: { for: "", missing: [], unread: [], refused: [], pending: [] },
    refresh: fn, retryStartSet: fn, refreshSessions: fn, loadMore: fn, forgetSession: fn, renameSession: fn,
    ...changes,
  };
}
const loaded = (changes: Record<string, unknown> = {}) =>
  catalog({
    workflows: normalizeWorkflowCatalog(BUNDLES),
    gatewayDefault: gatewayDefaultFromEnvelope(BUNDLES),
    policy: normalizeWorkspacePolicy({ max_attachment_bytes: 1000 }),
    executable: { status: "ready", data: parseExecutableWorkflows({ items: ITEMS, executable_for: AGENT }, AGENT), error: "" },
    loading: false,
    startSet: { for: ME, missing: [], unread: [], refused: [], pending: [] },
    ...changes,
  });
const accountChoice = (value: string | null) => ({
  status: "ok",
  row: { interface: AGENT, value, state: value ? "set" : "default", reason: null, gatewayDefaultLabel: "Basic agent", choices: [] },
  timeZone: { value: null, gateway_default: "UTC", effective: "UTC", label: "Time zone", choices: ["UTC"] },
});

function frame(): { html: string; gate: string; mainInert: boolean; sidebarInert: boolean } {
  const html = renderToStaticMarkup(<CodeWorkspace />);
  const at = html.indexOf('class="af-modal-backdrop code-ready-gate"');
  return {
    html,
    gate: at < 0 ? "" : html.slice(at).replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").replace(/&#x27;/g, "'").replace(/&amp;/g, "&").trim(),
    mainInert: /<div class="code-main-shell" inert="">/.test(html),
    sidebarInert: /<aside class="code-sidebar" aria-label="Conversations" inert="">/.test(html),
  };
}

afterEach(() => {
  fake.connected = true;
  fake.catalog = {};
  fake.account = { status: "loading" };
  fake.latched = false;
  fake.running = "";
  g.window.location.hash = "";
  store.clear();
});

describe("the workspace's first frame", () => {
  it("signed in, nothing answered yet: the gate covers it, says what it reads, and the app behind is inert", () => {
    fake.catalog = catalog();
    const view = frame();
    expect(view.gate).toContain("Getting AbstractCode ready");
    expect(view.gate).toContain("Reading your workflows, tools and workspace policy from the gateway…");
    expect(view.mainInert).toBe(true);
    expect(view.sidebarInert).toBe(true);
    // The composer is there, behind the gate (the operator's message could not reach it).
    expect(view.html).toContain("pc-composer");
  });

  it("signed out: no gate (the connection dialog is the app's), nothing inert", () => {
    fake.connected = false;
    fake.catalog = catalog();
    const view = frame();
    expect(view.gate).toBe("");
    expect(view.mainInert).toBe(false);
  });

  it("the workspace policy missing: a failed gate in the gateway's words", () => {
    fake.catalog = loaded({ policy: null, startSet: { for: ME, missing: ["Workspace policy: HTTP 502"], unread: [], refused: [], pending: [] } });
    fake.account = accountChoice(null);
    const view = frame();
    expect(view.gate).toContain("AbstractCode is not ready");
    expect(view.gate).toContain("Workspace policy: HTTP 502");
    expect(view.gate).toContain("Continue anyway");
  });

  it("the tools missing, with no tool choices of the person's own: not a failure (A5)", () => {
    fake.catalog = loaded({ startSet: { for: ME, missing: ["Tools: HTTP 500"], unread: [], refused: [], pending: [] } });
    fake.account = accountChoice(null);
    const view = frame();
    expect(view.gate).not.toContain("Tools: HTTP 500");
    expect(view.gate).toContain("Reading the inputs of Basic agent…");
  });

  it("waits for the account's default workflow before a new conversation can send", () => {
    fake.catalog = loaded();
    const view = frame();
    expect(view.gate).toContain("Reading your account's default workflow…");
  });

  it("this app's workflow list unanswered: the account's choice is found in the full listing (A1)", () => {
    fake.catalog = loaded({
      executable: { status: "error", data: null, error: "Workflows for this app: HTTP 502", transient: true },
      startSet: { for: ME, missing: [], unread: ["Workflows for this app: HTTP 502"], refused: [], pending: [] },
    });
    fake.account = accountChoice("coder:main");
    const view = frame();
    // The workflow the first message will use is the account's, not the gateway default.
    expect(view.gate).toContain("Reading the inputs of Coder…");
  });

  it("a choice only an unanswered list could hold: a failed gate that names it (A1)", () => {
    fake.catalog = loaded({
      executable: { status: "error", data: null, error: "Workflows for this app: HTTP 502", transient: true },
      startSet: { for: ME, missing: [], unread: ["Workflows for this app: HTTP 502", "Shared workflows: HTTP 502"], refused: [], pending: [] },
    });
    fake.account = accountChoice("catalog:shared-coder:main");
    const view = frame();
    expect(view.gate).toContain("Your workflow (catalog:shared-coder:main) could not be found: Workflows for this app: HTTP 502 Shared workflows: HTTP 502");
  });

  it("an opened conversation: the gate waits for its last turn, and offers New conversation only once slow", () => {
    g.window.location.hash = "#session=acode-1&run=run-1";
    fake.catalog = loaded();
    fake.account = accountChoice(null);
    const view = frame();
    expect(view.gate).toContain("Reading this conversation from the gateway…");
    expect(view.gate).not.toContain("New conversation");
  });
});

describe("after the first readiness (the gate latched)", () => {
  it("a wait holds Send with what is being read; typing goes on (A3)", () => {
    fake.latched = true;
    fake.catalog = loaded();
    fake.account = accountChoice(null);
    const view = frame();
    expect(view.gate).toBe("");
    expect(view.mainInert).toBe(false);
    expect(view.html).toMatch(/<span class="code-composer-wait" role="status"><span class="code-loading-spinner" aria-hidden="true"><\/span>Reading the inputs of Basic agent…<\/span>/);
    // Send waits (busy); the message box stays editable.
    expect(view.html).toMatch(/aria-label="Waiting…"/);
    expect(view.html).not.toMatch(/<textarea[^>]*disabled/);
  });

  it("a failure holds Send with what failed and Retry, not a red banner", () => {
    fake.latched = true;
    fake.catalog = loaded({ policy: null, startSet: { for: ME, missing: ["Workspace policy: HTTP 403"], unread: [], refused: ["Workspace policy: HTTP 403"], pending: [] } });
    fake.account = accountChoice(null);
    const view = frame();
    expect(view.html).toMatch(/<span class="code-composer-wait" role="status">Workspace policy: HTTP 403<button type="button">Retry<\/button><\/span>/);
    // No send failure of any presentation: the banner (panel-chat 0.9.15) or a "Not sent" message (0.9.17).
    expect(view.html).not.toContain("pc-workflow-chat__error");
    expect(view.html).not.toContain("pc-chat-item--unsent");
  });

  it("a gateway that lists workflows but has no default says so, not 'Register a workflow' (D1)", () => {
    fake.latched = true;
    const none = { items: BUNDLES.items, default_agent_workflows: {} };
    fake.catalog = loaded({ gatewayDefault: gatewayDefaultFromEnvelope(none) });
    fake.account = accountChoice(null);
    const view = frame();
    expect(view.html).toContain("The gateway lists workflows but none is its default: choose one in Agent.");
    expect(view.html).not.toContain("Register a workflow with AbstractGateway");
  });
});

describe("a run under way", () => {
  it("keeps Stop and steering while its last turn is still being read (B1, B14)", () => {
    fake.latched = true;
    g.window.location.hash = "#session=acode-1&run=run-1";
    fake.running = "run-1";
    fake.catalog = loaded();
    fake.account = accountChoice(null);
    const view = frame();
    // Not held: guidance and Stop are the run's.
    expect(view.html).not.toContain("code-composer-wait");
    expect(view.html).toContain('aria-label="Stop"');
    expect(view.html).toContain("pc-workflow-chat__steer-modes");
  });
});
