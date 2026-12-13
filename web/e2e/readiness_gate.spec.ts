// The operator, right after an update (2026-12-12): the page was open, the gateway slow to answer, they
// typed "just checking you are working" and pressed Enter. A red banner said "Could not send this
// message: Choose a workflow first." Try again worked a moment later. The composer accepted the message
// while the workflows, the tool choices and the workspace policy were still being read.
//
// The second half is the review of that fix (A1-A13, review 2026-12-12): where a message goes when a
// list fails, what a later wait does, what a failure does when the gateway comes back, and what a read
// that never answers does.
//
// A send that fails is shown by panel-chat: the banner "Could not send this message … Try again" up to
// 0.9.16, the person's message marked "Not sent" with Retry from 0.9.17. `sendFailure` matches both,
// so every "no failure" expectation below still fails if the original refusal came back, whichever
// kit the vendored conversation is.
//
// This spec owns its gateway: every gateway request the page makes is answered here, in the browser
// (page.route), so no gateway process is needed and any answer can be held back, failed or changed. It
// serves the built app (dist/, run `npm run build` first) with its own `node bin/cli.js` on a free port.
//   npx playwright test e2e/readiness_gate.spec.ts
import { expect, test, type Page, type Route } from "@playwright/test";
import { closeWorkspaceDrawer, openWorkspaceSection } from "./drawer_navigation";
import { spawn, type ChildProcess } from "node:child_process";
import { readFileSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const WEB = fileURLToPath(new URL("..", import.meta.url));
const FIXTURES = join(WEB, "src", "workspace", "fixtures");
const TOOLS = JSON.parse(readFileSync(join(FIXTURES, "discovery_tools_command_sandbox.json"), "utf8"));
const F = JSON.parse(readFileSync(join(FIXTURES, "notes_background.json"), "utf8"));
const SCHEMA = F.input_schemas["basic-agent@0.0.5:81795ea9"];
const AGENT = "abstractcode.agent.v1";
const ITEMS = [
  { bundle_id: "basic-agent", bundle_version: "0.0.5", registry_scope: "private", is_published: true, latest_published_version: "0.0.5", owner: { kind: "gateway" }, shipped: true,
    entrypoints: [{ flow_id: "81795ea9", name: "Basic agent", interfaces: [AGENT] }] },
  { bundle_id: "coder", bundle_version: "1.0.0", registry_scope: "private", is_published: true, latest_published_version: "1.0.0", owner: { kind: "gateway" }, shipped: true,
    entrypoints: [{ flow_id: "main", name: "Coder", interfaces: [AGENT] }] },
];
const DEFAULTS = { [AGENT]: { bundle_id: "basic-agent", bundle_version: "0.0.5", flow_id: "81795ea9", registry_scope: "private", name: "Basic agent" } };
const BUNDLES = "bundles?all_versions=true&include_drafts=false";
const EXEC = `bundles?executable_for=${AGENT}`;
// This app's workflow list carries the `executable_for` echo the kit requires (without it the picker
// is in its error state, and a person's choice is resolved another way: review 2026-12-12, 7.ii).
const START_SET: Record<string, unknown> = {
  [BUNDLES]: { items: ITEMS, default_agent_workflows: DEFAULTS },
  "workspace/policy": { max_attachment_bytes: 10_000_000 },
  "discovery/tools": TOOLS,
  // Speech to text is offered, so a message can be spoken (the held-start tests below).
  "discovery/capabilities": { capabilities: { contracts: { assistant: { voice: { stt: { available: true } } } } } },
  "workflow-catalog?scope=tenant": { items: [] },
  "config/capability-defaults": {},
  [EXEC]: { items: ITEMS, executable_for: AGENT, default_agent_workflows: DEFAULTS },
};
const ACCOUNT = (value: string | null) => ({
  apps: [{ interface: AGENT, value, state: value ? "set" : "default", reason: null, gateway_default_label: "Basic agent", choices: [] }],
  preferences: { default_workflow: { [AGENT]: value } },
  time_zone: { choices: ["UTC"], gateway_default: "UTC", effective: "UTC" },
});
// A finished conversation of Basic agent.
const RUN = "b64c9a33-d41e-4ff1-ab65-594a765f62d4";
const SESSION = "acode-8ec4cd0251ba";
const RUN_PATHS: Record<string, unknown> = {
  [`runs/${RUN}`]: F.runs.items.find((r: any) => r.run_id === RUN),
  [`runs/${RUN}/view`]: F.views[RUN],
  [`runs/${RUN}/input_data`]: F.input_data[RUN],
};
// A gateway whose default is Coder (the conversation above ran Basic agent, chosen by the person).
const CODER_DEFAULT = { [AGENT]: { bundle_id: "coder", bundle_version: "1.0.0", flow_id: "main", registry_scope: "private", name: "Coder" } };
const CODER_IS_DEFAULT = { [BUNDLES]: { items: ITEMS, default_agent_workflows: CODER_DEFAULT }, [EXEC]: { items: ITEMS, executable_for: AGENT, default_agent_workflows: CODER_DEFAULT } };
const BASIC_SCHEMA = "bundles/basic-agent/flows/81795ea9/input_schema?bundle_version=0.0.5";
const CODER_SCHEMA = "bundles/coder/flows/main/input_schema?bundle_version=1.0.0";
const IDENTITY = JSON.stringify(["http://gateway.test", "t1", "", "tester"]);
const PREFERENCES_KEY = `abstractcode.workspace.v2:${IDENTITY}`;
// The read deadline of the start set (src/workspace/deadline.ts), and a margin.
const DEADLINE_MS = 20_000;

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
  // The gateway URL is never reached: the page's gateway requests are answered by page.route.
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
  held: Map<string, Array<() => void>>;
  hold: Set<string>;
  fail: Map<string, number>;
  extra: Map<string, unknown>;
  starts: Array<Record<string, any>>;
  asked: string[];
  signedIn: boolean;
  probeStatus: number;
  /** path -> ms before it answers. */
  delay: Map<string, number>;
  /** path -> a function giving the body (checked before the static tables). */
  dynamic: Map<string, () => unknown>;
  times: Array<[number, string]>;
  /** "METHOD path" -> how it answers (checked first). */
  by: Map<string, { status?: number; body: unknown; delay?: number }>;
  spoken: string;
  posts: Array<{ path: string; body: any }>;
  /** The account the next sign-in is (default "tester"). */
  user?: string;
  release(path: string): void;
};
async function mockGateway(page: Page, options: { hold?: string[]; fail?: Record<string, number>; extra?: Record<string, unknown> } = {}): Promise<Gateway> {
  const gateway: Gateway = {
    held: new Map(), hold: new Set(options.hold || []), fail: new Map(Object.entries(options.fail || {})), extra: new Map(Object.entries(options.extra || {})),
    starts: [], asked: [], signedIn: true, probeStatus: 200, delay: new Map(), dynamic: new Map(), times: [], by: new Map(), spoken: "spoken words", posts: [],
    release(path) {
      gateway.hold.delete(path);
      for (const go of gateway.held.get(path) || []) go();
      gateway.held.delete(path);
    },
  };
  await page.route("**/*", async (route: Route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort("blockedbyclient");
    if (url.pathname === "/api/connection/gateway") {
      const method = route.request().method();
      if (method === "GET" && gateway.probeStatus !== 200) return route.fulfill({ status: gateway.probeStatus, json: { detail: "bad gateway" } });
      if (method === "DELETE") gateway.signedIn = false;
      if (method === "POST") gateway.signedIn = true;
      return route.fulfill({ json: gateway.signedIn
        ? { ok: true, has_session: true, gateway_url: "http://gateway.test", gateway: { principal: { user_id: gateway.user || "tester", tenant_id: "t1" } } }
        : { ok: true, has_session: false, gateway_url: "http://gateway.test" } });
    }
    if (!url.pathname.startsWith("/api/gateway/")) return route.continue();
    const path = `${url.pathname.slice("/api/gateway/".length)}${url.search}`;
    const method = route.request().method();
    gateway.asked.push(path);
    gateway.times.push([Date.now(), `${method} ${path}`]);
    if (method !== "GET") gateway.posts.push({ path: `${method} ${path}`, body: (() => { try { return route.request().postDataJSON(); } catch { return null; } })() });
    const answer = async () => {
      const special = gateway.by.get(`${method} ${path}`);
      if (special) {
        if (special.delay) await new Promise((r) => setTimeout(r, special.delay));
        return route.fulfill({ status: special.status || 200, json: special.body }).catch(() => undefined);
      }
      if (method === "POST" && path === "attachments/upload") return route.fulfill({ json: { attachment: { $artifact: "art-1", filename: "recording.webm", content_type: "audio/webm", size_bytes: 12 } } }).catch(() => undefined);
      if (method === "POST" && path.endsWith("/audio/transcribe")) return route.fulfill({ json: { text: gateway.spoken } }).catch(() => undefined);
      const wait = gateway.delay.get(path);
      if (wait) await new Promise((r) => setTimeout(r, wait));
      if (gateway.dynamic.has(path)) return route.fulfill({ json: gateway.dynamic.get(path)!() }).catch(() => undefined);
      const status = gateway.fail.get(path);
      if (status) return route.fulfill({ status, json: { detail: `fixture ${status}` } }).catch(() => undefined);
      if (gateway.extra.has(path)) return route.fulfill({ json: gateway.extra.get(path) }).catch(() => undefined);
      if (path in START_SET) return route.fulfill({ json: START_SET[path] }).catch(() => undefined);
      if (/^runs\/[^/]+\/view\/stream$/.test(path)) return route.fulfill({ status: 204, body: "" }).catch(() => undefined);
      if (/^runs\/[^/]+\/(ledger|history_bundle|artifacts)/.test(path)) return route.fulfill({ json: { items: [], next_after: 0, has_more: false } }).catch(() => undefined);
      if (path.startsWith("runs?")) return route.fulfill({ json: { items: [], count: 0, has_more: false } }).catch(() => undefined);
      if (/^bundles\/[^/]+\/flows\/[^/]+\/input_schema/.test(path)) return route.fulfill({ json: SCHEMA }).catch(() => undefined);
      if (/^workflow-catalog\/[^/]+\/versions\/[^/]+\/flows\/[^/]+\/input_schema/.test(path)) return route.fulfill({ json: SCHEMA }).catch(() => undefined);
      if (path === "runs/start" && route.request().method() === "POST") {
        gateway.starts.push(route.request().postDataJSON());
        return route.fulfill({ json: { run_id: "run-e2e-1", session_id: route.request().postDataJSON().session_id } }).catch(() => undefined);
      }
      return route.fulfill({ status: 404, json: { detail: "not in this fixture" } }).catch(() => undefined);
    };
    const key = gateway.hold.has(`${method} ${path}`) ? `${method} ${path}` : path;
    if (gateway.hold.has(key)) {
      gateway.held.set(key, [...(gateway.held.get(key) || []), () => void answer()]);
      return;
    }
    await answer();
  });
  return gateway;
}

