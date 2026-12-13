/**
 * The person's own event stream on the gateway (framework backlog 1046/1047),
 * for the Automations header badge.
 *
 * - `GET api/gateway/me/events?after=&limit=` → `{stream, events[], next_after, head, more}`
 *   (catch-up pages, oldest first);
 * - `GET api/gateway/me/events/stream` → SSE (`id: <sequence>`, `event: <type>`,
 *   `data: <CloudEvents JSON>`, keep-alive comments), resumed with `Last-Event-ID`.
 *
 * Both go through this app's authenticated proxy (relative `api/gateway/…`).
 * The live tail runs only while the tab is visible; a hidden tab reads one
 * catch-up page a minute. A 404 is a gateway without the stream: the follower
 * stops and the badge keeps the automation list's sum.
 */
import { gatewayApiPath } from "@abstractframework/ui-kit";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { SseParser } from "../lib/sse_parser";

export type UserEvent = {
  id?: string;
  type: string;
  sequence: number;
  data?: Record<string, any> | null;
};

/**
 * What the stream says that the lists do not carry, folded in stream order: the waits on the person
 * still open (a question or an approval, on any run), and when the automation list must be read
 * again. The automations' new results are not folded: the list carries each one's unseen count, and
 * the Automations badge sums those (automationNewResults), on every gateway.
 */
export type AttentionFold = {
  cursor: number;
  /** "run\u0000wait_key\u0000step_id" → session id (the same node asking again is a new wait). */
  waits: Record<string, string>;
  /** Waits already seen (record keys, step keys): an earlier raise replayed after its seen stays closed. */
  resolved: string[];
  /** Bumped by every automation-shaped event: the list is read again. */
  automationEpoch: number;
};

export const emptyFold = (): AttentionFold => ({ cursor: 0, waits: {}, resolved: [], automationEpoch: 0 });

const str = (d: Record<string, any>, k: string): string => (typeof d[k] === "string" && d[k] ? d[k] : "");
const num = (d: Record<string, any>, k: string): number => (typeof d[k] === "number" ? d[k] : 0);
const waitId = (run: string, key: string, step = "") => `${run}\u0000${key}\u0000${step}`;

/** Fold one event (pure: returns a new fold; a sequence already folded changes nothing). */
export function foldEvent(f: AttentionFold, ev: UserEvent): AttentionFold {
  const seq = Number(ev.sequence || 0);
  if (seq > 0 && seq <= f.cursor) return f;
  const out: AttentionFold = {
    cursor: Math.max(f.cursor, seq),
    waits: { ...f.waits },
    resolved: f.resolved,
    automationEpoch: f.automationEpoch,
  };
  const d = ev.data || {};
  switch (ev.type) {
    case "attention.raised": {
      const run = str(d, "run_id");
      const key = str(d, "wait_key");
      if (run && key) {
        const step = str(d, "step_id");
        if (str(d, "record_key") && f.resolved.includes(str(d, "record_key"))) break;
        if (step && f.resolved.includes(`step:${waitId(run, key, step)}`)) break;
        out.waits[waitId(run, key, step)] = str(d, "session_id");
      } else if (str(d, "automation_id") && num(d, "seq") > 0) {
        // A new result of an automation: its card's count changes (the list is read again).
        out.automationEpoch += 1;
      }
      break;
    }
    case "attention.seen": {
      const record = str(d, "record_key");
      if (record) out.resolved = [...out.resolved, record].slice(-500);
      // The gateway's seen of a wait: {kind, run_id, wait_key, step_id, outcome}.
      const run = str(d, "run_id");
      const key = str(d, "wait_key");
      if (run && key) {
        const step = str(d, "step_id");
        if (step) out.resolved = [...out.resolved, `step:${waitId(run, key, step)}`].slice(-500);
        const prefix = `${run}\u0000${key}\u0000`;
        for (const k of Object.keys(out.waits))
          if (k.startsWith(prefix) && (!step || k === prefix || k === prefix + step)) delete out.waits[k];
      }
      // An automation's results seen: its card's count changes (the list is read again).
      if (str(d, "automation_id")) out.automationEpoch += 1;
      break;
    }
    case "run.started":
    case "run.finished": {
      if (ev.type === "run.finished" && str(d, "run_id")) {
        const run = str(d, "run_id");
        for (const k of Object.keys(out.waits)) if (k.startsWith(`${run}\u0000`)) delete out.waits[k];
      }
      if (d.origin && typeof d.origin === "object" && d.origin.kind === "trigger") out.automationEpoch += 1;
      break;
    }
    case "trigger.event":
    case "wake.scheduled":
    case "wake.cancelled":
      out.automationEpoch += 1;
      break;
  }
  return out;
}

