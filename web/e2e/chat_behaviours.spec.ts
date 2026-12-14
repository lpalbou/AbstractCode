// The three chat behaviours of panel-chat 0.9.17 in AbstractCode (operator 2026-12-13):
//  1. "by default, we should hide the errors with a toggle to show/hide them": earlier failed runs on
//     the automation page, one line with Show; the choice is kept for the account in this browser.
//  2. two round buttons at the bottom right of every chat to go to the beginning or the end, shown
//     while scrolling: the main conversation, the automation conversation, the Docs drawer.
//  3. "if a user message couldn't be sent, we should also have a button retry": "Not sent" with
//     Retry, which sends it once; it stays with the conversation it was written in.
//
// Like readiness_gate.spec.ts, this spec owns its gateway (page.route) and serves the built app (dist/,
// run `npm run build` first) with its own `node bin/cli.js` on a free port.
//   npx playwright test e2e/chat_behaviours.spec.ts
import { expect, test, type Locator, type Page, type Route } from "@playwright/test";
import { spawn, type ChildProcess } from "node:child_process";
import { readFileSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const WEB = fileURLToPath(new URL("..", import.meta.url));
const FIXTURES = join(WEB, "src", "workspace", "fixtures");
const AUTO_FIXTURES = join(WEB, "..", "tui", "tests", "fixtures", "automations");
const TOOLS = JSON.parse(readFileSync(join(FIXTURES, "discovery_tools_command_sandbox.json"), "utf8"));
const F = JSON.parse(readFileSync(join(FIXTURES, "notes_background.json"), "utf8"));
const SCHEMA = F.input_schemas["basic-agent@0.0.5:81795ea9"];
const AGENT = "abstractcode.agent.v1";
const ITEMS = [
  { bundle_id: "basic-agent", bundle_version: "0.0.5", registry_scope: "private", is_published: true, latest_published_version: "0.0.5", owner: { kind: "gateway" }, shipped: true,
    entrypoints: [{ flow_id: "81795ea9", name: "Basic agent", interfaces: [AGENT] }] },
];
const DEFAULTS = { [AGENT]: { bundle_id: "basic-agent", bundle_version: "0.0.5", flow_id: "81795ea9", registry_scope: "private", name: "Basic agent" } };
const IDENTITY = JSON.stringify(["http://gateway.test", "t1", "", "tester"]);

// A finished conversation of Basic agent whose answer is long enough to scroll.
const RUN = "b64c9a33-d41e-4ff1-ab65-594a765f62d4";
const SESSION = "acode-8ec4cd0251ba";
const LONG = Array.from({ length: 60 }, (_, i) => `Paragraph ${i + 1}: the change is in place and the tests pass.`).join("\n\n");
const longView = (() => {
  const view = JSON.parse(JSON.stringify(F.views[RUN]));
  for (const m of view.messages) m.text = LONG;
  return view;
})();

// One automation ("Inbox triage") with 24 runs: 3 earlier failed runs the person has seen, the rest
// answered at length; nothing unseen.
const INBOX = "53443dd0-25c4-5fa8-bdad-e1ac3fdfff8e";
const BASE_ROW = JSON.parse(readFileSync(join(AUTO_FIXTURES, "occurrences.json"), "utf8")).items.find((r: { index: number }) => r.index === 6);
const FAILED = new Set([4, 9, 15]);
const ROWS = Array.from({ length: 24 }, (_, i) => {
  const index = 24 - i;
  const run_id = `occ-run-${index}`;
  const at = new Date(Date.parse("2026-09-27T00:00:00Z") + index * 1_800_000).toISOString();
  return FAILED.has(index)
    ? { ...BASE_ROW, run_id, index, status: "failed", answer: null, failure: { reason_code: "occurrence_failed", message: `IMAP read timed out (run ${index})`, attempts: 3 }, fired_at: at, finished_at: at, waits: [], artifacts: [] }
    : { ...BASE_ROW, run_id, index, status: "completed", answer: `Run ${index} answer.\n\n${LONG}`, failure: null, fired_at: at, finished_at: at, waits: [], artifacts: [] };
});
const SUMMARY = {
  ...JSON.parse(readFileSync(join(AUTO_FIXTURES, "list.json"), "utf8")).items.find((s: { automation_id: string }) => s.automation_id === INBOX),
  status: "active",
  occurrence_count: ROWS.length,
  current_occurrence: null,
  attention: { pending_waits: 0, unread: false, unseen_count: 0, cursor: null, items: [], waits: [] },
};
const DEFINITION = {
  schema_version: 2, revision: SUMMARY.revision ?? 1, title: SUMMARY.title,
  controller: { bundle_ref: "automation@1", flow_id: "controller" },
  target: { workflow_id: "basic-agent@0.0.5:81795ea9", bundle_ref: "basic-agent@0.0.5", flow_id: "81795ea9", input_data: { prompt: "Triage my inbox" } },
  trigger: SUMMARY.trigger, context: { mode: "independent", growing: {} },
  policy: { serial: true, misfire: "coalesce", failure: "continue", retry: { max_attempts: 3, backoff: { initial: "30s", factor: 2, max: "10m" } }, tool_approval: "auto" },
  session_id: "auto-session", workspace_root: "/srv/gateway/runtime/automations/auto_7f3c9a2b", created_at: "2026-09-26T00:00:00Z", archived_at: null,
};

const STATIC: Record<string, unknown> = {
  "bundles?all_versions=true&include_drafts=false": { items: ITEMS, default_agent_workflows: DEFAULTS },
  [`bundles?executable_for=${AGENT}`]: { items: ITEMS, executable_for: AGENT, default_agent_workflows: DEFAULTS },
  "workspace/policy": { max_attachment_bytes: 10_000_000 },
  "discovery/tools": TOOLS,
  // Speech to text offered: a message can be spoken (fakeMicrophone).
  "discovery/capabilities": { capabilities: { contracts: { common: { automations: { available: true } }, assistant: { voice: { stt: { available: true } } } } } },
  "workflow-catalog?scope=tenant": { items: [] },
  "config/capability-defaults": {},
  "accounts/me/preferences": { apps: [{ interface: AGENT, value: null, state: "default", reason: null, gateway_default_label: "Basic agent", choices: [] }], preferences: { default_workflow: { [AGENT]: null } }, time_zone: { choices: ["UTC"], gateway_default: "UTC", effective: "UTC" } },
  "bundles/basic-agent/flows/81795ea9/input_schema?bundle_version=0.0.5": SCHEMA,
  "me/email": { configured: false },
  "voice/defaults": {},
  "me/waits": { head: 0, waits: [] },
  [`runs/${RUN}`]: F.runs.items.find((r: { run_id: string }) => r.run_id === RUN),
  [`runs/${RUN}/view`]: longView,
  [`runs/${RUN}/input_data`]: F.input_data[RUN],
  [`automations/${INBOX}`]: { definition: DEFINITION, active_revision: DEFINITION.revision, summary: SUMMARY },
  "trigger-sources": JSON.parse(readFileSync(join(AUTO_FIXTURES, "trigger-sources.json"), "utf8")),
  "docs/corpus?app=code": { text: "Open Model on the right-hand rail.", corpus: "Open Model on the right-hand rail." },
};

let app: ChildProcess | null = null;
let origin = "";

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address() as { port: number };
      server.close(() => resolve(port));
    });
  });
}

