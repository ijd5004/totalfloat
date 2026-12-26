import { describe, expect, it } from "vitest";

import type { Fields } from "../api";
import { detailsOf, detailsQuery, heldOf, listItem, unitsLeft } from "./details";

describe("an activity's details", () => {
  it("escapes commas and backslashes in a column name", () => {
    expect(listItem("Cost, east\\west")).toBe("Cost\\, east\\\\west");
  });

  it("asks for the joined codes column when the code types aren't known", () => {
    expect(detailsQuery("A1", null)).toEqual({ text: "A1", columns: "id,notes,codes" });
    const details = detailsOf({ id: 1, notes: "", codes: "Phase=DESIGN, Area=E1" }, null);
    expect(details).toEqual({ assigned: [], codes: [{ type: "Phase", value: "DESIGN" }, { type: "Area", value: "E1" }], udfs: [], notes: [] });
  });

  it("lists each resource once with the roles it fills, then each role with no resource", () => {
    const held = heldOf([
      { id: 1, resource: "CREW", role: "PM", budgeted_units: 16, remaining_units: 8 },
      { id: 2, resource: "CREW", role: "LEAD", budgeted_units: 8, remaining_units: null },
      { id: 3, resource: "CRANE", role: null, budgeted_units: null, remaining_units: null },
      { id: 4, resource: null, role: "PM", budgeted_units: 4, remaining_units: 4 },
      { id: 5, resource: null, role: null, budgeted_units: 1, remaining_units: 1 },
    ]);
    expect(held).toEqual([
      { kind: "resource", name: "CREW", fills: ["PM", "LEAD"], count: 2, budgeted: 24, remaining: 8 },
      { kind: "resource", name: "CRANE", fills: [], count: 1, budgeted: null, remaining: null },
      { kind: "role", name: "PM", fills: [], count: 1, budgeted: 4, remaining: 4 },
    ]);
  });

  it("puts units in words, what's left first", () => {
    expect(unitsLeft(16, 24)).toBe("16 left of 24");
    expect(unitsLeft(1 / 3, null)).toBe("0.33 left");
    expect(unitsLeft(null, 24)).toBe("24 budgeted");
    expect(unitsLeft(null, null)).toBe("no units");
  });

  it("splits notes by topic, keeping each note's own lines", () => {
    const { notes } = detailsOf({ notes: "Scope: one\ntwo\n\nRisk: three" }, null);
    expect(notes).toEqual([
      { topic: "Scope", text: "one\ntwo" },
      { topic: "Risk", text: "three" },
    ]);
  });
});

describe("the columns asked for", () => {
  const fields: Fields = {
    schema: "totalfloat.fields/1",
    activity_codes: [
      { name: "Area ", values: [] },
      { name: "Phase", values: [] },
    ],
    activity_udfs: [
      { label: "", data_type: "text" },
      { label: "Pour", data_type: "start-date" },
      { label: "Pour", data_type: "start-date" },
      { label: " Owner", data_type: "text" },
    ],
    notebook_topics: [],
  };

  it("leaves out names the query would trim or refuse, and asks for each once", () => {
    // A refused column would refuse the whole query, and every section with it.
    expect(detailsQuery("A1", fields).columns).toBe("id,notes,code:Phase,udf:Pour");
  });

  it("marks a date field, to show in the date format chosen", () => {
    expect(detailsOf({ "udf:Pour": "2026-01-05 08:00" }, fields).udfs).toEqual([{ label: "Pour", value: "2026-01-05 08:00", date: true }]);
  });
});