const SHOTS = process.env.READINESS_SHOTS || join(WEB, "e2e", "artifacts");
const shot = (name: string) => join(SHOTS, `readiness-${name}.png`);
const composer = (page: Page) => page.locator(".code-conversation .pc-composer textarea");
const sendFailure = (page: Page) => page.locator(".code-conversation .pc-workflow-chat__error, .code-conversation .pc-chat-item--unsent");
/** A message marked "Not sent" (panel-chat 0.9.17's presentation of a send that failed). */
const notSent = (page: Page) => page.locator(".code-conversation .pc-chat-item--unsent");
const composerWait = (page: Page) => page.locator(".code-composer-wait");
const gate = (page: Page) => page.getByRole("dialog", { name: /^(Getting AbstractCode ready|AbstractCode is not ready)$/ });
const hint = (page: Page) => page.locator(".code-welcome-hint");
const count = (gateway: Gateway, path: string) => gateway.asked.filter((p) => p === path).length;
const savedChoice = (page: Page, workflow: string) =>
  page.addInitScript(([key, value]) => { if (!localStorage.getItem(key)) localStorage.setItem(key, value); }, [PREFERENCES_KEY, JSON.stringify({ workflow })]);
const sent = (gateway: Gateway) => gateway.starts.map((s) => s.bundle_id ?? s.flow_id);
const clone = (value: unknown, from: string[], to: string[]) => { let text = JSON.stringify(value); from.forEach((f, i) => { text = text.split(f).join(to[i]); }); return JSON.parse(text); };
/** Another conversation like RUN's, with its own run and session, in the given state. */
const runPaths = (run: string, session: string, status = "completed"): Record<string, unknown> => {
  const view = clone(F.views[RUN], [RUN, SESSION], [run, session]);
  view.status = status; view.runs[0].status = status;
  if (status !== "completed") view.messages = [];
  const record = { ...clone(F.runs.items.find((r: any) => r.run_id === RUN), [RUN, SESSION], [run, session]), status };
  return { [`runs/${run}`]: record, [`runs/${run}/view`]: view, [`runs/${run}/input_data`]: clone(F.input_data[RUN], [RUN, SESSION], [run, session]) };
};
/** The gate's states over `ms`, each with when it began. */
const gateSeen = async (page: Page, ms: number) => {
  const seen: string[] = [];
  const end = Date.now() + ms;
  let last = "";
  while (Date.now() < end) {
    const now = (await gate(page).isVisible().catch(() => false)) ? (await page.locator(".code-ready-gate__dialog").getAttribute("data-state").catch(() => "?")) || "shown" : "hidden";
    if (now !== last) { seen.push(`${Math.round((ms - (end - Date.now())) / 100) / 10}s:${now}`); last = now; }
    await page.waitForTimeout(100);
  }
  return seen;
};
const since = (gateway: Gateway, t0: number, match: (path: string) => boolean) =>
  gateway.times.filter(([t, p]) => t >= t0 && match(p.slice(p.indexOf(" ") + 1))).map(([t]) => Math.round((t - t0) / 100) / 10);

