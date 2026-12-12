/**
 * The unread dot on a conversation card is shown only once a read of the person's read marks made
 * with that card's run has landed (review 2026-12-12, WEB-LOAD item 1). The kit's `useSessionReads`
 * counts every receipt unread as soon as any read has landed, even one made with no run at all (an
 * empty read sends nothing and still counts as loaded): while the marks are read after the workspace
 * is ready (background_reads.ts), every card showed the dot until they landed.
 */
import type { SessionReadClient, SessionReceipt } from "../vendor/abstractsessions/session_cards.js";

/** The run a receipt is about (`revision` is `[run_id, status]` as JSON), or "". */
export function receiptRunId(receipt: SessionReceipt): string {
  try {
    const value = JSON.parse(receipt.revision);
    return Array.isArray(value) && typeof value[0] === "string" ? value[0] : "";
  } catch {
    return "";
  }
}

/**
 * The client, telling `onLanded` which runs a read covered once its answer is in. Said on the next
 * task, after the kit has taken the answer: a dot never shows on the old marks of a newer read.
 */
export function coveringReadClient(base: SessionReadClient, onLanded: (runIds: ReadonlySet<string>) => void): SessionReadClient {
  return {
    ...base,
    load: async (receipts, signal) => {
      const events = await base.load(receipts, signal);
      const runs = new Set(receipts.map(receiptRunId).filter(Boolean));
      setTimeout(() => {
        if (!signal.aborted) onLanded(runs);
      }, 0);
      return events;
    },
  };
}

/** Whether the card's dot shows: the kit says unread, and a read made with this run has landed. */
export function shownUnread(receipt: SessionReceipt, isUnread: (p: SessionReceipt) => boolean, covered: ReadonlySet<string>): boolean {
  return covered.has(receiptRunId(receipt)) && isUnread(receipt);
}
