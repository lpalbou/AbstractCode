import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// The sidebar's new-conversation row is its title alone, one line high (operator 2026-12-09).
describe("new conversation row", () => {
  const app = readFileSync(join(__dirname, "app.tsx"), "utf8");
  const css = readFileSync(join(__dirname, "workspace.css"), "utf8");

  it("has no second line", () => {
    expect(app).not.toMatch(/Ready when you are/);
    const row = app.slice(app.indexOf("code-session-placeholder"), app.indexOf("code-session-placeholder") + 400);
    expect(row).toMatch(/af-session-card__title">New conversation</);
    expect(row).not.toMatch(/af-session-card__meta/);
  });

  it("reserves no height for one", () => {
    expect(css).toMatch(/\.code-sidebar \.code-session-placeholder \.af-session-card__open \{ min-height: 0; \}/);
    // After the sidebar's every-row-the-same-height rule, so it wins.
    expect(css.indexOf(".code-sidebar .code-session-placeholder .af-session-card__open")).toBeGreaterThan(css.indexOf(".code-sidebar .af-session-card__open {"));
  });
});
