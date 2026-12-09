/**
 * Sign-in recovery when AbstractCode is served by the gateway (its apps/code/ mount).
 *
 * Served through the gateway, every request of this app passes the gateway's
 * app gate (abstractgateway `app_proxy.py`), which checks the app's own
 * session cookie (`abstractcode_gateway_session`, set by the console's
 * one-time handover). When that session ends while the page stays open (a
 * password change, the session's lifetime running out), the gate answers
 * every request with
 *   401 {"ok": false, "reason": "app_sign_in_required", "message": "Open Code from the gateway console to sign in."}
 * The console's own session is separate and may still be live, so the person
 * is signed in to the gateway, yet nothing in the page works and nothing in
 * the page can sign in again: the app's sign-in route sits behind the same
 * gate. Only a page load gets through: the gate sends it to the console,
 * which signs the app in again through the handover and brings the person
 * back (to the path; the `#…` fragment is not carried).
 *
 * `installAppSignInRecovery()` watches every same-origin response (a wrapper
 * around `window.fetch`, so the kit components' own requests count too). On
 * the gate's refusal:
 * - after the person's own Disconnect (a successful DELETE of the connection
 *   route, remembered for every tab until a page loads signed in), nothing
 *   happens: signing out stays signed out;
 * - while the page holds unsent work (the host's `hasUnsavedWork`: a typed
 *   message, queued turns, a send or an upload in flight), it does not reload;
 *   it tells the host (`subscribeAppSignIn`), which offers "Sign in again"
 *   (`signInAgainNow`). A later refusal (the next poll) reloads once the work
 *   is gone;
 * - otherwise it keeps the page's `#…` location with the signed-in identity
 *   and reloads, at most once per RELOAD_GUARD_MS per tab, so a gate that
 *   keeps refusing never loops. The host restores the location only once the
 *   new page is signed in as the SAME identity (`restorePageLocation`).
 * Responses are returned unchanged; the app's own error handling still runs.
 */

export const APP_SIGN_IN_REASON = "app_sign_in_required";
/** At most one automatic recovery reload per this window (per tab). */
export const RELOAD_GUARD_MS = 60_000;
/** A kept `#…` location is restored only within this window after the reload. */
export const KEPT_HASH_MAX_AGE_MS = 10 * 60_000;

const RELOAD_AT_KEY = "abstractcode:app-sign-in:reload-at";
const KEPT_HASH_KEY = "abstractcode:app-sign-in:hash";
/** localStorage (every tab): the person disconnected; never sign in again on their behalf. */
const SIGNED_OUT_KEY = "abstractcode:app-sign-in:signed-out";
const CONNECTION_ROUTE = "api/connection/gateway";

type KeyValueStore = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/** The window pieces this module uses (a test passes its own). */
export type SignInRecoveryHost = {
  fetch: typeof fetch;
  location: { href: string; hash: string; origin: string; reload: () => void };
  history: { replaceState: (data: unknown, unused: string, url?: string) => void };
  /** Per tab: the reload guard and the kept location. */
  sessionStorage: KeyValueStore | null;
  /** Every tab: the Disconnect flag. */
  localStorage: KeyValueStore | null;
  now: () => number;
  /** Announce a `#…` change the app must route to (replaceState fires no hashchange). */
  notifyHashChange?: () => void;
  /** The `#…` the page arrived with (captured before the app writes its own route). */
  arrivedHash?: string;
};

/** What the app tells the recovery (registered by the app, read at refusal time). */
export type SignInRecoveryGuards = {
  /** True while a reload would lose work the person has not sent. */
  hasUnsavedWork: () => boolean;
  /** The signed-in identity ("" when unknown): a kept location is restored only for it. */
  identity: () => string;
};

/**
 * `signInRequired`: the app's sign-in has ended and the page is not reloading on its own
 * ("ended": unsent work, or the once-a-minute guard; "disconnected": the person's own Disconnect).
 * While it is set the app must not re-probe the connection (a probe the gate refuses reads as
 * "unknown" and would reset the page's identity).
 */
export type AppSignInState = { signInRequired: boolean; reason: "ended" | "disconnected" | null };
const NOT_REQUIRED: AppSignInState = { signInRequired: false, reason: null };

/** The gate's refusal: a 401 whose JSON body names `app_sign_in_required`. */
export async function isAppSignInRefusal(response: Response): Promise<boolean> {
  if (response.status !== 401) return false;
  const type = String(response.headers.get("content-type") || "").toLowerCase();
  if (!type.includes("json")) return false;
  try {
    const body = await response.clone().json();
    return Boolean(body && typeof body === "object" && (body as Record<string, unknown>).reason === APP_SIGN_IN_REASON);
  } catch {
    return false;
  }
}

