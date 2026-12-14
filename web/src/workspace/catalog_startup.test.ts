// The first screen's requests (CODE-WEB-LOAD-PROFILE 2026-11-10, fixes 2 and 3): each part of the catalog is shown
// when its own answers are in, the `Archived · N` count is read once the conversations are on screen (without turn
// metrics), and the events catch-up does not read the conversation list again.
//
// This suite has no DOM, so the real hooks run under a minimal hook runner (state, refs, callbacks, effects, one
// component) against a gateway whose answers the test releases one at a time.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

const hooks = vi.hoisted(() => {
  const same = (a?: readonly unknown[], b?: readonly unknown[]) =>
    Boolean(a && b && a.length === b.length && a.every((v, i) => Object.is(v, b[i])));
  const h = { slots: [] as any[], at: 0, effects: [] as Array<() => void>, component: (() => {}) as () => void, queued: false };
  const render = () => {
    h.queued = false;
    h.at = 0;
    h.effects = [];
    h.component();
    for (const effect of h.effects.splice(0)) effect();
  };
  const schedule = () => {
    if (h.queued) return;
    h.queued = true;
    queueMicrotask(render);
  };
  return {
    h,
    render,
    mount(component: () => void) {
      for (const slot of h.slots) slot?.cleanup?.();
      h.slots = [];
      h.component = component;
      render();
    },
    useState(init: unknown) {
      const i = h.at++;
      if (!h.slots[i]) {
        const slot: any = { value: typeof init === "function" ? (init as () => unknown)() : init };
        slot.set = (next: unknown) => {
          slot.value = typeof next === "function" ? (next as (v: unknown) => unknown)(slot.value) : next;
          schedule();
        };
        h.slots[i] = slot;
      }
      return [h.slots[i].value, h.slots[i].set];
    },
    useRef(init: unknown) {
      const i = h.at++;
      h.slots[i] ??= { current: init };
      return h.slots[i];
    },
    useCallback(fn: unknown, deps: unknown[]) {
      const i = h.at++;
      if (!h.slots[i] || !same(h.slots[i].deps, deps)) h.slots[i] = { fn, deps };
      return h.slots[i].fn;
    },
    useEffect(fn: () => void | (() => void), deps?: unknown[]) {
      const i = h.at++;
      const previous = h.slots[i];
      if (previous && deps && same(previous.deps, deps)) return;
      const slot = (h.slots[i] = { deps, cleanup: previous?.cleanup });
      h.effects.push(() => {
        slot.cleanup?.();
        slot.cleanup = fn() || undefined;
      });
    },
  };
});

vi.mock("react", async (importOriginal) => ({
  ...(await importOriginal<typeof import("react")>()),
  useState: hooks.useState,
  useRef: hooks.useRef,
  useCallback: hooks.useCallback,
  useEffect: hooks.useEffect,
}));

const net = vi.hoisted(() => ({
  log: [] as string[],
  open: [] as Array<{ path: string; resolve(value: unknown): void; reject(reason: unknown): void }>,
  answered: 0,
}));

vi.mock("./transport", () => ({
  gatewayRequest: (path: string, init: { signal?: AbortSignal } = {}) =>
    new Promise((resolve, reject) => {
      net.log.push(path);
      net.open.push({ path, resolve, reject });
      init.signal?.addEventListener("abort", () => reject(Object.assign(new Error("aborted"), { name: "AbortError" })));
    }),
  formatError: (error: any) => String(error?.message || error),
}));

import { useCallback } from "react";
import { ARCHIVED_COUNT_PATH, ARCHIVED_RUNS_PATH } from "./archived_conversations";
import { useRefreshOnEvents, useWorkspaceCatalog } from "./use_workspace_catalog";

