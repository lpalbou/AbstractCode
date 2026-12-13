// The page CSS rules of DESIGN §12 (space on phones and tablets, drawers, type scale floors). The
// automation detail's own rules went with the old automation panel (automation_page.test.tsx checks
// the page that replaced it).
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync(new URL("./workspace.css", import.meta.url), "utf8");
const appSource = readFileSync(new URL("./app.tsx", import.meta.url), "utf8");

/** The body of the block opened by `head` (balanced braces), searched after `from`. */
function block(head: string, from = 0): string {
  const start = css.indexOf(head, from);
  expect(start, `${head} exists`).toBeGreaterThanOrEqual(0);
  let depth = 0;
  for (let i = css.indexOf("{", start); i < css.length; i++) {
    if (css[i] === "{") depth++;
    if (css[i] === "}" && --depth === 0) return css.slice(start, i + 1);
  }
  throw new Error("unbalanced");
}
const SPACE = css.indexOf("Space on phones and tablets (DESIGN §12");
/** One rule's declarations inside a block. */
function rule(scope: string, selector: string): string {
  const at = scope.indexOf(`${selector} {`);
  expect(at, `${selector} rule exists`).toBeGreaterThanOrEqual(0);
  return scope.slice(at, scope.indexOf("}", at) + 1);
}

describe("space on phones and tablets (DESIGN §12)", () => {
  const phone = block("@media (max-width: 767.98px) {", SPACE);

  it("phones: the approval is flat, the inspector prints the path once at reading size", () => {
    const approval = rule(phone, ".code-conversation .pc-workflow-interaction");
    expect(approval).toContain("border: 0;");
    expect(approval).toContain("padding: 12px 0;");
    expect(rule(phone, ".code-inspector .code-workspace-browser .pc-ws__root")).toContain("display: none;");
    expect(rule(phone, ".code-session-workspace-path code")).toContain("font-size: var(--font-size-body, 14px);");
  });

  it("phones: the navigation drawer is the full-width list screen, rows keep the text within 40 px of the edge", () => {
    expect(rule(phone, ".code-sidebar")).toContain("width: 100vw;");
    expect(rule(phone, ".code-session")).toContain("padding: 10px 8px;");
  });

  it("the rail drawer replaces the inspector and its separate backdrop", () => {
    expect(appSource).toContain("<CodeRightRail");
    expect(appSource).not.toContain('className="code-inspector-scrim"');
    expect(appSource).not.toContain('aria-label="Close workspace inspector"');
  });
});

describe("no list scrolls inside a scrolling page (DESIGN §12, round 4 drawers)", () => {
  // Round 4 (DESIGN §3): each list scrolls inside its own drawer and the frame around them never
  // scrolls, so no list scrolls inside a scrolling page; the drawer itself only scrolls on short
  // (landscape) screens, where every part takes its content height instead.
  it("each list scrolls inside its drawer, the frame and the drawer do not scroll too", () => {
    expect(rule(css, ".code-sidebar-lists")).toContain("overflow: hidden;");
    expect(rule(css, ".code-sidebar-lists")).not.toContain("overflow-y: auto;");
    expect(css).toMatch(/\.code-panel > nav,\s*\.code-panel > \[role="region"\] \{\s*flex: 1 1 auto;\s*min-height: 0;\s*overflow-y: auto;/);
    // No drawer-width block makes the whole sidebar scroll as well (that was 0.9.0's drawer rule).
    let drawers = 0;
    for (let at = css.indexOf("@media (max-width: 1023.98px) {"); at >= 0; at = css.indexOf("@media (max-width: 1023.98px) {", at + 1)) {
      const drawer = block("@media (max-width: 1023.98px) {", at);
      drawers++;
      if (drawer.includes(".code-sidebar {")) expect(rule(drawer, ".code-sidebar")).not.toContain("overflow-y: auto;");
    }
    expect(drawers).toBeGreaterThan(0);
  });
});

describe("type scale floors (DESIGN §12.1)", () => {
  const space = css.slice(SPACE);
  it("desktop: meta 12 px, helper and labels 13 px, at the scale", () => {
    const root = block(":root {", SPACE);
    expect(root).toContain("--font-size-xxs: calc(12px * var(--font-scale));");
    expect(root).toContain("--font-size-xs: calc(13px * var(--font-scale));");
    expect(root).toContain("--font-size-sm: calc(13px * var(--font-scale));");
  });
  it("touch: reading, helper and chrome text 14 px, body 15 px, meta 12 px", () => {
    const coarse = block("@media (pointer: coarse) {", SPACE);
    expect(coarse).toContain("--font-size-xs: calc(14px * var(--font-scale));");
    expect(coarse).toContain("--font-size-sm: calc(14px * var(--font-scale));");
    expect(coarse).toContain("--font-size-base: calc(15px * var(--font-scale));");
    expect(space.indexOf(":root {")).toBeLessThan(space.indexOf("@media (max-width: 767.98px) {"));
  });
  it("paths and sidebar second lines use the xs step, not the 10 px meta step", () => {
    expect(css).toMatch(/\.code-session-workspace-path code \{[^}]*font-size: var\(--font-size-xs\);/);
    expect(css).toMatch(/\.code-session small \{[^}]*font-size: var\(--font-size-xs\);/);
  });
});