test.describe.configure({ mode: "serial" });

test.beforeAll(async () => {
  const port = await freePort();
  origin = `http://127.0.0.1:${port}`;
  app = spawn(process.execPath, [join(WEB, "bin", "cli.js"), "--port", String(port), "--gateway-url", "http://127.0.0.1:9"], { cwd: WEB, stdio: "ignore" });
  const end = Date.now() + 20_000;
  while (Date.now() < end) {
    if (await fetch(`${origin}/`).then((r) => r.ok, () => false)) return;
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error("the Code app server did not start");
});

test.afterAll(async () => {
  if (app && app.exitCode === null) {
    const exited = new Promise((r) => app!.once("exit", r));
    app.kill("SIGTERM");
    await Promise.race([exited, new Promise((r) => setTimeout(r, 5_000))]);
  }
});

type Gateway = {
  /** The conversation starts the gateway accepted (their bodies). */
  starts: Array<Record<string, any>>;
  /** Every conversation start asked (accepted or refused). */
  asked: number;
  /** How many of the next conversation starts are refused (503). */
  refuse: number;
  /** While set, conversation starts wait for `answerStarts()` (then answer as usual, or refused). */
  holdStarts: boolean;
  answerStarts(): void;
  /** Every POST /commands (cancels), with its body. */
  commands: Array<Record<string, any>>;
  /** The discussions asked of the automation (their bodies), and how many of the next are refused. */
  discussions: Array<Record<string, any>>;
  refuseDiscuss: number;
  /** The runs the gateway created (accepted starts), listed by `runs?session_id=`. */
  created: Array<{ run_id: string; session_id: string; created_at: string; status: string; prompt: string }>;
  signedIn: boolean;
  user: string;
  /** The automation's title (a long one for the layout checks). */
  title?: string;
  /** The main conversation's view (default: the long answer). */
  view?: unknown;
};

async function mockGateway(page: Page): Promise<Gateway> {
  const held: Array<() => void> = [];
  const gateway: Gateway = {
    starts: [], asked: 0, refuse: 0, holdStarts: false, commands: [], created: [], discussions: [], refuseDiscuss: 0, signedIn: true, user: "tester",
    answerStarts() {
      gateway.holdStarts = false;
      for (const go of held.splice(0)) go();
    },
  };
  await page.route("**/*", async (route: Route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort("blockedbyclient");
    if (url.pathname === "/api/connection/gateway") {
      const method = route.request().method();
      if (method === "DELETE") gateway.signedIn = false;
      if (method === "POST") gateway.signedIn = true;
      return route.fulfill({ json: gateway.signedIn
        ? { ok: true, has_session: true, gateway_url: "http://gateway.test", gateway: { principal: { user_id: gateway.user, tenant_id: "t1" } } }
        : { ok: true, has_session: false, gateway_url: "http://gateway.test" } });
    }
    if (!url.pathname.startsWith("/api/gateway/")) return route.continue();
    const path = `${url.pathname.slice("/api/gateway/".length)}${url.search}`;
    const p = url.pathname.slice("/api/gateway/".length);
    const method = route.request().method();
    const json = (body: unknown, status = 200) => route.fulfill({ status, json: body }).catch(() => undefined);
    if (p === "me/events/stream") return; // the live tail: held open
    if (method === "POST" && p === "attachments/upload") return json({ attachment: { $artifact: "art-1", filename: "recording.webm", content_type: "audio/webm", size_bytes: 12 } });
    if (method === "POST" && p.endsWith("/audio/transcribe")) return json({ text: "said into the microphone" });
    if (method === "POST" && p === "commands") {
      gateway.commands.push(route.request().postDataJSON());
      return json({ accepted: true });
    }
    if (method === "POST" && p === "runs/start") {
      const body = route.request().postDataJSON();
      if (body.bundle_id === "docs-qa") return json({ run_id: "docs-run" });
      gateway.asked += 1;
      const runId = `run-e2e-${gateway.asked}`;
      // A start the gateway will accept creates its run now, even while its answer is held.
      const refused = gateway.refuse > 0;
      if (refused) gateway.refuse -= 1;
      else gateway.created.push({ run_id: runId, session_id: body.session_id, created_at: new Date().toISOString(), status: "running", prompt: body.input_data?.prompt ?? "" });
      if (gateway.holdStarts) await new Promise<void>((go) => held.push(go));
      if (refused) return json({ detail: "The gateway is restarting." }, 503);
      gateway.starts.push(body);
      return json({ run_id: runId, session_id: body.session_id });
    }
    if (p === "runs/docs-run") return json({ run_id: "docs-run", status: "completed", output: { response: LONG } });
    if (p === "runs/docs-run/ledger/stream") return route.fulfill({ body: "", contentType: "text/event-stream" }).catch(() => undefined);
    const summary = gateway.title ? { ...SUMMARY, title: gateway.title } : SUMMARY;
    if (p === `automations/${INBOX}`) return json({ definition: DEFINITION, active_revision: DEFINITION.revision, summary });
    if (p === `runs/${RUN}/view` && gateway.view) return json(gateway.view);
    if (path in STATIC) return json(STATIC[path]);
    if (p === "automations" && method === "GET") return json({ items: [summary], next_cursor: null, paused_automations_count: 0, archived_automations: 0, archived_automations_count: 0 });
    if (p === `automations/${INBOX}/occurrences`) return json({ items: ROWS, next_cursor: null });
    if (method === "POST" && p === `automations/${INBOX}/seen`) return json({ ok: true });
    if (method === "POST" && p === `automations/${INBOX}/discuss`) {
      gateway.discussions.push(route.request().postDataJSON());
      if (gateway.refuseDiscuss > 0) {
        gateway.refuseDiscuss -= 1;
        return json({ detail: "The gateway is restarting." }, 503);
      }
      return json({ session_id: SESSION, run_id: RUN, session_kind: "discussion", workspace_root: "/own", mounted_workspace: "/auto" });
    }
    if (/^runs\/occ-run-\d+\/input_data$/.test(p)) return json({ input_data: {} });
    if (/^runs\/[^/]+\/view\/stream$/.test(p)) return route.fulfill({ status: 204, body: "" }).catch(() => undefined);
    if (/^runs\/[^/]+\/(ledger|history_bundle|artifacts)/.test(p)) return json({ items: [], next_after: 0, has_more: false });
    // A conversation's runs (what a reloaded page's Stop looks for); the sidebar's list stays empty.
    if (p === "runs") {
      const sid = url.searchParams.get("session_id");
      const items = sid ? gateway.created.filter((r) => r.session_id === sid).map(({ prompt: _p, ...r }) => r) : [];
      return json({ items, count: items.length, has_more: false });
    }
    const createdView = /^runs\/(run-e2e-\d+)\/view$/.exec(p);
    if (createdView) {
      const run = gateway.created.find((r) => r.run_id === createdView[1]);
      const view = JSON.parse(JSON.stringify(longView));
      view.root_run_id = createdView[1];
      view.session_id = run?.session_id ?? SESSION;
      view.messages = [{ ...view.messages[0], id: `${createdView[1]}:u`, role: "user", kind: "prompt", text: run?.prompt ?? "", run_id: createdView[1], source: "input" }];
      return json(view);
    }
    if (p === "me/session-reads") return json({ items: [], more: false });
    if (/^runs\/run-e2e-\d+$/.test(p)) return json({ run_id: p.slice(5), status: "running", session_id: SESSION });
    return json({ detail: "not in this fixture" }, 404);
  });
  return gateway;
}

const ready = async (page: Page) => {
  await expect(page.locator(".af-topbar__identity--menu .af-topbar__dot--connected")).toBeVisible();
  await expect(page.getByRole("dialog", { name: /^(Getting AbstractCode ready|AbstractCode is not ready)$/ })).toBeHidden({ timeout: 20_000 });
};
const composer = (page: Page) => page.locator(".code-conversation .pc-composer textarea");
const notSent = (page: Page) => page.locator(".code-conversation .pc-chat-item--unsent");
const openA = async (page: Page) => {
  await page.evaluate(([s, r]) => { window.location.hash = `session=${s}&run=${r}`; }, [SESSION, RUN]);
  await expect(page.getByText("Paragraph 60:").first()).toBeVisible();
};
const openInbox = async (page: Page) => {
  await page.locator(`.code-automation-item[data-automation-id="${INBOX}"]`).click();
  // The header card or, on a short page, the compact row (its card behind Controls).
  await expect(page.locator(".code-automation-main .pc-automation-view")).toBeVisible();
  await expect(page.locator(".code-automation-main .pc-automation-chat")).toBeVisible();
};

/**
 * The thread's jump buttons: hidden at rest, shown while the person scrolls, gone again a moment after;
 * each one takes the thread to its end. `thread` is the thread's own scroll container.
 */
async function jumpButtonsFollowScrolling(page: Page, thread: Locator): Promise<void> {
  const jump = thread.locator(":scope > .pc-chat-jump");
  const shown = thread.locator(':scope > .pc-chat-jump[data-visible="true"]');
  await expect(thread).toBeVisible();
  // Long enough to scroll.
  expect(await thread.evaluate((el) => el.scrollHeight > el.clientHeight + 200)).toBe(true);
  await expect(shown).toHaveCount(0);
  const box = (await thread.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, -600);
  await expect(shown).toHaveCount(1);
  await expect(jump.locator('[data-action="jump-start"]')).toBeVisible();
  await expect(jump.locator('[data-action="jump-end"]')).toBeVisible();
  await jump.locator('[data-action="jump-start"]').click();
  await expect.poll(() => thread.evaluate((el) => el.scrollTop)).toBeLessThan(4);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, 300);
  await expect(shown).toHaveCount(1);
  await jump.locator('[data-action="jump-end"]').click();
  await expect.poll(() => thread.evaluate((el) => el.scrollHeight - el.clientHeight - el.scrollTop)).toBeLessThan(4);
  // Gone a moment after the scrolling stops (CHAT_JUMP_HIDE_MS = 1.4 s), the pointer away from them.
  await page.mouse.move(box.x + 10, box.y + 10);
  await expect(shown).toHaveCount(0, { timeout: 4_000 });
}