const F = JSON.parse(readFileSync(join(__dirname, "fixtures/notes_background.json"), "utf8"));
const TOOLS = JSON.parse(readFileSync(join(__dirname, "fixtures/discovery_tools_command_sandbox.json"), "utf8"));
const RUNS = /^api\/gateway\/runs\?root_only=true&include_ledger_len=false&include_metrics=true&limit=\d+$/;
const ARCHIVED = `api/gateway/${ARCHIVED_COUNT_PATH}`;
// The runs page counts 5 archived sessions; the archived listing holds 2 of Notes' (`notes_work.test.tsx`).
const runsPage = { ...F.runs, archived_sessions: 5 };
const archivedPage = { ...F.runs, items: F.runs.items.filter((r: any) => r.session_kind === "chat") };
const START_SET: Array<[string, unknown]> = [
  ["bundles?all_versions=true&include_drafts=false", F.bundles],
  ["workspace/policy", { max_attachment_bytes: 1000 }],
  ["discovery/tools", TOOLS],
  ["workflow-catalog?scope=tenant", { items: [] }],
  ["config/capability-defaults", {}],
  // With the `executable_for` echo the kit requires: without it the picker is in its error state
  // (review 2026-12-12, 7.ii).
  ["bundles?executable_for=abstractcode.agent.v1", { items: [], executable_for: "abstractcode.agent.v1" }],
];

// Stable, as app.tsx's (a useCallback): a new one each render would re-run the catalog's refresh.
const onAuthError = () => {};
const settle = () => new Promise<void>((resolve) => setImmediate(resolve));
async function release(match: string | RegExp, body: unknown, fail = false) {
  const at = net.open.findIndex((p) => (typeof match === "string" ? p.path === (match.startsWith("api/") ? match : `api/gateway/${match}`) : match.test(p.path)));
  if (at < 0) throw new Error(`no open request for ${match}; open: ${net.open.map((p) => p.path).join(", ")}`);
  const [request] = net.open.splice(at, 1);
  net.answered += 1;
  if (fail) request.reject(body);
  else request.resolve(body);
  await settle();
}
const answerLabels = async () => {
  while (net.open.some((p) => p.path.endsWith("/input_data"))) await release(/\/input_data$/, {});
};
const listings = () => net.log.filter((path) => RUNS.test(path)).length;
const archivedReads = () => net.log.filter((path) => path.includes("archived_only=true")).length;

afterEach(() => {
  hooks.mount(() => {});
  net.log = [];
  net.open = [];
  net.answered = 0;
  vi.useRealTimers();
});

function mountCatalog(onPaint?: (catalog: ReturnType<typeof useWorkspaceCatalog>) => void) {
  const view: { catalog: ReturnType<typeof useWorkspaceCatalog> } = {} as any;
  hooks.mount(() => {
    view.catalog = useWorkspaceCatalog("default:admin", onAuthError);
    onPaint?.(view.catalog);
  });
  return view;
}

