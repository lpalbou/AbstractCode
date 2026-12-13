import { expect, test } from "@playwright/test";
import { automationHeader } from "./drawer_navigation";

// AbstractCode served THROUGH the gateway at /apps/code/ (the app-server kit's
// mount contract). Driven by a harness that starts a gateway managing this
// web build and hands over a one-use Open URL (the console's Open):
//   ABSTRACTCODE_E2E_URL=<gateway origin> ABSTRACTCODE_E2E_MOUNT_OPEN_URL=<open_url>
// Without the handover there is nothing to open, so the test does not run.
const openUrl = process.env.ABSTRACTCODE_E2E_MOUNT_OPEN_URL || "";

test.skip(!openUrl, "needs a gateway-managed AbstractCode and its Open URL (ABSTRACTCODE_E2E_MOUNT_OPEN_URL)");

test("works under /apps/code/: automations, approval, folder and discuss", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  const gatewayRequestsOutsideTheMount: string[] = [];
  page.on("request", (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith("/api/")) gatewayRequestsOutsideTheMount.push(u.pathname);
  });

  // The handover signs the browser in and lands on the app.
  await page.goto(openUrl);
  await expect(page).toHaveURL(/\/apps\/code\/(#.*)?$/);
  await expect(page.locator(".af-topbar__identity--menu .af-topbar__dot--connected")).toBeVisible();

  // Create an automation with the gateway default agent (the toolbar's default).
  const title = `Mounted automation ${Date.now()}`;
  await page.getByRole("button", { name: "New automation" }).click();
  const dialog = page.getByRole("dialog", { name: "Schedule a task" });
  await dialog.getByLabel("Task").fill("Write the tick file");
  await dialog.getByText("Ask me before each tool call").click();
  await dialog.getByLabel("Title").fill(title);
  await dialog.getByRole("button", { name: "Create automation" }).click();
  await expect(dialog).toBeHidden();

  const row = page.locator(".code-automation-item", { hasText: title });
  await expect(row.locator('[data-field="cadence"]')).toBeVisible();
  await expect(row.getByRole("switch")).toHaveCount(0);
  const main = page.locator(".code-automation-main");
  const approval = main.locator(".pc-workflow-interaction");
  await expect(approval.getByRole("button", { name: "Allow", exact: true })).toBeVisible({ timeout: 45_000 });
  await approval.getByRole("button", { name: "Allow", exact: true }).click();
  await expect(approval).toHaveCount(0, { timeout: 45_000 });
  await expect(main.locator(".pc-chat-item--live")).toHaveCount(0, { timeout: 45_000 });

  // The automation's folder, through the mount (the facts line's open-folder icon shows it).
  await (await automationHeader(page)).locator('.code-auto-facts [data-action="open-folder"]').click();
  const folder = page.getByRole("region", { name: "Automation folder" });
  await expect(folder.locator('[data-path="tick.txt"]')).toBeVisible({ timeout: 15_000 });
  await page.keyboard.press("Escape");

  // Discuss run #1 (its task footer, then the dialog): the fork opens here as a conversation, and
  // asks before its tool.
  await main.locator('[data-foot="task"][data-run-index="1"] [data-action="discuss"]').click();
  const discuss = page.getByRole("dialog", { name: "Discuss this run · Run #1" });
  await discuss.getByLabel("Your message").fill("What did run 1 write?");
  await discuss.getByRole("button", { name: "Start discussion" }).click();
  await expect(page).toHaveURL(/\/apps\/code\/#session=discussion-session/);
  await expect(page.getByRole("button", { name: "Allow", exact: true })).toBeVisible({ timeout: 30_000 });
  await page.getByRole("button", { name: "Allow", exact: true }).click();

  // Every gateway call went through the app's own base.
  expect(gatewayRequestsOutsideTheMount).toEqual([]);
  expect(errors).toEqual([]);
});
