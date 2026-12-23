import { describe, expect, it } from "vitest";

import {
  addNote,
  assignResource,
  assignRole,
  clearCode,
  clearUdf,
  deleteNote,
  detailKey,
  isDetailKey,
  setCode,
  setNote,
  setUdf,
  setUnits,
  unassignResource,
  unassignRole,
  unitsOf,
} from "./detailEdits";

const A1 = { id: 101, code: "A1", project: 1 };

describe("detail edits as the pending-edits flow takes them", () => {
  it("assign, set units on and unassign a resource, each one command", () => {
    expect(assignResource(A1, " CREW ", 40)).toEqual({
      key: "detail:101:resource:CREW",
      edit: { op: "assign_resource", activity: "A1", resource: "CREW", units: 40 },
      words: "A1: CREW assigned, 40 units",
      project: 1,
    });
    expect(assignResource(A1, "CREW", null).edit).toEqual({ op: "assign_resource", activity: "A1", resource: "CREW" });
    expect(setUnits(A1, "CREW", 24)).toEqual({
      key: "detail:101:units:CREW",
      edit: { op: "set_assignment_units", activity: "A1", resource: "CREW", remaining_units: 24 },
      words: "A1: CREW remaining units set to 24",
      project: 1,
    });
    // Unassigning waits under the assignment's key, in place of an assign.
    expect(unassignResource(A1, "CREW")).toMatchObject({ key: "detail:101:resource:CREW", edit: { op: "unassign_resource", activity: "A1", resource: "CREW" } });
  });

  it("assign and unassign a role", () => {
    expect(assignRole(A1, "ENG", 8)).toMatchObject({ key: "detail:101:role:ENG", edit: { op: "assign_role", activity: "A1", role: "ENG", units: 8 }, words: "A1: role ENG assigned, 8 units" });
    expect(unassignRole(A1, "ENG")).toMatchObject({ key: "detail:101:role:ENG", edit: { op: "unassign_role", activity: "A1", role: "ENG" }, words: "A1: role ENG unassigned" });
  });

  it("set and clear a code and a user field under one key each", () => {
    expect(setCode(A1, "Phase", "BUILD")).toMatchObject({ key: "detail:101:code:Phase", edit: { op: "set_code", activity: "A1", code_type: "Phase", value: "BUILD" } });
    expect(clearCode(A1, "Phase")).toMatchObject({ key: "detail:101:code:Phase", edit: { op: "clear_code", activity: "A1", code_type: "Phase" }, words: "A1: Phase cleared" });
    expect(setUdf(A1, "Risk", "12.5")).toMatchObject({ key: "detail:101:udf:Risk", edit: { op: "set_udf", activity: "A1", field: "Risk", value: "12.5" } });
    expect(clearUdf(A1, "Risk")).toMatchObject({ key: "detail:101:udf:Risk", edit: { op: "clear_udf", activity: "A1", field: "Risk" } });
  });

  it("add, change and delete a note under its topic", () => {
    expect(addNote(A1, " Basis ", "Line one\nLine two")).toMatchObject({
      key: "detail:101:note:Basis",
      edit: { op: "add_note", activity: "A1", topic: "Basis", text: "Line one\nLine two" },
      words: "A1: note added under Basis",
    });
    expect(setNote(A1, "Basis", "New")).toMatchObject({ key: "detail:101:note:Basis", edit: { op: "set_note", activity: "A1", topic: "Basis", text: "New" } });
    expect(deleteNote(A1, "Basis")).toMatchObject({ key: "detail:101:note:Basis", edit: { op: "delete_note", activity: "A1", topic: "Basis" } });
  });

  it("names no project when the row has none", () => {
    expect(setCode({ id: 2, code: "A2" }, "Phase", "X")).not.toHaveProperty("project");
  });

  it("tell detail edits from others by key", () => {
    expect(isDetailKey(detailKey(1, "note", "Basis"))).toBe(true);
    expect(isDetailKey("link:12")).toBe(false);
  });

  it("read units as a number, none, or a problem", () => {
    expect(unitsOf(" 40 ")).toBe(40);
    expect(unitsOf("2.5")).toBe(2.5);
    expect(unitsOf("")).toBeNull();
    expect(unitsOf("forty")).toMatchObject({ message: '"forty" isn\'t a number of units' });
    expect(unitsOf("-1")).toMatchObject({ hint: "type a number such as 40, or leave it empty" });
  });
});
