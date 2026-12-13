// "Show errors" (operator 2026-12-13: "by default, we should hide the errors with a toggle to
// show/hide them"): one choice per account in this browser, hidden by default (shared by the main
// conversation and the automation page: e2e/chat_behaviours.spec.ts). And what a start takes from
// the message box, and the kept note's words.
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { chatViewKey, preferencesKey, readShowErrors, useShowErrors, writeShowErrors } from "./preferences";
import { boxTakenBy, draftAfterStart, keepMessage, keptNotice } from "./held_start";


describe("the show-errors choice", () => {
  let store: Map<string, string>;
  beforeEach(() => {
    store = new Map();
    vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("is hidden by default, per account, and never written while signed out", () => {
    expect(readShowErrors("alice")).toBe(false);
    writeShowErrors("alice", true);
    expect(store.get(chatViewKey("alice"))).toBe('{"showErrors":true}');
    expect(readShowErrors("alice")).toBe(true);
    expect(readShowErrors("bob")).toBe(false);
    writeShowErrors("", true);
    expect(readShowErrors("")).toBe(false);
    expect([...store.keys()]).toEqual([chatViewKey("alice")]);
  });

  it("is a view choice, kept apart from the run preferences (which also describe an automation)", () => {
    expect(chatViewKey("alice")).not.toBe(preferencesKey("alice"));
    writeShowErrors("alice", true);
    expect(store.has(preferencesKey("alice"))).toBe(false);
  });

  it("anything unreadable is hidden; a blocked storage never throws", () => {
    store.set(chatViewKey("alice"), "{nope");
    expect(readShowErrors("alice")).toBe(false);
    store.set(chatViewKey("alice"), '{"showErrors":"yes"}');
    expect(readShowErrors("alice")).toBe(false);
    vi.stubGlobal("localStorage", { getItem: () => { throw new Error("SecurityError"); }, setItem: () => { throw new Error("QuotaExceeded"); } });
    expect(readShowErrors("alice")).toBe(false);
    expect(() => writeShowErrors("alice", true)).not.toThrow();
  });

  it("the hook reads the signed-in account's choice", () => {
    writeShowErrors("alice", true);
    const Probe = (p: { identity: string }) => <i>{String(useShowErrors(p.identity)[0])}</i>;
    expect(renderToStaticMarkup(<Probe identity="alice" />)).toBe("<i>true</i>");
    expect(renderToStaticMarkup(<Probe identity="bob" />)).toBe("<i>false</i>");
    expect(renderToStaticMarkup(<Probe identity="" />)).toBe("<i>false</i>");
  });
});

describe("the message box and the kept note (held_start.ts)", () => {
  it("a start clears only what it took from the box: a Retry of an earlier message leaves what was typed since", () => {
    expect(boxTakenBy("hello", "hello")).toBe("hello");
    // Typed, then spoken after it (spokenMessage).
    expect(boxTakenBy("typed part\nsaid part", "typed part")).toBe("typed part");
    // A Retry of "first message" while the box holds a second text.
    expect(boxTakenBy("first message", "second text")).toBe("");
    expect(boxTakenBy("first message", "first")).toBe("");
    expect(boxTakenBy("anything", "")).toBe("");
    expect(draftAfterStart("second text", boxTakenBy("first message", "second text"))).toBe("second text");
    expect(draftAfterStart("hello", boxTakenBy("hello", "hello"))).toBe("");
  });

  it("says why a message is kept, whole", () => {
    expect(keptNotice({ kind: "moved", text: " hi " })).toBe("Not sent: your message was written in another conversation, so it was not sent here. It was: “hi”");
    expect(keptNotice({ kind: "failed", text: "hi", reason: "The gateway is restarting." })).toBe("Not sent (The gateway is restarting): your message could not be sent. It was: “hi”");
    expect(keptNotice({ kind: "stranded", text: "hi" })).toContain("a conversation that was never started");
  });

  it("one note per message, and a message the gateway accepted is never 'Not sent'", () => {
    let list = keepMessage([], { kind: "stranded", text: "hi" });
    list = keepMessage(list, { kind: "stranded", text: " hi " });
    list = keepMessage(list, { kind: "moved", text: "other" });
    expect(list.map((k) => `${k.kind}:${k.text.trim()}`)).toEqual(["stranded:hi", "moved:other"]);
    const sent = keptNotice({ kind: "sent", text: "went", from: { sessionId: "s", runId: "r" } });
    expect(sent).toBe("Sent in the conversation it was written in: “went”");
    expect(sent).not.toContain("Not sent");
  });
});