test.describe("the first load", () => {
  test("a message typed while the gateway is still answering is never refused with 'Choose a workflow first.'", async ({ page }) => {
    const gateway = await mockGateway(page, { hold: [BUNDLES] });
    await page.goto(origin);
    await expect(page.locator(".af-topbar__identity--menu .af-topbar__dot--connected")).toBeVisible();
    await expect(composer(page)).toBeVisible();
    // The operator's keystrokes. Before the fix the composer took them and Enter answered with the banner.
    await composer(page).focus().catch(() => undefined);
    await page.keyboard.type("just checking you are working");
    await page.keyboard.press("Enter");
    await page.waitForTimeout(300);
    await expect(sendFailure(page)).toHaveCount(0);
    // The gate covers the workspace and says what it waits for; nothing behind it took the text.
    await expect(gate(page)).toBeVisible();
    await expect(gate(page)).toContainText("workflows");
    await expect(composer(page)).toHaveValue("");
    expect(gateway.starts).toEqual([]);

    gateway.release(BUNDLES);
    await expect(gate(page)).toBeHidden();
    await expect(hint(page)).toContainText("Using Basic agent");
    await composer(page).fill("just checking you are working");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    expect(gateway.starts[0].flow_id).toBe("@default");
    await expect(page.getByText("Choose a workflow first.")).toHaveCount(0);
  });

  test("the account's default workflow is what a new conversation sends (A0)", async ({ page }) => {
    const gateway = await mockGateway(page, { extra: { "accounts/me/preferences": ACCOUNT("coder:main") } });
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Coder");
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["coder"]);
  });

  test("this app's workflow list failing does not send the account's choice to the default (A1)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { [EXEC]: 502 }, extra: { "accounts/me/preferences": ACCOUNT("coder:main") } });
    await page.goto(origin);
    // Found in the full listing instead.
    await expect(hint(page)).toContainText("Using Coder");
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["coder"]);
  });

  test("a choice only an unanswered list could hold is a failed gate that names it (A1, shared workflow)", async ({ page }) => {
    const gateway = await mockGateway(page, {
      fail: { [EXEC]: 502, "workflow-catalog?scope=tenant": 502 },
      extra: { "accounts/me/preferences": ACCOUNT("catalog:shared-coder:main") },
    });
    await page.goto(origin);
    await expect(gate(page)).toContainText("could not be found");
    await expect(gate(page)).toContainText("catalog:shared-coder:main");
    expect(gateway.starts).toEqual([]);
  });

  test("a saved workflow the gateway no longer lists falls back to the default at once (A10)", async ({ page }) => {
    await savedChoice(page, "private:gone@0.1.0:x");
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Basic agent");
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    expect(gateway.starts[0].flow_id).toBe("@default");
  });

  test("a slow gateway gets a sentence after a few seconds; Retry asks again", async ({ page }) => {
    const gateway = await mockGateway(page, { hold: ["workspace/policy"] });
    await page.goto(origin);
    await expect(gate(page)).toBeVisible();
    // The quick case shows the ring and the sentence only.
    await expect(gate(page).getByRole("button")).toHaveCount(0);
    await page.screenshot({ path: shot("gate-waiting") });
    await expect(gate(page)).toContainText("taking longer than usual", { timeout: 12_000 });
    await page.screenshot({ path: shot("gate-slow") });
    await expect(gate(page).getByRole("button", { name: "Retry" })).toBeVisible();
    await expect(gate(page).getByRole("button", { name: "Connection settings" })).toBeVisible();
    await expect(gate(page).getByRole("button", { name: "Disconnect" })).toBeVisible();
    // Focus is inside the gate, not left on the page behind it; Tab stays in it.
    for (let i = 0; i < 6; i++) {
      expect(await page.evaluate(() => Boolean(document.activeElement?.closest(".code-ready-gate")))).toBe(true);
      await page.keyboard.press("Tab");
    }
    expect(count(gateway, "workspace/policy")).toBe(1);
    await gate(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => count(gateway, "workspace/policy")).toBe(2);
    gateway.release("workspace/policy");
    await expect(gate(page)).toBeHidden();
    await expect(composer(page)).toBeEditable();
  });

  test("Connection settings opens the connection dialog over the gate; closing it keeps the slow state", async ({ page }) => {
    await mockGateway(page, { hold: ["workspace/policy"] });
    await page.goto(origin);
    await expect(gate(page).getByRole("button", { name: "Connection settings" })).toBeVisible({ timeout: 12_000 });
    await gate(page).getByRole("button", { name: "Connection settings" }).click();
    const dialog = page.getByRole("dialog", { name: "Gateway connection" });
    await expect(dialog).toBeVisible();
    await expect(gate(page)).toBeHidden();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    // Back at once with its buttons: the five seconds did not start again.
    await expect(gate(page).getByRole("button", { name: "Retry" })).toBeVisible({ timeout: 1_000 });
  });

  test("a failed start set says so in words; it asks again by itself and closes when the gateway is back (A11)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: Object.fromEntries(Object.keys(START_SET).map((p) => [p, 502])) });
    await page.goto(origin);
    await expect(gate(page)).toContainText("Workspace policy");
    await expect(gate(page)).toContainText("fixture 502");
    await page.screenshot({ path: shot("gate-failed") });
    const before = count(gateway, BUNDLES);
    gateway.fail.clear();
    // Nothing pressed: the automatic Retry (2 s, then 4 s...) reads it again.
    await expect(gate(page)).toBeHidden({ timeout: 10_000 });
    expect(count(gateway, BUNDLES)).toBeGreaterThan(before);
    await composer(page).fill("after the gateway came back");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
  });

  test("Retry on a failed gate asks at once", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { "workspace/policy": 503 } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("fixture 503");
    gateway.fail.delete("workspace/policy");
    const before = count(gateway, "workspace/policy");
    await gate(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => count(gateway, "workspace/policy")).toBeGreaterThan(before);
    await expect(gate(page)).toBeHidden({ timeout: 1_500 });
  });

  test("after Continue anyway, the gate stays closed; the composer holds Send with what failed and Retry (A11, C2)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { "workspace/policy": 502 } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("Workspace policy");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    await expect(gate(page)).toBeHidden();
    // The automatic Retry goes on quietly: the gate never comes back.
    const seen = await gateSeen(page, 7_000);
    expect(seen).toEqual(["0s:hidden"]);
    await expect(composerWait(page)).toContainText("Workspace policy: fixture 502");
    await composer(page).fill("will this go?");
    await composer(page).press("Enter");
    await page.waitForTimeout(300);
    await expect(sendFailure(page)).toHaveCount(0);
    expect(gateway.starts).toEqual([]);
    // The gateway is back: the composer's Retry reads it again; Send works.
    gateway.fail.clear();
    await composerWait(page).getByRole("button", { name: "Retry" }).click();
    await expect(composerWait(page)).toHaveCount(0);
    await expect(composer(page)).toHaveValue("will this go?");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
  });

  test("a workspace policy answered as null is the missing policy (A8)", async ({ page }) => {
    const gateway = await mockGateway(page, { extra: { "workspace/policy": null } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("without a workspace policy");
    expect(gateway.starts).toEqual([]);
  });

  test("tools that cannot be read do not stop a person with no tool choices (A5)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { "discovery/tools": 500 } });
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Basic agent");
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    expect(gateway.starts[0].input_data?._runtime?.tool_policy ?? null).toBeNull();
  });

  test("tools that cannot be read stop a person who has tool choices, and say why (A5)", async ({ page }) => {
    const tool = (TOOLS.items as Array<{ name: string }>)[0].name;
    await page.addInitScript(([key, value]) => localStorage.setItem(key, value), [`af.tools.app.${AGENT}.${IDENTITY}`, JSON.stringify({ modes: { [tool]: "off" } })]);
    await mockGateway(page, { fail: { "discovery/tools": 500 } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("Your tool choices cannot be applied");
  });

  test("the account's default unanswered for 20 s: the gate says so, offers the ways out, and Retry reads it again in place (A12)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    const gateway = await mockGateway(page, { hold: ["accounts/me/preferences"] });
    await page.goto(origin);
    await expect(gate(page)).toContainText("account");
    await expect(gate(page)).toContainText("has not answered yet", { timeout: DEADLINE_MS + 8_000 });
    await expect(gate(page).getByRole("button", { name: "Continue anyway" })).toBeVisible();
    const loads = count(gateway, BUNDLES);
    const reads = count(gateway, "accounts/me/preferences");
    // Nothing was cut or asked again by itself.
    expect(reads).toBe(1);
    gateway.hold.clear();
    await gate(page).getByRole("button", { name: "Retry" }).click();
    await expect(gate(page)).toBeHidden();
    expect(count(gateway, "accounts/me/preferences")).toBeGreaterThan(reads);
    expect(count(gateway, BUNDLES)).toBe(loads);
  });

  test("the workspace behind the gate is inert, and the app's shortcuts do nothing (A13)", async ({ page }) => {
    await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(gate(page)).toContainText("Reading this conversation");
    expect(await page.locator(".code-main-shell").getAttribute("inert")).not.toBeNull();
    expect(await page.locator(".code-sidebar").getAttribute("inert")).not.toBeNull();
    const before = page.url();
    await page.keyboard.press("Control+Shift+N");
    await page.keyboard.press("Meta+Shift+N");
    await page.waitForTimeout(500);
    expect(page.url()).toBe(before);
    await expect(gate(page)).toBeVisible();
  });

  test("the ring stands still when the person asks for reduced motion", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await mockGateway(page, { hold: ["workspace/policy"] });
    await page.goto(origin);
    await expect(gate(page)).toBeVisible();
    expect(await page.locator(".code-ready-gate__ring").evaluate((el) => getComputedStyle(el).animationName)).toBe("none");
  });
});

