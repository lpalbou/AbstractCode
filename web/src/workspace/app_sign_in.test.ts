import { describe, expect, it, vi } from "vitest";

import {
  APP_SIGN_IN_REASON,
  KEPT_HASH_MAX_AGE_MS,
  RELOAD_GUARD_MS,
  isAppSignInRefusal,
  recoverAppSignIn,
  restoreKeptLocation,
  watchAppSignIn,
  type SignInRecoveryHost,
} from "./app_sign_in";

const PAGE = "https://gw.example/apps/code/";
const ALICE = "default:alice:alice";

function memoryStorage() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => (m.has(k) ? m.get(k)! : null),
    setItem: (k: string, v: string) => void m.set(k, String(v)),
    removeItem: (k: string) => void m.delete(k),
    map: m,
  };
}

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

const gateRefusal = () => json(401, { ok: false, reason: APP_SIGN_IN_REASON, message: "Open Code from the gateway console to sign in." });

type Storage = ReturnType<typeof memoryStorage>;

function makeHost(opts: { hash?: string; arrivedHash?: string; respond?: (url: string, init?: RequestInit) => Response; now?: number; session?: Storage | null; local?: Storage | null } = {}) {
  let now = opts.now ?? 1_000_000;
  const hash = opts.hash ?? "";
  const location = { href: PAGE + hash, hash, origin: "https://gw.example", reload: vi.fn() };
  const history = {
    replaceState: vi.fn((_d: unknown, _u: string, url?: string) => {
      if (url) {
        const u = new URL(url);
        location.href = u.href;
        location.hash = u.hash;
      }
    }),
  };
  const session = opts.session === undefined ? memoryStorage() : opts.session;
  const local = opts.local === undefined ? memoryStorage() : opts.local;
  const fetchImpl = vi.fn(async (url: string, init?: RequestInit) => (opts.respond ? opts.respond(url, init) : json(200, { ok: true })));
  const notifyHashChange = vi.fn();
  const host: SignInRecoveryHost = {
    fetch: fetchImpl as unknown as typeof fetch,
    location,
    history,
    sessionStorage: session,
    localStorage: local,
    now: () => now,
    notifyHashChange,
    ...(opts.arrivedHash !== undefined ? { arrivedHash: opts.arrivedHash } : {}),
  };
  return { host, location, history, session, local, fetchImpl, notifyHashChange, advance: (ms: number) => (now += ms) };
}

function watcher(h: ReturnType<typeof makeHost>, guards?: { unsaved?: () => boolean; identity?: string | (() => string) }) {
  const w = watchAppSignIn(h.host);
  const who = guards?.identity;
  w.setGuards({ hasUnsavedWork: guards?.unsaved ?? (() => false), identity: () => (typeof who === "function" ? who() : who ?? ALICE) });
  const states: boolean[] = [];
  const reasons: (string | null)[] = [];
  w.subscribe((s) => {
    states.push(s.signInRequired);
    reasons.push(s.reason);
  });
  return { ...w, states, reasons };
}

describe("isAppSignInRefusal", () => {
  it("reads the gateway app gate's 401 as a sign-in refusal", async () => {
    expect(await isAppSignInRefusal(gateRefusal())).toBe(true);
  });

  it("ignores other 401s, other statuses and non-JSON bodies", async () => {
    expect(await isAppSignInRefusal(json(401, { detail: "Gateway sign-in required" }))).toBe(false);
    expect(await isAppSignInRefusal(json(401, { detail: { reason_code: "unauthorized", message: "x" } }))).toBe(false);
    expect(await isAppSignInRefusal(json(403, { reason: APP_SIGN_IN_REASON }))).toBe(false);
    expect(await isAppSignInRefusal(new Response("<html>", { status: 401, headers: { "content-type": "text/html" } }))).toBe(false);
    expect(await isAppSignInRefusal(new Response("{not json", { status: 401, headers: { "content-type": "application/json" } }))).toBe(false);
  });

  it("leaves the response body readable for the caller", async () => {
    const r = gateRefusal();
    await isAppSignInRefusal(r);
    expect((await r.json()).reason).toBe(APP_SIGN_IN_REASON);
  });
});

