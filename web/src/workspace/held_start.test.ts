// A start of a turn asked while the workspace is not ready (review 2026-12-12, round 2, B3): it waits or
// reads again, then goes on only where it was asked. Every start goes through it (app.tsx startTurn):
// the composer, the microphone (sendSpoken → send), Run workflow and a queued turn.
import { afterEach, describe, expect, it, vi } from "vitest";
import { draftAfterStart, holdStart, isMovedStart, movedNotice, movedStart, sameStart, type StartFrom } from "./held_start";
import { createWaiter } from "./readiness_waiter";
import type { Readiness } from "./workspace_readiness";

afterEach(() => vi.useRealTimers());

const A: StartFrom = { sessionId: "a", runId: "run-a", identity: "me", epoch: 1 };
const WAITING: Readiness = { state: "waiting", what: "Reading this conversation from the gateway…", about: "conversation" };
const FAILED: Readiness = { state: "failed", problems: ["This conversation: HTTP 500"], about: ["conversation"], retry: ["conversation"] };
const READY: Readiness = { state: "ready" };

function setup(first: Readiness) {
  const waiter = createWaiter<Readiness>();
  waiter.publish(first);
  const where = { now: { ...A } };
  const reread = vi.fn(async () => {});
  const stop = new AbortController();
  const start = (timeoutMs = 10_000) =>
    holdStart({ readiness: first, waiter, reread, from: A, now: () => where.now, signal: stop.signal, timeoutMs });
  return { waiter, where, reread, stop, start };
}
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("holdStart", () => {
  it("a wait that ends where the start was asked: go", async () => {
    const { waiter, start } = setup(WAITING);
    const outcome = start();
    await tick();
    waiter.publish(READY);
    await expect(outcome).resolves.toBe("go");
  });

  it("a wait that ends after the person opened another conversation: moved, nothing sent (B3)", async () => {
    const { waiter, where, start } = setup(WAITING);
    const outcome = start();
    await tick();
    where.now = { ...A, sessionId: "b", runId: "run-b" };
    waiter.publish(READY);
    await expect(outcome).resolves.toBe("moved");
  });

  it("a new conversation, another account or a renewed sign-in are elsewhere too (B3b)", () => {
    expect(sameStart(A, { ...A, runId: "" })).toBe(false);
    expect(sameStart(A, { ...A, identity: "other" })).toBe(false);
    expect(sameStart(A, { ...A, epoch: 2 })).toBe(false);
    expect(sameStart(A, { ...A })).toBe(true);
  });

  it("a failure: reads again once, then goes on if it came back", async () => {
    const { waiter, reread, start } = setup(FAILED);
    reread.mockImplementation(async () => { waiter.publish(READY); });
    await expect(start()).resolves.toBe("go");
    expect(reread).toHaveBeenCalledTimes(1);
  });

  it("a failure that stays: not ready after one re-read", async () => {
    const { reread, start } = setup(FAILED);
    await expect(start()).resolves.toBe("not-ready");
    expect(reread).toHaveBeenCalledTimes(1);
  });

  it("the person moved during the re-read: moved", async () => {
    const { where, reread, start } = setup(FAILED);
    reread.mockImplementation(async () => { where.now = { ...A, sessionId: "new", runId: "" }; });
    await expect(start()).resolves.toBe("moved");
  });

  it("Stop or Cancel while it waits: AbortError, nothing sent", async () => {
    const { stop, start } = setup(WAITING);
    const outcome = start();
    stop.abort();
    await expect(outcome).rejects.toMatchObject({ name: "AbortError" });
  });

  it("a wait that does not end in time: not ready", async () => {
    vi.useFakeTimers();
    const { start } = setup(WAITING);
    const outcome = start(1000);
    await vi.advanceTimersByTimeAsync(1000);
    await expect(outcome).resolves.toBe("not-ready");
  });

  it("already ready: go at once", async () => {
    const { start } = setup(READY);
    await expect(start()).resolves.toBe("go");
  });
});

describe("what the person is told when a held start is not sent", () => {
  it("one sentence that quotes the message, so it is not lost", () => {
    expect(movedNotice("  this is for conversation A ")).toBe("Not sent: your message was written in another conversation, so it was not sent here. It was: “this is for conversation A”");
    // Whole, however long (review round 3, V10).
    expect(movedNotice("x".repeat(2000))).toContain("x".repeat(2000));
  });
  it("its error is an AbortError the callers say nothing more about, and is recognised", () => {
    const error = movedStart();
    expect(error.name).toBe("AbortError");
    expect(isMovedStart(error)).toBe(true);
    expect(isMovedStart(new DOMException("x", "AbortError"))).toBe(false);
  });
});

describe("the message box once a start has gone (draftAfterStart, round 3 V5)", () => {
  it("clears only what the start took; what was typed meanwhile stays", () => {
    expect(draftAfterStart("hello", "hello")).toBe("");
    expect(draftAfterStart("typed while it waited", "")).toBe("typed while it waited");
    expect(draftAfterStart("typed before and more", "typed before")).toBe("and more");
    expect(draftAfterStart("something else", "typed before")).toBe("something else");
    expect(draftAfterStart("", "")).toBe("");
  });
});