test.describe("an opened conversation", () => {
  test("a reload on another workflow's conversation keeps the gate until that workflow's inputs are read (A4)", async ({ page }) => {
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`, BASIC_SCHEMA], extra: { ...RUN_PATHS, ...CODER_IS_DEFAULT } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(gate(page)).toContainText("Reading this conversation");
    // The default workflow's (Coder's) inputs are read first, so the conversation's last turn lands
    // on a page that has another workflow's inputs: its own workflow must count from that render on.
    await expect.poll(() => count(gateway, CODER_SCHEMA)).toBe(1);
    await page.waitForTimeout(400);
    gateway.release(`runs/${RUN}/input_data`);
    await expect(gate(page)).toContainText("Reading the inputs of Basic agent");
    gateway.release(BASIC_SCHEMA);
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("just checking you are working");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["basic-agent"]);
  });

  test("a reload on a finished conversation reads the start set once (finding 12)", async ({ page }) => {
    const gateway = await mockGateway(page, { extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await expect(gate(page)).toBeHidden();
    await page.waitForTimeout(1_500);
    console.log(`finished-conversation reload: ${count(gateway, BUNDLES)} bundles read(s), ${count(gateway, "workspace/policy")} policy read(s), ${gateway.asked.length} gateway requests`);
    expect(count(gateway, BUNDLES)).toBe(1);
    expect(count(gateway, "workspace/policy")).toBe(1);
  });

  test("after the first readiness, a wait holds Send with what is read; typing goes on; no banner (A3)", async ({ page }) => {
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS, ...CODER_IS_DEFAULT } });
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Coder");
    // The first readiness reached (Coder's inputs read too): the gate is down for good.
    await expect(gate(page)).toBeHidden();
    await expect(composerWait(page)).toHaveCount(0);
    await page.evaluate(([s, r]) => { window.location.hash = `session=${s}&run=${r}`; }, [SESSION, RUN]);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    // No gate for this short wait: the composer says it, and Send waits.
    await expect(gate(page)).toBeHidden();
    await expect(composerWait(page)).toContainText("Reading this conversation");
    await composer(page).fill("just checking you are working");
    await expect(composer(page)).toHaveValue("just checking you are working");
    await composer(page).press("Enter");
    await page.waitForTimeout(500);
    await expect(sendFailure(page)).toHaveCount(0);
    expect(gateway.starts).toEqual([]);
    await page.screenshot({ path: shot("composer-hold") });
    // Its last turn is in; its workflow's inputs are read next, and Send still waits.
    gateway.hold.add(BASIC_SCHEMA);
    gateway.release(`runs/${RUN}/input_data`);
    await expect(composerWait(page)).toContainText("Reading the inputs of Basic agent");
    await composer(page).press("Enter");
    await page.waitForTimeout(300);
    await expect(sendFailure(page)).toHaveCount(0);
    expect(gateway.starts).toEqual([]);
    gateway.release(BASIC_SCHEMA);
    await expect(composerWait(page)).toHaveCount(0);
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["basic-agent"]);
  });

  test("a conversation whose last turn is unanswered for 20 s: the gate says so; Retry reads it in place; New conversation is offered (A7)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(gate(page)).toContainText("Reading this conversation");
    await expect(gate(page).getByRole("button", { name: "New conversation" })).toBeVisible({ timeout: 12_000 });
    await expect(gate(page)).toContainText("has not answered yet", { timeout: DEADLINE_MS + 8_000 });
    const loads = count(gateway, BUNDLES);
    const reads = count(gateway, `runs/${RUN}/input_data`);
    expect(reads).toBe(1);
    const url = page.url();
    gateway.hold.clear();
    await gate(page).getByRole("button", { name: "Retry" }).click();
    await expect(gate(page)).toBeHidden();
    expect(count(gateway, `runs/${RUN}/input_data`)).toBeGreaterThan(reads);
    expect(count(gateway, BUNDLES)).toBe(loads);
    expect(page.url()).toBe(url);
  });

  test("New conversation on a conversation that cannot be read opens the rest of the app (A7)", async ({ page }) => {
    await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await gate(page).getByRole("button", { name: "New conversation" }).click({ timeout: 12_000 });
    await expect(gate(page)).toBeHidden();
    await expect(hint(page)).toContainText("Using Basic agent");
  });
});

test.describe("later", () => {
  test("the gate does not come back for a background refresh", async ({ page }) => {
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Basic agent");
    await expect(gate(page)).toBeHidden();
    for (const path of Object.keys(START_SET)) gateway.hold.add(path);
    const shown: boolean[] = [];
    await page.getByRole("button", { name: "Refresh conversations" }).click();
    for (let i = 0; i < 10; i++) {
      shown.push(await gate(page).isVisible());
      await page.waitForTimeout(100);
    }
    expect(shown.every((v) => !v)).toBe(true);
    for (const path of Object.keys(START_SET)) gateway.release(path);
  });

  test("a saved choice survives a background refresh that fails (A2)", async ({ page }) => {
    await savedChoice(page, "private:coder@1.0.0:main");
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Coder");
    for (const path of Object.keys(START_SET)) gateway.fail.set(path, 502);
    await page.getByRole("button", { name: "Refresh conversations" }).click();
    await expect.poll(() => count(gateway, "workspace/policy")).toBe(2);
    await page.waitForTimeout(800);
    await expect(hint(page)).toContainText("Using Coder");
    await expect(gate(page)).toBeHidden();
    gateway.fail.clear();
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["coder"]);
    expect(JSON.parse((await page.evaluate((key) => localStorage.getItem(key), PREFERENCES_KEY)) || "{}").workflow).toBe("private:coder@1.0.0:main");
  });

  test("signed out and in again: the gate covers the emptied workspace until it is read again", async ({ page }) => {
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Basic agent");
    await expect(gate(page)).toBeHidden();
    for (const path of Object.keys(START_SET)) gateway.hold.add(path);
    await page.locator(".af-topbar__identity--menu").click();
    await page.getByRole("menuitem", { name: /Disconnect/ }).click();
    const dialog = page.getByRole("dialog", { name: "Gateway connection" });
    await expect(dialog).toBeVisible();
    await page.locator("#gateway-session-user").fill("tester");
    await page.locator("#gateway-session-token").fill("token");
    await dialog.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect(gate(page)).toBeVisible();
    await expect(gate(page)).toContainText("workflows");
    for (const path of Object.keys(START_SET)) gateway.release(path);
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("after signing in again");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
  });
});

test.describe("review round 2", () => {
  test("a /bundles that needs 22 s: the gate says it is late at 20 s, the read is not cut, the app is ready at 22 s (B6)", async ({ page }) => {
    test.setTimeout(120_000);
    const gateway = await mockGateway(page);
    gateway.delay.set(BUNDLES, 22_000);
    await page.goto(origin);
    const t0 = Date.now();
    await expect(gate(page)).toContainText("has not answered yet", { timeout: DEADLINE_MS + 5_000 });
    await expect(gate(page).getByRole("button", { name: "Continue anyway" })).toBeVisible();
    await expect(gate(page)).toBeHidden({ timeout: 10_000 });
    expect(Date.now() - t0).toBeLessThan(30_000);
    expect(count(gateway, BUNDLES)).toBe(1);
    await expect(hint(page)).toContainText("Using Basic agent");
  });

  test("Continue anyway on a late conversation: the gate stays closed and the app is usable (C1)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(gate(page).getByRole("button", { name: "Continue anyway" })).toBeVisible({ timeout: DEADLINE_MS + 8_000 });
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    expect(await gateSeen(page, 15_000)).toEqual(["0s:hidden"]);
    expect(await page.locator(".code-sidebar").getAttribute("inert")).toBeNull();
    await expect(composerWait(page)).toContainText("Reading this conversation");
  });

  test("a refusal is final: a 404 conversation and a 403 policy are not read again by themselves (B4, B5)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { [`runs/${RUN}/input_data`]: 404, "workspace/policy": 403 }, extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(gate(page)).toContainText("This conversation");
    await expect(gate(page)).toContainText("Workspace policy");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    const t0 = Date.now();
    expect(await gateSeen(page, 12_000)).toEqual(["0s:hidden"]);
    expect(since(gateway, t0, (p) => p.endsWith("/input_data"))).toEqual([]);
    expect(since(gateway, t0, (p) => p === "workspace/policy")).toEqual([]);
    expect(since(gateway, t0, (p) => p.startsWith("runs?"))).toEqual([]);
    // The person may still ask.
    await composerWait(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => since(gateway, t0, (p) => p === "workspace/policy").length).toBe(1);
  });

  test("an account default answering 500 for good: asked again with growing gaps, the gate never back after Continue anyway (B11)", async ({ page }) => {
    test.setTimeout(90_000);
    const gateway = await mockGateway(page, { fail: { "accounts/me/preferences": 500 } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("account");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    const t0 = Date.now();
    expect(await gateSeen(page, 30_000)).toEqual(["0s:hidden"]);
    const reads = since(gateway, t0, (p) => p === "accounts/me/preferences");
    // 2 s, 4 s, 8 s, 15 s apart from the first failure: at most four in 30 s, never every second.
    expect(reads.length).toBeLessThanOrEqual(4);
    for (let i = 2; i < reads.length; i++) expect(reads[i] - reads[i - 1]).toBeGreaterThan(reads[i - 1] - reads[i - 2] - 0.5);
  });

  test("an opened conversation does not need the account's default: a 500 there does not stop it (finding 8)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { "accounts/me/preferences": 500 }, extra: { ...RUN_PATHS } });
    await page.goto(`${origin}/#session=${SESSION}&run=${RUN}`);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("continue");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    expect(gateway.starts[0].session_id).toBe(SESSION);
  });

  test("a message typed for an unreadable conversation is never sent to the one opened next (B3)", async ({ page }) => {
    const other = runPaths("run-b", "sess-b");
    const gateway = await mockGateway(page, { extra: { ...RUN_PATHS, ...other } });
    await page.goto(origin);
    await expect(gate(page)).toBeHidden();
    gateway.fail.set(`runs/${RUN}/input_data`, 500);
    await page.evaluate(([s, r]) => { window.location.hash = `session=${s}&run=${r}`; }, [SESSION, RUN]);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await composer(page).fill("this is for conversation A");
    gateway.fail.delete(`runs/${RUN}/input_data`);
    gateway.hold.add(`runs/${RUN}/input_data`);
    await composer(page).press("Enter");
    await page.waitForTimeout(600);
    await page.evaluate(() => { window.location.hash = "session=sess-b&run=run-b"; });
    await page.waitForTimeout(2500);
    expect(gateway.starts.filter((s) => s.session_id === "sess-b")).toEqual([]);
    await expect(sendFailure(page)).toHaveCount(0);
  });

  test("the same with New conversation (B3b)", async ({ page }) => {
    const gateway = await mockGateway(page, { extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await expect(gate(page)).toBeHidden();
    gateway.fail.set(`runs/${RUN}/input_data`, 500);
    await page.evaluate(([s, r]) => { window.location.hash = `session=${s}&run=${r}`; }, [SESSION, RUN]);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await composer(page).fill("this is for conversation A");
    gateway.fail.delete(`runs/${RUN}/input_data`);
    gateway.hold.add(`runs/${RUN}/input_data`);
    await composer(page).press("Enter");
    await page.waitForTimeout(600);
    await page.keyboard.press("Control+Shift+N");
    await page.waitForTimeout(2500);
    expect(gateway.starts).toEqual([]);
  });

  test("the browser's saved choice keeps applying while its move to the account has not answered (B9)", async ({ page }) => {
    test.setTimeout(90_000);
    await savedChoice(page, "private:coder@1.0.0:main");
    const gateway = await mockGateway(page, { hold: ["PUT accounts/me/preferences"], extra: { "accounts/me/preferences": ACCOUNT(null) } });
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Coder", { timeout: DEADLINE_MS + 8_000 });
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["coder"]);
    expect(JSON.parse((await page.evaluate((key) => localStorage.getItem(key), PREFERENCES_KEY)) || "{}").workflow).toBe("private:coder@1.0.0:main");
  });

  test("a run this page started that is over before it is seen running still reads the lists again (B7)", async ({ page }) => {
    let startedSession = "";
    const gateway = await mockGateway(page);
    const done = runPaths("run-e2e-1", "S", "completed");
    gateway.dynamic.set("runs/run-e2e-1/view", () => clone(done["runs/run-e2e-1/view"], ['"S"'], [JSON.stringify(startedSession)]));
    gateway.dynamic.set("runs/run-e2e-1", () => clone(done["runs/run-e2e-1"], ['"S"'], [JSON.stringify(startedSession)]));
    gateway.dynamic.set("runs/run-e2e-1/input_data", () => done["runs/run-e2e-1/input_data"]);
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Basic agent");
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("quick one");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    startedSession = gateway.starts[0].session_id;
    const t0 = Date.now();
    await expect.poll(() => since(gateway, t0 - 300, (p) => p.startsWith("runs?root_only")).length, { timeout: 6_000 }).toBeGreaterThan(0);
  });

  test("a run seen running, then over, reads the lists again (D2)", async ({ page }) => {
    let views = 0;
    let startedSession = "";
    const gateway = await mockGateway(page);
    const live = runPaths("run-e2e-1", "S", "running");
    const done = runPaths("run-e2e-1", "S", "completed");
    const mine = (value: unknown) => clone(value, ['"S"'], [JSON.stringify(startedSession)]);
    gateway.dynamic.set("runs/run-e2e-1/view", () => mine((++views <= 3 ? live : done)["runs/run-e2e-1/view"]));
    gateway.dynamic.set("runs/run-e2e-1", () => mine((views <= 3 ? live : done)["runs/run-e2e-1"]));
    gateway.dynamic.set("runs/run-e2e-1/input_data", () => done["runs/run-e2e-1/input_data"]);
    await page.goto(origin);
    await expect(hint(page)).toContainText("Using Basic agent");
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("a longer one");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    startedSession = gateway.starts[0].session_id;
    const t0 = Date.now();
    await expect.poll(() => since(gateway, t0 - 300, (p) => p.startsWith("runs?root_only")).length, { timeout: 8_000 }).toBeGreaterThan(0);
  });

  test("a gateway that lists workflows but reports no default says so, not 'Register a workflow' (D1)", async ({ page }) => {
    const noDefault = { [BUNDLES]: { items: ITEMS, default_agent_workflows: {} }, [EXEC]: { items: ITEMS, executable_for: AGENT, default_agent_workflows: {} } };
    await mockGateway(page, { extra: noDefault });
    await page.goto(origin);
    await expect(hint(page)).toContainText("none is its default: choose one in Agent");
    await expect(hint(page)).not.toContainText("Register a workflow");
  });
});

// Review round 3: a message started while the workspace waits (a held start), reached through the
// microphone with a fake MediaRecorder; Continue anyway before the start set is listed; a part a turn
// does not need never holds the window.
const fakeMicrophone = (page: Page) => page.addInitScript(() => {
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia: async () => ({ getTracks: () => [{ stop() {} }] }), enumerateDevices: async () => [], addEventListener() {}, removeEventListener() {} } });
  (window as any).MediaRecorder = class {
    static isTypeSupported() { return true; }
    onstop: any; ondataavailable: any; onerror: any; state = "inactive"; mimeType = "audio/webm";
    start() { this.state = "recording"; }
    stop() { if (this.state !== "recording") return; this.state = "inactive"; this.ondataavailable?.({ data: new Blob(["a recording"], { type: "audio/webm" }) }); this.onstop?.(); }
  };
});
const speak = async (page: Page, gateway: Gateway, words: string) => {
  gateway.spoken = words;
  const before = gateway.posts.filter((p) => p.path.endsWith("/audio/transcribe")).length;
  await page.getByRole("button", { name: "Hold to talk", exact: true }).dispatchEvent("pointerdown", { button: 0 });
  await expect(page.getByRole("button", { name: "Recording — release to send", exact: true })).toBeVisible();
  await page.waitForTimeout(900);
  await page.getByRole("button", { name: "Recording — release to send", exact: true }).dispatchEvent("pointerup", { button: 0 });
  await expect.poll(() => gateway.posts.filter((p) => p.path.endsWith("/audio/transcribe")).length, { timeout: 10_000 }).toBe(before + 1);
  await page.waitForTimeout(400);
};
const readyNow = async (page: Page) => { await expect(hint(page)).toContainText("Using", { timeout: 20_000 }); await expect(gate(page)).toBeHidden(); };
const openA = async (page: Page) => {
  await page.evaluate(([s, r]) => { window.location.hash = `session=${s}&run=${r}`; }, [SESSION, RUN]);
  await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
};
const prompts = (gateway: Gateway) => gateway.starts.map((s) => `${s.session_id}:${s.input_data?.prompt}`);
const unsentNotes = (page: Page) => page.locator('[data-field="unsent"]');
const composerStop = (page: Page) => page.locator(".code-conversation .pc-composer").getByRole("button", { name: /^Stop/ });

