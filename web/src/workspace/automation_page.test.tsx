// The automation page (web 0.17.3 migration, operator 2026-12-13): the kit's header card, this app's
// facts, then the runs as panel-chat's `AutomationChat`, the same automation conversation as
// AbstractObserver's and AbstractAssistant's, with the thread's jump buttons, its hidden failed runs
// and "Not sent" with Retry. Red when the page goes back to the old panel or its own header, loses a
// control it had (Back, Active, Run now, Edit, Details, Archive, the folder with open and copy, the
// Workspaces line, the per-run actions), lets `.code-auto-main-body` scroll instead of the thread, or
// hides a failed run the "N new" count counts.
import React from "react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { AutomationDefinition, AutomationSummary, OccurrenceRow } from "@abstractframework/ui-kit";

import { automationNewResults, type AutomationsController, type AutomationsState } from "./automations";
import { AutomationMain, AutomationRunActions, DiscussRunDialog } from "./automations_view";

const FIXTURES = join(__dirname, "../../../tui/tests/fixtures/automations");
const fixture = (name: string) => JSON.parse(readFileSync(join(FIXTURES, name), "utf8"));
const INBOX = "53443dd0-25c4-5fa8-bdad-e1ac3fdfff8e";
const NOW = Date.parse("2026-09-27T06:35:00Z");
const inbox = (): AutomationSummary => ({ ...fixture("list.json").items.find((s: AutomationSummary) => s.automation_id === INBOX), workspace_root: "/srv/gateway/runtime/automations/auto_7f3c9a2b" });
const rows = (): OccurrenceRow[] => fixture("occurrences.json").items;
const definition = (s: AutomationSummary): AutomationDefinition => ({
  schema_version: 2,
  revision: s.revision ?? 1,
  title: s.title,
  controller: { bundle_ref: "automation@1", flow_id: "controller" },
  target: { workflow_id: "basic-agent@0.0.5:main", bundle_ref: "basic-agent@0.0.5", flow_id: "main", input_data: { prompt: "Triage my inbox" } },
  trigger: s.trigger,
  context: { mode: "independent", growing: {} },
  policy: { serial: true, misfire: "coalesce", failure: "continue", retry: { max_attempts: 3, backoff: { initial: "30s", factor: 2, max: "10m" } }, tool_approval: "auto" },
  session_id: "auto-session",
  workspace_root: s.workspace_root || "",
  created_at: "2026-09-26T00:00:00Z",
  archived_at: null,
}) as AutomationDefinition;

/** A controller in one state: only what the page reads and calls. */
function controller(summary = inbox(), over: Partial<AutomationsState> = {}) {
  const state = {
    detail: { automationId: summary.automation_id, summary, definition: definition(summary), occurrences: rows(), nextCursor: null },
    triggerSources: fixture("trigger-sources.json").items ?? [],
    busy: false,
    error: null,
    notice: "",
    emailStatus: null,
    ...over,
  };
  return {
    state,
    previewSchedule: vi.fn(),
    revise: vi.fn(),
    command: vi.fn(async () => ({})),
    discuss: vi.fn(),
    seen: vi.fn(async () => {}),
    answerWait: vi.fn(),
    loadMore: vi.fn(async () => {}),
    reportError: vi.fn(),
  } as unknown as AutomationsController;
}

const page = (ctl: AutomationsController, over: Partial<React.ComponentProps<typeof AutomationMain>> = {}) =>
  renderToStaticMarkup(
    <AutomationMain ctl={ctl} host={{ openConversation: vi.fn(), openRun: vi.fn() }} enabled onClose={() => {}} onEdit={() => {}} onEditWorkspaces={() => {}} nowMs={NOW} {...over} />,
  );
const visibleText = (html: string) => html.replace(/<[^>]+>/g, " ");

