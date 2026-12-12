// The readiness gate's hook (review 2026-12-12): it latches once ready and opens again only when the
// catalog is emptied; Continue anyway closes a failure; the slow sentence waits five seconds and is not
// restarted by the gate stepping aside; a failure asks again by itself after 2 s, 4 s, 8 s, then 15 s.
//
// This suite has no DOM, so the real hook runs under a minimal hook runner (state, refs, callbacks,
// effects, one component), as in catalog_startup.test.ts.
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

import { SLOW_AFTER_MS, useReadinessGate, type ReadinessGateState } from "./readiness_gate";
import { OVERDUE_AFTER_MS } from "./deadline";
import type { Readiness } from "./workspace_readiness";

const ME = "me";
const WAITING: Readiness = { state: "waiting", what: "Reading…", about: "catalog" };
const WAITING_ACCOUNT: Readiness = { state: "waiting", what: "Reading your account's default workflow…", about: "account" };
const FAILED: Readiness = { state: "failed", problems: ["Workflows: HTTP 502"], about: ["catalog"], retry: ["catalog"] };
const REFUSED: Readiness = { state: "failed", problems: ["Workspace policy: HTTP 403"], about: ["catalog"], retry: [] };
const READY: Readiness = { state: "ready" };
const settle = () => new Promise<void>((resolve) => setImmediate(resolve));

afterEach(() => {
  hooks.mount(() => {});
  vi.useRealTimers();
  delete (globalThis as any).document;
});

function mountGate(initial: { readiness: Readiness; listedFor: string }, retry = vi.fn(async (_person: boolean) => {})) {
  const props = { ...initial };
  const view: { gate: ReadinessGateState } = {} as any;
  hooks.mount(() => {
    view.gate = useReadinessGate(props.readiness, ME, props.listedFor, retry);
  });
  const step = async (next: Partial<typeof props>) => {
    Object.assign(props, next);
    hooks.render();
    await settle();
  };
  return { view, step, retry };
}
const advance = async (ms: number) => {
  await vi.advanceTimersByTimeAsync(ms);
  await settle();
};