test.describe("a message started while the workspace waits (held start, review round 3)", () => {
  test("spoken during a wait: sent once, to the conversation it was said in, when the wait ends (V2)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    await speak(page, gateway, "said for A");
    expect(gateway.starts).toEqual([]);
    await expect(composerWait(page)).toContainText("Reading this conversation");
    gateway.release(`runs/${RUN}/input_data`);
    await expect.poll(() => prompts(gateway)).toEqual([`${SESSION}:said for A`]);
    await page.waitForTimeout(1000);
    expect(gateway.starts).toHaveLength(1);
  });

  test("spoken when ready and refused: the spoken words are 'Not sent' with Retry, Retry sends them once (V11)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page);
    await page.goto(origin);
    await readyNow(page);
    gateway.by.set("POST runs/start", { status: 503, body: { detail: "The gateway is restarting." } });
    await speak(page, gateway, "said and refused");
    await expect(notSent(page)).toHaveCount(1);
    await expect(notSent(page)).toContainText("said and refused");
    await expect(composer(page)).toHaveValue("");
    await expect(page.locator(".code-conversation .code-alert")).toHaveCount(0);
    gateway.by.delete("POST runs/start");
    await notSent(page).getByRole("button", { name: "Retry" }).click();
    await expect.poll(() => prompts(gateway).filter((p) => p.endsWith(":said and refused")).length).toBe(1);
    await expect(notSent(page)).toHaveCount(0);
  });

  test("Stop in the composer cancels it: nothing is sent when the wait ends (V4)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    await speak(page, gateway, "stop me");
    await composerStop(page).first().click();
    await expect(composerWait(page).getByRole("button", { name: "Cancel" })).toHaveCount(0);
    gateway.release(`runs/${RUN}/input_data`);
    await page.waitForTimeout(2000);
    expect(gateway.starts).toEqual([]);
    await expect(sendFailure(page)).toHaveCount(0);
  });

  test("the note's Cancel cancels it (V3)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    await speak(page, gateway, "cancel me");
    await composerWait(page).getByRole("button", { name: "Cancel" }).click();
    // A cancel the person asked for is not an error: no red alert, no "Not sent"; the words are back in the box.
    await expect(composer(page)).toHaveValue("cancel me");
    await expect(page.locator(".code-conversation .code-alert")).toHaveCount(0);
    await expect(sendFailure(page)).toHaveCount(0);
    gateway.release(`runs/${RUN}/input_data`);
    await page.waitForTimeout(2000);
    expect(gateway.starts).toEqual([]);
    await composer(page).fill("typed after the cancel");
    await composer(page).press("Enter");
    await expect.poll(() => prompts(gateway)).toEqual([`${SESSION}:typed after the cancel`]);
  });

  test("another conversation opened meanwhile: nothing sent anywhere; the whole message is kept until dismissed (V1, V10, V7)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS, ...runPaths("run-b", "sess-b") } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    const long = Array.from({ length: 60 }, (_, i) => `word${i}`).join(" ");
    await speak(page, gateway, long);
    await page.evaluate(() => { window.location.hash = "session=sess-b&run=run-b"; });
    await expect(unsentNotes(page)).toHaveCount(1);
    gateway.release(`runs/${RUN}/input_data`);
    await page.waitForTimeout(1500);
    expect(gateway.starts).toEqual([]);
    await expect(unsentNotes(page)).toContainText("word59");
    // A start dropped because the person moved on is not a failed send: no "Not sent" here or in A.
    await expect(sendFailure(page)).toHaveCount(0);
    // Kept across another switch, until dismissed; it can be put back in the message box.
    await page.evaluate(([s, r]) => { window.location.hash = `session=${s}&run=${r}`; }, [SESSION, RUN]);
    await expect(unsentNotes(page)).toHaveCount(1);
    await expect(sendFailure(page)).toHaveCount(0);
    await unsentNotes(page).getByRole("button", { name: "Put in the message box" }).click();
    await expect(composer(page)).toHaveValue(long);
    await expect(unsentNotes(page)).toHaveCount(0);
  });

  test("text typed while it waits stays in the box when it goes (V5)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    await speak(page, gateway, "first thing said");
    await composer(page).fill("typed while it waited");
    gateway.release(`runs/${RUN}/input_data`);
    await expect.poll(() => prompts(gateway)).toEqual([`${SESSION}:first thing said`]);
    await page.waitForTimeout(800);
    await expect(composer(page)).toHaveValue("typed while it waited");
  });

  test("a start that waited and is still not ready is refused, never sent without the person's tool choices (N16)", async ({ page }) => {
    const tool = (TOOLS.items as Array<{ name: string }>)[0].name;
    await page.addInitScript(([key, value]) => localStorage.setItem(key, value), [`af.tools.app.${AGENT}.${IDENTITY}`, JSON.stringify({ modes: { [tool]: "off" } })]);
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { fail: { "discovery/tools": 500 } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("Your tool choices cannot be applied");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    await expect(gate(page)).toBeHidden();
    await speak(page, gateway, "said without tools");
    await page.waitForTimeout(1500);
    expect(gateway.starts).toEqual([]);
    // A spoken message is sent without the message box: its refusal is said, and its words are back in
    // the box (panel-chat's "Not sent" follows the message box's own send).
    await expect(page.locator(".code-alert")).toContainText("could not read what a turn needs");
    await expect(composer(page)).toHaveValue("said without tools");
    await expect(notSent(page)).toHaveCount(0);
  });

  test("a start that re-reads a failed conversation, then another one is opened: nothing sent (V9)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { extra: { ...RUN_PATHS, ...runPaths("run-b", "sess-b") } });
    await page.goto(origin);
    await readyNow(page);
    gateway.fail.set(`runs/${RUN}/input_data`, 500);
    await openA(page);
    await expect(composerWait(page)).toContainText("This conversation");
    gateway.fail.delete(`runs/${RUN}/input_data`);
    gateway.hold.add(`runs/${RUN}/input_data`);
    await speak(page, gateway, "said for unreadable A");
    await page.evaluate(() => { window.location.hash = "session=sess-b&run=run-b"; });
    gateway.release(`runs/${RUN}/input_data`);
    await page.waitForTimeout(2500);
    expect(gateway.starts).toEqual([]);
    await expect(unsentNotes(page)).toContainText("said for unreadable A");
  });
});

