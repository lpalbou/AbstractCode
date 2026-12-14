import { useMemo } from "react";
import { useStoredShowErrors } from "@abstractframework/panel-chat";
import { normalizeSpeculationValue } from "@abstractframework/ui-kit";
import { DEFAULT_PREFERENCES, type RunPreferences } from "./settings_panel";
import { normalizeStreamReplies } from "./stream_replies";
import { legacyToolPreferences } from "./tool_layers";

export function preferencesKey(identity: string): string {
  return `abstractcode.workspace.v2:${identity}`;
}

/** Parse the saved run preferences. Anything unreadable falls back to the
 * defaults (a fresh browser uses the gateway default workflow). */
export function parsePreferences(raw: string | null): RunPreferences {
  try {
    // "showAllWorkflows" (the removed toolbar switch) is dropped: the gateway decides what the picker lists.
    // The pre-0033 tool fields (Permissions tier, tool picker) are kept aside as `legacyTools` until
    // their one-time migration into the kit's tool layer (tool_layers.ts); the layer itself is not
    // stored here (the kit's tool layer store keeps it).
    const { showAllWorkflows: _removed, tools, toolsCustomized, permissions, toolLayer: _layer, legacyTools: kept, ...saved } = JSON.parse(raw || "{}");
    const legacy = legacyToolPreferences({ tools, toolsCustomized, permissions }) ?? (kept && typeof kept === "object" ? kept : null);
    const workflow =
      typeof saved.workflow === "string" && saved.workflow.trim()
        ? saved.workflow.trim()
        : DEFAULT_PREFERENCES.workflow;
    return {
      ...DEFAULT_PREFERENCES,
      ...saved,
      workflow,
      speculation: normalizeSpeculationValue(saved.speculation),
      streamReplies: normalizeStreamReplies(saved.streamReplies),
      toolLayer: {},
      ...(legacy ? { legacyTools: legacy } : {}),
    };
  } catch {
    return DEFAULT_PREFERENCES;
  }
}

export function readPreferences(identity: string): RunPreferences {
  try {
    return parsePreferences(localStorage.getItem(preferencesKey(identity)));
  } catch {
    return DEFAULT_PREFERENCES;
  }
}

export function writePreferences(identity: string, value: RunPreferences): void {
  // Round 14: "workflow" is written only while it holds a choice of this browser (a gateway
  // older than 0.13.1); the gateway default is the absence of the key, so the one-time move of
  // the choice to the account (account_preferences.ts) removes it from this browser.
  const { workflow, toolLayer: _layer, ...rest } = value;
  const stored = workflow && workflow !== "@default" ? { ...rest, workflow } : rest;
  try {
    localStorage.setItem(preferencesKey(identity), JSON.stringify(stored));
  } catch {
    /* In-memory settings remain usable. */
  }
}

/**
 * Earlier errors in the chats (the main conversation and the automation page): shown or hidden,
 * one choice per account in this browser, hidden by default (operator 2026-12-13: "by default, we
 * should hide the errors with a toggle to show/hide them"). A view choice, not a run setting: kept
 * apart from the run preferences above, which also describe an automation's definition. Stored by
 * panel-chat's `useStoredShowErrors` under this key.
 */
export function chatViewKey(identity: string): string {
  return `abstractcode.chat_view.v1:${identity}`;
}

/**
 * Web 0.18.0 stored the choice as `{"showErrors":true}`; panel-chat stores "1" under the same key.
 * Rewritten once, so the choice carries over (anything else unreadable is the default, hidden).
 */
export function migrateShowErrors(key: string, storage: Pick<Storage, "getItem" | "setItem" | "removeItem"> | null = typeof localStorage === "undefined" ? null : localStorage): void {
  try {
    const raw = storage?.getItem(key);
    if (!raw || raw === "1" || !raw.startsWith("{")) return;
    const saved: unknown = JSON.parse(raw);
    if (saved && typeof saved === "object" && (saved as { showErrors?: unknown }).showErrors === true) storage?.setItem(key, "1");
    else storage?.removeItem(key);
  } catch {
    try {
      storage?.removeItem(key);
    } catch {
      /* blocked storage: the default applies */
    }
  }
}

/** The signed-in account's choice, to spread on a chat (`{ showErrors, onShowErrorsChange }`); none signed in: for the page view. */
export function useAccountShowErrors(identity: string): { showErrors: boolean; onShowErrorsChange: (show: boolean) => void } {
  const key = identity ? chatViewKey(identity) : "";
  // Before the kit reads the key (hooks run in order).
  useMemo(() => key && migrateShowErrors(key), [key]);
  return useStoredShowErrors(key || null);
}