export const needsYou = (f: AttentionFold): number => Object.keys(f.waits).length;

export type FollowState = "connecting" | "following" | "unsupported" | "stopped";

type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

/**
 * The follower: catch-up pages, then (while `live()`) the SSE tail resumed
 * with `Last-Event-ID`; when not live, one catch-up per `catchUpMs`.
 */
export class MeEventsFollower {
  fold: AttentionFold = emptyFold();
  state: FollowState = "stopped";
  private listeners = new Set<() => void>();
  private abort: AbortController | null = null;
  private wakeUp: (() => void) | null = null;
  /** A stopped loop that is still awaiting must not run on after a restart. */
  private generation = 0;

  constructor(
    private readonly opts: {
      fetch?: FetchLike;
      live: () => boolean;
      catchUpMs?: number;
      maxBackoffMs?: number;
    },
  ) {}

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  private emit(): void {
    for (const fn of this.listeners) fn();
  }

  private set(state: FollowState): void {
    if (this.state === state) return;
    this.state = state;
    this.emit();
  }

  private apply(events: UserEvent[]): void {
    let f = this.fold;
    for (const e of events) f = foldEvent(f, e);
    if (f !== this.fold) {
      this.fold = f;
      this.emit();
    }
  }

  /** The tab became visible (or hidden): cut a wait short. */
  nudge(): void {
    this.wakeUp?.();
    if (!this.opts.live()) this.abort?.abort();
  }

  /**
   * `seed` (seededFold): the state at the stream's head, from the gateway; the follower starts there
   * and reads no catch-up page first (the live tail resumes after the head). Used only by a follower
   * that has folded nothing yet; without it the history is caught up from where the fold stands.
   */
  start(seed?: AttentionFold | null): void {
    if (this.state !== "stopped") return;
    const seeded = Boolean(seed) && this.fold.cursor === 0;
    if (seeded) {
      this.fold = seed!;
      this.emit();
    }
    this.set("connecting");
    this.generation += 1;
    void this.loop(this.generation, seeded);
  }

  stop(): void {
    this.set("stopped");
    this.abort?.abort();
    this.wakeUp?.();
  }

  private get fetcher(): FetchLike {
    return this.opts.fetch || ((input, init) => fetch(input, { ...init, credentials: "same-origin" }));
  }

  private sleep(ms: number): Promise<void> {
    return new Promise((resolve) => {
      const t = setTimeout(() => {
        this.wakeUp = null;
        resolve();
      }, ms);
      this.wakeUp = () => {
        clearTimeout(t);
        this.wakeUp = null;
        resolve();
      };
    });
  }

  /** One catch-up read of every page after the cursor. Throws `{status}` on HTTP errors. */
  async catchUp(): Promise<void> {
    for (let i = 0; i < 100; i += 1) {
      const r = await this.fetcher(gatewayApiPath(`me/events?after=${this.fold.cursor}&limit=1000`), { headers: { Accept: "application/json" } });
      if (!r.ok) throw Object.assign(new Error(`me/events: HTTP ${r.status}`), { status: r.status });
      const page = await r.json();
      this.apply(Array.isArray(page?.events) ? page.events : []);
      if (!page?.more) return;
    }
  }

  /** The live tail until it closes, breaks, or the tab is hidden. */
  async tail(): Promise<void> {
    const abort = new AbortController();
    this.abort = abort;
    const headers: Record<string, string> = { Accept: "text/event-stream" };
    if (this.fold.cursor > 0) headers["Last-Event-ID"] = String(this.fold.cursor);
    try {
      const r = await this.fetcher(gatewayApiPath("me/events/stream?heartbeat_s=15"), { headers, signal: abort.signal });
      if (!r.ok) throw Object.assign(new Error(`me/events/stream: HTTP ${r.status}`), { status: r.status });
      if (!r.body) return;
      const reader = r.body.getReader();
      const decoder = new TextDecoder("utf-8");
      const parser = new SseParser();
      // Read, fold, then ask whether to go on: a hidden tab ends the tail
      // (and `nudge` aborts a read that is waiting when the tab hides).
      for (;;) {
        const { value, done } = await reader.read();
        if (done) return;
        const batch: UserEvent[] = [];
        parser.push(decoder.decode(value, { stream: true }), (ev) => {
          try {
            const e = JSON.parse(ev.data ?? "");
            if (e && typeof e === "object") {
              if (typeof e.sequence !== "number" && ev.id && /^\d+$/.test(ev.id)) e.sequence = Number(ev.id);
              batch.push(e);
            }
          } catch {
            /* a malformed frame is skipped; the next one resumes */
          }
        });
        this.apply(batch);
        if (this.state === "stopped" || !this.opts.live()) return;
      }
    } catch (err: any) {
      if (err?.name === "AbortError") return;
      throw err;
    } finally {
      if (this.abort === abort) this.abort = null;
    }
  }

