import { describe, expect, it } from "vitest";

import type { EditReport, Summary } from "../api";
import editReport from "../api/golden/edit-1.json";
import { golden } from "../api/schemas/golden";
import { inspectOf } from "../api/testing";
import { sample } from "../edit/fixture";
import { movedText, outlookOf } from "./outlook";

const SUMMARY = {
  ...golden["summary-1"],
  inspect: inspectOf("plant.tfdb", [
    { id: 7, short_name: "P", name: "Plant", data_date: "2026-01-05 08:00", finish: "2026-01-09 17:00", activities: 3 },
  ]),
} as Summary;

describe("the title block's finish and float", () => {
  it("shows the lowest total float of unfinished work, in days of its calendar", () => {
    const rows = sample({ total_float_hours: [16, -8, 0], hours_per_day: [8, 8, 8], status: ["not-started", "completed", "in-progress"] });
    // A2 is finished, so its float doesn't count.
    expect(outlookOf(rows, SUMMARY, null)).toEqual({ float: "0d" });
    expect(outlookOf(sample({ total_float_hours: [16, -8, 0], hours_per_day: [8, 8, 8] }), SUMMARY, null).float).toBe("−1d");
    expect(outlookOf(null, SUMMARY, null)).toEqual({ float: null });
  });

  /** The golden edit report, its first project made project 7's with `change`. */
  function previewOf(change: Record<string, unknown>): EditReport {
    const report = editReport as unknown as EditReport;
    const template = report.projects[0];
    if (!template) throw new Error("the golden edit report has no project");
    return {
      ...report,
      projects: [{ ...template, id: 7, previous_finish: "2026-01-09 17:00", scheduled_finish: "2026-01-13 17:00", ...change }],
    } as EditReport;
  }

  it("with edits waiting, gives the finish they give, how far it moves, and the float they leave", () => {
    const rows = sample({ total_float_hours: [16, 0, 0], hours_per_day: [8, 8, 8] });
    const preview = previewOf({ lowest_float: { hours: -32, activity: "A2", hours_per_day: 8 }, previous_lowest_float: { hours: 0, activity: "A2", hours_per_day: 8 } });
    expect(outlookOf(rows, SUMMARY, preview)).toEqual({
      float: "0d",
      pending: { finish: "2026-01-13 17:00", moved: "+4d", float: "−4d", lower: true },
    });
  });

  it("gives the float the preview gives when more floats change than it lists", () => {
    const rows = sample({ total_float_hours: [16, 0, 0], hours_per_day: [8, 8, 8] });
    // 30 changed, one listed, and the one listed isn't the lowest.
    const preview = previewOf({
      changed_dates_or_float: 30,
      changes: { by_field: {}, starts_at: [], starts_at_total: 0, activities: [{ code: "A2", name: "Name A2", fields: [{ field: "total_float", from: "0h", to: "8h" }] }] },
      lowest_float: { hours: -16, activity: "A29", hours_per_day: 8 },
    });
    expect(outlookOf(rows, SUMMARY, preview).pending).toEqual({ finish: "2026-01-13 17:00", moved: "+4d", float: "−2d", lower: true });
  });

  it("gives the float of an activity the edits add, in days of its own calendar", () => {
    const rows = sample({ total_float_hours: [16, 0, 0], hours_per_day: [8, 8, 8] });
    // X1 isn't in the rows yet; its days are 10 hours.
    const preview = previewOf({ added: ["X1"], lowest_float: { hours: -20, activity: "X1", hours_per_day: 10 } });
    expect(outlookOf(rows, SUMMARY, preview).pending?.float).toBe("−2d");
    // With no unfinished work left with a float, none is given.
    expect(outlookOf(rows, SUMMARY, previewOf({ lowest_float: null })).pending?.float).toBeNull();
  });

  it("says a move in calendar days, or hours within a day", () => {
    expect(movedText("2026-01-09 17:00", "2026-01-13 17:00")).toBe("+4d");
    expect(movedText("2026-01-09 17:00", "2026-01-09 09:00")).toBe("−8h");
    expect(movedText("2026-01-09 17:00", "2026-01-09 17:00")).toBeNull();
    expect(movedText(null, "2026-01-09 17:00")).toBeNull();
  });
});