test.describe("parts a turn does not need, and Continue anyway before the start set is listed (review round 3)", () => {




  test("an overdue account read after Continue anyway: the note offers Retry, which reads it again (finding 6)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    const gateway = await mockGateway(page, { hold: ["accounts/me/preferences"] });
    await page.goto(origin);
    await gate(page).getByRole("button", { name: "Continue anyway" }).click({ timeout: DEADLINE_MS + 8_000 });
    await expect(gate(page)).toBeHidden();
    await expect(composerWait(page)).toContainText("account");
    const reads = count(gateway, "accounts/me/preferences");
    gateway.hold.clear();
    await composerWait(page).getByRole("button", { name: "Retry" }).click();
    await expect(composerWait(page)).toHaveCount(0);
    expect(count(gateway, "accounts/me/preferences")).toBeGreaterThan(reads);
  });

  test("a run started here that ends reads the conversation list a second time (E1)", async ({ page }) => {
    let startedSession = "";
    const gateway = await mockGateway(page);
    const done = runPaths("run-e2e-1", "S", "completed");
    for (const path of Object.keys(done)) gateway.dynamic.set(path, () => clone(done[path], ['"S"'], [JSON.stringify(startedSession)]));
    await page.goto(origin);
    await readyNow(page);
    // The conversation listing (the `Archived · N` count is also a root_only listing: not counted).
    const listing = (p: string) => p.startsWith("runs?root_only") && !p.includes("archived_only");
    const listingsBefore = gateway.asked.filter(listing).length;
    const bundlesBefore = count(gateway, BUNDLES);
    await composer(page).fill("quick one");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    startedSession = gateway.starts[0].session_id;
    // The start reads the lists once (it always has); the run's end reads them a second time.
    await expect.poll(() => gateway.asked.filter(listing).length, { timeout: 8_000 }).toBeGreaterThanOrEqual(listingsBefore + 2);
    await expect.poll(() => count(gateway, BUNDLES)).toBeGreaterThan(bundlesBefore);
  });
});

