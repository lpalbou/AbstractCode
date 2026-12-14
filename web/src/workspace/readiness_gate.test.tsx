// The readiness gate's markup in each state (operator 2026-12-12; review 2026-12-12): a dialog with what
// it waits for, a live region outside any busy element, recovery only when it is slow or failed, New
// conversation when it is about the opened conversation, Retry kept focusable while it is answered.
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { GATE_FAILED_TITLE, GATE_TITLE, OVERDUE_TEXT, ReadinessGate, SLOW_TEXT, TRYING_AGAIN, lateReadsText, type ReadinessGateProps } from "./readiness_gate";
import { WAITING_FOR_CATALOG, WAITING_FOR_CONVERSATION } from "./workspace_readiness";

const noop = () => undefined;
const render = (view: ReadinessGateProps["view"], extra: Partial<ReadinessGateProps> = {}) =>
  renderToStaticMarkup(
    <ReadinessGate view={view} slow={false} attempting={false} onRetry={noop} onConnection={noop} onDisconnect={noop} onContinue={noop} onNewConversation={noop} {...extra} />,
  );
const buttons = (html: string) => [...html.matchAll(/<button[^>]*>([^<]*)<\/button>/g)].map((m) => m[1]);

describe("the readiness gate", () => {
  it("waiting: a modal dialog with the ring and what it waits for; nothing to press yet", () => {
    const html = render({ kind: "waiting", what: WAITING_FOR_CATALOG, about: "catalog", overdue: false });
    expect(html).toContain('class="af-modal-backdrop code-ready-gate"');
    expect(html).toMatch(/role="dialog" aria-modal="true" aria-labelledby="code-ready-gate-title" aria-describedby="code-ready-gate-text"/);
    expect(html).toContain(`id="code-ready-gate-title">${GATE_TITLE}</h2>`);
    expect(html).toContain('<span class="code-ready-gate__ring" aria-hidden="true"></span>');
    // The live region is not inside an aria-busy element (it would not be announced).
    expect(html).not.toContain("aria-busy");
    expect(html).toMatch(/<div id="code-ready-gate-text" role="status" aria-live="polite"><p>Reading your workflows/);
    expect(buttons(html)).toEqual([]);
  });

  it("slow: says what is known, and offers Retry, the connection and Disconnect", () => {
    const html = render({ kind: "waiting", what: WAITING_FOR_CATALOG, about: "catalog", overdue: false }, { slow: true });
    expect(html).toContain(SLOW_TEXT);
    expect(SLOW_TEXT).toBe("The gateway is taking longer than usual to answer.");
    expect(buttons(html)).toEqual(["Retry", "Connection settings", "Disconnect"]);
  });

  it("a long wait names the reads without an answer, and says when they were asked again (operator 2026-12-14)", () => {
    const waiting = { kind: "waiting", what: WAITING_FOR_CATALOG, about: "catalog", overdue: false } as const;
    const late = { pending: ["Tools", "Capabilities"], asked: 1 };
    // Not while the wait is still short.
    expect(render(waiting, { late })).not.toContain("Not answered yet");
    expect(render(waiting, { slow: true, late })).toContain('<p class="code-ready-gate__slow code-ready-gate__late">Not answered yet: Tools, Capabilities.</p>');
    expect(render({ ...waiting, overdue: true }, { slow: true, late: { pending: ["Workspace policy"], asked: 3 } })).toContain("Not answered yet: Workspace policy. Asked 3 times.");
    // Nothing to name: nothing said. The opened conversation's wait is not the start set's.
    expect(render(waiting, { slow: true, late: { pending: [], asked: 2 } })).not.toContain("Not answered yet");
    expect(render({ kind: "waiting", what: WAITING_FOR_CONVERSATION, about: "conversation", overdue: true }, { slow: true, late })).not.toContain("Not answered yet");
    expect([lateReadsText(undefined), lateReadsText({ pending: [], asked: 5 })]).toEqual(["", ""]);
  });

  it("slow on the opened conversation: New conversation too", () => {
    const html = render({ kind: "waiting", what: WAITING_FOR_CONVERSATION, about: "conversation", overdue: false }, { slow: true });
    expect(buttons(html)).toEqual(["Retry", "New conversation", "Connection settings", "Disconnect"]);
  });

  it("failed: the problems in words, Retry, Continue anyway, the connection and Disconnect; no ring", () => {
    const html = render({ kind: "failed", problems: ["Workspace policy: Gateway request failed (503)"], about: ["catalog"] });
    expect(html).toContain(GATE_FAILED_TITLE);
    expect(html).not.toContain("code-ready-gate__ring");
    expect(html).toContain("<li>Workspace policy: Gateway request failed (503)</li>");
    expect(buttons(html)).toEqual(["Retry", "Continue anyway", "Connection settings", "Disconnect"]);
  });

  it("failed about the conversation offers New conversation", () => {
    expect(buttons(render({ kind: "failed", problems: ["This conversation: x"], about: ["conversation"] }))).toContain("New conversation");
  });

  it("an attempt: the ring and 'Trying again…'; Retry stays focusable, marked unavailable", () => {
    const html = render({ kind: "failed", problems: ["Tools: x"], about: ["catalog"] }, { attempting: true });
    expect(html).toContain("code-ready-gate__ring");
    expect(html).toContain(TRYING_AGAIN);
    expect(html).toMatch(/<button type="button" class="code-ready-gate__primary" aria-disabled="true">Retry<\/button>/);
    expect(html).not.toMatch(/<button[^>]*disabled=""[^>]*>Retry/);
  });

  it("an ended app sign-in offers Sign in again instead of Retry", () => {
    const html = render({ kind: "failed", problems: ["Workflows: 401"], about: ["catalog"] }, { signInAgain: noop });
    expect(buttons(html)[0]).toBe("Sign in again");
    expect(buttons(html)).not.toContain("Retry");
  });

  it("late (20 s unanswered): says so without cutting the read, and offers every way out (B6)", () => {
    const html = render({ kind: "waiting", what: WAITING_FOR_CONVERSATION, about: "conversation", overdue: true }, { slow: true });
    expect(html).toContain(OVERDUE_TEXT);
    expect(html).not.toContain(SLOW_TEXT);
    expect(html).toContain("code-ready-gate__ring");
    expect(html).toContain('data-state="overdue"');
    expect(buttons(html)).toEqual(["Retry", "Continue anyway", "New conversation", "Connection settings", "Disconnect"]);
  });
});