  private async loop(generation: number, seeded = false): Promise<void> {
    let backoff = 1000;
    const max = this.opts.maxBackoffMs ?? 30_000;
    let caughtUp = seeded;
    while (this.state !== "stopped" && generation === this.generation) {
      try {
        if (!caughtUp) await this.catchUp();
        caughtUp = false;
        this.set("following");
        backoff = 1000;
        if (this.opts.live()) await this.tail();
        else await this.sleep(this.opts.catchUpMs ?? 60_000);
        continue;
      } catch (err: any) {
        const status = Number(err?.status || 0);
        if (status === 404) return this.set("unsupported");
        if (status === 401 || status === 403) return this.set("stopped");
      }
      if ((this.state as FollowState) === "stopped" || generation !== this.generation) return;
      await this.sleep(backoff);
      backoff = Math.min(max, backoff * 2);
    }
  }
}

/**
 * Where the person's stream stands when the page starts reading its lists, and the waits on the
 * person open there. Asked BEFORE the conversation and automation lists (not awaited by them), so
 * that every event at or below `head` is in their answers (see listStaleAtFollow for the window).
 *
 * - "waits": `GET me/waits` answers `{head, waits}` (the gateway release after 0.29.0). The waits are
 *   all the replay of the history was for here: the follower starts from `head` with them
 *   (seededFold), no catch-up page.
 * - "head": no `me/waits` (404/405), and `GET me/events?limit=0` answers the head (0.29.0): the
 *   history is replayed from 0 as before; the head says whether the lists are read again.
 * - "replay": neither (before 0.29.0 `limit=0` is a validation error), or no usable answer (a
 *   network failure, a 5xx: not taken for an older gateway): the history is replayed from 0 and the
 *   lists are read again once it follows.
 * The follower does not wait for it: it starts when the workspace is ready, from this answer if it is
 * in by then, else as "replay" (useMeEvents).
 */
export type OpenWait = { run_id: string; session_id?: string | null; wait_key: string; step_id?: string | null };
export type EventsStart =
  | { mode: "reading" }
  | { mode: "waits"; head: number; waits: OpenWait[] }
  | { mode: "head"; head: number }
  | { mode: "replay" };

export const WAITS_PATH = "me/waits";
export const HEAD_PATH = "me/events?limit=0";

/** One answer: its status and body; null when none came (a network failure). */
export type Answer = { status: number; body: unknown } | null;

const headOf = (body: unknown): number | null => {
  const head = Number((body as { head?: unknown } | null)?.head);
  return Number.isSafeInteger(head) && head >= 0 ? head : null;
};

/**
 * What the two answers say (the version-dependent choice, in one place). `head` is the answer of
 * `me/events?limit=0`, asked only when `me/waits` is not found (undefined until then):
 * the result is "ask-head" while it is needed and not asked yet.
 */
export function eventsStart(waits: Answer, head: Answer | undefined): EventsStart | "ask-head" {
  if (waits && waits.status >= 200 && waits.status < 300) {
    const at = headOf(waits.body);
    const list = (waits.body as { waits?: unknown } | null)?.waits;
    if (at === null || !Array.isArray(list)) return { mode: "replay" };
    const valid = list.filter((w): w is OpenWait => Boolean(w) && typeof (w as OpenWait).run_id === "string" && Boolean((w as OpenWait).run_id) && typeof (w as OpenWait).wait_key === "string" && Boolean((w as OpenWait).wait_key));
    return { mode: "waits", head: at, waits: valid };
  }
  // Only a gateway without the route is older; a failure of it is not.
  if (!waits || (waits.status !== 404 && waits.status !== 405)) return { mode: "replay" };
  if (head === undefined) return "ask-head";
  const at = head && head.status >= 200 && head.status < 300 ? headOf(head.body) : null;
  return at === null ? { mode: "replay" } : { mode: "head", head: at };
}

