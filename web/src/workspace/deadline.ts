/**
 * How long a read a turn's start needs (the catalog's start set, the account's default workflow, an
 * opened conversation's last turn, the workflow's inputs) may go unanswered before the readiness gate
 * says so and offers the ways out (Retry, Continue anyway, the connection). The read is never cut:
 * it keeps running and its answer is used when it lands (review 2026-12-12, round 2: a `/bundles`
 * that needs 22 s on a slow gateway must still make the app ready at 22 s).
 */
export const OVERDUE_AFTER_MS = 20_000;

/**
 * Whether `pending` settles within `ms`: its value, or `{ answered: false }` (it keeps running).
 * A rejection within `ms` rejects.
 */
export async function answeredWithin<T>(pending: Promise<T>, ms: number): Promise<{ answered: true; value: T } | { answered: false }> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<{ answered: false }>((resolve) => {
    timer = setTimeout(() => resolve({ answered: false }), ms);
  });
  try {
    return await Promise.race([pending.then((value) => ({ answered: true as const, value })), late]);
  } finally {
    clearTimeout(timer);
  }
}

/**
 * A failure worth asking again and worth keeping the previous answer over: no answer (network) or
 * the gateway's own trouble (5xx but 501, 408, 429). A refusal (401, 403, 404, 400) or "not
 * served" (501) is an answer: it is not
 * kept over and not asked again by itself, only when the person asks.
 */
export function transientFailure(reason: unknown): boolean {
  const status = (reason as { status?: unknown } | null)?.status;
  if (typeof status !== "number" || !status) return true;
  // 501: the gateway does not serve it (an answer, like 404).
  return (status >= 500 && status !== 501) || status === 408 || status === 429;
}
