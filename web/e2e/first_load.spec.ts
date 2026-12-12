// The first load (operator 2026-12-12: "the app takes 14 to 20 seconds to become usable, even
// reloading"; "loading those short conversations and automations cards should be mostly
// instantaneous"; "how come [the collapsible headers] don't have a brighter background color than the
// discussions themselves?").
//
// What the page asks first, and what it asks only once nothing is waited for (src/workspace/
// background_reads.ts), with 123 automations and an event history of several pages; and the section
// headers' band. Like readiness_gate.spec.ts, this spec owns its gateway: every gateway request is
// answered here, in the browser (page.route), and it serves the built app (dist/, run `npm run build`
// first) with its own `node bin/cli.js` on a free port.
//   npx playwright test e2e/first_load.spec.ts
import { expect, test, type Page, type Route } from "@playwright/test";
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
const AUTOMATION = JSON.parse(readFileSync(join(WEB, "..", "tui", "tests", "fixtures", "automations", "list.json"), "utf8")).items;
const AGENT = "abstractcode.agent.v1";
const ITEMS = [
  { bundle_id: "basic-agent", bundle_version: "0.0.5", registry_scope: "private", is_published: true, latest_published_version: "0.0.5", owner: { kind: "gateway" }, shipped: true,
    entrypoints: [{ flow_id: "81795ea9", name: "Basic agent", interfaces: [AGENT] }] },
];
const DEFAULTS = { [AGENT]: { bundle_id: "basic-agent", bundle_version: "0.0.5", flow_id: "81795ea9", registry_scope: "private", name: "Basic agent" } };
const SCHEMA_PATH = "bundles/basic-agent/flows/81795ea9/input_schema?bundle_version=0.0.5";
const STATIC: Record<string, unknown> = {
  "bundles?all_versions=true&include_drafts=false": { items: ITEMS, default_agent_workflows: DEFAULTS },
  "workspace/policy": { max_attachment_bytes: 10_000_000 },
  "discovery/tools": TOOLS,
  "discovery/capabilities": { capabilities: { contracts: { common: { automations: { available: true } } } } },
  "workflow-catalog?scope=tenant": { items: [] },
  "config/capability-defaults": {},
  [`bundles?executable_for=${AGENT}`]: { items: ITEMS, executable_for: AGENT, default_agent_workflows: DEFAULTS },
  "accounts/me/preferences": { apps: [{ interface: AGENT, value: null, state: "default", reason: null, gateway_default_label: "Basic agent", choices: [] }], preferences: { default_workflow: { [AGENT]: null } } },
  [SCHEMA_PATH]: SCHEMA,
  "me/email": { configured: false },
  "voice/defaults": {},
};
// 5 conversations whose rows carry no prompt (their labels are read from each first turn's input).
const RUNS = Array.from({ length: 5 }, (_, s) => {
  const at = new Date(Date.now() - s * 3_600_000).toISOString();
  return { run_id: `run-${s}`, workflow_id: "basic-agent:81795ea9", status: "completed", created_at: at, updated_at: at, session_id: `sess-${s}`, parent_run_id: null, session_kind: "chat", kind: "conversation", tool_calls: 1 };
});
const AUTOMATIONS = Array.from({ length: 123 }, (_, i) => ({ ...AUTOMATION[i % AUTOMATION.length], automation_id: `auto-${i}`, title: `Automation ${i + 1}`, status: "active", section: "active", current_occurrence: null }));
const EVENTS = Array.from({ length: 2500 }, (_, i) => ({ id: `e${i + 1}`, type: i % 2 ? "wake.scheduled" : "attention.raised", sequence: i + 1, data: { automation_id: `auto-${i % 123}`, seq: i + 1 } }));
const DELAY_MS = 150;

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

