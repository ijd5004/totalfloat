// Trend reports for tests: one project at three data dates, with milestone
// M1, as `trend --json` gives them.

import type { TrendReport } from "../api";

type Point = TrendReport["projects"][number]["points"][number];

export function point(index: number, dataDate: string, finish: string | null, m1: string | null, moved: number | null): Point {
  return {
    source: `plant.tfdb@${String(index).repeat(10)}`,
    changeset: String(index).repeat(64),
    data_date: dataDate,
    finish,
    finish_moved_days: moved,
    finish_moved_from_first_days: null,
    not_started: 3,
    in_progress: 1,
    finished: index,
    critical: 2,
    critical_joined: index === 0 ? null : 0,
    critical_left: index === 0 ? null : 0,
    lowest_float_hours: -8 * index,
    negative_float: index,
    near_critical_hours: null,
    near_critical: null,
    milestones: [{ code: "M1", date: m1, total_float_hours: 0, achieved: false }],
  };
}

/** Three updates a week apart: the finish slips a day, then two more; M1 slips once. */
export function threeUpdates(): TrendReport {
  return {
    schema: "totalfloat.trend/1",
    projects: [
      {
        code: "PLANT",
        points: [
          point(1, "2026-01-05 08:00", "2026-02-02 17:00", "2026-01-20 17:00", null),
          point(2, "2026-01-12 08:00", "2026-02-03 17:00", "2026-01-21 17:00", 1),
          point(3, "2026-01-19 08:00", "2026-02-05 17:00", "2026-01-21 17:00", 2),
        ],
      },
    ],
    warnings: [],
  };
}

/** A plain file: one point, with no changeset. */
export function onePoint(): TrendReport {
  const only = { ...point(1, "2026-01-05 08:00", "2026-02-02 17:00", null, null), changeset: null, source: "plant.xer" };
  return { schema: "totalfloat.trend/1", projects: [{ code: "PLANT", points: [only] }], warnings: [] };
}
