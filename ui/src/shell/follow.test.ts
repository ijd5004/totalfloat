import { describe, expect, it } from "vitest";
import type { ServerEvent } from "../api";
import { eventLoads, pointOf } from "./follow";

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

  it("leaves the branch shown moving to the view event that follows", () => {
    expect(eventLoads(branch("moved", "main", "c2"), pointOf("main", "c1"), "main")).toBe(false);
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