type Asked = { path: string; at: number; answered: number };
type MockOptions = {
  /** How `me/events?limit=0` answers: the head it says (default: the last event), or a refusal status. */
  head?: number | { status: number };
  /** The runs whose read marks the gateway has (default: every listed run). */
  readRuns?: string[];
};
async function mockGateway(page: Page, options: MockOptions = {}): Promise<{ asked: Asked[]; maxLabelsAtOnce: (before?: number) => number }> {
  const asked: Asked[] = [];
  let labels = 0;
  const labelPeaks: Array<[number, number]> = [];
  await page.route("**/*", async (route: Route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort("blockedbyclient");
    if (url.pathname === "/api/connection/gateway")
      return route.fulfill({ json: { ok: true, has_session: true, gateway_url: "http://gateway.test", gateway: { principal: { user_id: "tester", tenant_id: "t1" } } } });
    if (!url.pathname.startsWith("/api/gateway/")) return route.continue();
    const path = `${url.pathname.slice("/api/gateway/".length)}${url.search}`;
    const p = url.pathname.slice("/api/gateway/".length);
    const entry: Asked = { path, at: Date.now(), answered: 0 };
    asked.push(entry);
    if (p === "me/events/stream") return; // held open, never answered (the live tail)
    const label = /^runs\/[^/]+\/input_data$/.test(p);
    if (label) labelPeaks.push([Date.now(), ++labels]);
    // The head read is cheap on the gateway (no events): it answers at once.
    const headRead = p === "me/events" && url.searchParams.get("limit") === "0";
    await new Promise((r) => setTimeout(r, headRead ? 10 : DELAY_MS));
    let status = 200;
    let body: unknown;
    if (path in STATIC) body = STATIC[path];
    else if (p === "runs" && url.searchParams.get("root_only") === "true")
      body = { items: RUNS, count: RUNS.length, has_more: false, archived_sessions: 1, session_totals: Object.fromEntries(RUNS.map((r) => [r.session_id, { turns: 1, runs: 1 }])) };
    else if (label) body = { input_data: { prompt: `Conversation ${p.split("/")[1]}` } };
    else if (p === "automations") {
      const limit = Number(url.searchParams.get("limit") || 50);
      const start = Number(url.searchParams.get("cursor") || 0);
      body = { items: AUTOMATIONS.slice(start, start + limit), next_cursor: start + limit < AUTOMATIONS.length ? String(start + limit) : null, paused_automations_count: 0, failed_automations_count: 0, archived_automations_count: 0, archived_automations: 0 };
    } else if (headRead) {
      if (typeof options.head === "object") {
        status = options.head.status;
        body = { detail: [{ loc: ["query", "limit"], msg: "Input should be greater than or equal to 1", type: "greater_than_equal" }] };
      } else body = { stream: "me", events: [], next_after: Number(url.searchParams.get("after") || 0), head: options.head ?? EVENTS.length, more: false };
    } else if (p === "me/events") {
      const after = Number(url.searchParams.get("after") || 0);
      const limit = Number(url.searchParams.get("limit") || 100);
      const events = EVENTS.slice(after, after + limit);
      body = { events, next_after: after + events.length, head: EVENTS.length, more: after + events.length < EVENTS.length };
    } else if (p === "me/session-reads") {
      const read = new Set(options.readRuns ?? RUNS.map((r) => r.run_id));
      const items = url.searchParams.getAll("run_id").filter((run) => read.has(run)).map((run, i) => ({
        sequence: i + 1, event_id: `read-${run}`, session_id: RUNS.find((r) => r.run_id === run)!.session_id, run_id: run, at: new Date().toISOString(), status: "completed",
      }));
      body = { items, more: false };
    }
    else {
      status = 404;
      body = { detail: "not in this fixture" };
    }
    if (label) labels -= 1;
    entry.answered = Date.now();
    await route.fulfill({ status, json: body }).catch(() => undefined);
  });
  return { asked, maxLabelsAtOnce: (before = Infinity) => Math.max(0, ...labelPeaks.filter(([at]) => at < before).map(([, n]) => n)) };
}

const gate = (page: Page) => page.getByRole("dialog", { name: /^(Getting AbstractCode ready|AbstractCode is not ready)$/ });

/** Records, from the first frame, whether any conversation card ever showed the unread dot. */
const watchDots = (page: Page) =>
  page.addInitScript(() => {
    (window as any).__dots = [] as string[];
    new MutationObserver(() => {
      for (const card of document.querySelectorAll(".code-sessions .af-session-card[data-unread]"))
        (window as any).__dots.push(card.textContent || "");
    }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ["data-unread"] });
  });

