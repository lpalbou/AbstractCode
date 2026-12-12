// Review 2026-12-12, item 1: no unread dot until a read of the read marks made with the card's run
// has landed (an empty read sends nothing and still counted as loaded: every card showed the dot).
import { describe, expect, it, vi } from "vitest";
import { coveringReadClient, receiptRunId, shownUnread } from "./read_marks";

const receipt = (run: string, status = "completed") => ({ sessionId: `s-${run}`, revision: JSON.stringify([run, status]), updatedAt: "" });

describe("read marks", () => {
  it("names a receipt's run", () => {
    expect(receiptRunId(receipt("r1"))).toBe("r1");
    expect(receiptRunId({ sessionId: "s", revision: "not json", updatedAt: "" })).toBe("");
  });

  it("a dot only for a run a landed read covered", () => {
    const unread = () => true;
    expect(shownUnread(receipt("r1"), unread, new Set())).toBe(false);
    expect(shownUnread(receipt("r1"), unread, new Set(["r2"]))).toBe(false);
    expect(shownUnread(receipt("r1"), unread, new Set(["r1"]))).toBe(true);
    expect(shownUnread(receipt("r1"), () => false, new Set(["r1"]))).toBe(false);
  });

  it("the client says which runs a read covered, once its answer is in (an empty read covers none)", async () => {
    vi.useFakeTimers();
    try {
      let answer: (v: unknown[]) => void = () => {};
      const base = { load: vi.fn(() => new Promise<any[]>((resolve) => (answer = resolve))), mark: vi.fn(async () => []) };
      const landed: string[][] = [];
      const client = coveringReadClient(base, (runs) => landed.push([...runs].sort()));
      const signal = new AbortController().signal;
      const read = client.load([receipt("r2"), receipt("r1")], signal);
      await vi.advanceTimersByTimeAsync(10);
      expect(landed).toEqual([]);
      answer([]);
      await read;
      expect(landed).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(landed).toEqual([["r1", "r2"]]);
      base.load.mockImplementationOnce(async () => []);
      await client.load([], signal);
      await vi.advanceTimersByTimeAsync(1);
      expect(landed.at(-1)).toEqual([]);
      // An aborted read covers nothing.
      const abort = new AbortController();
      base.load.mockImplementationOnce(async () => []);
      await client.load([receipt("r3")], abort.signal);
      abort.abort();
      await vi.advanceTimersByTimeAsync(1);
      expect(landed).toHaveLength(2);
    } finally {
      vi.useRealTimers();
    }
  });
});