describe("the catalog shows each part as its answers land", () => {
  it("conversations after their own answer, the archived count after them, workflows after the start set", async () => {
    // Answers in before each part is first on screen (the old hook: 9 for every part, 8 catalog + archived).
    const answeredAt: Record<string, number> = {};
    const view = mountCatalog((c) => {
      if (c.sessionsLoaded) answeredAt.conversations ??= net.answered;
      if (!c.capabilitiesLoading) answeredAt.automations ??= net.answered;
      if (!c.loading && c.workflows.length) answeredAt.workflows ??= net.answered;
      if (c.archivedSessions) answeredAt.archived ??= net.answered;
    });
    await settle();
    expect(net.log).toHaveLength(8);
    expect(view.catalog.sessionsLoading && !view.catalog.sessionsLoaded).toBe(true);

    await release(RUNS, runsPage);
    expect(view.catalog.sessions.map((s) => s.sessionId).sort()).toEqual(["acode-4b0e9d7c2f1a", "acode-8ec4cd0251ba", "acode-9f8e7d6c5b4a"]);
    expect(view.catalog.sessionsLoading).toBe(false);
    expect([view.catalog.loading, view.catalog.capabilitiesLoading, view.catalog.workflows.length]).toEqual([true, true, 0]);
    // The count is asked only now, while the list is shown, and without turn metrics.
    expect(net.open.map((p) => p.path)).toContain(ARCHIVED);
    expect(ARCHIVED).not.toContain("include_metrics");
    expect(ARCHIVED_RUNS_PATH).toContain("include_metrics=true"); // the footer's rows still show "N tools"
    expect(view.catalog.archivedSessions).toBe(0);

    await release("discovery/capabilities", { capabilities: { contracts: { automations: { version: 1 } } } });
    expect(view.catalog.capabilitiesLoading).toBe(false);
    expect(view.catalog.capabilities).toEqual({ automations: { version: 1 } });
    expect(view.catalog.loading).toBe(true);

    await release(ARCHIVED, archivedPage);
    expect(view.catalog.archivedSessions).toBe(3);

    for (const [path, body] of START_SET) await release(path, body);
    expect(view.catalog.loading).toBe(false);
    expect(view.catalog.workflows.length).toBeGreaterThan(0);
    expect(view.catalog.errors).toEqual([]);
    // The workflows show once all seven reads of the start set have settled (review round 6).
    expect(answeredAt).toEqual({ conversations: 1, automations: 2, archived: 3, workflows: 9 });
  });

  it("the workflows wait for every answer a turn's start reads (a turn sent earlier would lose the tool choices)", async () => {
    const view = mountCatalog();
    await settle();
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET.filter(([path]) => path !== "discovery/tools")) await release(path, body);
    expect([view.catalog.loading, view.catalog.workflows.length, view.catalog.executable.status]).toEqual([true, 0, "loading"]);
    await release("discovery/tools", TOOLS);
    expect(view.catalog.loading).toBe(false);
    expect(view.catalog.workflows.length).toBeGreaterThan(0);
  });

  it("a list reload (an event, Load more, an archive) never shows 'Discovering your workflows…'", async () => {
    // Review 224800e (mutant M6): `catalog.loading` stays false across refreshSessions once the start set is in.
    const loadingSeen: boolean[] = [];
    const view = mountCatalog((c) => loadingSeen.push(c.loading));
    await settle();
    await release(RUNS, { ...F.runs, archived_sessions: 0 });
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET) await release(path, body);
    expect(view.catalog.loading).toBe(false);
    loadingSeen.length = 0;
    void view.catalog.refreshSessions();
    await settle();
    expect(view.catalog.sessionsLoading).toBe(true);
    await release(RUNS, { ...F.runs, archived_sessions: 0 });
    expect(view.catalog.sessionsLoading).toBe(false);
    expect(loadingSeen.length).toBeGreaterThan(0);
    expect(loadingSeen.every((v) => v === false)).toBe(true);
  });

  it("a failed conversation list is still said, and stays said once the rest lands", async () => {
    const view = mountCatalog();
    await settle();
    await release(RUNS, Object.assign(new Error("HTTP 503"), { status: 503 }), true);
    expect(view.catalog.errors).toEqual(["Conversations: HTTP 503"]);
    expect([view.catalog.sessionsLoading, view.catalog.sessionsLoaded]).toEqual([false, false]);
    await release("discovery/capabilities", Object.assign(new Error("HTTP 500"), { status: 500 }), true);
    for (const [path, body] of START_SET) await release(path, body);
    expect(view.catalog.errors).toEqual(["Capabilities: HTTP 500", "Conversations: HTTP 503"]);
    expect(view.catalog.capabilitiesError).toBe("Could not read the gateway's capabilities: HTTP 500");
    expect(archivedReads()).toBe(0);
  });
});

describe("the capabilities read again (the Automations section's Retry)", () => {
  it("is the load's own read: its answer replaces the failure and clears the 'Capabilities:' error", async () => {
    const view = mountCatalog();
    await settle();
    await release("discovery/capabilities", Object.assign(new Error("HTTP 502"), { status: 502 }), true);
    for (const [path, body] of START_SET) await release(path, body);
    expect(view.catalog.capabilitiesError).toBe("Could not read the gateway's capabilities: HTTP 502");
    expect(view.catalog.errors).toContain("Capabilities: HTTP 502");
    const before = net.log.filter((p) => p === "api/gateway/discovery/capabilities").length;
    const retried = view.catalog.refreshCapabilities();
    await settle();
    expect(net.log.filter((p) => p === "api/gateway/discovery/capabilities").length).toBe(before + 1);
    await release("discovery/capabilities", { capabilities: { contracts: { common: { automations: { available: true } } } } });
    await retried;
    await settle();
    expect(view.catalog.capabilitiesError).toBe("");
    expect(view.catalog.capabilitiesLoading).toBe(false);
    expect(view.catalog.capabilities.common.automations.available).toBe(true);
    expect(view.catalog.errors.some((e) => e.startsWith("Capabilities: "))).toBe(false);
  });
});