function requestUrl(input: RequestInfo | URL, base: string): URL | null {
  try {
    const raw = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    return new URL(raw, base);
  } catch {
    return null;
  }
}

function requestMethod(input: RequestInfo | URL, init?: RequestInit): string {
  const m = init?.method || (typeof input === "object" && !(input instanceof URL) ? input.method : "") || "GET";
  return String(m).toUpperCase();
}

function get(store: KeyValueStore | null, key: string): string | null {
  try {
    return store?.getItem(key) ?? null;
  } catch {
    return null;
  }
}

function set(store: KeyValueStore | null, key: string, value: string): void {
  try {
    store?.setItem(key, value);
  } catch {
    // Private mode / quota: best-effort.
  }
}

function remove(store: KeyValueStore | null, key: string): void {
  try {
    store?.removeItem(key);
  } catch {
    // Best-effort.
  }
}

/** The person disconnected (in this tab or another): recovery stays off. */
export function signedOutByPerson(host: SignInRecoveryHost): boolean {
  return get(host.localStorage, SIGNED_OUT_KEY) !== null;
}

/**
 * The new page is signed in as `identity`: put back the `#…` location the
 * previous page had when the recovery reloaded it, only for the same identity,
 * only a recent one, and only when this page arrived without its own. The kept
 * location is used once.
 */
export function restoreKeptLocation(host: SignInRecoveryHost, identity: string): boolean {
  const raw = get(host.sessionStorage, KEPT_HASH_KEY);
  if (raw === null) return false;
  remove(host.sessionStorage, KEPT_HASH_KEY);
  try {
    const kept = JSON.parse(raw) as { hash?: unknown; at?: unknown; identity?: unknown };
    const hash = typeof kept.hash === "string" ? kept.hash : "";
    const at = typeof kept.at === "number" ? kept.at : 0;
    const who = typeof kept.identity === "string" ? kept.identity : "";
    if (!hash.startsWith("#") || hash.length < 2) return false;
    if (!who || !identity || who !== identity) return false;
    const now = host.now();
    if (now < at || now - at > KEPT_HASH_MAX_AGE_MS) return false;
    const arrived = host.arrivedHash ?? host.location.hash;
    if (arrived && arrived !== "#") return false;
    const url = new URL(host.location.href);
    url.hash = hash;
    host.history.replaceState(null, "", url.href);
    host.notifyHashChange?.();
    return true;
  } catch {
    return false;
  }
}

/** Keep the `#…` location (with who was signed in) and reload. */
function reloadKeepingLocation(host: SignInRecoveryHost, identity: string): void {
  const now = host.now();
  set(host.sessionStorage, RELOAD_AT_KEY, String(now));
  if (host.location.hash && host.location.hash !== "#" && identity)
    set(host.sessionStorage, KEPT_HASH_KEY, JSON.stringify({ hash: host.location.hash, at: now, identity }));
  else remove(host.sessionStorage, KEPT_HASH_KEY);
  host.location.reload();
}

/**
 * The automatic recovery: reload once, unless a recovery reload already
 * happened within RELOAD_GUARD_MS (then the refusal is left to the app's own
 * messages: never a reload loop). Returns whether it reloaded.
 */
export function recoverAppSignIn(host: SignInRecoveryHost, identity = ""): boolean {
  const now = host.now();
  const last = Number(get(host.sessionStorage, RELOAD_AT_KEY) || "0");
  if (Number.isFinite(last) && last > 0 && now >= last && now - last < RELOAD_GUARD_MS) return false;
  reloadKeepingLocation(host, identity);
  return true;
}

export type AppSignInWatcher = {
  fetch: typeof fetch;
  setGuards: (guards: SignInRecoveryGuards | null) => void;
  subscribe: (listener: (state: AppSignInState) => void) => () => void;
  state: () => AppSignInState;
  /** The person asked: reload now (the location is kept), whatever is unsent. */
  signInAgainNow: () => void;
};

/**
 * Wrap `host.fetch` so the gate's refusal of any same-origin request starts
 * the recovery described above.
 */
