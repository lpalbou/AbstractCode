import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { HEAD_PATH, MeEventsFollower, WAITS_PATH, emptyFold, eventsStart, foldEvent, listStaleAtFollow, needsYou, readEventsStart, seededFold, type EventsStart, type UserEvent } from "./me_events";
import { AutomationsSection, attentionBadgeTitle } from "./automations_view";

const ev = (sequence: number, type: string, data: Record<string, any>): UserEvent => ({ type, sequence, data });

describe("the person's event stream (backlog 1047)", () => {
  it("folds the open waits; an automation's results (raised or seen) only say the list is read again", () => {
    let f = emptyFold();
    for (const e of [
      ev(1, "attention.raised", { automation_id: "a", seq: 1, kind: "notify" }),
      // The gateway's wait shapes (L3 item 4b): seen names the step, no record_key.
      ev(2, "attention.raised", { kind: "approval", wait_kind: "tool_approval", run_id: "r1", session_id: "s", wait_key: "k1", step_id: "a", record_key: "wait:r1:k1:a" }),
      ev(3, "attention.raised", { kind: "question", wait_kind: "ask_user", run_id: "r2", session_id: "s", wait_key: "k2", step_id: "b", record_key: "wait:r2:k2:b" }),
    ])
      f = foldEvent(f, e);
    expect(needsYou(f)).toBe(2);
    expect(f.automationEpoch).toBe(1);
    expect(Object.keys(f)).toEqual(["cursor", "waits", "resolved", "automationEpoch"]);
    const epoch = f.automationEpoch;
    f = foldEvent(f, ev(4, "attention.seen", { kind: "approval", run_id: "r1", wait_key: "k1", step_id: "a", outcome: "approved" }));
    f = foldEvent(f, ev(5, "run.finished", { run_id: "r2", status: "completed", origin: { kind: "trigger" } }));
    f = foldEvent(f, ev(6, "attention.seen", { automation_id: "a", seq: 1 }));
    expect(needsYou(f)).toBe(0);
    expect(f.automationEpoch).toBe(epoch + 2);
    // Replayed frames fold once.
    expect(foldEvent(f, ev(6, "attention.raised", { automation_id: "a", seq: 9 }))).toBe(f);
    expect(foldEvent(f, ev(7, "attention.raised", { automation_id: "a", seq: 2 })).automationEpoch).toBe(epoch + 3);
    // The same node asking again is a new wait; an older step's seen leaves it open.
    f = foldEvent(f, ev(8, "attention.raised", { kind: "approval", run_id: "r3", wait_key: "k", step_id: "s2" }));
    f = foldEvent(f, ev(9, "attention.seen", { kind: "approval", run_id: "r3", wait_key: "k", step_id: "s1", outcome: "approved" }));
    expect(needsYou(f)).toBe(1);
    f = foldEvent(f, ev(10, "attention.seen", { kind: "approval", run_id: "r3", wait_key: "k", step_id: "s2", outcome: "denied" }));
    expect(needsYou(f)).toBe(0);
  });

  it("catches up, then tails with Last-Event-ID while the tab is visible; a hidden tab only catches up", async () => {
    const calls: { url: string; lastId: string | null }[] = [];
    const page = { events: [ev(1, "attention.raised", { automation_id: "a", seq: 1 }), ev(2, "attention.raised", { automation_id: "b", seq: 1 })], next_after: 2, head: 2, more: false };
    const sse = `: stream user:default:a\n\nid: 3\nevent: attention.raised\ndata: ${JSON.stringify(ev(3, "attention.raised", { kind: "approval", run_id: "r", wait_key: "k" }))}\n\n`;
    let visible = true;
    const fakeFetch = async (url: string, init?: RequestInit) => {
      const headers = new Headers(init?.headers);
      calls.push({ url, lastId: headers.get("Last-Event-ID") });
      if (url.includes("me/events/stream")) {
        visible = false; // the tab is hidden after this frame: the tail ends
        return new Response(new Blob([sse]).stream(), { status: 200, headers: { "Content-Type": "text/event-stream" } });
      }
      return new Response(JSON.stringify(url.includes("after=0") ? page : { events: [], next_after: 3, head: 3, more: false }), { status: 200 });
    };
    const f = new MeEventsFollower({ fetch: fakeFetch, live: () => visible, catchUpMs: 20 });
    f.start();
    await new Promise((r) => setTimeout(r, 120));
    f.stop();
    expect(calls[0].url).toBe("api/gateway/me/events?after=0&limit=1000");
    const tails = calls.filter((c) => c.url.includes("/stream"));
    expect(tails.length).toBe(1);
    expect(tails[0].lastId).toBe("2");
    expect(needsYou(f.fold)).toBe(1);
    expect(f.fold.automationEpoch).toBe(2);
    // Hidden: catch-up reads resume from the last sequence, no second tail.
    const after = calls.filter((c) => !c.url.includes("/stream")).slice(1);
    expect(after.length).toBeGreaterThan(0);
    expect(after.every((c) => c.url.startsWith("api/gateway/me/events?after=3"))).toBe(true);
  });

  it("a gateway without the stream is unsupported", async () => {
    const f = new MeEventsFollower({ fetch: async () => new Response("{}", { status: 404 }), live: () => true });
    f.start();
    await new Promise((r) => setTimeout(r, 20));
    expect(f.state).toBe("unsupported");
  });

  it("the Automations badge counts what the stream says", () => {
    const html = renderToStaticMarkup(
      <AutomationsSection
        state={{ items: [], loaded: true, loading: false, error: null, selectedId: "", archived: null, archivedCount: 0 } as any}
        available={{ available: true } as any}
        attention={{ needsYou: 1, newResults: 2 }}
        onSelect={() => undefined}
        onNew={() => undefined}
        onRefresh={() => undefined}
      />,
    );
    expect(html).toContain('data-field="attention-total"');
    expect(html).toContain(">3</span>");
    expect(html).toContain("1 waiting for you · 2 new");
    expect(attentionBadgeTitle(0, 1)).toBe("1 new");
  });
});


