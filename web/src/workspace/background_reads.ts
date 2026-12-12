/**
 * The order of the first reads (operator 2026-12-12: "the app takes 14 to 20 seconds to become usable,
 * even reloading"; "loading those short conversations and automations cards should be mostly
 * instantaneous").
 *
 * The browser keeps at most six connections open to one origin over HTTP/1.1 (the gateway and this
 * app's server both serve it), and hands a free one to the request asked first. A first load asks
 * for about twenty answers: whatever is asked early takes a connection, and whatever comes after it
 * waits for one of those answers to end. Measured against a mocked gateway answering every read in
 * 300 ms (WEB-LOAD 2026-12-12), the reads nothing on screen waits for (the event stream's catch-up,
 * the read marks, the `Archived · N` count, the voice defaults, the conversation labels four at a
 * time) went before the automation list and the workflow's inputs: those each waited a whole answer
 * more, and every answer more is seconds on a gateway that takes seconds.
 *
 * So the page first asks what it draws and what a message needs (the start set, the conversation
 * list, the account's default, the automation list, the workflow's inputs); the rest goes once this
 * sign-in's workspace is ready, or has failed, or its gate was closed (Continue anyway). Nothing is
 * kept between page loads: every answer is the gateway's, read again on each load.
 */
export function backgroundReadsAllowed(options: {
  identity: string;
  /** The catalog's start set has landed for this identity. */
  listed: boolean;
  readiness: "signed-out" | "ready" | "waiting" | "failed";
  /** The readiness gate covers the workspace. */
  gateShown: boolean;
}): boolean {
  if (!options.identity || !options.listed || options.readiness === "signed-out") return false;
  return options.readiness !== "waiting" || !options.gateShown;
}

/**
 * Whose sign-in the background reads may go for: set once they are allowed, kept while that sign-in's
 * start set is on screen, and forgotten when it is not (signed out, or the catalog emptied for a new
 * sign-in), so signing in again, as the same account too, waits for that sign-in's workspace.
 */
export function backgroundOwner(previous: string, options: { identity: string; listed: boolean; allowed: boolean }): string {
  if (!options.identity || !options.listed) return "";
  if (options.allowed) return options.identity;
  return previous === options.identity ? previous : "";
}

/**
 * Per-card detail (the conversation labels read from each first turn's input) is read this many at a
 * time while the wait screen is up (the list reads and the start set keep the other connections),
 * and four at a time once the background reads may go.
 */
export const LABEL_READS_WHILE_WAITING = 2;
export const LABEL_READS_AFTER = 4;
export const labelReadsAtOnce = (background: boolean): number => (background ? LABEL_READS_AFTER : LABEL_READS_WHILE_WAITING);

/** A latch: `wait()` resolves once `open()` was called (at once if it was). */
export function createLatch(): { wait(): Promise<void>; open(): void; close(): void; readonly isOpen: boolean } {
  let isOpen = false;
  let waiters: Array<() => void> = [];
  return {
    get isOpen() {
      return isOpen;
    },
    wait() {
      return isOpen ? Promise.resolve() : new Promise<void>((resolve) => waiters.push(resolve));
    },
    open() {
      isOpen = true;
      const ready = waiters;
      waiters = [];
      for (const go of ready) go();
    },
    close() {
      isOpen = false;
    },
  };
}
