// The archived conversations under the Conversations list's `Archived · N` footer (round 5).
// The gateway owns archiving (contract assigned 2026-10-04 to the gateway seat):
//   - `GET /runs?root_only=true` leaves archived sessions out and carries `archived_sessions: N`;
//   - `GET /runs?root_only=true&archived_only=true` lists them;
//   - `POST /sessions/{session_id}/archive` hides one (round 6: the card's and the header's "⋯");
//   - `POST /sessions/{session_id}/unarchive` brings one back (history is kept either way).
// This file only reads and forwards; a refusal is shown as the gateway said it.
import React, { useEffect, useState } from "react";
import { gatewayApiPath } from "@abstractframework/ui-kit";
import { normalizeSessionSummaries, type SessionSummary } from "./catalog";
import { formatError, gatewayRequest } from "./transport";
import { ArchivedRow } from "./sidebar_panels";
import { conversationMetaLine, conversationTitle } from "./sidebar_cards";
import { LoadingStatus } from "./loading_status";

export const ARCHIVED_RUNS_PATH = "runs?root_only=true&archived_only=true&include_ledger_len=false&include_metrics=true&limit=200";
/** The same listing for the `Archived · N` count: it reads only the sessions, so no turn metrics. */
export const ARCHIVED_COUNT_PATH = "runs?root_only=true&archived_only=true&include_ledger_len=false&limit=200";
export const archiveSessionPath = (sessionId: string) => `sessions/${encodeURIComponent(sessionId)}/archive`;
export const unarchiveSessionPath = (sessionId: string) => `sessions/${encodeURIComponent(sessionId)}/unarchive`;

/** Archive one conversation through the gateway (POST, never DELETE: nothing is deleted). */
export async function archiveSession(sessionId: string, request: typeof gatewayRequest = gatewayRequest): Promise<unknown> {
  return request(gatewayApiPath(archiveSessionPath(sessionId)), { method: "POST", body: "{}" });
}

/**
 * The conversation to show after archiving `archivedId` from `list` (the visible order): the
 * next one, else the previous one, else none (a new conversation).
 */
export function nextConversationAfterArchive<T extends { sessionId: string }>(list: readonly T[], archivedId: string): T | null {
  const at = list.findIndex((item) => item.sessionId === archivedId);
  const rest = list.filter((item) => item.sessionId !== archivedId);
  if (!rest.length) return null;
  if (at < 0) return rest[0];
  return rest[Math.min(at, rest.length - 1)];
}

/** `archived_sessions` of the runs list; a list without it has no archived sessions to show. */
export function archivedSessionCount(runs: unknown): number {
  const n = (runs as { archived_sessions?: unknown } | null)?.archived_sessions;
  return typeof n === "number" && Number.isFinite(n) && n > 0 ? Math.floor(n) : 0;
}

/**
 * The page's `archived_sessions` already leaves AbstractNote's sessions out: a gateway that serves
 * `session_totals` (0.21.0 and later) counts the archived sessions of the listed purpose, and Notes'
 * sessions have their own purpose (`notes`) there. Its count is the footer's as served.
 */
export function archivedCountExcludesNotes(runs: unknown): boolean {
  const totals = (runs as { session_totals?: unknown } | null)?.session_totals;
  return Boolean(totals) && typeof totals === "object" && !Array.isArray(totals);
}

/**
 * The `Archived · N` count without AbstractNote's sessions (`notes_work.ts`). A gateway older than
 * 0.21.0 counts every archived session and lists them only when asked, so when it counts any, the
 * archived listing (the one the footer opens) is read and its Notes sessions are taken off the
 * count; a newer one already counts conversations only (archivedCountExcludesNotes) and nothing is
 * read. A failed read keeps the gateway's count.
 */
export async function archivedConversationCount(
  runs: unknown,
  request: (path: string, init?: { signal?: AbortSignal }) => Promise<unknown>,
  signal?: AbortSignal,
): Promise<number> {
  const served = archivedSessionCount(runs);
  if (!served || archivedCountExcludesNotes(runs)) return served;
  try {
    const archived = await request(gatewayApiPath(ARCHIVED_COUNT_PATH), { signal });
    return Math.max(0, served - normalizeSessionSummaries(archived, {}, { purpose: "notes" }).length);
  } catch (reason) {
    if (signal?.aborted) throw reason;
    return served;
  }
}

export function ArchivedConversations(props: {
  /** Fetch only while the footer is open and connected. */
  enabled: boolean;
  /** Changes when the gateway's count changes (refetch). */
  revision: number;
  onOpen(item: SessionSummary): void;
  onUnarchived(item: SessionSummary): void;
  request?: typeof gatewayRequest;
}): React.ReactElement {
  const request = props.request ?? gatewayRequest;
  const [items, setItems] = useState<SessionSummary[] | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState("");
  const [rowError, setRowError] = useState<{ id: string; message: string } | null>(null);
  useEffect(() => {
    if (!props.enabled) return;
    const abort = new AbortController();
    setError("");
    void request(gatewayApiPath(ARCHIVED_RUNS_PATH), { signal: abort.signal })
      .then(async (runs) => {
        if (abort.signal.aborted) return;
        const first = normalizeSessionSummaries(runs);
        setItems(first);
        // Run summaries carry no user input: name each conversation from its first turn's input
        // (the same authorized endpoint the main list uses); a refused one keeps its fallback name.
        const values: Record<string, unknown> = {};
        await Promise.all(
          first.filter((item) => !item.prompt).slice(0, 50).map(async (item) => {
            try {
              values[item.firstRunId] = await request(gatewayApiPath(`runs/${encodeURIComponent(item.firstRunId)}/input_data`), { signal: abort.signal });
            } catch {
              /* the fallback name stays */
            }
          }),
        );
        if (!abort.signal.aborted && Object.keys(values).length) setItems(normalizeSessionSummaries(runs, values));
      })
      .catch((e) => !abort.signal.aborted && setError(`Archived conversations unavailable: ${formatError(e)}`));
    return () => abort.abort();
  }, [props.enabled, props.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  if (error) return <li className="code-inline-error" role="alert">{error}</li>;
  if (!items) return <li><LoadingStatus>Loading archived conversations…</LoadingStatus></li>;
  return (
    <>
      {items.map((item) => (
        <ArchivedRow
          key={item.sessionId}
          id={item.sessionId}
          title={conversationTitle(item)}
          meta={conversationMetaLine(item)}
          busy={busy === item.sessionId}
          error={rowError?.id === item.sessionId ? rowError.message : undefined}
          onOpen={() => props.onOpen(item)}
          onUnarchive={() => {
            setBusy(item.sessionId);
            setRowError(null);
            void request(gatewayApiPath(unarchiveSessionPath(item.sessionId)), { method: "POST", body: "{}" })
              .then(() => {
                setItems((prev) => (prev || []).filter((x) => x.sessionId !== item.sessionId));
                props.onUnarchived(item);
              })
              .catch((e) => setRowError({ id: item.sessionId, message: `Not unarchived: ${formatError(e)}` }))
              .finally(() => setBusy(""));
          }}
        />
      ))}
    </>
  );
}