test.describe("the automation page", () => {
  test("earlier failed runs are hidden by default with one line and Show; the choice is kept for the account", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openInbox(page);
    const main = page.locator(".code-automation-main");
    const toggle = main.locator(".pc-chat-errors");
    await expect(toggle).toHaveAttribute("data-errors", "hidden");
    await expect(toggle).toContainText("3 failed runs hidden");
    await expect(main.getByText("IMAP read timed out (run 9)")).toHaveCount(0);
    // A hidden failed run's task goes with it; the runs around it stay.
    await expect(main.locator('[data-foot="task"][data-run-index="9"]')).toHaveCount(0);
    await expect(main.locator('[data-foot="task"][data-run-index="10"]')).toHaveCount(1);
    await toggle.getByRole("button", { name: "Show" }).click();
    await expect(toggle).toHaveAttribute("data-errors", "shown");
    await expect(toggle).toContainText("3 failed runs shown");
    await expect(main.getByText("IMAP read timed out (run 9)")).toHaveCount(1);
    expect(await page.evaluate((key) => localStorage.getItem(key), `abstractcode.chat_view.v1:${IDENTITY}`)).toBe("1");
    // Kept for the account: after a reload the failed runs are still shown.
    await page.reload();
    await ready(page);
    await openInbox(page);
    await expect(main.locator(".pc-chat-errors")).toHaveAttribute("data-errors", "shown");
    await expect(main.getByText("IMAP read timed out (run 9)")).toHaveCount(1);
    await main.locator(".pc-chat-errors").getByRole("button", { name: "Hide" }).click();
    await expect(main.getByText("IMAP read timed out (run 9)")).toHaveCount(0);
  });

  test("the thread is the page's scroll surface: the jump buttons appear while scrolling it", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openInbox(page);
    const main = page.locator(".code-automation-main");
    // The page itself does not scroll; the header card and the facts stay put above the thread.
    expect(await main.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
    await jumpButtonsFollowScrolling(page, main.locator(".pc-chat-thread"));
    await expect(main.locator(".pc-automation-view__top")).toBeInViewport();
  });

  test("the per-run actions sit in each run's task footer", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openInbox(page);
    const foot = page.locator('.code-automation-main [data-foot="task"][data-run-index="24"]');
    await foot.scrollIntoViewIfNeeded();
    for (const action of ["open-context", "discuss", "open-run", "open-ledger-json"]) await expect(foot.locator(`[data-action="${action}"]`)).toBeVisible();
    await foot.locator('[data-action="discuss"]').click();
    const dialog = page.getByRole("dialog", { name: "Discuss this run · Run #24" });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('[data-action="discuss-submit"]')).toBeDisabled();
    await dialog.locator('[data-action="discuss-cancel"]').click();
    await expect(dialog).toBeHidden();
  });
});