// Review round 4: a conversation on a shared (tenant catalog) workflow whose list has not answered;
// a choice made in the picker before a late list; another account after a dropped start; Stream
// replies and a reasoning choice before the answers they depend on.
const SHARED_ITEM = { bundle_id: "shared-coder", bundle_version: "2.0.0", registry_scope: "tenant_catalog", is_published: true, latest_published_version: "2.0.0", owner: { kind: "gateway" }, shipped: false,
  entrypoints: [{ flow_id: "main", name: "Shared coder", interfaces: [AGENT] }] };
const sharedRun = (run: string, session: string) => {
  const paths = clone(runPaths(run, session, "completed"), ["basic-agent@0.0.5:81795ea9", '"basic-agent"', '"0.0.5"', '"81795ea9"', "Basic agent", '"private"'], ["shared-coder@2.0.0:main", '"shared-coder"', '"2.0.0"', '"main"', "Shared coder", '"tenant_catalog"']);
  (paths[`runs/${run}/input_data`] as any).workflow_selection = { source: "client", registry_scope: "tenant_catalog", bundle_id: "shared-coder", bundle_version: "2.0.0", flow_id: "main" };
  return paths;
};
const CATALOG = "workflow-catalog?scope=tenant";
const CAPS = "discovery/capabilities";
const CAPDEFAULTS = "config/capability-defaults";
const startOf = (gateway: Gateway) => gateway.starts.map((s) => `${s.registry_scope ?? ""}:${s.bundle_id ?? s.flow_id}`);

test.describe("review round 4", () => {
  test("a conversation on a shared workflow, every list answered: its next turn goes to that workflow (W0)", async ({ page }) => {
    const gateway = await mockGateway(page, { extra: { ...sharedRun("run-s", "sess-s"), [CATALOG]: { items: [SHARED_ITEM] } } });
    await page.goto(`${origin}/#session=sess-s&run=run-s`);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("continue");
    await composer(page).press("Enter");
    await expect.poll(() => startOf(gateway)).toEqual(["tenant_catalog:shared-coder"]);
  });

  test("the same while the shared list has not answered: it waits, never the gateway default; it goes to that workflow once the list lands (W1)", async ({ page }) => {
    const gateway = await mockGateway(page, { hold: [CATALOG], extra: { ...sharedRun("run-s", "sess-s"), [CATALOG]: { items: [SHARED_ITEM] } } });
    await page.goto(`${origin}/#session=sess-s&run=run-s`);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await expect(gate(page)).toContainText("Reading your workflows");
    gateway.release(CATALOG);
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("continue the shared conversation");
    await composer(page).press("Enter");
    await expect.poll(() => startOf(gateway)).toEqual(["tenant_catalog:shared-coder"]);
  });

  test("the shared list failing for want of an answer: a failure that names the workflow, nothing sent to the default (W1 variant)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { [CATALOG]: 502 }, extra: { ...sharedRun("run-s", "sess-s") } });
    await page.goto(`${origin}/#session=sess-s&run=run-s`);
    await expect(gate(page)).toContainText("could not be found: Shared workflows: fixture 502");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    await expect(gate(page)).toBeHidden();
    await composer(page).fill("continue");
    await composer(page).press("Enter");
    await page.waitForTimeout(800);
    expect(gateway.starts).toEqual([]);
  });

  test("after Continue anyway, the same opened conversation is held in the composer until its list lands (W1, held)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    const gateway = await mockGateway(page, { hold: [CATALOG], extra: { ...sharedRun("run-s", "sess-s"), [CATALOG]: { items: [SHARED_ITEM] } } });
    await page.goto(`${origin}/#session=sess-s&run=run-s`);
    await gate(page).getByRole("button", { name: "Continue anyway" }).click({ timeout: DEADLINE_MS + 10_000 });
    // Not answered counts as failed: a failure that names the workflow, never the gateway default.
    await expect(composerWait(page)).toContainText("could not be found: Shared workflows: The gateway has not answered yet.");
    await composer(page).fill("continue");
    await composer(page).press("Enter");
    await page.waitForTimeout(500);
    expect(gateway.starts).toEqual([]);
    gateway.release(CATALOG);
    await expect(composerWait(page)).toHaveCount(0);
    await composer(page).press("Enter");
    await expect.poll(() => startOf(gateway)).toEqual(["tenant_catalog:shared-coder"]);
  });

  test("a workflow chosen in the picker before a late list lands (after Continue anyway) is the one shown and the one sent", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    // The shared list is late; the picker's own list answered: after Continue anyway the picker works.
    const gateway = await mockGateway(page, { hold: [CATALOG] });
    await page.goto(origin);
    await gate(page).getByRole("button", { name: "Continue anyway" }).click({ timeout: DEADLINE_MS + 10_000 });
    await expect(gate(page)).toBeHidden();
    await openWorkspaceSection(page, "Workflow");
    const picker = page.getByRole("combobox", { name: "Workflow", exact: true });
    await picker.click();
    await page.getByRole("listbox", { name: "Workflow" }).locator('[role="option"]').filter({ has: page.locator(".af-workflow-picker__name", { hasText: /^Coder$/ }) }).first().click();
    await expect(page.locator("#code-workflow-picker .af-workflow-picker__name")).toHaveText("Coder");
    await closeWorkspaceDrawer(page);
    gateway.release(CATALOG);
    await page.waitForTimeout(800);
    await expect(hint(page)).toContainText("Using Coder");
    await composer(page).fill("for the picked workflow");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["coder"]);
    await openWorkspaceSection(page, "Workflow");
    await expect(page.locator("#code-workflow-picker .af-workflow-picker__name")).toHaveText("Coder");
  });

  test("a message kept after a dropped start is never shown to another account (W5)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    await speak(page, gateway, "my private note, account A only");
    await page.keyboard.press("Control+Shift+N");
    await expect(unsentNotes(page)).toContainText("my private note");
    await page.locator(".af-topbar__identity--menu").click();
    await page.getByRole("menuitem", { name: /Disconnect/ }).click();
    const dialog = page.getByRole("dialog", { name: "Gateway connection" });
    await expect(dialog).toBeVisible();
    gateway.user = "someone-else";
    await page.locator("#gateway-session-user").fill("someone-else");
    await page.locator("#gateway-session-token").fill("token");
    await dialog.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect(page.locator(".af-topbar__identity--menu")).toContainText("someone-else");
    await readyNow(page);
    await expect(unsentNotes(page)).toHaveCount(0);
    await expect(notSent(page)).toHaveCount(0);
    await expect(page.getByText("my private note")).toHaveCount(0);
    expect(gateway.starts).toEqual([]);
  });




});

