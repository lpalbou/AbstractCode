// Round 4 (DESIGN §3): the conversation card `title / Oct 2 · 2 turns · 7 tools`. Red when a card
// loses its tool figure, counts tools itself or shows a year. (The automation page's header is the
// kit's header card: automation_page.test.tsx.)
import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { normalizeSessionSummaries } from "./catalog";
import { ConversationCard, conversationTitle, searchConversations } from "./sidebar_cards";

const run = (session: string, id: string, at: string, tools: unknown) => ({
  run_id: id, session_id: session, status: "completed", created_at: at, updated_at: at, parent_run_id: null,
  ...(tools === undefined ? {} : { tool_calls: tools }),
});

describe("shared conversation card", () => {
  const card = (item: ReturnType<typeof normalizeSessionSummaries>[number]) => renderToStaticMarkup(<ConversationCard item={item} selected onClick={() => {}} />);
  it("presents known Gateway totals and hides unknown tool counts", () => {
    const [known] = normalizeSessionSummaries({ items: [run("s1", "r2", "2026-10-02T10:05:00Z", 4), run("s1", "r1", "2026-10-02T10:00:00Z", 3)] });
    expect(known.toolCalls).toBe(7);
    expect(card(known)).toContain('aria-label="7 tool calls"');
    const [unknown] = normalizeSessionSummaries({ items: [run("s1", "r2", "2026-10-02T10:05:00Z", 4), run("s1", "r1", "2026-10-02T10:00:00Z", null)] });
    expect(unknown.toolCalls).toBeUndefined();
    expect(card(unknown)).not.toContain('tool calls');
  });
  it("uses the shared selected state and compact statistics", () => {
    const [s] = normalizeSessionSummaries({items:[run("s1","r1","2026-10-02T10:00:00Z",7)]});
    const html=card(s);
    expect(html).toContain('class="af-session-card" data-selected="true"');
    expect(html).toContain('class="af-session-card__title"');
    expect(html).toContain('class="af-session-card__meta"');
    expect(html).toContain('data-session-id="s1"');
  });
  it("keeps attention independent of both unread and selection", () => {
    const [s] = normalizeSessionSummaries({items:[run("s1","r1","2026-10-02T10:00:00Z",0)]});
    const html=renderToStaticMarkup(<ConversationCard item={s} selected unread needsAttention onClick={() => {}} />);
    expect(html).toContain('data-unread="true" data-attention="true"');
    expect(html).toContain('Needs you');
    expect(html).not.toContain('0 tool');
  });
});

describe("a conversation's name and search (backlog 1343)", () => {
  const titled = (over: Record<string, unknown>) => ({ ...normalizeSessionSummaries({ items: [run("s1", "r1", "2026-10-02T10:00:00Z", 0)] })[0], ...over });
  it("the card shows the stored name over the first message, and the first message once it is cleared", () => {
    expect(renderToStaticMarkup(<ConversationCard item={titled({ prompt: "Write a snake game", title: "Snake" })} selected={false} onClick={() => {}} />)).toContain(">Snake</span>");
    expect(renderToStaticMarkup(<ConversationCard item={titled({ prompt: "Write a snake game" })} selected={false} onClick={() => {}} />)).toContain(">Write a snake game</span>");
    expect(conversationTitle(titled({}))).toBe("Untitled conversation");
  });
  it("search matches the stored name, the first message and the session id", () => {
    const items = [titled({ sessionId: "a", title: "Arcade", prompt: "Write a snake game" }), titled({ sessionId: "b", prompt: "Fix the parser" })];
    expect(searchConversations(items, "ARCADE").map((s) => s.sessionId)).toEqual(["a"]);
    expect(searchConversations(items, "snake").map((s) => s.sessionId)).toEqual(["a"]);
    expect(searchConversations(items, "parser").map((s) => s.sessionId)).toEqual(["b"]);
    expect(searchConversations(items, "b").map((s) => s.sessionId)).toEqual(["b"]);
  });
  it("without onRename the card offers no Rename (an older gateway)", () => {
    expect(renderToStaticMarkup(<ConversationCard item={titled({})} selected onClick={() => {}} />)).not.toContain("af-session-card__rename");
  });
});