test.describe("the main conversation and the Docs drawer", () => {
  test("the jump buttons appear while scrolling the main conversation", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    await jumpButtonsFollowScrolling(page, page.locator(".code-conversation .pc-chat-thread"));
  });

  test("the jump buttons appear while scrolling the Docs drawer", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await page.getByRole("button", { name: "Docs assistant", exact: true }).click();
    const docs = page.locator(".pc-docs-assistant-drawer");
    await expect(docs).toBeVisible();
    await docs.getByRole("button", { name: "How do I change the model?", exact: true }).click();
    await expect(docs.getByText("Paragraph 60:").first()).toBeVisible();
    await jumpButtonsFollowScrolling(page, docs.locator(".pc-chat-thread"));
  });

  test("a send that fails is 'Not sent' with Retry; Retry sends it once", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.refuse = 1;
    await composer(page).fill("please work");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await expect(notSent(page)).toContainText("please work");
    await expect(notSent(page)).toContainText("Not sent");
    // The message box is emptied: the words are in the thread, not in two places.
    await expect(composer(page)).toHaveValue("");
    // No other presentation of the same failure (the old banner, the app's own red alert).
    await expect(page.locator(".code-conversation .pc-workflow-chat__error")).toHaveCount(0);
    await expect(page.locator(".code-conversation .code-alert")).toHaveCount(0);
    expect(gateway.asked).toBe(1);
    expect(gateway.starts).toEqual([]);
    await notSent(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => gateway.starts.length).toBe(1);
    expect(gateway.starts[0].input_data?.prompt).toBe("please work");
    await expect(notSent(page)).toHaveCount(0);
    await expect(page.locator(".code-conversation .pc-chat-item--user", { hasText: "please work" })).toHaveCount(1);
    await page.waitForTimeout(1_000);
    expect(gateway.asked).toBe(2);
  });

  test("a message that could not be sent stays with its conversation", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    gateway.refuse = 1;
    await composer(page).fill("for conversation A only");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await page.keyboard.press("Control+Shift+N");
    // Never shown, never sent in another conversation. (Whether it is still there on returning to A
    // is the kit's final rule, under review: not asserted.)
    await expect(notSent(page)).toHaveCount(0);
    await expect(page.getByText("for conversation A only")).toHaveCount(0);
    await page.waitForTimeout(500);
    expect(gateway.starts).toEqual([]);
  });
});