describe("the automation page: the kit's header card, this app's facts, the shared chat thread", () => {
  it("keeps Back, the title and every control: Active, Run now, Edit, Details, Archive", () => {
    const html = page(controller());
    expect(html).toContain("Back to the conversation");
    expect(html).toContain("af-auto-headcard");
    expect(html).toContain(">Inbox triage</h2>");
    expect(html).toMatch(/role="switch"[^>]*data-action="active"/);
    // Run #7 waits on the person: the one Run now / Stop button reads Stop only while a run is current.
    expect(html).toMatch(/data-action="(run_now|stop_current)"/);
    expect(html).toContain('data-action="edit"');
    expect(html).toContain('data-action="details"');
    expect(html).toContain('data-action="archive"');
    // Edit is this app's Workflow panel: the card's own form never opens here.
    expect(html).not.toContain("af-auto__revise");
    // The old page is gone: its own header, the old panel and the scroll container around them.
    expect(html).not.toContain("code-auto-header");
    expect(html).not.toContain("code-auto-main-body");
    expect(html).not.toContain("af-auto-occ");
  });

  it("the folder as a short name with open and copy, never the full path on screen; the Workspaces line and its edit", () => {
    const html = page(controller());
    const facts = /<div class="code-auto-facts"[\s\S]*?<\/div><\/div>/.exec(html)?.[0] ?? "";
    expect(visibleText(facts)).toContain("auto_7f3c9a2b");
    expect(visibleText(html)).not.toContain("/srv/gateway");
    expect(facts).toMatch(/data-action="open-folder" aria-label="Open folder"/);
    expect(facts).toMatch(/data-action="copy-path" aria-label="Copy path"/);
    // The card's own Files and Workspaces chips are not used: the facts line is the one place.
    expect(html).toContain('data-fact="trigger"');
    expect(html).not.toContain('data-fact="workspace"');
    expect(html).not.toContain('data-fact="workspaces"');
  });

  it("the runs are the shared chat thread with the per-run actions in each task's footer", () => {
    const html = page(controller());
    expect(html).toContain("pc-automation-chat");
    // The footer is one toolbar (one tab stop, the kit's roving focus): its attributes follow the data ones.
    const foot = /<div class="pc-auto-foot" data-foot="task" data-run-id="dd8f2c90[^"]*" data-run-index="6"[^>]*>([\s\S]*?)<\/div>/.exec(html)?.[1] ?? "";
    expect(foot).toContain("Run #6");
    expect(foot).toContain('data-action="open-context"');
    expect(foot).toMatch(/data-action="discuss"[^>]*aria-label="Discuss this run · Run #6"/);
    expect(foot).toMatch(/data-action="open-workspace"[^>]*aria-label="Files · Run #6"/);
    expect(foot).toMatch(/data-action="open-run"[^>]*aria-label="Open run · Run #6"/);
    expect(foot).toMatch(/data-action="open-ledger-json"[^>]*aria-label="Ledger · Run #6"/);
    // "Talk about its latest run": the composer of the shared thread.
    expect(html).toContain("pc-composer");
  });

  it("nothing open: Loading, or the gateway's refusal", () => {
    expect(page(controller(inbox(), { detail: null }))).toContain("Loading automation…");
    const refused = page(controller(inbox(), { detail: null, error: { status: 403, code: "forbidden", message: "No access." } }));
    expect(refused).toContain('role="alert"');
  });
});

