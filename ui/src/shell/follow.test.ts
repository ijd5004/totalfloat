import { describe, expect, it } from "vitest";
import type { ServerEvent } from "../api";
import { Following, eventLoads, pointOf } from "./follow";

const view = (branch: string | null, head: string | null): ServerEvent => ({
  schema: "totalfloat.event/1",
  event: "view",
  label: "plan.tfdb",
  branch,
  head,
});

const branch = (change: "created" | "moved" | "deleted", name: string, head: string | null): ServerEvent => ({
  schema: "totalfloat.event/1",
  event: "branch",
  change,
  name,
  head,
  from: "c0",
});

describe("pointOf", () => {
  it("keys a branch and head together, and nothing without a head", () => {
    expect(pointOf("main", "c1")).toBe(pointOf("main", "c1"));
    expect(pointOf("main", "c1")).not.toBe(pointOf("alt", "c1"));
    expect(pointOf(null, "c1")).not.toBe(pointOf("main", "c1"));
    expect(pointOf("main", null)).toBeNull();
    expect(pointOf("main", undefined)).toBeNull();
  });
});

describe("eventLoads", () => {
  it("skips a view of the point already fetched or shown", () => {
    expect(eventLoads(view("main", "c1"), pointOf("main", "c1"), "main")).toBe(false);
  });

  it("loads a view of another head, or the same head on another branch", () => {
    expect(eventLoads(view("main", "c2"), pointOf("main", "c1"), "main")).toBe(true);
    expect(eventLoads(view("alt", "c1"), pointOf("main", "c1"), "main")).toBe(true);
    expect(eventLoads(view(null, "c1"), pointOf("main", "c1"), "main")).toBe(true);
  });

  it("loads any view while the point shown isn't known", () => {
    expect(eventLoads(view("main", "c1"), null, "main")).toBe(true);
    expect(eventLoads(view("main", null), null, "main")).toBe(true);
  });

  it("skips the branch shown moving to the point already fetched, and loads it moving to another", () => {
    expect(eventLoads(branch("moved", "main", "c2"), pointOf("main", "c2"), "main")).toBe(false);
    expect(eventLoads(branch("moved", "main", "c2"), pointOf("main", "c1"), "main")).toBe(true);
    expect(eventLoads(branch("moved", "main", "c2"), null, "main")).toBe(true);
  });

  it("loads another branch moving, and any branch made or dropped, for the picker", () => {
    expect(eventLoads(branch("moved", "alt", "c2"), pointOf("main", "c1"), "main")).toBe(true);
    expect(eventLoads(branch("created", "main", "c1"), pointOf("main", "c1"), "main")).toBe(true);
    expect(eventLoads(branch("deleted", "alt", null), pointOf("main", "c1"), "main")).toBe(true);
    expect(eventLoads(branch("moved", "main", "c2"), pointOf(null, "c1"), null)).toBe(true);
  });

  it("loads nothing for a changeset or proposal", () => {
    const changeset = {
      schema: "totalfloat.event/1",
      event: "changeset",
      branch: "main",
      changeset: {
        id: "c2",
        short_id: "c2",
        parent: "c1",
        kind: "edit",
        state: "accepted",
        author: "a",
        author_kind: "human",
        message: "",
        created: "2026-01-01T00:00:00Z",
        summary: "",
      },
    } as ServerEvent;
    expect(eventLoads(changeset, pointOf("main", "c1"), "main")).toBe(false);
  });
});

/** Following a page that has shown main at c1. */
function showing(): Following {
  const following = new Following();
  following.started(null);
  following.finished(true, "main", "c1");
  return following;
}

describe("Following", () => {
  it("loads once for an edit the page recorded, whose notice comes while it loads", () => {
    const following = showing();
    const { point, waits } = following.after("c2");
    expect(waits).toBe(false);
    expect(point).toBe(pointOf("main", "c2"));
    following.started(point);
    expect(following.heard(view("main", "c2")).load).toBe(false);
    expect(following.finished(true, "main", "c2")).toBe(false);
    // Shown now, so a late notice of it is skipped too.
    expect(following.heard(view("main", "c2")).load).toBe(false);
  });

  it("loads again when the load shows another point than a notice it skipped", () => {
    const following = showing();
    following.started(following.after("c2").point);
    expect(following.heard(view("main", "c2")).load).toBe(false);
    // The server was on another branch at c2: the notice wasn't met.
    expect(following.finished(true, "alt", "c2")).toBe(true);
  });

  it("loads again once when a load fails after a notice was skipped for it", () => {
    const following = showing();
    following.started(following.after("c2").point);
    following.heard(view("main", "c2"));
    expect(following.finished(false, null, null)).toBe(true);
    following.started(null);
    expect(following.finished(false, null, null)).toBe(false);
    // Nothing is known after a failure, so the next notice loads.
    expect(following.heard(view("main", "c2")).load).toBe(true);
  });

  it("waits for a load still out for the point an edit answered with", () => {
    const following = showing();
    const heard = following.heard(view("main", "c2"));
    expect(heard).toEqual({ load: true, point: pointOf("main", "c2") });
    following.started(heard.point);
    expect(following.after("c2").waits).toBe(true);
    expect(following.after("c3").waits).toBe(false);
  });

  it("starts a load after an edit when the one for its point has finished", () => {
    const following = showing();
    // The page shows main at c1, and the answer names c1: the server may
    // show another branch at c1, so it's fetched again.
    expect(following.after("c1").waits).toBe(false);
  });

  it("loads when the branch shown moves to a head no load is for, and skips its view notice", () => {
    const following = showing();
    const heard = following.heard(branch("moved", "main", "c2"));
    expect(heard).toEqual({ load: true, point: pointOf("main", "c2") });
    following.started(heard.point);
    expect(following.heard(view("main", "c2")).load).toBe(false);
    expect(following.finished(true, "main", "c2")).toBe(false);
  });

  it("skips the branch shown moving to the head an edit's load is for", () => {
    const following = showing();
    following.started(following.after("c2").point);
    expect(following.heard(branch("moved", "main", "c2")).load).toBe(false);
    expect(following.finished(true, "main", "c2")).toBe(false);
  });

  it("loads when the branch shown moves though no view notice follows", () => {
    // The server showed alt and went back to main between two looks of the
    // feed, so the page that loaded alt hears only that alt moved.
    const following = new Following();
    following.started(null);
    following.finished(true, "alt", "c1");
    expect(following.heard(branch("moved", "alt", "c2")).load).toBe(true);
  });

  it("loads again when the load an edit waited for fails", () => {
    const following = showing();
    const heard = following.heard(view("main", "c2"));
    following.started(heard.point);
    expect(following.after("c2").waits).toBe(true);
    expect(following.finished(false, null, null)).toBe(true);
  });

  it("loads again when the load an edit waited for shows another point", () => {
    const following = showing();
    following.started(following.heard(view("main", "c2")).point);
    expect(following.after("c2").waits).toBe(true);
    expect(following.finished(true, "alt", "c2")).toBe(true);
  });

  it("holds when the load an edit waited for shows its point", () => {
    const following = showing();
    following.started(following.heard(view("main", "c2")).point);
    expect(following.after("c2").waits).toBe(true);
    expect(following.finished(true, "main", "c2")).toBe(false);
  });
});