const signOutAndInAs = async (page: Page, gateway: Gateway, user: string) => {
  await page.locator(".af-topbar__identity--menu").click();
  await page.getByRole("menuitem", { name: /Disconnect/ }).click();
  const dialog = page.getByRole("dialog", { name: "Gateway connection" });
  await expect(dialog).toBeVisible();
  return async () => {
    gateway.user = user;
    await page.locator("#gateway-session-user").fill(user);
    await page.locator("#gateway-session-token").fill("token");
    await dialog.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect(page.locator(".af-topbar__identity--menu")).toContainText(user);
    await ready(page);
  };
};
const kept = (page: Page) => page.locator('.code-conversation [data-field="unsent"]');
const fakeMicrophone = (page: Page) => page.addInitScript(() => {
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia: async () => ({ getTracks: () => [{ stop() {} }] }), enumerateDevices: async () => [], addEventListener() {}, removeEventListener() {} } });
  (window as any).MediaRecorder = class {
    static isTypeSupported() { return true; }
    onstop: any; ondataavailable: any; onerror: any; state = "inactive"; mimeType = "audio/webm";
    start() { this.state = "recording"; }
    stop() { if (this.state !== "recording") return; this.state = "inactive"; this.ondataavailable?.({ data: new Blob(["a recording"], { type: "audio/webm" }) }); this.onstop?.(); }
  };
});
const speak = async (page: Page) => {
  await page.getByRole("button", { name: "Hold to talk", exact: true }).dispatchEvent("pointerdown", { button: 0 });
  await expect(page.getByRole("button", { name: "Recording — release to send", exact: true })).toBeVisible();
  await page.waitForTimeout(900);
  await page.getByRole("button", { name: "Recording — release to send", exact: true }).dispatchEvent("pointerup", { button: 0 });
};