describe("the events catch-up does not read the conversation list again", () => {
  it("one runs listing and one archived listing for the startup and its catch-up; a later event reads them once more", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const events = { cursor: 0, following: false };
    hooks.mount(() => {
      const catalog = useWorkspaceCatalog("default:admin", onAuthError);
      const refresh = useCallback(() => void catalog.refreshSessions(), [catalog.refreshSessions]);
      useRefreshOnEvents("default:admin", events.cursor, events.following, refresh);
    });
    await settle();
    await release(RUNS, runsPage);
    await release(ARCHIVED, archivedPage);
    await answerLabels();
    // The catch-up from 0: eleven pages of history, then "following" on the head.
    for (const cursor of [1000, 2000, 5000, 10000]) {
      events.cursor = cursor;
      hooks.render();
      await vi.advanceTimersByTimeAsync(200);
    }
    events.cursor = 10317;
    events.following = true;
    hooks.render();
    await vi.advanceTimersByTimeAsync(1000);
    await settle();
    expect([listings(), archivedReads()]).toEqual([1, 1]);

    // A live event: the list is read again, once.
    events.cursor = 10318;
    hooks.render();
    await vi.advanceTimersByTimeAsync(600);
    await settle();
    expect(listings()).toBe(2);
    await release(RUNS, runsPage);
    expect(archivedReads()).toBe(2);
    hooks.render();
    await vi.advanceTimersByTimeAsync(600);
    expect(listings()).toBe(2);
  });

  it("review 2026-12-12 (item 2): past the head read before the lists, the list is read once at follow start; at it, not", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const refresh = vi.fn();
    const props = { identity: "a", cursor: 0, following: false, stale: false };
    hooks.mount(() => useRefreshOnEvents(props.identity, props.cursor, props.following, refresh, props.stale));
    const step = async (next: Partial<typeof props>) => {
      Object.assign(props, next);
      hooks.render();
      await vi.advanceTimersByTimeAsync(600);
    };
    // Caught up exactly to the head the page read before its lists: nothing to read again.
    await step({ cursor: 900 });
    await step({ cursor: 1000, following: true, stale: false });
    expect(refresh).not.toHaveBeenCalled();
    await step({ cursor: 1001 });
    expect(refresh).toHaveBeenCalledTimes(1);
    // Another sign-in: an occurrence finished during the load (the catch-up went past the head): once.
    await step({ identity: "b", cursor: 0, following: false, stale: false });
    await step({ cursor: 1203, following: true, stale: true });
    expect(refresh).toHaveBeenCalledTimes(2);
    await step({});
    expect(refresh).toHaveBeenCalledTimes(2);
  });

  it("each identity starts a new baseline; events caught up after a reconnect are news", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const refresh = vi.fn();
    const props = { identity: "a", cursor: 0, following: false };
    hooks.mount(() => useRefreshOnEvents(props.identity, props.cursor, props.following, refresh));
    const step = async (next: Partial<typeof props>) => {
      Object.assign(props, next);
      hooks.render();
      await vi.advanceTimersByTimeAsync(600);
    };
    await step({ cursor: 40 });
    await step({ cursor: 50, following: true });
    expect(refresh).not.toHaveBeenCalled();
    await step({ following: false });
    await step({ cursor: 55 }); // a catch-up after the baseline (the stream reconnected)
    expect(refresh).toHaveBeenCalledTimes(1);
    await step({ identity: "b", cursor: 0, following: false });
    await step({ cursor: 30 });
    await step({ following: true });
    expect(refresh).toHaveBeenCalledTimes(1);
    await step({ cursor: 31 });
    expect(refresh).toHaveBeenCalledTimes(2);
  });
});