test("the first load asks what it draws first; the rest waits for the workspace; nothing is asked twice", async ({ page }) => {
  await watchDots(page);
  const gateway = await mockGateway(page);
  await page.goto(origin);
  await expect(page.locator(".code-sessions .code-session-item")).toHaveCount(5);
  await expect(page.locator(".code-automation-item")).toHaveCount(123);
  await expect(gate(page)).toBeHidden();
  // The event stream's catch-up (2,500 events: three pages) ends and the live tail opens.
  await expect.poll(() => gateway.asked.some((a) => a.path.startsWith("me/events/stream"))).toBe(true);
  await page.waitForTimeout(1_500);
  const asked = gateway.asked;
  const count = (match: (path: string) => boolean) => asked.filter((a) => match(a.path)).length;
  // The stream's head is asked before the lists (it says which events the lists already hold).
  const at = (match: (path: string) => boolean) => asked.findIndex((a) => match(a.path));
  expect(at((p) => p === "me/events?limit=0")).toBeGreaterThanOrEqual(0);
  expect(at((p) => p === "me/events?limit=0")).toBeLessThan(at((p) => p.startsWith("runs?root_only=true")));
  expect(at((p) => p === "me/events?limit=0")).toBeLessThan(at((p) => p.startsWith("automations")));
  // The automations: one page of 200, read once (not again when the event stream starts following:
  // its catch-up ended on the head read before the lists).
  expect(asked.filter((a) => a.path.startsWith("automations")).map((a) => a.path)).toEqual(["automations?limit=200"]);
  // A gateway that serves `session_totals` counts the archived conversations without Notes': no second listing.
  expect(count((p) => p.includes("archived_only=true"))).toBe(0);
  // Each start read once; the conversation list once.
  for (const path of Object.keys(STATIC).filter((p) => !["me/email", "voice/defaults", SCHEMA_PATH].includes(p))) expect(count((p) => p === path), path).toBe(1);
  expect(count((p) => p.startsWith("runs?root_only=true"))).toBe(1);
  expect(count((p) => p === "voice/defaults")).toBe(1);
  // The labels: at most two at a time while the wait screen is up (until the workflow's inputs, the
  // last read it needs, have answered), four after.
  const inputs = asked.find((a) => a.path === SCHEMA_PATH)!;
  expect(inputs.answered).toBeGreaterThan(0);
  expect(count((p) => p.endsWith("/input_data"))).toBe(5);
  expect(gateway.maxLabelsAtOnce(inputs.answered)).toBeLessThanOrEqual(2);
  expect(gateway.maxLabelsAtOnce()).toBeLessThanOrEqual(4);
  // Every conversation is read: no unread dot ever showed, not even while the read marks were read.
  await expect.poll(() => count((p) => p.startsWith("me/session-reads"))).toBeGreaterThan(0);
  await page.waitForTimeout(500);
  expect(await page.evaluate(() => (window as any).__dots)).toEqual([]);
  for (const background of asked.filter((a) => /^(me\/events\?after|me\/events\/stream|me\/session-reads|voice\/defaults)/.test(a.path)))
    expect(background.at, background.path).toBeGreaterThanOrEqual(inputs.answered);
  // The Docs assistant is mounted when first opened (closed, it read the gateway during the load).
  await page.getByRole("button", { name: "Docs assistant", exact: true }).click();
  await expect(page.locator(".pc-docs-assistant-drawer")).toBeVisible();
  await page.locator(".pc-docs-assistant-drawer").getByRole("button", { name: /^Close/ }).click();
  await expect(page.locator(".pc-docs-assistant-drawer")).toBeHidden();
  await page.getByRole("button", { name: "Docs assistant", exact: true }).click();
  await expect(page.locator(".pc-docs-assistant-drawer")).toBeVisible();
});