test.describe("what a send does when the person moves on, signs out or retries", () => {
  test("signing out while a start is in flight cancels nothing, then or for the next account", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.holdStarts = true;
    await composer(page).fill("started, then signed out");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.asked).toBe(1);
    const signIn = await signOutAndInAs(page, gateway, "someone-else");
    gateway.answerStarts();
    await page.waitForTimeout(800);
    expect(await page.evaluate(() => sessionStorage.getItem("abstractcode.stop-while-starting.v1"))).toBeNull();
    await signIn();
    // The next account's page finishes no stop of the first one (its retry loop runs at sign-in and every 3 s).
    await page.waitForTimeout(4_000);
    expect(gateway.commands).toEqual([]);
    await expect(page.getByText("started, then signed out")).toHaveCount(0);
  });

  test("Stop pressed while a start is in flight still cancels the run it returns (the person's Stop)", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.holdStarts = true;
    await composer(page).fill("stop me while starting");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.asked).toBe(1);
    await page.locator(".code-conversation .pc-composer").getByRole("button", { name: /^Stop/ }).first().click();
    gateway.answerStarts();
    await expect.poll(() => gateway.commands.map((c) => `${c.type}:${c.run_id}`)).toEqual(["cancel:run-e2e-1"]);
  });

  test("Stop while a start is in flight, then a reload: the next page cancels exactly that run and forgets the stop", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.holdStarts = true;
    await composer(page).fill("stop me, then reload");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.asked).toBe(1);
    await page.locator(".code-conversation .pc-composer").getByRole("button", { name: /^Stop/ }).first().click();
    await expect.poll(() => page.evaluate(() => JSON.parse(sessionStorage.getItem("abstractcode.stop-while-starting.v1") || "[]").length)).toBe(1);
    const owner = await page.evaluate(() => JSON.parse(sessionStorage.getItem("abstractcode.stop-while-starting.v1") || "[]")[0].owner);
    expect(owner).toContain("tester");
    // The answer never comes to this page: it reloads first.
    await page.reload();
    await ready(page);
    await expect.poll(() => gateway.commands.map((c) => `${c.type}:${c.run_id}`), { timeout: 15_000 }).toEqual(["cancel:run-e2e-1"]);
    await expect.poll(() => page.evaluate(() => sessionStorage.getItem("abstractcode.stop-while-starting.v1"))).toBeNull();
    await page.waitForTimeout(3_500);
    expect(gateway.commands).toHaveLength(1);
  });

  test("opening an automation while a start is in flight: the start finishes and the conversation shows its turn", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.holdStarts = true;
    await composer(page).fill("sent while I look at an automation");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.asked).toBe(1);
    await openInbox(page);
    gateway.answerStarts();
    await page.waitForTimeout(800);
    await page.getByRole("button", { name: "Back to the conversation" }).click();
    await expect(page.locator(".code-conversation .pc-chat-item--user", { hasText: "sent while I look at an automation" })).toHaveCount(1);
    await expect(composer(page)).toHaveValue("");
    await expect(notSent(page)).toHaveCount(0);
    expect(gateway.commands).toEqual([]);
    expect(gateway.starts).toHaveLength(1);
  });

  test("a start the gateway accepts after the person opened another conversation is said as sent, never 'Not sent'", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    gateway.holdStarts = true;
    await composer(page).fill("accepted while I was elsewhere");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.asked).toBe(1);
    await page.keyboard.press("Control+Shift+N");
    gateway.answerStarts();
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toHaveAttribute("data-kind", "sent");
    await expect(kept(page)).not.toContainText("Not sent");
    await expect(kept(page).getByRole("button", { name: "Put in the message box" })).toHaveCount(0);
    expect(gateway.starts.map((b) => b.session_id)).toEqual([SESSION]);
    await kept(page).getByRole("button", { name: "Open that conversation" }).click();
    await expect(page.locator(".code-conversation .pc-chat-item--user", { hasText: "accepted while I was elsewhere" })).toHaveCount(1);
  });

  test("the kept note holds a message once (failed Retries are the same message), and never one deleted from its bubble", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.refuse = 3;
    await composer(page).fill("refused three times");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    for (let i = 0; i < 2; i++) {
      await notSent(page).getByRole("button", { name: "Retry" }).click();
      await expect.poll(() => gateway.asked).toBe(i + 2);
      await expect(notSent(page)).toContainText("Not sent");
    }
    await openA(page);
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText("refused three times");
    await kept(page).getByRole("button", { name: "Dismiss" }).click();
    // Deleted from its bubble: not kept.
    await page.keyboard.press("Control+Shift+N");
    gateway.refuse = 1;
    await composer(page).fill("deleted by me");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await notSent(page).getByRole("button", { name: "Delete" }).click();
    await expect(notSent(page)).toHaveCount(0);
    await openA(page);
    await expect(kept(page)).toHaveCount(0);
  });

  for (const how of ["typed", "spoken"] as const) {
    test(`a ${how} message refused while an automation page is open: its words and the reason are in the kept note`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 720 });
      if (how === "spoken") await fakeMicrophone(page);
      const gateway = await mockGateway(page);
      await page.goto(origin);
      await ready(page);
      await openA(page);
      gateway.holdStarts = true;
      gateway.refuse = 1;
      if (how === "typed") {
        await composer(page).fill("said while I looked away");
        await composer(page).press("Enter");
      } else await speak(page);
      await expect.poll(() => gateway.asked).toBe(1);
      await openInbox(page);
      gateway.answerStarts();
      await page.waitForTimeout(800);
      await page.getByRole("button", { name: "Back to the conversation" }).click();
      await expect(kept(page)).toHaveCount(1);
      await expect(kept(page)).toHaveAttribute("data-kind", "failed");
      await expect(kept(page)).toContainText(how === "typed" ? "said while I looked away" : "said into the microphone");
      await expect(kept(page)).toContainText("The gateway is restarting");
      expect(gateway.starts).toEqual([]);
    });
  }

  test("back to a never-started conversation whose message is 'Not sent' again: the bubble, not also the note", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.refuse = 1;
    await composer(page).fill("only once, please");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await openA(page);
    await expect(kept(page)).toHaveCount(1);
    await page.goBack();
    await expect(notSent(page)).toHaveCount(1);
    await expect(kept(page)).toHaveCount(0);
    await notSent(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => gateway.starts.map((b) => b.input_data?.prompt)).toEqual(["only once, please"]);
  });

  test("a 'Not sent' message survives opening an automation and coming back (the chat is remounted)", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    gateway.refuse = 1;
    await composer(page).fill("still here after the round trip");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await openInbox(page);
    await page.getByRole("button", { name: "Back to the conversation" }).click();
    await expect(notSent(page)).toHaveCount(1);
    await expect(notSent(page)).toContainText("still here after the round trip");
    await expect(kept(page)).toHaveCount(0);
    await notSent(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => gateway.starts.map((b) => b.input_data?.prompt)).toEqual(["still here after the round trip"]);
  });

  test("a talk message refused, then the page left and opened again: its Retry is the same request, for the same run", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openInbox(page);
    gateway.refuseDiscuss = 1;
    const talk = page.locator(".code-automation-main .pc-composer textarea");
    await talk.fill("what changed in the last run?");
    await talk.press("Enter");
    const unsentTalk = page.locator(".code-automation-main .pc-chat-item--unsent");
    await expect(unsentTalk).toHaveCount(1);
    await page.getByRole("button", { name: "Back to the conversation" }).click();
    await openInbox(page);
    await expect(unsentTalk).toHaveCount(1);
    await unsentTalk.getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => gateway.discussions.length).toBe(2);
    const [first, retry] = gateway.discussions;
    expect(retry.request_id).toBe(first.request_id);
    expect(retry.occurrence_index).toBe(first.occurrence_index);
  });

  test("signed out and back in as the same account: a 'Not sent' message is still there, also after an automation round trip", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    gateway.refuse = 1;
    await composer(page).fill("kept for my account");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    const signIn = await signOutAndInAs(page, gateway, "tester");
    await signIn();
    await openA(page);
    await expect(notSent(page)).toHaveCount(1);
    await openInbox(page);
    await page.getByRole("button", { name: "Back to the conversation" }).click();
    await expect(notSent(page)).toHaveCount(1);
    await expect(notSent(page)).toContainText("kept for my account");
  });

  test("a Retry refused while its chat is off screen stays one 'Not sent' message, never also a note", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    gateway.refuse = 1;
    await composer(page).fill("retried away from here");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    gateway.holdStarts = true;
    gateway.refuse = 1;
    await notSent(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => gateway.asked).toBe(2);
    await openInbox(page);
    gateway.answerStarts();
    await page.waitForTimeout(800);
    await page.getByRole("button", { name: "Back to the conversation" }).click();
    await expect(notSent(page)).toHaveCount(1);
    await expect(kept(page)).toHaveCount(0);
    expect(gateway.starts).toEqual([]);
  });

  test("Retry leaves what the person typed since in the message box", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.refuse = 1;
    await composer(page).fill("first message");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await composer(page).fill("second text, not sent yet");
    await notSent(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => gateway.starts.map((b) => b.input_data?.prompt)).toEqual(["first message"]);
    await page.waitForTimeout(500);
    await expect(composer(page)).toHaveValue("second text, not sent yet");
  });

  test("a start that fails after the person opened another conversation is said there, with the words and a way back", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    await openA(page);
    gateway.holdStarts = true;
    gateway.refuse = 1;
    await composer(page).fill("written in A");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.asked).toBe(1);
    await page.keyboard.press("Control+Shift+N");
    gateway.answerStarts();
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toHaveAttribute("data-kind", "failed");
    await expect(kept(page)).toContainText("written in A");
    await expect(kept(page)).toContainText("The gateway is restarting");
    await kept(page).getByRole("button", { name: "Open that conversation" }).click();
    await expect(page.getByText("Paragraph 60:").first()).toBeVisible();
    expect(gateway.starts).toEqual([]);
  });

  test("leaving a never-started conversation that holds a message not sent keeps the words in the note", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await ready(page);
    gateway.refuse = 1;
    await composer(page).fill("only in a new conversation");
    await composer(page).press("Enter");
    await expect(notSent(page)).toHaveCount(1);
    await openA(page);
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toHaveAttribute("data-kind", "stranded");
    await kept(page).getByRole("button", { name: "Put in the message box" }).click();
    await expect(composer(page)).toHaveValue("only in a new conversation");
  });

  test("the show-errors choice is one for the conversation and the automation page", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    const gateway = await mockGateway(page);
    // A conversation whose first turn failed (an error card), then answered.
    const view = JSON.parse(JSON.stringify(longView));
    const base = view.messages[0];
    view.messages = [
      { ...base, id: "u1", role: "user", kind: "prompt", text: "first try", source: "input" },
      { ...base, id: "e1", role: "system", kind: "error", level: "error", text: "The model provider refused the request." },
      { ...base, id: "u2", role: "user", kind: "prompt", text: "second try", source: "input" },
      { ...base, id: "a2", role: "assistant", kind: "answer", text: LONG },
    ];
    gateway.view = view;
    await page.goto(origin);
    await ready(page);
    await openA(page);
    const line = page.locator(".code-conversation .pc-chat-errors");
    await expect(line).toHaveAttribute("data-errors", "hidden");
    await expect(page.getByText("The model provider refused the request.")).toHaveCount(0);
    await line.getByRole("button", { name: "Show" }).click();
    await expect(page.getByText("The model provider refused the request.")).toHaveCount(1);
    // The same choice on the automation page.
    await openInbox(page);
    await expect(page.locator(".code-automation-main .pc-chat-errors")).toHaveAttribute("data-errors", "shown");
  });
});

