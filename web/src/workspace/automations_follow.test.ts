// The automation list and the event stream's first catch-up (WEB-LOAD 2026-12-12; review item 2): the list
// read at load is not read again when the stream starts following, unless the catch-up went past the
// stream's head read before the lists (or that head is unknown: a gateway that refuses `limit=0`); a later
// automation event reads it again. The real hook runs under a minimal hook runner (no DOM).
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
    useMemo(fn: () => unknown, deps: unknown[]) {
      const i = h.at++;
      if (!h.slots[i] || !same(h.slots[i].deps, deps)) h.slots[i] = { value: fn(), deps };
      return h.slots[i].value;
    },
    useSyncExternalStore(subscribe: (fn: () => void) => () => void, get: () => unknown) {
      const i = h.at++;
      if (!h.slots[i]) h.slots[i] = { unsubscribe: subscribe(schedule) };
      return get();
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
  useMemo: hooks.useMemo,
  useSyncExternalStore: hooks.useSyncExternalStore,
  useEffect: hooks.useEffect,
}));

const lists = vi.hoisted(() => ({ count: 0 }));
vi.mock("./automations", async (importOriginal) => {
  const original = await importOriginal<typeof import("./automations")>();
  return {
    ...original,
    codeAutomationsClient: () => ({
      listAutomations: async () => {
        lists.count += 1;
        return { items: [], next_cursor: null, failed_automations_count: 0, archived_automations_count: 0, paused_automations_count: 0 };
      },
      getMyEmail: async () => null,
    }),
  };
});

const g = globalThis as any;
g.document ??= { visibilityState: "visible", addEventListener() {}, removeEventListener() {} };
g.window ??= g;

import { useAutomations } from "./automations_view";

afterEach(() => {
  vi.useRealTimers();
  lists.count = 0;
});

async function run(stale: boolean) {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
  const stream = { following: false, epoch: 0, staleAtFollow: stale };
  hooks.mount(() => void useAutomations("me", true, { ...stream }));
  const step = async (next: Partial<typeof stream>) => {
    Object.assign(stream, next);
    hooks.render();
    await vi.advanceTimersByTimeAsync(600);
  };
  await step({});
  expect(lists.count).toBe(1); // the list at load (the stream not following yet)
  // The catch-up replays the history: epochs move; then it follows.
  await step({ epoch: 40 });
  await step({ epoch: 80, following: true });
  return step;
}

describe("the automation list when the event stream starts following", () => {
  it("caught up to the head read before the lists: not read again; a later automation event reads it once", async () => {
    const step = await run(false);
    expect(lists.count).toBe(1);
    await step({ epoch: 81 });
    expect(lists.count).toBe(2);
  });

  it("past that head, or a gateway that refuses `limit=0` (head unknown): read once more at follow start", async () => {
    const step = await run(true);
    expect(lists.count).toBe(2);
    await step({});
    expect(lists.count).toBe(2);
    await step({ epoch: 81 });
    expect(lists.count).toBe(3);
  });
});