describe("where the stream starts (me/waits: the waits open at its head; review 2026-12-12, items 1-3)", () => {
  const answer = (status: number, body: unknown) => async () => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
  const W1 = { run_id: "r1", session_id: "s1", wait_key: "k1", step_id: "st1", kind: "question", wait_kind: "ask_user", record_key: "x", prompt_ref: "/api/gateway/runs/r1", since: "2026-12-12T10:00:00Z" };
  const W2 = { run_id: "r2", session_id: "s2", wait_key: "k2", step_id: "st2", kind: "approval", wait_kind: "tool_approval", record_key: "y", prompt_ref: "/api/gateway/runs/r2", since: "2026-12-12T11:00:00Z" };

  it("me/waits first; only a gateway without it is asked the head; what each answers decides the way (the version-dependent choice)", async () => {
    const gateway = (answers: Record<string, () => Promise<Response>>) => {
      const asked: string[] = [];
      const fetcher = async (input: string) => {
        asked.push(input);
        const reply = answers[input.replace("api/gateway/", "")];
        return reply ? reply() : new Response("{}", { status: 404 });
      };
      return { asked, read: () => readEventsStart(fetcher) };
    };
    // The release after 0.29.0: the waits, no second read.
    const fresh = gateway({ [WAITS_PATH]: answer(200, { head: 9000, waits: [W1, W2, { run_id: "", wait_key: "z" }] }) });
    expect(await fresh.read()).toEqual({ mode: "waits", head: 9000, waits: [W1, W2] });
    expect(fresh.asked).toEqual([`api/gateway/${WAITS_PATH}`]);
    // 0.29.0: no me/waits (404); the head only.
    const v029 = gateway({ [HEAD_PATH]: answer(200, { events: [], head: 9000, next_after: 0, more: false }) });
    expect(await v029.read()).toEqual({ mode: "head", head: 9000 });
    expect(v029.asked).toEqual([`api/gateway/${WAITS_PATH}`, `api/gateway/${HEAD_PATH}`]);
    // A 405 is a gateway without it too.
    expect(await gateway({ [WAITS_PATH]: answer(405, {}), [HEAD_PATH]: answer(200, { head: 5 }) }).read()).toEqual({ mode: "head", head: 5 });
    // Before 0.29.0: `limit=0` is a validation error: the history is replayed.
    expect(await gateway({ [HEAD_PATH]: answer(422, { detail: [{ msg: "Input should be greater than or equal to 1" }] }) }).read()).toEqual({ mode: "replay" });
    // A failure of me/waits is not an older gateway: no head read, replay (and the lists read again).
    const down = gateway({ [WAITS_PATH]: answer(503, {}), [HEAD_PATH]: answer(200, { head: 5 }) });
    expect(await down.read()).toEqual({ mode: "replay" });
    expect(down.asked).toEqual([`api/gateway/${WAITS_PATH}`]);
    expect(await readEventsStart(async () => Promise.reject(new TypeError("offline")))).toEqual({ mode: "replay" });
    // Answers without what they must carry: replay.
    expect(eventsStart({ status: 200, body: { head: 3 } }, undefined)).toEqual({ mode: "replay" });
    expect(eventsStart({ status: 404, body: null }, { status: 200, body: { events: [] } })).toEqual({ mode: "replay" });
    expect(eventsStart({ status: 404, body: null }, undefined)).toBe("ask-head");
  });

  it("the state at head is what folding the history gives; the same fold goes on from there", () => {
    // The history: W1 raised and still open; W2 raised; a wait raised then seen; a run finished.
    const history: UserEvent[] = [
      { type: "attention.raised", sequence: 1, data: { run_id: "r1", wait_key: "k1", step_id: "st1", session_id: "s1" } },
      { type: "attention.raised", sequence: 2, data: { run_id: "r9", wait_key: "k9", step_id: "st9", session_id: "s9" } },
      { type: "attention.seen", sequence: 3, data: { run_id: "r9", wait_key: "k9", step_id: "st9" } },
      { type: "attention.raised", sequence: 4, data: { run_id: "r2", wait_key: "k2", step_id: "st2", session_id: "s2" } },
    ];
    const after: UserEvent[] = [
      { type: "attention.seen", sequence: 5, data: { run_id: "r1", wait_key: "k1", step_id: "st1" } },
      { type: "attention.raised", sequence: 6, data: { run_id: "r3", wait_key: "k3", step_id: "st3", session_id: "s3" } },
    ];
    const replayed = history.reduce(foldEvent, emptyFold());
    const seeded = seededFold({ mode: "waits", head: 4, waits: [W1, W2] })!;
    expect(seeded.waits).toEqual(replayed.waits);
    expect(seeded.cursor).toBe(replayed.cursor);
    expect(after.reduce(foldEvent, seeded).waits).toEqual(after.reduce(foldEvent, replayed).waits);
    expect(Object.values(after.reduce(foldEvent, seeded).waits).sort()).toEqual(["s2", "s3"]);
    expect(seededFold({ mode: "head", head: 4 })).toBeNull();
    expect(seededFold({ mode: "replay" })).toBeNull();
  });

  it("seeded, the follower reads no catch-up page: the live tail resumes after the head", async () => {
    const calls: Array<{ url: string; lastId: string | null }> = [];
    const f = new MeEventsFollower({
      fetch: async (url, init) => {
        calls.push({ url, lastId: new Headers(init?.headers).get("Last-Event-ID") });
        // The live tail: one event, then held open (as the gateway's stream is).
        if (url.includes("/stream")) {
          const frame = `id: 9001\nevent: attention.raised\ndata: ${JSON.stringify({ type: "attention.raised", sequence: 9001, data: { run_id: "r3", wait_key: "k3", step_id: "st3", session_id: "s3" } })}\n\n`;
          return new Response(new ReadableStream({ start: (c) => c.enqueue(new TextEncoder().encode(frame)) }), { status: 200 });
        }
        return new Response(JSON.stringify({ events: [], next_after: 9001, head: 9001, more: false }), { status: 200 });
      },
      live: () => true,
    });
    f.start(seededFold({ mode: "waits", head: 9000, waits: [W1] }));
    expect(needsYou(f.fold)).toBe(1);
    await new Promise((r) => setTimeout(r, 30));
    f.stop();
    expect(calls[0]).toEqual({ url: "api/gateway/me/events/stream?heartbeat_s=15", lastId: "9000" });
    expect(calls.some((c) => c.url.includes("after=0"))).toBe(false);
    expect(needsYou(f.fold)).toBe(2);
    expect(f.fold.cursor).toBe(9001);
  });

  it("the lists are read again at follow start only when the stream moved past the head, or the head is not known (the 0.17.1 rule)", () => {
    const known: EventsStart = { mode: "waits", head: 100, waits: [] };
    expect(listStaleAtFollow(known, 100)).toBe(false);
    expect(listStaleAtFollow({ mode: "head", head: 100 }, 100)).toBe(false);
    expect(listStaleAtFollow(known, 101)).toBe(true);
    expect(listStaleAtFollow({ mode: "replay" }, 0)).toBe(true);
    expect(listStaleAtFollow({ mode: "reading" }, 0)).toBe(true);
  });

  it("a follower that has folded events already is not seeded again (a restart goes on from where it stands)", async () => {
    const calls: string[] = [];
    const f = new MeEventsFollower({
      fetch: async (url) => {
        calls.push(url);
        if (url.includes("/stream")) return new Response(new ReadableStream({ start: () => undefined }), { status: 200 });
        return new Response(JSON.stringify({ events: [{ type: "attention.raised", sequence: 7, data: { run_id: "r7", wait_key: "k7", session_id: "s7" } }], next_after: 7, head: 7, more: false }), { status: 200 });
      },
      live: () => true,
    });
    f.start(null);
    await new Promise((r) => setTimeout(r, 20));
    f.stop();
    expect(f.fold.cursor).toBe(7);
    f.start(seededFold({ mode: "waits", head: 9000, waits: [W1] }));
    expect(f.fold.cursor).toBe(7);
    expect(Object.values(f.fold.waits)).toEqual(["s7"]);
    await new Promise((r) => setTimeout(r, 20));
    f.stop();
    // It caught up from where it stood (after=7), not from the seed's head.
    expect(calls.filter((u) => !u.includes("/stream"))).toEqual(["api/gateway/me/events?after=0&limit=1000", "api/gateway/me/events?after=7&limit=1000"]);
  });

  it("seeded, once the first tail closes the follower catches up from where it stands before tailing again", async () => {
    const calls: Array<{ url: string; lastId: string | null }> = [];
    let tails = 0;
    const f = new MeEventsFollower({
      fetch: async (url, init) => {
        calls.push({ url, lastId: new Headers(init?.headers).get("Last-Event-ID") });
        if (url.includes("/stream")) {
          tails += 1;
          // The first tail delivers one event and closes; the second stays open.
          if (tails === 1) return new Response(`id: 9001\nevent: wake.scheduled\ndata: ${JSON.stringify({ type: "wake.scheduled", sequence: 9001, data: {} })}\n\n`, { status: 200 });
          return new Response(new ReadableStream({ start: () => undefined }), { status: 200 });
        }
        return new Response(JSON.stringify({ events: [{ type: "attention.raised", sequence: 9002, data: { run_id: "r3", wait_key: "k3", session_id: "s3" } }], next_after: 9002, head: 9002, more: false }), { status: 200 });
      },
      live: () => true,
    });
    f.start(seededFold({ mode: "waits", head: 9000, waits: [W1] }));
    await new Promise((r) => setTimeout(r, 30));
    f.stop();
    expect(calls.map((c) => [c.url, c.lastId])).toEqual([
      ["api/gateway/me/events/stream?heartbeat_s=15", "9000"],
      ["api/gateway/me/events?after=9001&limit=1000", null],
      ["api/gateway/me/events/stream?heartbeat_s=15", "9002"],
    ]);
    expect(needsYou(f.fold)).toBe(2);
  });
});
