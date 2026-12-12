// The order of the first reads (WEB-LOAD 2026-12-12): the reads nothing on screen waits for go once
// the workspace is ready, failed, or its gate was closed; never before the start set has landed.
import { describe, expect, it } from "vitest";
import { backgroundOwner, backgroundReadsAllowed, createLatch, labelReadsAtOnce } from "./background_reads";

const ME = "me";

describe("backgroundReadsAllowed", () => {
  it("waits while the gate waits; goes once ready, failed, or the gate is closed", () => {
    expect(backgroundReadsAllowed({ identity: "", listed: false, readiness: "signed-out", gateShown: false })).toBe(false);
    // The start set has not landed: even with the gate closed (Continue anyway), the start set's own
    // reads keep the connections.
    expect(backgroundReadsAllowed({ identity: ME, listed: false, readiness: "waiting", gateShown: false })).toBe(false);
    expect(backgroundReadsAllowed({ identity: ME, listed: true, readiness: "waiting", gateShown: true })).toBe(false);
    expect(backgroundReadsAllowed({ identity: ME, listed: true, readiness: "ready", gateShown: false })).toBe(true);
    expect(backgroundReadsAllowed({ identity: ME, listed: true, readiness: "failed", gateShown: true })).toBe(true);
    // A later wait (the gate latched or closed) does not hold them.
    expect(backgroundReadsAllowed({ identity: ME, listed: true, readiness: "waiting", gateShown: false })).toBe(true);
  });

});

describe("createLatch", () => {
  it("holds waiters until opened; an open latch lets them through at once; closing holds new ones", async () => {
    const latch = createLatch();
    const seen: string[] = [];
    void latch.wait().then(() => seen.push("first"));
    await Promise.resolve();
    expect(seen).toEqual([]);
    latch.open();
    await Promise.resolve();
    expect(seen).toEqual(["first"]);
    await latch.wait();
    latch.close();
    expect(latch.isOpen).toBe(false);
    let late = false;
    void latch.wait().then(() => (late = true));
    await Promise.resolve();
    expect(late).toBe(false);
    latch.open();
    await Promise.resolve();
    expect(late).toBe(true);
  });
});

describe("backgroundOwner (review 2026-12-12, item 4)", () => {
  it("is set when allowed, kept while listed, forgotten when signed out or emptied; the same account signing in again waits", () => {
    let owner = "";
    owner = backgroundOwner(owner, { identity: ME, listed: true, allowed: false });
    expect(owner).toBe("");
    owner = backgroundOwner(owner, { identity: ME, listed: true, allowed: true });
    expect(owner).toBe(ME);
    // A later wait (allowed false again, the gate latched or not) keeps it for this sign-in.
    expect(backgroundOwner(owner, { identity: ME, listed: true, allowed: false })).toBe(ME);
    // Signed out, then in again as the same account: nothing until that sign-in is allowed.
    owner = backgroundOwner(owner, { identity: "", listed: false, allowed: false });
    expect(owner).toBe("");
    expect(backgroundOwner(owner, { identity: ME, listed: false, allowed: false })).toBe("");
    expect(backgroundOwner(owner, { identity: ME, listed: true, allowed: false })).toBe("");
    // The catalog emptied for a new sign-in without a sign-out in between.
    expect(backgroundOwner(ME, { identity: ME, listed: false, allowed: false })).toBe("");
    expect(backgroundOwner(ME, { identity: "other", listed: true, allowed: false })).toBe("");
  });
});

describe("labelReadsAtOnce (item 6)", () => {
  it("two while the wait screen is up, four once it has gone", () => {
    expect(labelReadsAtOnce(false)).toBe(2);
    expect(labelReadsAtOnce(true)).toBe(4);
  });
});
