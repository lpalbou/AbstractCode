// A read the gateway is slow to answer is never cut (review 2026-12-12, round 2: a /bundles that needs
// 22 s must make the app ready at 22 s); the gate only says it is late. Only a failure for want of an
// answer keeps the previous answer or is asked again by itself (a 401 or 403 is an answer).
import { afterEach, describe, expect, it, vi } from "vitest";
import { OVERDUE_AFTER_MS, answeredWithin, transientFailure } from "./deadline";
import { createWaiter } from "./readiness_waiter";

afterEach(() => vi.useRealTimers());

describe("answeredWithin", () => {
  it("says whether an answer came in time, without cutting the read", async () => {
    vi.useFakeTimers();
    let answer: (value: string) => void = () => {};
    const read = new Promise<string>((resolve) => { answer = resolve; });
    const within = answeredWithin(read, 1000);
    await vi.advanceTimersByTimeAsync(1000);
    await expect(within).resolves.toEqual({ answered: false });
    answer("late");
    await expect(read).resolves.toBe("late");
    await expect(answeredWithin(Promise.resolve("ok"), 1000)).resolves.toEqual({ answered: true, value: "ok" });
    await expect(answeredWithin(Promise.reject(new Error("no")), 1000)).rejects.toThrow("no");
  });
  it("the gate says a read is late after 20 s", () => {
    expect(OVERDUE_AFTER_MS).toBe(20_000);
  });
});

describe("transientFailure", () => {
  it("no answer, 5xx, 408 and 429 are worth asking again; a refusal is an answer", () => {
    expect(transientFailure(new TypeError("Failed to fetch"))).toBe(true);
    for (const status of [500, 502, 503, 504, 408, 429]) expect(transientFailure({ status })).toBe(true);
    for (const status of [400, 401, 403, 404, 501]) expect(transientFailure({ status })).toBe(false);
  });
});

describe("the readiness waiter (a start made during a wait goes on with the render that ended it)", () => {
  it("resolves at the first published value that passes, or null at the timeout", async () => {
    vi.useFakeTimers();
    const waiter = createWaiter<string>();
    waiter.publish("waiting");
    const ended = waiter.until((v) => v !== "waiting", { timeoutMs: 1000 });
    waiter.publish("waiting");
    waiter.publish("ready");
    await expect(ended).resolves.toBe("ready");
    const never = waiter.until((v) => v === "never", { timeoutMs: 1000 });
    await vi.advanceTimersByTimeAsync(1000);
    await expect(never).resolves.toBeNull();
  });

  it("is already there when the current value passes; Stop rejects it", async () => {
    const waiter = createWaiter<string>();
    waiter.publish("ready");
    await expect(waiter.until((v) => v === "ready", { timeoutMs: 10 })).resolves.toBe("ready");
    const stop = new AbortController();
    const held = waiter.until((v) => v === "x", { timeoutMs: 10_000, signal: stop.signal });
    stop.abort();
    await expect(held).rejects.toMatchObject({ name: "AbortError" });
  });
});