// The readiness gate (operator 2026-12-12, workspace_readiness.ts): the catalog says whose start set is
// on screen and which part a turn cannot go without is missing; a refresh that fails keeps the answers.
describe("the start set the readiness gate reads", () => {
  const loadAll = async (overrides: Record<string, unknown> = {}) => {
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET) {
      const failure = overrides[path];
      await release(path, failure ?? body, Boolean(failure));
    }
  };
  const fail = (status: number) => Object.assign(new Error(`HTTP ${status}`), { status });

  it("is nobody's until all seven reads have settled; Continue anyway counts one not answered as failed, and its late answer is applied (round 6)", async () => {
    const view = mountCatalog();
    await settle();
    // The operator's moment: the gateway default not answered, no workflow, no policy.
    expect(view.catalog.startSet).toEqual({ for: "", missing: [], unread: [], refused: [] });
    expect([view.catalog.gatewayDefault.status, view.catalog.workflows.length, view.catalog.policy]).toEqual(["loading", 0, null]);
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET.filter(([path]) => path !== "workflow-catalog?scope=tenant")) await release(path, body);
    expect(view.catalog.startSet.for).toBe("");
    // Continue anyway: the shared list, not answered, counts as a failed read (for want of an answer).
    view.catalog.settleNow();
    await settle();
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: [], unread: ["Shared workflows: The gateway has not answered yet."], refused: [] });
    // It answers later: applied as it lands.
    await release("workflow-catalog?scope=tenant", { items: [] });
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: [], unread: [], refused: [] });
  });



  it("a first load without the policy, the workflows or the tools names them; other failures do not", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll({ "workspace/policy": fail(503), "config/capability-defaults": fail(500), "workflow-catalog?scope=tenant": fail(404) });
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: ["Workspace policy: HTTP 503"], unread: [], refused: [] });
    expect(view.catalog.errors).toContain("Gateway defaults: HTTP 500");
  });

  it("a background refresh that fails keeps the workflows, the policy and the tools on screen", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll();
    const before = { workflows: view.catalog.workflows, policy: view.catalog.policy, tools: view.catalog.toolCatalog, gatewayDefault: view.catalog.gatewayDefault };
    expect(before.policy).not.toBeNull();
    void view.catalog.refresh();
    await settle();
    // While it is read again, the start set stays this identity's: no gate over the page.
    expect([view.catalog.loading, view.catalog.startSet.for]).toEqual([true, "default:admin"]);
    await loadAll({ "bundles?all_versions=true&include_drafts=false": fail(502), "workspace/policy": fail(502), "discovery/tools": fail(502) });
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: [], unread: [], refused: [] });
    expect(view.catalog.workflows).toBe(before.workflows);
    expect(view.catalog.gatewayDefault).toBe(before.gatewayDefault);
    expect(view.catalog.policy).toBe(before.policy);
    expect(view.catalog.toolCatalog).toBe(before.tools);
    // The failures are still said.
    expect(view.catalog.errors).toEqual(["Workflows: HTTP 502", "Workspace policy: HTTP 502", "Tools: HTTP 502"]);
  });

  it("a part missing since the first load stays missing until a refresh brings it", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll({ "discovery/tools": fail(500) });
    expect(view.catalog.startSet.missing).toEqual(["Tools: HTTP 500"]);
    void view.catalog.refresh();
    await settle();
    await loadAll({ "discovery/tools": fail(500) });
    expect(view.catalog.startSet.missing).toEqual(["Tools: HTTP 500"]);
    void view.catalog.refresh();
    await settle();
    await loadAll();
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: [], unread: [], refused: [] });
    expect(view.catalog.toolCatalog.length).toBeGreaterThan(0);
  });

  it("a refusal (401, 403) in a later refresh is an answer: it replaces what was shown (review 9)", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll();
    void view.catalog.refresh();
    await settle();
    await loadAll({ "workspace/policy": fail(403), "discovery/tools": fail(401) });
    expect(view.catalog.policy).toBeNull();
    expect(view.catalog.toolCatalog).toEqual([]);
    expect(view.catalog.startSet.missing).toEqual(["Workspace policy: HTTP 403", "Tools: HTTP 401"]);
  });

  it("a policy answered as null is the missing policy (review 10, A8)", async () => {
    const view = mountCatalog();
    await settle();
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET) await release(path, path === "workspace/policy" ? null : body);
    expect(view.catalog.policy).toBeNull();
    expect(view.catalog.startSet.missing).toEqual(["Workspace policy: the gateway answered without a workspace policy"]);
  });

  it("this app's workflow list: kept over a refresh that got no answer, so the person's choice stays found (A2)", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll();
    const shown = view.catalog.executable.data;
    expect(view.catalog.executable.status).toBe("ready");
    expect(shown).not.toBeNull();
    void view.catalog.refresh();
    await settle();
    await loadAll({ "bundles?executable_for=abstractcode.agent.v1": fail(502) });
    expect(view.catalog.executable.status).toBe("ready");
    expect(view.catalog.executable.data).toEqual(shown);
    expect(view.catalog.startSet.unread).toEqual([]);
    expect(view.catalog.errors).toContain("Workflows for this app: HTTP 502");
    // A refusal replaces it.
    void view.catalog.refresh();
    await settle();
    await loadAll({ "bundles?executable_for=abstractcode.agent.v1": fail(403) });
    expect(view.catalog.executable).toMatchObject({ status: "error", data: null });
  });

  it("lists that could name a person's choice and got no answer are said as unread; a refusal is not (A1)", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll({ "bundles?executable_for=abstractcode.agent.v1": fail(502), "workflow-catalog?scope=tenant": fail(504) });
    expect(view.catalog.startSet.unread).toEqual(["Workflows for this app: HTTP 502", "Shared workflows: HTTP 504"]);
    void view.catalog.refresh();
    await settle();
    await loadAll({ "bundles?executable_for=abstractcode.agent.v1": fail(404), "workflow-catalog?scope=tenant": fail(403) });
    expect(view.catalog.startSet.unread).toEqual([]);
  });

  it("a slow read is not cut: the start set lands when its last answer does (review round 2, B6)", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const view = mountCatalog();
    await settle();
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET.filter(([path]) => path !== "workspace/policy")) await release(path, body);
    await vi.advanceTimersByTimeAsync(60_000);
    await settle();
    expect(view.catalog.startSet.for).toBe("");
    // Not asked again either.
    expect(net.log.filter((path) => path.endsWith("workspace/policy"))).toHaveLength(1);
    await release("workspace/policy", { max_attachment_bytes: 1000 });
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: [], unread: [], refused: [] });
  });

  it("names the reads not answered yet, and how many times they were asked (operator 2026-12-14)", async () => {
    const view = mountCatalog();
    await settle();
    // Asked once; nothing has answered.
    expect(view.catalog.startWait).toEqual({ asked: 1, pending: ["Workflows", "Workspace policy", "Tools", "Capabilities", "Shared workflows", "Gateway defaults", "This app's workflows"] });
    await release("discovery/capabilities", {});
    for (const [path, body] of START_SET.filter(([path]) => path !== "workspace/policy" && path !== "discovery/tools")) await release(path, body);
    expect(view.catalog.startWait).toEqual({ asked: 1, pending: ["Workspace policy", "Tools"] });
    // The whole start set asked again before it landed (a refresh): said, and every read is pending again.
    void view.catalog.refresh();
    await settle();
    expect(view.catalog.startWait.asked).toBe(2);
    expect(view.catalog.startWait.pending).toHaveLength(7);
  });

  it("once the start set has landed nothing is pending, and a later refresh is the first asking again", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll();
    expect(view.catalog.startSet.for).toBe("default:admin");
    expect(view.catalog.startWait).toEqual({ asked: 0, pending: [] });
    void view.catalog.refresh();
    await settle();
    expect(view.catalog.startWait.asked).toBe(1);
  });

  it("a refusal is said as one (not asked again by itself); a 5xx is not", async () => {
    const view = mountCatalog();
    await settle();
    await loadAll({ "workspace/policy": fail(403), "bundles?all_versions=true&include_drafts=false": fail(502) });
    expect(view.catalog.startSet.missing).toEqual(["Workflows: HTTP 502", "Workspace policy: HTTP 403"]);
    expect(view.catalog.startSet.refused).toEqual(["Workspace policy: HTTP 403"]);
  });

  it("a retry reads again only what failed: not the whole start set, not the conversation list (B5)", async () => {
    const view = mountCatalog();
    await settle();
    await release(RUNS, runsPage);
    await loadAll({ "workspace/policy": fail(403), "discovery/tools": fail(502) });
    expect(view.catalog.startSet.missing).toEqual(["Workspace policy: HTTP 403", "Tools: HTTP 502"]);
    net.log = [];
    // The automatic one: only what failed for want of an answer.
    const automatic = view.catalog.retryStartSet(true);
    await settle();
    expect(net.log).toEqual(["api/gateway/discovery/tools"]);
    await release("discovery/tools", TOOLS);
    await automatic;
    expect(view.catalog.startSet.missing).toEqual(["Workspace policy: HTTP 403"]);
    expect(view.catalog.toolCatalog.length).toBeGreaterThan(0);
    // The person's: the refusal too.
    net.log = [];
    const person = view.catalog.retryStartSet(false);
    await settle();
    expect(net.log).toEqual(["api/gateway/workspace/policy"]);
    await release("workspace/policy", { max_attachment_bytes: 1000 });
    await person;
    expect(view.catalog.startSet).toEqual({ for: "default:admin", missing: [], unread: [], refused: [] });
    expect(view.catalog.policy).not.toBeNull();
  });

});