describe("watchAppSignIn: the gate's refusal reloads the page once", () => {
  it("reloads once on a same-origin refusal and returns the response unchanged", async () => {
    const h = makeHost({ respond: gateRefusal });
    const w = watcher(h);
    const r = await w.fetch("api/gateway/automations?limit=50");
    expect(r.status).toBe(401);
    expect((await r.json()).reason).toBe(APP_SIGN_IN_REASON);
    expect(h.location.reload).toHaveBeenCalledTimes(1);
    await w.fetch("api/gateway/automations/a1");
    await w.fetch(new Request(PAGE + "api/connection/gateway"));
    expect(h.location.reload).toHaveBeenCalledTimes(1);
  });

  it("does nothing on success, on other 401s, or on another origin's refusal", async () => {
    let next: () => Response = () => json(200, { items: [] });
    const h = makeHost({ respond: () => next() });
    const w = watcher(h);
    await w.fetch("api/gateway/automations");
    next = () => json(401, { detail: "Gateway sign-in required" });
    await w.fetch("api/gateway/automations");
    next = gateRefusal;
    await w.fetch("https://elsewhere.example/apps/code/api/gateway/automations");
    expect(h.location.reload).not.toHaveBeenCalled();
    expect(w.states).toEqual([]);
  });

  it("never loops: within the guard window the reloaded page asks instead, and may retry after it", async () => {
    const session = memoryStorage();
    const a = makeHost({ respond: gateRefusal, session, now: 2_000_000 });
    await watcher(a).fetch("api/gateway/automations");
    expect(a.location.reload).toHaveBeenCalledTimes(1);

    const b = makeHost({ respond: gateRefusal, session, now: 2_000_000 + 3_000 });
    const wb = watcher(b);
    await wb.fetch("api/gateway/automations");
    expect(b.location.reload).not.toHaveBeenCalled();
    expect(wb.states).toEqual([true]);

    b.advance(RELOAD_GUARD_MS);
    await wb.fetch("api/gateway/automations");
    expect(b.location.reload).toHaveBeenCalledTimes(1);
  });

  it("still reloads without storage", () => {
    const h = makeHost({ session: null, local: null, hash: "#session=s1" });
    expect(recoverAppSignIn(h.host, ALICE)).toBe(true);
    expect(h.location.reload).toHaveBeenCalledTimes(1);
  });
});

describe("watchAppSignIn: never over unsent work", () => {
  it("asks instead of reloading while a message is unsent, then reloads on a later refusal once it is gone", async () => {
    let unsent = true;
    const h = makeHost({ respond: gateRefusal });
    const w = watcher(h, { unsaved: () => unsent });
    await w.fetch("api/gateway/automations");
    expect(h.location.reload).not.toHaveBeenCalled();
    expect(w.state().signInRequired).toBe(true);
    expect(w.states).toEqual([true]);

    unsent = false;
    await w.fetch("api/gateway/automations");
    expect(h.location.reload).toHaveBeenCalledTimes(1);
  });

  it("treats a failing unsent-work check as unsent work", async () => {
    const h = makeHost({ respond: gateRefusal });
    const w = watcher(h, {
      unsaved: () => {
        throw new Error("boom");
      },
    });
    await w.fetch("api/gateway/automations");
    expect(h.location.reload).not.toHaveBeenCalled();
    expect(w.state().signInRequired).toBe(true);
  });

  it("'Sign in again' keeps the location under the identity signed in at the first refusal", async () => {
    let who = ALICE;
    const h = makeHost({ respond: gateRefusal, hash: "#session=s1" });
    const w = watcher(h, { unsaved: () => true, identity: () => who });
    await w.fetch("api/gateway/automations");
    expect(w.reasons).toEqual(["ended"]);
    // A later failure resets the app's identity (a probe read as "unknown").
    who = "::::session";
    await w.fetch("api/gateway/automations");
    w.signInAgainNow();
    expect(JSON.parse(h.session.getItem("abstractcode:app-sign-in:hash")!).identity).toBe(ALICE);
  });

  it("'Sign in again' reloads at once, keeping the location", async () => {
    const h = makeHost({ respond: gateRefusal, hash: "#session=s1" });
    const w = watcher(h, { unsaved: () => true });
    await w.fetch("api/gateway/automations");
    w.signInAgainNow();
    expect(h.location.reload).toHaveBeenCalledTimes(1);
    expect(h.session.getItem("abstractcode:app-sign-in:hash")).toContain("#session=s1");
  });
});

