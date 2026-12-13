import { automationHeader, openWorkspaceSection, openWorkflowInputs, closeWorkspaceDrawer } from "./drawer_navigation";
import { expect, test, type Page } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// Automations against the isolated fixture gateway (e2e/gateway_fixture.py):
// create from the web app with the toolbar's workflow, see the run and its
// tool approval, approve it, read the folder, discuss a run (a real chat in
// place), archive (hidden, history kept). Real gateway routes, no mocks.
const appOrigin = process.env.ABSTRACTCODE_E2E_URL || "http://127.0.0.1:18782";
const fixtureGateway = process.env.ABSTRACTCODE_E2E_GATEWAY_URL || "http://127.0.0.1:18781";
const fixtureUser = process.env.ABSTRACTCODE_E2E_USER || "web-tester";
const fixtureToken = process.env.ABSTRACTCODE_E2E_TOKEN || "abstractcode-e2e-only";
const artifactsDir = join(fileURLToPath(new URL(".", import.meta.url)), "artifacts");

async function capture(page: Page, name: string): Promise<void> {
  mkdirSync(artifactsDir, { recursive: true });
  await page.screenshot({ path: join(artifactsDir, `${name}.png`), fullPage: true });
}

/** The header's kit WorkflowPicker (round 3: no "Show all workflows" — it lists only what the
 * gateway returns for abstractcode.agent.v1): open it and choose the entry named `name`. */
