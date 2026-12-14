import { bindAfModal, Icon } from "@abstractframework/ui-kit";
import React, { useCallback, useEffect, useRef, useState } from "react";
import { OVERDUE_AFTER_MS } from "./deadline";
import { gateView, retryDelay, type GateView, type Readiness } from "./workspace_readiness";

/** After this long, the gate says the gateway is slow and offers Retry and the connection. */
export const SLOW_AFTER_MS = 5000;
export const SLOW_TEXT = "The gateway is taking longer than usual to answer.";
export const TRYING_AGAIN = "Trying again…";
export const OVERDUE_TEXT = "The gateway has not answered yet. It may still answer: AbstractCode goes on as soon as it does.";

/**
 * Which start reads have no answer yet, once the wait is long: "Not answered yet: Tools, Capabilities."
 * and, when the reads were started more than once, "Asked 3 times." ("" when there is nothing to name).
 */
export function lateReadsText(late: { pending: string[]; asked: number } | undefined): string {
  if (!late || !late.pending.length) return "";
  return `Not answered yet: ${late.pending.join(", ")}.${late.asked > 1 ? ` Asked ${late.asked} times.` : ""}`;
}
export const GATE_TITLE = "Getting AbstractCode ready";
export const GATE_FAILED_TITLE = "AbstractCode is not ready";

export type ReadinessGateState = {
  view: GateView | null;
  /** The wait has lasted SLOW_AFTER_MS (kept while the gate steps aside for the connection dialog). */
  slow: boolean;
  /** A Retry (the person's or the automatic one) is being answered. */
  attempting: boolean;
  /** Ask again now (the person): everything missing or still being read. */
  retryNow: () => void;
  /** "Continue anyway": close the gate for this sign-in, whatever it waits for. */
  dismiss: () => void;
  /** The current wait has gone unanswered for OVERDUE_AFTER_MS (gate or composer: both offer Retry then). */
  overdue: boolean;
};

/** Whether the page is shown (an automatic Retry waits while the tab is hidden). */
function useVisible(): boolean {
  const [visible, setVisible] = useState(() => typeof document === "undefined" || document.visibilityState !== "hidden");
  useEffect(() => {
    if (typeof document === "undefined") return;
    const changed = () => setVisible(document.visibilityState !== "hidden");
    document.addEventListener("visibilitychange", changed);
    return () => document.removeEventListener("visibilitychange", changed);
  }, []);
  return visible;
}

/**
 * Whether the readiness gate shows (workspace_readiness.ts gateView): it latches once the workspace is
 * ready for this identity's start set; Continue anyway closes it for this sign-in; both are forgotten
 * when the catalog is emptied (a new sign-in). `listedFor`: the identity whose start set is on screen.
 *
 * A wait unanswered for OVERDUE_AFTER_MS (on the same part) is said, with the ways out; the read keeps
 * running. A failure for want of an answer (`readiness.retry`) is asked again by itself while the gate
 * is up or was closed with Continue anyway, after 2 s, 4 s, 8 s, then every 15 s, never while the tab
 * is hidden; the count of attempts starts again only when the workspace is ready or the person asks.
 * `retry(person)` re-reads: everything missing or being read for the person, only what failed for want
 * of an answer otherwise.
 */
export function useReadinessGate(readiness: Readiness, identity: string, listedFor: string, retry: (person: boolean) => Promise<unknown>): ReadinessGateState {
  // One sign-in's gate: a new identity, or the catalog emptied after it was listed (a new sign-in),
  // starts again (the latch, Continue anyway and what is late are forgotten).
  const listedNow = Boolean(identity) && listedFor === identity;
  const [epoch, setEpoch] = useState(0);
  const wasListed = useRef(false);
  useEffect(() => {
    if (wasListed.current && !listedNow) setEpoch((n) => n + 1);
    wasListed.current = listedNow;
  }, [listedNow]);
  const key = `${identity}#${epoch}`;
  const [reached, setReached] = useState("");
  const [dismissed, setDismissed] = useState("");
  useEffect(() => {
    if (listedNow && readiness.state === "ready") setReached(key);
  }, [listedNow, readiness.state, key]);
  const latched = Boolean(identity) && reached === key;
  // Continue anyway counts at once, listed or not.
  const closed = Boolean(identity) && dismissed === key;
  // A wait unanswered for OVERDUE_AFTER_MS on the same part (gate or composer), this sign-in only.
  const waitingPart = readiness.state === "waiting" ? readiness.about : "";
  const [overdueOn, setOverdueOn] = useState("");
  useEffect(() => {
    setOverdueOn("");
    if (!waitingPart) return;
    const timer = setTimeout(() => setOverdueOn(`${key}|${waitingPart}`), OVERDUE_AFTER_MS);
    return () => clearTimeout(timer);
  }, [waitingPart, key]);
  const overdue = Boolean(waitingPart) && overdueOn === `${key}|${waitingPart}`;
  const gateWaiting = Boolean(waitingPart) && !latched && !closed;
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    setSlow(false);
    if (!gateWaiting) return;
    const timer = setTimeout(() => setSlow(true), SLOW_AFTER_MS);
    return () => clearTimeout(timer);
  }, [gateWaiting]);
  const view = gateView(readiness, { latched, dismissed: closed, overdue });
  const retryRef = useRef(retry);
  retryRef.current = retry;
  const [attempting, setAttempting] = useState(false);
  const attempts = useRef(0);
  const run = useCallback(async (person: boolean) => {
    if (person) attempts.current = 0;
    setAttempting(true);
    try {
      await retryRef.current(person);
    } catch {
      /* the readiness that follows says what is still wrong */
    } finally {
      if (!person) attempts.current += 1;
      setAttempting(false);
    }
  }, []);
  const visible = useVisible();
  // Settled: the attempts start again from 2 s next time.
  if (readiness.state === "ready" || readiness.state === "signed-out") attempts.current = 0;
  const automatic = readiness.state === "failed" && readiness.retry.length > 0 && !latched && visible;
  useEffect(() => {
    if (!automatic || attempting) return;
    const timer = setTimeout(() => void run(false), retryDelay(attempts.current));
    return () => clearTimeout(timer);
  }, [automatic, attempting, run]);
  const retryNow = useCallback(() => {
    if (!attempting) void run(true);
  }, [attempting, run]);
  const dismiss = useCallback(() => setDismissed(key), [key]);
  return { view, slow, overdue, attempting, retryNow, dismiss };
}