describe("hidden failed runs and the \"N new\" count", () => {
  // The fixture: run #5 failed and its failure is unseen (attention.items index 5), run #2 notified.
  it("\"N new\" keeps meaning unseen, failed runs included; Show reaches an unseen failed run with its New marker", () => {
    // Whether an unseen failed run is hidden by default is the kit's rule (under review: hidden too,
    // the line then says how many of the hidden are new). The page passes the summary as served and
    // the count is the gateway's either way.
    const s = inbox();
    expect(s.attention.items.some((it) => it.index === 5)).toBe(true);
    expect(automationNewResults([s])).toBe(s.attention.unseen_count);
    const shown = page(controller(s), { showErrors: true });
    expect(shown).toContain("IMAP read timed out after 60 s");
    expect(shown).toMatch(/data-unseen="5"/);
  });

  it("a failed run already seen is hidden with its task by default, one line says so with Show", () => {
    const s = inbox();
    const seen: AutomationSummary = { ...s, attention: { ...s.attention, unseen_count: 1, items: s.attention.items.filter((it) => it.index !== 5) } };
    const html = page(controller(seen));
    expect(html).not.toContain("IMAP read timed out after 60 s");
    expect(html).toMatch(/data-errors="hidden"[\s\S]*1 failed run hidden[\s\S]*data-action="toggle-errors" aria-expanded="false"/);
    // The count does not change: what it counts (run #2's notice) is still shown.
    expect(automationNewResults([seen])).toBe(1);
    // The account's choice shows them again.
    const shown = page(controller(seen), { showErrors: true });
    expect(shown).toContain("IMAP read timed out after 60 s");
    expect(shown).toMatch(/1 failed run shown[\s\S]*aria-expanded="true"/);
  });
});

describe("per-run actions", () => {
  const row = (over: Partial<OccurrenceRow> = {}) => ({ ...rows().find((r) => r.index === 6)!, ...over });
  const actions = (props: Partial<React.ComponentProps<typeof AutomationRunActions>> = {}) =>
    renderToStaticMarkup(<AutomationRunActions row={row()} discussEnabled onDiscuss={() => {}} onBrowse={() => {}} onOpenRun={() => {}} onOpenLedger={() => {}} {...props} />);

  it("Discuss is offered once the run finished and while the automation allows it", () => {
    expect(actions()).not.toMatch(/data-action="discuss" disabled/);
    expect(actions({ row: row({ status: "running" }) })).toMatch(/data-action="discuss" disabled=""[^>]*title="Available once this run finishes\./);
    expect(actions({ discussEnabled: false })).toMatch(/data-action="discuss" disabled=""/);
  });

  it("Files only for a run the gateway serves a folder for, and only where the pane can show", () => {
    expect(actions()).toContain('data-action="open-workspace"');
    expect(actions({ row: row({ workspace_url: undefined }) })).not.toContain('data-action="open-workspace"');
    expect(actions({ onBrowse: undefined })).not.toContain('data-action="open-workspace"');
  });

  it("the Discuss dialog asks the first message, says what the fork is, and starts nothing without words", () => {
    const html = renderToStaticMarkup(<DiscussRunDialog index={6} busy={false} onClose={() => {}} onStart={async () => {}} />);
    expect(html).toContain("Discuss this run · Run #6");
    expect(html).toContain("whole history (runs 1–6)");
    expect(html).toMatch(/data-action="discuss-submit" disabled=""/);
    expect(renderToStaticMarkup(<DiscussRunDialog index={null} busy={false} onClose={() => {}} onStart={async () => {}} />)).toBe("");
  });
});

describe("the page is panel-chat's AutomationView (the runs keep most of the height: the kit's rule)", () => {
  const css = readFileSync(new URL("./workspace.css", import.meta.url), "utf8");
  it("Back starts the top row, this app's facts are part of the header, the runs are its chat", () => {
    const html = page(controller());
    expect(html).toMatch(/class="pc-automation-view code-automation-view"/);
    expect(html).toMatch(/class="pc-automation-view__start">[\s\S]*?Back to the conversation/);
    expect(html).toMatch(/class="pc-automation-view__head"[\s\S]*?af-auto-headcard[\s\S]*?code-auto-facts/);
    expect(html).toContain("pc-automation-chat");
  });
  it("no page layout of this app's own is left (the kit owns the compact row and the card over the runs)", () => {
    for (const gone of [".code-auto-top", ".code-auto-compact", ".code-auto-head", ".code-auto-main-body", ".code-auto-folder-pane"]) expect(css).not.toContain(gone);
    expect(css).toMatch(/\.code-automation-view > \.pc-automation-view__top/);
  });
});