test("an unread conversation gets its dot once its read marks are in, and only it", async ({ page }) => {
  await watchDots(page);
  await mockGateway(page, { readRuns: RUNS.filter((r) => r.run_id !== "run-3").map((r) => r.run_id) });
  await page.goto(origin);
  await expect(page.locator(".code-sessions .af-session-card[data-unread]")).toHaveCount(1);
  await expect(page.locator(".code-sessions .af-session-card[data-unread]")).toContainText("run-3");
  expect([...new Set(await page.evaluate(() => (window as any).__dots as string[]))].every((text) => text.includes("run-3"))).toBe(true);
});

for (const [name, head, again] of [
  ["an event recorded during the load (the catch-up goes past the head read before the lists): the lists are read once more", EVENTS.length - 7, 1],
  ["a gateway that refuses `limit=0`: the lists are read once more when the stream follows, as before", { status: 422 }, 1],
] as const) {
  test(name, async ({ page }) => {
    const gateway = await mockGateway(page, { head });
    await page.goto(origin);
    await expect(page.locator(".code-automation-item")).toHaveCount(123);
    await expect.poll(() => gateway.asked.some((a) => a.path.startsWith("me/events/stream"))).toBe(true);
    await page.waitForTimeout(1_500);
    const count = (match: (path: string) => boolean) => gateway.asked.filter((a) => match(a.path)).length;
    expect(count((p) => p.startsWith("automations"))).toBe(1 + again);
    expect(count((p) => p.startsWith("runs?root_only=true"))).toBe(1 + again);
    // Once, not on every later look.
    await page.waitForTimeout(1_000);
    expect(count((p) => p.startsWith("automations"))).toBe(1 + again);
  });
}

/** The colours as the eye gets them: each layer composited over the sidebar (canvas); luminance and contrast. */
async function headerLook(page: Page) {
  return page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
    const sidebar = document.querySelector<HTMLElement>(".code-sidebar")!;
    const lin = (c: number) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
    const lum = (...layers: string[]) => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 1, 1);
      for (const layer of layers) {
        ctx.fillStyle = layer;
        ctx.fillRect(0, 0, 1, 1);
      }
      const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
      return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    };
    const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    const bg = (el: Element) => getComputedStyle(el).backgroundColor;
    const base = bg(sidebar);
    const headers = [...document.querySelectorAll<HTMLElement>(".code-sidebar .code-panel-header")].map((h) => {
      const band = lum(base, bg(h));
      const toggle = h.querySelector(".code-panel-toggle")!;
      const pill = h.querySelector(".code-auto-badge");
      return {
        panel: h.dataset.panel,
        background: bg(h),
        luminance: band,
        title: contrast(lum(base, bg(h), getComputedStyle(toggle).color), band),
        pill: pill ? contrast(lum(base, bg(h), bg(pill), getComputedStyle(pill).color), lum(base, bg(h), bg(pill))) : null,
        borderTop: getComputedStyle(h).borderTopColor,
      };
    });
    const lists = [...document.querySelectorAll<HTMLElement>(".code-sidebar .code-panel > nav, .code-sidebar .code-panel > [role=region]")].map((l) => lum(base, bg(l)));
    // The rows at rest (the open one wears its own tone).
    const rows = [...document.querySelectorAll<HTMLElement>(".code-sidebar .af-session-card:not([data-selected])")].slice(0, 6).map((r) => lum(base, bg(r)));
    return { sidebar: lum(base), headers, lists, rows };
  });
}

