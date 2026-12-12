/**
 * The last committed value of something a render computes (the workspace's readiness), for code that
 * started in an earlier render and must wait for a later one: a start of a turn made during a short
 * wait (a queued turn, the microphone, Run workflow) waits for it to end, then goes on with the
 * render that ended it. `publish` is called after each commit (an effect).
 */
export type Waiter<T> = {
  publish(value: T): void;
  current(): T | undefined;
  /** Resolves with the first published value (this one included) that passes `test`; null at the timeout. Rejects with AbortError on `signal`. */
  until(test: (value: T) => boolean, options: { timeoutMs: number; signal?: AbortSignal }): Promise<T | null>;
  /** Resolves at the next publish. */
  next(): Promise<T>;
};

export function createWaiter<T>(): Waiter<T> {
  let value: T | undefined;
  let published = false;
  const listeners = new Set<(value: T) => void>();
  return {
    publish(next) {
      value = next;
      published = true;
      for (const listener of [...listeners]) listener(next);
    },
    current: () => value,
    until(test, options) {
      return new Promise<T | null>((resolve, reject) => {
        if (options.signal?.aborted) return reject(new DOMException("Stopped.", "AbortError"));
        if (published && test(value as T)) return resolve(value as T);
        const done = () => {
          listeners.delete(listener);
          clearTimeout(timer);
          options.signal?.removeEventListener("abort", aborted);
        };
        const listener = (next: T) => {
          if (!test(next)) return;
          done();
          resolve(next);
        };
        const aborted = () => {
          done();
          reject(new DOMException("Stopped.", "AbortError"));
        };
        const timer = setTimeout(() => {
          done();
          resolve(null);
        }, options.timeoutMs);
        listeners.add(listener);
        options.signal?.addEventListener("abort", aborted, { once: true });
      });
    },
    next() {
      return new Promise<T>((resolve) => {
        const listener = (next: T) => {
          listeners.delete(listener);
          resolve(next);
        };
        listeners.add(listener);
      });
    },
  };
}