// The runs keep most of the page at every size (panel-chat AutomationView: the full header only while
// it leaves them 55%; otherwise one compact row whose card opens over the runs). Nothing above the
// thread scrolls; the folder and Details are dialogs; Archive's confirmation is in view.
const LONG_TITLE = "Inbox triage for the whole team, with every label, every folder and every mailbox we answer from";
for (const [w, h] of [[1440, 900], [1366, 650], [1000, 700], [844, 390], [390, 844]]) {
  test(`the automation page at ${w}x${h}: the runs keep most of the height`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: h });
    const gateway = await mockGateway(page);
    gateway.title = LONG_TITLE;
    await page.goto(origin);
    await ready(page);
    if (w < 1024) await page.locator(".code-mobile-nav").click();
    await page.locator(`.code-automation-item[data-automation-id="${INBOX}"]`).click();
    const main = page.locator(".code-automation-main");
    await expect(main.locator(".pc-automation-chat")).toBeVisible();
    await page.waitForTimeout(300);
    const share = async () => main.evaluate((el) => (el.querySelector(".pc-chat-thread") as HTMLElement).clientHeight / el.clientHeight);
    expect(await share()).toBeGreaterThanOrEqual(0.5);
    // No second scroller above the thread.
    expect(await main.locator(".pc-automation-view__top").evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
    const compact = (await main.locator(".pc-automation-view").getAttribute("data-header")) === "compact";
    if (compact) {
      await main.locator('[data-action="toggle-header"]').click();
      // Over the runs: the thread keeps its height.
      expect(await share()).toBeGreaterThanOrEqual(0.5);
    }
    // Details is a dialog.
    await main.locator('.af-auto-headcard [data-action="details"]').click();
    await expect(page.locator(".af-auto__details-dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    // Archive asks in view.
    await main.locator('.af-auto-headcard [data-action="archive"]').click();
    await expect(main.locator('[data-action="archive-confirm"]')).toBeInViewport();
    await main.locator('[data-action="archive-cancel"]').click();
    // The folder opens in a dialog with room of its own; the runs keep theirs.
    await main.locator('.code-auto-facts [data-action="open-folder"]').click();
    const folder = page.locator(".code-auto-folder-dialog");
    await expect(folder).toBeVisible();
    expect((await folder.boundingBox())!.height).toBeGreaterThanOrEqual(Math.min(200, h * 0.5));
    await page.keyboard.press("Escape");
    if (compact) await main.locator('[data-action="toggle-header"]').click();
    expect(await share()).toBeGreaterThanOrEqual(0.5);
    // A run's Files can be pressed.
    const files = main.locator('[data-foot="task"] [data-action="open-workspace"]').first();
    await files.scrollIntoViewIfNeeded();
    await files.click();
    await expect(page.locator(".code-auto-folder-dialog")).toBeVisible();
  });
}