// The operator's theme (Observer Night, a dark one): the band is brighter than the rows. The light
// themes: the same token is a faint shade (their form of a raised band). In every one the titles and
// the count pill read at 4.5:1 or more on it; Everforest Light is the theme where that is closest.
for (const theme of ["observer-night", "everforest-light", "light"]) {
  test(`the section headers are a band (${theme}): ${theme === "observer-night" ? "brighter than the sidebar and the rows, " : ""}titles and count at 4.5:1, open or folded, desktop and phone; hover and keyboard focus show`, async ({ page }) => {
    const dark = theme === "observer-night";
    await page.addInitScript((t) => localStorage.setItem("af_appearance_abstractcode_v1", JSON.stringify({ theme: t, font_scale: "md", header_density: "standard" })), theme);
    await mockGateway(page);
    for (const [width, height] of [[1440, 900], [390, 844]]) {
      await page.setViewportSize({ width, height });
      await page.goto(origin);
      await expect(page.locator(".code-automation-item")).toHaveCount(123);
      await expect(gate(page)).toBeHidden();
      expect(await page.evaluate(() => document.documentElement.className)).toContain(`theme-${theme}`);
      const opener = page.locator(".code-mobile-nav");
      if (await opener.isVisible()) {
        await opener.click();
        await page.waitForFunction(() => getComputedStyle(document.querySelector(".code-sidebar")!).transform === "none");
      }
      await page.mouse.move(1, height - 1);
      const check = async (state: string) => {
        const look = await headerLook(page);
        expect(look.headers.map((h) => h.panel), `${width} ${state}`).toEqual(["conversations", "automations"]);
        for (const h of look.headers) {
          const at = `${theme} ${width} ${state} ${h.panel}`;
          expect(h.background, `${at} has a background`).not.toBe("rgba(0, 0, 0, 0)");
          expect(h.title, `${at} title contrast`).toBeGreaterThanOrEqual(4.5);
          if (h.pill !== null) expect(h.pill, `${at} count contrast`).toBeGreaterThanOrEqual(4.5);
          if (dark) {
            expect(h.luminance, `${at} brighter than the sidebar`).toBeGreaterThan(look.sidebar * 1.15);
            for (const l of look.lists) expect(h.luminance, `${at} brighter than its list`).toBeGreaterThan(l * 1.15);
            for (const r of look.rows) expect(h.luminance, `${at} brighter than a row`).toBeGreaterThan(r);
          } else {
            expect(Math.abs(h.luminance - look.sidebar), `${at} a visible shade`).toBeGreaterThan(0.02);
          }
        }
        expect(look.headers.some((h) => h.pill !== null), `${width} the count pill is shown`).toBe(true);
        return look;
      };
      const rest = await check("expanded");
      // Hover: the band changes (brighter in the dark theme) and the titles still read.
      await page.locator("#code-panel-automations-toggle").hover();
      const hovered = await headerLook(page);
      if (dark) expect(hovered.headers[1].luminance, `${width} hover`).toBeGreaterThan(rest.headers[1].luminance);
      else expect(Math.abs(hovered.headers[1].luminance - rest.headers[1].luminance), `${width} hover`).toBeGreaterThan(0.01);
      expect(hovered.headers[1].title, `${theme} ${width} hover title contrast`).toBeGreaterThanOrEqual(4.5);
      if (hovered.headers[1].pill !== null) expect(hovered.headers[1].pill, `${theme} ${width} hover count contrast`).toBeGreaterThanOrEqual(4.5);
      // Keyboard focus: the toggle's ring.
      await page.locator("#code-panel-conversations-toggle").focus();
      await page.keyboard.press("Shift+Tab");
      await page.keyboard.press("Tab");
      const ring = await page.locator("#code-panel-conversations-toggle").evaluate((el) => ({ focused: el.matches(":focus-visible"), outline: getComputedStyle(el).outlineStyle, width: getComputedStyle(el).outlineWidth }));
      expect(ring, `${width} focus ring`).toEqual({ focused: true, outline: "solid", width: "2px" });
      // Both folded: the bands stay, one hairline between them (the second header draws no top line).
      await page.keyboard.press("Enter");
      await page.locator("#code-panel-automations-toggle").click();
      await page.mouse.move(1, height - 1);
      await expect(page.locator("#code-panel-automations")).toBeHidden();
      await expect(page.locator("#code-panel-conversations")).toBeHidden();
      const folded = await check("collapsed");
      expect(folded.headers[1].borderTop, `${width} one hairline between folded sections`).toBe("rgba(0, 0, 0, 0)");
      await page.locator("#code-panel-automations-toggle").click();
      await page.locator("#code-panel-conversations-toggle").click();
      await page.mouse.move(1, height - 1);
      // Open again: the second header's top line is back (it separates it from the list above).
      expect((await headerLook(page)).headers[1].borderTop).not.toBe("rgba(0, 0, 0, 0)");
    }
  });
}