// Review round 6: every start-set read settles before the window closes; Continue anyway counts one
// not answered as failed; a held start at sign-out; a picked workflow; a refusal during a refresh.
const goneRun = (run: string, session: string) => clone(runPaths(run, session, "completed"), ["basic-agent@0.0.5:81795ea9", '"basic-agent"', '"0.0.5"', '"81795ea9"', "Basic agent"], ["gone-agent@9.9.9:gone", '"gone-agent"', '"9.9.9"', '"gone"', "Gone agent"]);

test.describe("review round 6", () => {
  test("a read a turn does not need never answering: the window waits; at 20 s Continue anyway, and the message goes as after a failed read (H3)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    const gateway = await mockGateway(page, { hold: [CAPDEFAULTS] });
    await page.goto(origin);
    await expect(gate(page)).toContainText("Reading your workflows");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click({ timeout: DEADLINE_MS + 10_000 });
    await expect(gate(page)).toBeHidden();
    await expect(composerWait(page)).toHaveCount(0);
    await composer(page).fill("can I send?");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
  });

  test("an essential read never answering: after Continue anyway the composer holds with the reason and Retry, and sends once it answers", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    const gateway = await mockGateway(page, { hold: ["workspace/policy"] });
    await page.goto(origin);
    await gate(page).getByRole("button", { name: "Continue anyway" }).click({ timeout: DEADLINE_MS + 10_000 });
    await expect(gate(page)).toBeHidden();
    await expect(composerWait(page)).toContainText("Workspace policy: The gateway has not answered yet.");
    await expect(composerWait(page).getByRole("button", { name: "Retry" })).toBeVisible();
    await composer(page).fill("not yet");
    await composer(page).press("Enter");
    await page.waitForTimeout(300);
    expect(gateway.starts).toEqual([]);
    gateway.release("workspace/policy");
    await expect(composerWait(page)).toHaveCount(0);
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
  });

  test("Stream replies On, capabilities never answering: Continue anyway, and the message goes without `stream`, as after a failed read (W3)", async ({ page }) => {
    test.setTimeout(DEADLINE_MS + 70_000);
    await page.addInitScript(([key, value]) => localStorage.setItem(key, value), [PREFERENCES_KEY, JSON.stringify({ streamReplies: "on" })]);
    const gateway = await mockGateway(page, { hold: [CAPS] });
    await page.goto(origin);
    await gate(page).getByRole("button", { name: "Continue anyway" }).click({ timeout: DEADLINE_MS + 10_000 });
    // Type once the window has closed: a key pressed while it is still up is held, by design.
    await expect(gate(page)).toBeHidden();
    await expect(composerWait(page)).toHaveCount(0);
    await composer(page).fill("hello");
    await composer(page).press("Enter");
    await expect.poll(() => gateway.starts.length).toBe(1);
    expect(gateway.starts[0].input_data?._runtime?.stream ?? null).toBeNull();
  });

  test("a start still held at sign-out: nothing of it reaches the next account's message box, and no error (item 1)", async ({ page }) => {
    await fakeMicrophone(page);
    const gateway = await mockGateway(page, { hold: [`runs/${RUN}/input_data`], extra: { ...RUN_PATHS } });
    await page.goto(origin);
    await readyNow(page);
    await openA(page);
    await speak(page, gateway, "account A's words, still waiting");
    await expect(composerWait(page).getByRole("button", { name: "Cancel" })).toBeVisible();
    await page.locator(".af-topbar__identity--menu").click();
    await page.getByRole("menuitem", { name: /Disconnect/ }).click();
    const dialog = page.getByRole("dialog", { name: "Gateway connection" });
    await expect(dialog).toBeVisible();
    gateway.release(`runs/${RUN}/input_data`);
    gateway.user = "someone-else";
    await page.locator("#gateway-session-user").fill("someone-else");
    await page.locator("#gateway-session-token").fill("token");
    await dialog.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect(page.locator(".af-topbar__identity--menu")).toContainText("someone-else");
    await readyNow(page);
    await page.waitForTimeout(800);
    await expect(composer(page)).toHaveValue("");
    await expect(page.getByText("account A's words")).toHaveCount(0);
    await expect(page.locator(".code-conversation .code-alert")).toHaveCount(0);
    await expect(sendFailure(page)).toHaveCount(0);
    expect(gateway.starts).toEqual([]);
  });

  test("a workflow picked while the account's default cannot be resolved is the one sent (item 5)", async ({ page }) => {
    const gateway = await mockGateway(page, { fail: { [CATALOG]: 502 }, extra: { "accounts/me/preferences": ACCOUNT("catalog:gone:x") } });
    await page.goto(origin);
    await expect(gate(page)).toContainText("could not be found");
    await gate(page).getByRole("button", { name: "Continue anyway" }).click();
    await expect(composerWait(page)).toContainText("could not be found");
    await openWorkspaceSection(page, "Workflow");
    await page.getByRole("combobox", { name: "Workflow", exact: true }).click();
    await page.getByRole("listbox", { name: "Workflow" }).locator('[role="option"]').filter({ has: page.locator(".af-workflow-picker__name", { hasText: /^Coder$/ }) }).first().click();
    await closeWorkspaceDrawer(page);
    await expect(composerWait(page)).toHaveCount(0);
    await composer(page).fill("for Coder");
    await composer(page).press("Enter");
    await expect.poll(() => sent(gateway)).toEqual(["coder"]);
  });

  test("a conversation whose workflow is gone: Enter during a refresh still refuses, never the gateway default (item 6)", async ({ page }) => {
    const gateway = await mockGateway(page, { extra: { ...goneRun("run-g", "sess-g") } });
    await page.goto(`${origin}/#session=sess-g&run=run-g`);
    await expect(page.getByText("Done: the change is in place").first()).toBeVisible();
    await expect(gate(page)).toBeHidden();
    gateway.hold.add(BUNDLES);
    await page.getByRole("button", { name: "Refresh conversations" }).click();
    await composer(page).fill("continue");
    await composer(page).press("Enter");
    await page.waitForTimeout(800);
    expect(gateway.starts).toEqual([]);
    gateway.release(BUNDLES);
  });
});