export type ReadinessGateProps = {
  view: GateView;
  slow: boolean;
  attempting: boolean;
  onRetry: () => void;
  /** Opens the gateway connection dialog (the gate steps aside while it is open). */
  onConnection: () => void;
  onDisconnect: () => void;
  /** A failure or an overdue wait: close the gate for this sign-in (the composer then says what is missing). */
  onContinue: () => void;
  /** Offered when what waits or failed is the opened conversation: the rest of the app stays reachable. */
  onNewConversation: () => void;
  /** The app's gateway sign-in has ended (app_sign_in.ts): the one thing that helps. */
  signInAgain?: () => void;
  /** The start set's reads without an answer and how often they were asked (use_workspace_catalog.ts startWait). */
  late?: { pending: string[]; asked: number };
};

/**
 * The modal over the workspace while it is not ready (operator 2026-12-12): a spinning ring and what
 * it waits for, over the blurred page. The kit's modal behaviour (bindAfModal: focus moved in and
 * kept in, scroll locked, focus returned on close) without its close button, Escape or backdrop
 * click; the app behind it is `inert` (app.tsx), so nothing there can be typed into or sent. It
 * never traps: after SLOW_AFTER_MS, or on a failure, it offers Retry, the connection settings and
 * Disconnect; a failure, or a wait unanswered for OVERDUE_AFTER_MS, also offers Continue anyway, and a
 * conversation that cannot be read New conversation.
 */
export function ReadinessGate(props: ReadinessGateProps): React.ReactElement {
  const backdrop = useRef<HTMLDivElement | null>(null);
  const view = props.view;
  const waiting = view.kind === "waiting";
  useEffect(() => {
    const root = backdrop.current;
    if (!root) return;
    return bindAfModal(root, { onClose: () => undefined, closeOnEscape: false, closeOnBackdrop: false });
  }, []);
  const spinning = waiting || props.attempting;
  const overdue = view.kind === "waiting" && view.overdue;
  const offerRecovery = !waiting || props.slow;
  const aboutConversation = view.kind === "waiting" ? view.about === "conversation" : view.about.includes("conversation");
  return (
    <div className="af-modal-backdrop code-ready-gate" ref={backdrop}>
      <div
        className="af-modal af-modal--narrow code-ready-gate__dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="code-ready-gate-title"
        aria-describedby="code-ready-gate-text"
        data-state={waiting ? (overdue ? "overdue" : props.slow ? "slow" : "waiting") : props.attempting ? "retrying" : "failed"}
      >
        <div className="af-modal__body code-ready-gate__body">
          {spinning ? (
            <span className="code-ready-gate__ring" aria-hidden="true" />
          ) : (
            <span className="code-ready-gate__icon" aria-hidden="true"><Icon name="warning" size={22} /></span>
          )}
          <h2 className="code-ready-gate__title" id="code-ready-gate-title">{waiting ? GATE_TITLE : GATE_FAILED_TITLE}</h2>
          <div id="code-ready-gate-text" role="status" aria-live="polite">
            {view.kind === "waiting" ? (
              <>
                <p>{view.what}</p>
                {overdue ? <p className="code-ready-gate__slow">{OVERDUE_TEXT}</p> : props.slow ? <p className="code-ready-gate__slow">{SLOW_TEXT}</p> : null}
                {(overdue || props.slow) && view.about === "catalog" && lateReadsText(props.late) ? (
                  <p className="code-ready-gate__slow code-ready-gate__late">{lateReadsText(props.late)}</p>
                ) : null}
              </>
            ) : (
              <>
                <p>AbstractCode could not read what it needs from the gateway to send a message:</p>
                <ul className="code-ready-gate__problems">
                  {view.problems.map((line) => <li key={line}>{line}</li>)}
                </ul>
                {props.attempting ? <p className="code-ready-gate__slow">{TRYING_AGAIN}</p> : null}
              </>
            )}
            {props.signInAgain ? <p>Your AbstractCode sign-in has ended.</p> : null}
          </div>
          {offerRecovery ? (
            <div className="code-ready-gate__actions">
              {props.signInAgain ? (
                <button type="button" className="code-ready-gate__primary" onClick={props.signInAgain}>Sign in again</button>
              ) : (
                <button type="button" className="code-ready-gate__primary" onClick={() => { if (!props.attempting) props.onRetry(); }} aria-disabled={props.attempting || undefined}>
                  Retry
                </button>
              )}
              {!waiting || overdue ? <button type="button" onClick={props.onContinue}>Continue anyway</button> : null}
              {aboutConversation ? <button type="button" onClick={props.onNewConversation}>New conversation</button> : null}
              <button type="button" onClick={props.onConnection}>Connection settings</button>
              <button type="button" onClick={props.onDisconnect}>Disconnect</button>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
