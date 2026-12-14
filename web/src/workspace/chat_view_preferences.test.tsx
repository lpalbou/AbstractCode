// "Show errors" (operator 2026-12-13: "by default, we should hide the errors with a toggle to
// show/hide them"): one choice per account in this browser, hidden by default (shared by the main
// conversation and the automation page: e2e/chat_behaviours.spec.ts). And what a start takes from
// the message box, and the kept note's words.
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { chatViewKey, migrateShowErrors, preferencesKey, useAccountShowErrors } from "./preferences";
import { boxTakenBy, draftAfterStart, keepMessage, keptNotice } from "./held_start";

describe("the show-errors choice (panel-chat useStoredShowErrors, one key per account)", () => {
  let store: Map<string, string>;
  beforeEach(() => {
    store = new Map();
    vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) });
  });
  afterEach(() => vi.unstubAllGlobals());

  const Probe = (p: { identity: string }) => <i>{String(useAccountShowErrors(p.identity).showErrors)}</i>;

  it("the choice web 0.18.0 stored carries over, once, as the kit's value; anything else is the default (hidden)", () => {
    store.set(chatViewKey("alice"), '{"showErrors":true}');
    store.set(chatViewKey("bob"), '{"showErrors":false}');
    store.set(chatViewKey("carol"), "{nope");
    expect(renderToStaticMarkup(<Probe identity="alice" />)).toBe("<i>true</i>");
    expect(store.get(chatViewKey("alice"))).toBe("1");
    expect(renderToStaticMarkup(<Probe identity="bob" />)).toBe("<i>false</i>");
    expect(store.has(chatViewKey("bob"))).toBe(false);
    migrateShowErrors(chatViewKey("carol"));
    expect(store.has(chatViewKey("carol"))).toBe(false);
    // Already the kit's value: left as it is.
    migrateShowErrors(chatViewKey("alice"));
    expect(store.get(chatViewKey("alice"))).toBe("1");
  });

  it("hidden by default, per account; a view choice kept apart from the run preferences; nothing read while signed out", () => {
    expect(renderToStaticMarkup(<Probe identity="dave" />)).toBe("<i>false</i>");
    expect(chatViewKey("alice")).not.toBe(preferencesKey("alice"));
    expect(renderToStaticMarkup(<Probe identity="" />)).toBe("<i>false</i>");
    expect([...store.keys()]).toEqual([]);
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