export function watchAppSignIn(host: SignInRecoveryHost): AppSignInWatcher {
  const original = host.fetch;
  let guards: SignInRecoveryGuards | null = null;
  let reloading = false;
  let state: AppSignInState = NOT_REQUIRED;
  // The identity signed in when the first refusal arrived: kept for "Sign in again", since the
  // app's own identity may be reset by later failures.
  let refusedIdentity = "";
  const listeners = new Set<(s: AppSignInState) => void>();
  const publish = (next: AppSignInState) => {
    if (next.signInRequired === state.signInRequired && next.reason === state.reason) return;
    state = next;
    for (const fn of listeners) fn(state);
  };
  const identity = () => {
    try {
      return guards?.identity() || "";
    } catch {
      return "";
    }
  };
  const unsaved = () => {
    try {
      return Boolean(guards?.hasUnsavedWork());
    } catch {
      return true; // Unknown: never risk the person's work.
    }
  };

  const onRefusal = () => {
    if (reloading) return;
    if (!refusedIdentity) refusedIdentity = identity();
    if (signedOutByPerson(host)) {
      publish({ signInRequired: true, reason: "disconnected" });
      return;
    }
    if (unsaved()) {
      publish({ signInRequired: true, reason: "ended" });
      return;
    }
    if (recoverAppSignIn(host, refusedIdentity)) reloading = true;
    else publish({ signInRequired: true, reason: "ended" });
  };

  const wrapped = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const response = await original(input, init);
    const url = requestUrl(input, host.location.href);
    if (!url || url.origin !== host.location.origin) return response;
    if (response.ok && requestMethod(input, init) === "DELETE" && url.pathname.endsWith(`/${CONNECTION_ROUTE}`)) {
      // The person's own Disconnect: stay signed out, in every tab.
      set(host.localStorage, SIGNED_OUT_KEY, String(host.now()));
      return response;
    }
    if (response.status === 401 && !reloading && (await isAppSignInRefusal(response))) onRefusal();
    return response;
  }) as typeof fetch;

  return {
    fetch: wrapped,
    setGuards: (g) => {
      guards = g;
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    state: () => state,
    signInAgainNow: () => {
      reloading = true;
      remove(host.localStorage, SIGNED_OUT_KEY);
      reloadKeepingLocation(host, refusedIdentity || identity());
    },
  };
}

// -- the page --------------------------------------------------------------------------------

let pageHost: SignInRecoveryHost | null = null;
let pageWatcher: AppSignInWatcher | null = null;

/**
 * Install on the page (idempotent), before the app renders. A page that loads
 * is signed in (the gate serves no page without a session), so the Disconnect
 * flag is cleared here.
 */
export function installAppSignInRecovery(): void {
  if (pageWatcher || typeof window === "undefined" || typeof window.fetch !== "function") return;
  const storage = (pick: () => Storage): KeyValueStore | null => {
    try {
      return pick();
    } catch {
      return null;
    }
  };
  pageHost = {
    fetch: window.fetch.bind(window),
    location: window.location,
    history: window.history,
    sessionStorage: storage(() => window.sessionStorage),
    localStorage: storage(() => window.localStorage),
    now: () => Date.now(),
    arrivedHash: window.location.hash,
    notifyHashChange: () => {
      try {
        window.dispatchEvent(new HashChangeEvent("hashchange"));
      } catch {
        window.dispatchEvent(new Event("hashchange"));
      }
    },
  };
  remove(pageHost.localStorage, SIGNED_OUT_KEY);
  pageWatcher = watchAppSignIn(pageHost);
  window.fetch = pageWatcher.fetch;
}

/** The app's guards (unsent work, signed-in identity); null to clear. */
export function setAppSignInGuards(guards: SignInRecoveryGuards | null): void {
  pageWatcher?.setGuards(guards);
}

export function subscribeAppSignIn(listener: (state: AppSignInState) => void): () => void {
  return pageWatcher ? pageWatcher.subscribe(listener) : () => {};
}

export function appSignInState(): AppSignInState {
  return pageWatcher ? pageWatcher.state() : NOT_REQUIRED;
}

/**
 * True while the app must not re-probe its connection: the sign-in has ended and the page waits
 * for the person (or the person disconnected).
 */
export function appSignInHolds(): boolean {
  if (!pageWatcher || !pageHost) return false;
  return pageWatcher.state().signInRequired || signedOutByPerson(pageHost);
}

export function signInAgainNow(): void {
  if (pageWatcher) pageWatcher.signInAgainNow();
  else if (typeof window !== "undefined") window.location.reload();
}

/** Once the page is signed in as `identity`: restore the location kept by a recovery reload. */
export function restorePageLocation(identity: string): boolean {
  return pageHost ? restoreKeptLocation(pageHost, identity) : false;
}
