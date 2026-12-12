import type { Waiter } from "./readiness_waiter";
import type { Readiness } from "./workspace_readiness";

/**
 * A start of a turn asked while the workspace is not ready (a queued turn, the microphone, Run
 * workflow, a send made as the composer was being held): it waits for a wait to end, or reads again
 * what failed, then goes on (review 2026-12-12, round 2). It goes on only where it was asked: if the
 * person opened another conversation, started a new one, signed in as someone else or the sign-in
 * was renewed meanwhile, nothing is sent ("moved"). The person can cancel it while it waits.
 */
export type StartFrom = {
  sessionId: string;
  runId: string;
  identity: string;
  epoch: number;
  /** What the message box held when the start was asked (only that is cleared once it goes: draftAfterStart). */
  draft?: string;
};

export function sameStart(a: StartFrom, b: StartFrom): boolean {
  return a.sessionId === b.sessionId && a.runId === b.runId && a.identity === b.identity && a.epoch === b.epoch;
}

/** The sentence said when a held start is not sent because the person moved on (the message whole: it must not be lost). */
export function movedNotice(text: string): string {
  return `Not sent: your message was written in another conversation, so it was not sent here. It was: “${text.trim()}”`;
}

/**
 * The message box once a start has gone: only what the start took is cleared (`asked`: the box when
 * the start was asked). Whatever the person typed meanwhile stays.
 */
export function draftAfterStart(current: string, asked: string): string {
  if (current === asked) return "";
  if (asked && current.startsWith(asked)) return current.slice(asked.length).replace(/^\s+/, "");
  return current;
}

export type HeldOutcome = "go" | "moved" | "not-ready";

/**
 * Wait (up to `timeoutMs`) for a wait to end and read again once what failed; then "go" when ready
 * where the start was asked, "moved" when the person is elsewhere now, "not-ready" otherwise.
 * Rejects with AbortError when `signal` (Stop, Cancel) aborts.
 */
export async function holdStart(options: {
  readiness: Readiness;
  waiter: Waiter<Readiness>;
  /** Read again what failed; resolves once those reads landed. */
  reread: () => Promise<unknown>;
  from: StartFrom;
  now: () => StartFrom;
  signal: AbortSignal;
  timeoutMs: number;
}): Promise<HeldOutcome> {
  const stopped = () => {
    if (options.signal.aborted) throw new DOMException("Stopped before the run started.", "AbortError");
  };
  let current: Readiness = options.waiter.current() ?? options.readiness;
  let reread = false;
  const end = Date.now() + options.timeoutMs;
  for (let round = 0; round < 4; round += 1) {
    stopped();
    if (!sameStart(options.from, options.now())) return "moved";
    if (current.state === "ready" || current.state === "signed-out") break;
    if (current.state === "waiting") {
      const left = end - Date.now();
      if (left <= 0) break;
      const settled = await options.waiter.until((r) => r.state !== "waiting", { timeoutMs: left, signal: options.signal });
      if (!settled) break;
      current = settled;
      continue;
    }
    if (reread) break;
    reread = true;
    await abortable(options.reread(), options.signal);
    // The render that shows what the re-read brought (or a moment, if it changed nothing).
    await abortable(Promise.race([options.waiter.next(), new Promise((resolve) => setTimeout(resolve, 250))]), options.signal);
    current = options.waiter.current() ?? current;
  }
  stopped();
  if (!sameStart(options.from, options.now())) return "moved";
  return current.state === "ready" ? "go" : "not-ready";
}

function abortable<T>(pending: Promise<T>, signal: AbortSignal): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    if (signal.aborted) return reject(new DOMException("Stopped before the run started.", "AbortError"));
    const stop = () => reject(new DOMException("Stopped before the run started.", "AbortError"));
    signal.addEventListener("abort", stop, { once: true });
    pending.then(
      (value) => { signal.removeEventListener("abort", stop); resolve(value); },
      (reason) => { signal.removeEventListener("abort", stop); reject(reason); },
    );
  });
}

/** What a held start throws when the person moved on: an AbortError (callers say nothing more), marked. */
export function movedStart(): DOMException {
  const error = new DOMException("The start was asked in another conversation.", "AbortError");
  (error as DOMException & { moved?: true }).moved = true;
  return error;
}

export function isMovedStart(error: unknown): boolean {
  return Boolean((error as { moved?: unknown } | null)?.moved);
}