async function chooseWorkflow(page: Page, name: string): Promise<void> {
  await openWorkspaceSection(page, "Workflow");
  const picker = page.getByRole("combobox", { name: "Workflow", exact: true });
  await expect(picker).toBeEnabled();
  await picker.click();
  const exact = new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`);
  await page
    .getByRole("listbox", { name: "Workflow" })
    .locator('[role="option"]')
    .filter({ has: page.locator(".af-workflow-picker__name", { hasText: exact }) })
    .first()
    .click();
  await expect(page.locator("#code-workflow-picker .af-workflow-picker__name")).toHaveText(name);
  // The chosen workflow's inputs have loaded (a send before that is refused).
  await expect(page.locator(".code-workflow-select")).not.toHaveAttribute("aria-busy", "true");
  await closeWorkspaceDrawer(page);
}

async function signIn(page: Page): Promise<void> {
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (url.origin === new URL(appOrigin).origin) return route.continue();
    await route.abort("blockedbyclient");
  });
  await page.goto("/", { waitUntil: "domcontentloaded" });
  const dialog = page.getByRole("dialog", { name: "Gateway connection" });
  await expect(dialog).toBeVisible();
  await page.locator("#gateway-session-url").fill(fixtureGateway);
  await page.locator("#gateway-session-user").fill(fixtureUser);
  await page.locator("#gateway-session-token").fill(fixtureToken);
  await dialog.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(dialog).toBeHidden();
  await openWorkspaceSection(page, "Workflow");
  await expect(page.getByRole("combobox", { name: "Workflow", exact: true })).toBeEnabled();
  await closeWorkspaceDrawer(page);
}

test("creates, runs, approves, browses, discusses and archives an automation", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await signIn(page);
  const title = `E2E automation ${Date.now()}`;

  // The toolbar's workflow is the target: the fixture's native tool call.
  await chooseWorkflow(page, "Native tool approval");

  // Create with the kit dialog: ask before each tool call.
  await page.getByRole("button", { name: "New automation" }).click();
  const dialog = page.getByRole("dialog", { name: "Schedule a task" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("combobox", { name: "Automation flow", exact: true })).toContainText("Native tool approval");
  await dialog.getByLabel("Task").fill("Write the fixture file");
  await dialog.getByText("Ask me before each tool call").click();
  await dialog.getByLabel("Title").fill(title);
  await dialog.getByRole("button", { name: "Create automation" }).click();
  await expect(dialog).toBeHidden();

  // The row states the gateway's truth: text + icon, next run from next_fire_at.
  const row = page.locator(".code-automation-item", { hasText: title });
  await expect(row).toBeVisible();
  // The kit's state label: the word, then its icon.
  await expect(row.locator('[data-field="cadence"]')).toBeVisible();
  await expect(row.getByRole("switch")).toHaveCount(0);
  await expect(row.locator('[data-field="cadence"]')).toHaveText(/^(\d+[smhd]|Daily|Weekly|Monthly|Once)$/);

  // The first run starts now and parks on a typed tool approval: the shared thread's approval panel
  // (the page is the kit's header card and panel-chat's AutomationChat since web 0.17.3).
  const main = page.locator(".code-automation-main");
  const approval = main.locator(".pc-workflow-interaction");
  await expect(approval.getByRole("button", { name: "Allow", exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".code-breadcrumb")).toContainText(title);
  await capture(page, "automation-approval");
  await approval.getByRole("button", { name: "Allow", exact: true }).click();
  await expect(approval).toHaveCount(0, { timeout: 30_000 });
  await expect(main.locator(".pc-chat-item--live")).toHaveCount(0, { timeout: 30_000 });

  // The run's ledger opens through this app's proxy, never as a raw gateway link (run #1's task footer).
  const run1 = main.locator('[data-foot="task"][data-run-index="1"]');
  const [ledgerTab] = await Promise.all([page.waitForEvent("popup"), run1.locator('[data-action="open-ledger-json"]').click()]);
  await ledgerTab.waitForLoadState();
  expect(await ledgerTab.evaluate(() => document.contentType)).toBe("application/json");
  expect(await ledgerTab.evaluate(() => location.protocol)).toBe("blob:");
  await ledgerTab.close();

  // Run now works again (a second run, again waiting for approval) — then deny it.
  await (await automationHeader(page)).getByRole("button", { name: "Run now", exact: true }).click();
  await expect(main.locator('[data-foot="task"][data-run-index="2"]')).toBeVisible({ timeout: 30_000 });
  await expect(approval.getByRole("button", { name: "Deny", exact: true })).toBeVisible({ timeout: 30_000 });
  await approval.getByRole("button", { name: "Deny", exact: true }).click();
  await expect(approval).toHaveCount(0, { timeout: 30_000 });
  await expect(main.locator(".pc-chat-item--live")).toHaveCount(0, { timeout: 30_000 });

  // The folder is the automation's workspace_root, browsed through the gateway with the shared
  // WorkspaceBrowser: the facts line's open-folder icon shows it (round 4: short name, no full path).
  await (await automationHeader(page)).locator('.code-auto-facts [data-action="open-folder"]').click();
  // The folder opens in a dialog (it never takes height from the runs).
  const folder = page.getByRole("region", { name: "Automation folder" });
  await expect(folder).toBeVisible();
  await expect(folder.locator('[data-path="fixture-tool-approval.txt"]')).toBeVisible({ timeout: 15_000 });
  // Round 4: a click on the name previews the file in place with the kit's shared viewer
  // (text as text; never rendered in the app origin); no "Open" button; download is an icon.
  await expect(folder.locator('[data-action="open-file"]')).toHaveCount(0);
  await folder.locator('[data-path="fixture-tool-approval.txt"] [data-action="select-file"]').click();
  const viewer = folder.locator(".af-file-viewer");
  await expect(viewer).toBeVisible();
  await expect(viewer).toHaveAttribute("data-kind", "text");
  await expect(viewer.locator('[data-action="download-file"]')).toBeVisible();
  await viewer.locator('[data-action="close-preview"]').click();
  await expect(viewer).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(folder).toHaveCount(0);
  // A run's Files shows that run's folder in the same dialog.
  await run1.locator('[data-action="open-workspace"]').click();
  await expect(page.getByRole("region", { name: "Run #1 folder" })).toBeVisible();
  await page.keyboard.press("Escape");

  // Discuss run #1 (its task footer, then the dialog's first message): the fork opens as THIS app's
  // conversation, in place.
  await run1.locator('[data-action="discuss"]').click();
  const discuss = page.getByRole("dialog", { name: "Discuss this run · Run #1" });
  await discuss.getByLabel("Your message").fill("What did run 1 write?");
  await discuss.getByRole("button", { name: "Start discussion" }).click();
  await expect(page.locator(".code-automation-main")).toHaveCount(0);
  await expect(page.locator(".code-breadcrumb")).toContainText("Conversations");
  await expect(page.getByText("What did run 1 write?").first()).toBeVisible({ timeout: 15_000 });
  await expect(page).toHaveURL(/session=discussion-session/);
  // The fork says where it works: its own workspace, the automation's read-only.
  await expect(page.getByText(/Discussion forked from run #1\. It works in its own workspace .*mounted read-only/)).toBeVisible();
  await capture(page, "automation-discussion");

  // Archive: asks first; then hidden from the list, history kept (the `Archived · N` footer, R5).
  await row.locator(".af-session-card__open").click();
  const head = await automationHeader(page);
  await head.locator('.af-auto-headcard [data-action="archive"]').click();
  await head.locator('[data-action="archive-confirm"]').click();
  await expect(head.locator(".af-auto-headcard .af-auto__notice")).toHaveText("Archive requested.");
  await expect(row).toHaveCount(0, { timeout: 15_000 });
  const archivedFooter = page.locator('.code-archived[data-section="archived"][data-list="automations"]');
  await expect(archivedFooter.locator(".code-archived-toggle")).toHaveText(/^Archived · \d+$/);
  if ((await archivedFooter.locator(".code-archived-toggle").getAttribute("aria-expanded")) !== "true") await archivedFooter.locator(".code-archived-toggle").click();
  const archivedRow = archivedFooter.locator(".code-archived-row", { hasText: title });
  await expect(archivedRow.locator('[data-action="unarchive"]')).toBeVisible();
  await archivedRow.locator(".code-archived-name").click();
  await expect(main.locator('[data-foot="task"][data-run-index="1"]')).toBeVisible();
  expect(errors).toEqual([]);
});

// DESIGN §12 (space on phones): the page is the kit's header card over the shared chat thread; at phone
// width the thread is the one scroll surface and keeps most of the height, and the card fits the width.
test("the automation page at phone width: the runs keep most of the height, the header card fits", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  const title = `E2E phone ${Date.now()}`;
  await chooseWorkflow(page, "Native tool approval");
  await page.locator(".code-mobile-nav").click();
  await page.getByRole("button", { name: "New automation" }).click();
  const dialog = page.getByRole("dialog", { name: "Schedule a task" });
  await dialog.getByLabel("Task").fill("Write the fixture file");
  await dialog.getByLabel("Title").fill(title);
  await dialog.getByRole("button", { name: "Create automation" }).click();
  await expect(dialog).toBeHidden();

  const main = page.locator(".code-automation-main");
  await expect(main.locator('[data-foot="task"][data-run-index="1"]')).toBeVisible({ timeout: 30_000 });
  expect(await main.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
  // The runs keep most of the page: on a phone the header is the compact row; its card opens over them.
  expect(await main.evaluate((el) => (el.querySelector(".pc-chat-thread") as HTMLElement).clientHeight / el.clientHeight)).toBeGreaterThanOrEqual(0.5);
  if ((await main.locator(".pc-automation-view").getAttribute("data-header")) === "compact") await main.locator('[data-action="toggle-header"]').click();
  const card = main.locator(".af-auto-headcard");
  await expect(card).toBeVisible();
  expect(await card.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  await capture(page, "automation-phone");
});


test("creates and edits a custom growing context budget", async ({ page }) => {
  await signIn(page);
  await chooseWorkflow(page, "Native tool approval");
  const title = `Growing budget ${Date.now()}`;
  await page.getByRole("button", { name: "New automation" }).click();
  const dialog = page.getByRole("dialog", { name: "Schedule a task" });
  await dialog.getByLabel("Task").fill("Check growing history");
  await expect(dialog.getByRole("spinbutton", { name: /Max growing context/ })).toBeHidden();
  await dialog.getByText("Growing — each run sees the previous runs", { exact: true }).click();
  const budget = dialog.getByRole("spinbutton", { name: /Max growing context/ });
  await expect(budget).toHaveValue("50000");
  await budget.fill("30000");
  await dialog.getByText("Ask me before each tool call").click();
  await dialog.getByLabel("Title").fill(title);
  const posted = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/automations"));
  await dialog.getByRole("button", { name: "Create automation" }).click();
  expect((await posted).postDataJSON().context).toEqual({ mode: "growing", growing: { max_tokens: 30000 } });
  await expect(dialog).toBeHidden();
  const row = page.locator(".code-automation-item", { hasText: title });
  await expect(row).toBeVisible();
  const main = page.locator(".code-automation-main");
  // Round 5: Edit opens the rail's Workflow panel on this automation; its definition form holds the context.
  await (await automationHeader(page)).getByRole("button", { name: "Edit", exact: true }).click();
  const settings = page.locator("#code-rail-panel-agent");
  const editBudget = settings.getByRole("spinbutton", { name: /Max growing context/ });
  await expect(editBudget).toHaveValue("30000");
  await settings.getByRole("radio", { name: /Independent/ }).check();
  await expect(editBudget).toBeHidden();
  await settings.getByRole("radio", { name: /Growing —/ }).check();
  await expect(editBudget).toHaveValue("30000");
  await editBudget.fill("20000");
  const patched = page.waitForRequest((r) => r.method() === "PATCH" && r.url().includes("/automations/"));
  await settings.getByRole("button", { name: "Save", exact: true }).click();
  expect((await patched).postDataJSON().changes).toEqual({ context: { mode: "growing", growing: { max_tokens: 20000 } } });
  await expect(settings.getByTestId("automation-revision")).toHaveText("Revision 2");
  await page.reload();
  await expect(row).toBeVisible();
  await row.locator(".af-session-card__open").click();
  await (await automationHeader(page)).getByRole("button", { name: "Edit", exact: true }).click();
  await expect(editBudget).toHaveValue("20000");
  await editBudget.scrollIntoViewIfNeeded();
  await capture(page, "automation-growing-context-budget");
});

test("list refreshes preserve sidebar rows without adding loading messages", async ({ page }) => {
  await signIn(page);
  // The first loads have landed (a refresh held below must not be the first one: that one says Loading).
  await expect(page.locator(".code-automation-item").or(page.getByText("No automations yet", { exact: false })).first()).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: /Loading (automations|conversations)…/ })).toHaveCount(0);
  for (const [label, endpoint, message] of [
    ["Refresh automations", /\/automations\?/, "Loading automations…"],
    ["Refresh conversations", /\/runs\?/, "Loading conversations…"],
  ] as const) {
    const button = page.getByRole("button", { name: label, exact: true });
    await expect(button).toBeEnabled();
    const rows = page.locator(".code-automation-item, .code-session-item");
    const before = await rows.allTextContents();
    expect(before.length).toBeGreaterThan(0);
    const bounds = await button.boundingBox();
    let release!: () => void;
    const pending = new Promise<void>((resolve) => { release = resolve; });
    await page.route(endpoint, async (route) => { await pending; await route.continue(); });
    try {
      await button.click();
      await expect(button).toBeDisabled();
      const status = page.getByRole("status").filter({ hasText: message });
      await expect(status).toBeHidden();
      expect(await rows.allTextContents()).toEqual(before);
      expect(await button.boundingBox()).toEqual(bounds);
    } finally {
      release();
      await page.unroute(endpoint);
    }
    await expect(button).toBeEnabled();
  }
});

test("initial discovery shows loading instead of an unsupported gateway warning", async ({ page }) => {
  await signIn(page);
  let release!: () => void;
  const pending = new Promise<void>((resolve) => { release = resolve; });
  await page.route("**/discovery/capabilities", async (route) => { await pending; await route.continue(); });
  try {
    await page.reload({ waitUntil: "domcontentloaded" });
    const status = page.getByRole("status").filter({ hasText: "Loading automations…" });
    await expect(status).toBeVisible();
    await expect(status.locator(".code-loading-spinner")).toBeVisible();
    await expect(page.locator('[data-unavailable="true"]')).toBeHidden();
  } finally { release(); }
  await expect(page.getByRole("button", { name: "New automation", exact: true })).toBeEnabled();
});