export async function readEventsStart(fetcher: FetchLike = (input, init) => fetch(input, { ...init, credentials: "same-origin" })): Promise<EventsStart> {
  const ask = async (path: string): Promise<Answer> => {
    try {
      const r = await fetcher(gatewayApiPath(path), { headers: { Accept: "application/json" } });
      return { status: r.status, body: r.ok ? await r.json() : null };
    } catch {
      return null;
    }
  };
  const waits = await ask(WAITS_PATH);
  const first = eventsStart(waits, undefined);
  if (first !== "ask-head") return first;
  return eventsStart(waits, await ask(HEAD_PATH)) as EventsStart;
}

/**
 * The state the follower starts from: the open waits at `head` folded as their `attention.raised`
 * events would be (foldEvent goes on from there with every event after `head`); null = replay the
 * history from an empty fold.
 */
export function seededFold(start: EventsStart): AttentionFold | null {
  if (start.mode !== "waits") return null;
  const fold = emptyFold();
  for (const w of start.waits) fold.waits[waitId(w.run_id, w.wait_key, w.step_id || "")] = w.session_id || "";
  fold.cursor = start.head;
  return fold;
}

/**
 * Whether the lists are read again when the stream starts following (`start`: the answer the
 * follower started from; `cursor`: where it stands then): once when the stream has moved past the
 * head, or the head is not known; otherwise not.
 *
 * The window this leaves: the head is asked before the lists but not awaited by them, so the gateway
 * may compute a list just before the head; an event recorded between the two is counted in the head
 * and missing from that list until the next event reads the lists again (as in 0.17.1).
 */
export function listStaleAtFollow(start: EventsStart, cursor: number): boolean {
  if (start.mode === "reading" || start.mode === "replay") return true;
  return cursor > start.head;
}

/** `readEventsStart` once per sign-in (a new identity, or connected again), before the lists. */
export function useEventsStart(identity: string, enabled: boolean): EventsStart {
  const [value, setValue] = useState<{ key: string; start: EventsStart }>({ key: "", start: { mode: "reading" } });
  const key = enabled && identity ? identity : "";
  useEffect(() => {
    // Signed out: forgotten, so signing in again (the same account too) reads it again.
    if (!key) {
      setValue((v) => (v.key ? { key: "", start: { mode: "reading" } } : v));
      return;
    }
    let alive = true;
    void readEventsStart().then((start) => {
      if (alive) setValue({ key, start });
    });
    return () => {
      alive = false;
    };
  }, [key]);
  return key && value.key === key ? value.start : { mode: "reading" };
}

/**
 * One follower per signed-in identity; the tail runs only while the tab is visible. It starts when
 * `enabled` (the workspace is ready), never waiting for `start` (useEventsStart): from its state when
 * it is in by then, else as a replay of the history; an answer that lands later is not used.
 * `startedFrom`: the answer it started from ("replay" when there was none).
 */
export function useMeEvents(identity: string, enabled: boolean, start: EventsStart = { mode: "replay" }): { fold: AttentionFold; state: FollowState; startedFrom: EventsStart } {
  const visible = () => typeof document === "undefined" || document.visibilityState !== "hidden";
  const follower = useMemo(() => new MeEventsFollower({ live: visible }), [identity]);
  const snapshot = useSyncExternalStore(
    (fn) => follower.subscribe(fn),
    () => follower.fold,
  );
  const [state, setState] = useState<FollowState>(follower.state);
  useEffect(() => follower.subscribe(() => setState(follower.state)), [follower]);
  const startRef = useRef(start);
  startRef.current = start;
  const [startedFrom, setStartedFrom] = useState<EventsStart>({ mode: "replay" });
  useEffect(() => {
    if (!identity || !enabled) return;
    const from: EventsStart = startRef.current.mode === "reading" ? { mode: "replay" } : startRef.current;
    setStartedFrom(from);
    follower.start(seededFold(from));
    const on = () => follower.nudge();
    document.addEventListener("visibilitychange", on);
    return () => {
      document.removeEventListener("visibilitychange", on);
      follower.stop();
    };
  }, [follower, identity, enabled]);
  return { fold: snapshot, state, startedFrom };
}