describe("watchAppSignIn: Disconnect stays signed out", () => {
  it("after a successful DELETE of the connection route, refusals never sign in again, in any tab", async () => {
    const local = memoryStorage();
    const h = makeHost({ local, respond: (_url, init) => (init?.method === "DELETE" ? json(200, { ok: true }) : gateRefusal()) });
    const w = watcher(h);
    await w.fetch("api/connection/gateway", { method: "DELETE" });
    await w.fetch("api/connection/gateway");
    expect(h.location.reload).not.toHaveBeenCalled();
    // The page says so (and offers "Sign in again") instead of going silently dead.
    expect(w.state()).toEqual({ signInRequired: true, reason: "disconnected" });

    // Another tab (its own sessionStorage, the same localStorage).
    const other = makeHost({ local, respond: gateRefusal });
    const wo = watcher(other);
    await wo.fetch("api/gateway/automations");
    expect(other.location.reload).not.toHaveBeenCalled();
    expect(wo.reasons).toEqual(["disconnected"]);

    // "Sign in again" lifts the Disconnect.
    wo.signInAgainNow();
    expect(other.location.reload).toHaveBeenCalledTimes(1);
    expect(local.getItem("abstractcode:app-sign-in:signed-out")).toBeNull();
  });

  it("a failed DELETE is not a Disconnect", async () => {
    const h = makeHost({ respond: (_url, init) => (init?.method === "DELETE" ? json(500, {}) : gateRefusal()) });
    const w = watcher(h);
    await w.fetch("api/connection/gateway", { method: "DELETE" });
    await w.fetch("api/gateway/automations");
    expect(h.location.reload).toHaveBeenCalledTimes(1);
  });
});

describe("the #… location across the reload", () => {
  async function reloadFrom(hash: string, session: Storage, identity = ALICE) {
    session.removeItem("abstractcode:app-sign-in:reload-at"); // each case is its own earlier page
    const h = makeHost({ hash, respond: gateRefusal, session, now: 1_000_000 });
    await watcher(h, { identity }).fetch("api/gateway/automations");
    expect(h.location.reload).toHaveBeenCalledTimes(1);
  }

  it("is restored once on the next page, signed in as the same identity, even after the app wrote its own route", async () => {
    const session = memoryStorage();
    await reloadFrom("#session=s1&run=r1", session);
    // The console round trip lands without a fragment; the app then writes a fresh route.
    const next = makeHost({ arrivedHash: "", hash: "#session=fresh", session, now: 1_005_000 });
    expect(restoreKeptLocation(next.host, ALICE)).toBe(true);
    expect(next.history.replaceState).toHaveBeenCalledWith(null, "", PAGE + "#session=s1&run=r1");
    expect(next.notifyHashChange).toHaveBeenCalledTimes(1);
    expect(restoreKeptLocation(next.host, ALICE)).toBe(false);
  });

  it("is dropped for another identity, for a stale record, and when the page arrived with its own location", async () => {
    const session = memoryStorage();
    await reloadFrom("#session=s1", session);
    const bob = makeHost({ arrivedHash: "", session, now: 1_001_000 });
    expect(restoreKeptLocation(bob.host, "default:bob:bob")).toBe(false);
    expect(bob.history.replaceState).not.toHaveBeenCalled();

    await reloadFrom("#session=s1", session);
    const late = makeHost({ arrivedHash: "", session, now: 1_000_000 + KEPT_HASH_MAX_AGE_MS + 1 });
    expect(restoreKeptLocation(late.host, ALICE)).toBe(false);

    await reloadFrom("#session=s1", session);
    const own = makeHost({ arrivedHash: "#session=link", hash: "#session=link", session, now: 1_001_000 });
    expect(restoreKeptLocation(own.host, ALICE)).toBe(false);
    expect(own.history.replaceState).not.toHaveBeenCalled();
  });

  it("is not kept when the identity is unknown", async () => {
    const session = memoryStorage();
    await reloadFrom("#session=s1", session, "");
    expect(session.getItem("abstractcode:app-sign-in:hash")).toBeNull();
  });
});