describe("useReadinessGate", () => {
  it("shows the first wait, latches once ready, and shows again only when the catalog is emptied", async () => {
    const { view, step } = mountGate({ readiness: WAITING, listedFor: "" });
    expect(view.gate.view).toEqual({ kind: "waiting", what: "Reading…", about: "catalog", overdue: false });
    await step({ readiness: READY, listedFor: ME });
    expect(view.gate.view).toBeNull();
    await step({ readiness: WAITING });
    expect(view.gate.view).toBeNull();
    await step({ readiness: FAILED });
    expect(view.gate.view).toBeNull();
    await step({ readiness: WAITING, listedFor: "" });
    expect(view.gate.view?.kind).toBe("waiting");
  });

  it("Continue anyway closes it for every later wait or failure of this sign-in; an emptied catalog forgets it (C1, C2)", async () => {
    const { view, step } = mountGate({ readiness: FAILED, listedFor: ME });
    expect(view.gate.view?.kind).toBe("failed");
    view.gate.dismiss();
    await step({});
    expect(view.gate.view).toBeNull();
    await step({ readiness: WAITING_ACCOUNT });
    expect(view.gate.view).toBeNull();
    await step({ readiness: FAILED });
    expect(view.gate.view).toBeNull();
    await step({ readiness: WAITING, listedFor: "" });
    await step({ readiness: FAILED, listedFor: ME });
    expect(view.gate.view?.kind).toBe("failed");
  });

  it("says it is slow after five seconds of the wait", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { view, step } = mountGate({ readiness: WAITING, listedFor: "" });
    await advance(SLOW_AFTER_MS - 1);
    expect(view.gate.slow).toBe(false);
    await advance(1);
    expect(view.gate.slow).toBe(true);
    await step({ readiness: WAITING_ACCOUNT, listedFor: ME });
    expect(view.gate.slow).toBe(true);
  });

  it("says a part is late after 20 s of waiting on it, and starts counting again for the next part (B6)", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { view, step, retry } = mountGate({ readiness: WAITING, listedFor: "" });
    await advance(OVERDUE_AFTER_MS - 1);
    expect(view.gate.view).toMatchObject({ kind: "waiting", overdue: false });
    await advance(1);
    expect(view.gate.view).toMatchObject({ kind: "waiting", overdue: true });
    // A late read is not asked again by itself.
    expect(retry).not.toHaveBeenCalled();
    await step({ readiness: WAITING_ACCOUNT, listedFor: ME });
    expect(view.gate.view).toMatchObject({ about: "account", overdue: false });
  });

  it("asks again by itself only what failed for want of an answer: 2 s, 4 s, 8 s, not reset by a wait in between (B11)", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { step, retry } = mountGate({ readiness: FAILED, listedFor: ME });
    await advance(1999);
    expect(retry).toHaveBeenCalledTimes(0);
    await advance(1);
    expect(retry).toHaveBeenCalledTimes(1);
    expect(retry).toHaveBeenLastCalledWith(false);
    // The re-read passes through a wait and fails again: the next attempt is 4 s later, not 2 s.
    await step({ readiness: WAITING_ACCOUNT });
    await step({ readiness: FAILED });
    await advance(2000);
    expect(retry).toHaveBeenCalledTimes(1);
    await advance(2000);
    expect(retry).toHaveBeenCalledTimes(2);
    await advance(8000);
    expect(retry).toHaveBeenCalledTimes(3);
  });

  it("a refusal is not asked again by itself, only when the person asks (B4, B5)", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { view, retry } = mountGate({ readiness: REFUSED, listedFor: ME });
    await advance(60_000);
    expect(retry).not.toHaveBeenCalled();
    view.gate.retryNow();
    await settle();
    expect(retry).toHaveBeenCalledWith(true);
  });

  it("the person's Retry and a success start the count again", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { view, step, retry } = mountGate({ readiness: FAILED, listedFor: ME });
    await advance(2000);
    await advance(4000);
    expect(retry).toHaveBeenCalledTimes(2);
    view.gate.retryNow();
    await settle();
    expect(retry).toHaveBeenCalledTimes(3);
    await advance(2000);
    expect(retry).toHaveBeenCalledTimes(4);
    await step({ readiness: READY, listedFor: "" });
    await step({ readiness: FAILED, listedFor: ME });
    await advance(2000);
    expect(retry).toHaveBeenCalledTimes(5);
  });

  it("no automatic Retry while the tab is hidden; it resumes when the tab is shown", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const listeners = new Set<() => void>();
    const doc = { visibilityState: "hidden", addEventListener: (_: string, fn: () => void) => listeners.add(fn), removeEventListener: (_: string, fn: () => void) => listeners.delete(fn) };
    (globalThis as any).document = doc;
    const { retry } = mountGate({ readiness: FAILED, listedFor: ME });
    await advance(30_000);
    expect(retry).not.toHaveBeenCalled();
    doc.visibilityState = "visible";
    for (const fn of listeners) fn();
    await settle();
    await advance(2000);
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("shows the attempt while it is answered", async () => {
    let finish = () => {};
    const retry = vi.fn(() => new Promise<void>((resolve) => { finish = resolve; }));
    const { view } = mountGate({ readiness: FAILED, listedFor: ME }, retry);
    view.gate.retryNow();
    await settle();
    expect(view.gate.attempting).toBe(true);
    finish();
    await settle();
    expect(view.gate.attempting).toBe(false);
  });

  it("after the first readiness, and after sign-out, nothing is asked again by itself", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { step, retry } = mountGate({ readiness: READY, listedFor: ME });
    await step({ readiness: FAILED });
    await advance(30_000);
    expect(retry).not.toHaveBeenCalled();
    await step({ readiness: { state: "signed-out" }, listedFor: "" });
    await advance(30_000);
    expect(retry).not.toHaveBeenCalled();
  });

  it("Continue anyway closes it before the start set is listed too (round 3, H3)", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { view, step } = mountGate({ readiness: WAITING, listedFor: "" });
    await advance(OVERDUE_AFTER_MS);
    expect(view.gate.view).toMatchObject({ kind: "waiting", overdue: true });
    view.gate.dismiss();
    await step({});
    expect(view.gate.view).toBeNull();
    // Listed later, then a failure: still closed for this sign-in.
    await step({ readiness: FAILED, listedFor: ME });
    expect(view.gate.view).toBeNull();
    // The composer still learns that the wait is late (it offers Retry then).
    await step({ readiness: WAITING_ACCOUNT });
    await advance(OVERDUE_AFTER_MS);
    expect(view.gate.overdue).toBe(true);
  });

  it("a new sign-in starts again: the latch, Continue anyway and what was late are forgotten (round 3)", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { view, step } = mountGate({ readiness: WAITING, listedFor: "" });
    await advance(OVERDUE_AFTER_MS);
    expect(view.gate.overdue).toBe(true);
    await step({ readiness: READY, listedFor: ME });
    expect(view.gate.view).toBeNull();
    // Emptied for a new sign-in, waiting on the same part again: not late yet, gate back.
    await step({ readiness: WAITING, listedFor: "" });
    await settle();
    expect(view.gate.view).toEqual({ kind: "waiting", what: "Reading…", about: "catalog", overdue: false });
    expect(view.gate.overdue).toBe(false);
  });
});
