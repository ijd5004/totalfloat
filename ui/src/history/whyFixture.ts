// A finish attribution for tests: progress and a duration moved the finish
// later, logic moved it earlier, and the later update's own calculation is
// 8 hours past the last step.

import type { Attribution } from "../api";

type Step = Attribution["projects"][number]["steps"][number];

const step = (kind: Step["kind"], edits: number, date: string, moved: number, ranking?: Step["ranking"]): Step => ({
  kind,
  edits,
  finish: { date, moved_hours: moved },
  milestones: [],
  ...(ranking ? { ranking } : {}),
});

/** The report, ranked or not: ranking lists A2 and a link into A3 under Durations. */
export function attribution(ranked = false): Attribution {
  const ranking: Step["ranking"] = ranked
    ? {
        note: "Withheld effects can overlap and need not add up to the step's movement.",
        measured: 2,
        unmeasured: 0,
        shown: [
          { subject: { kind: "activity", activity: "A2" }, finish_hours: 16, milestones: [] },
          {
            subject: { kind: "relationship", predecessor: "A1", successor: "A3", link_type: "FS" },
            finish_hours: 0,
            milestones: [],
          },
        ],
      }
    : undefined;
  return {
    schema: "totalfloat.attribution/1",
    projects: [
      {
        code: "rel-fs-positive",
        finish: {
          stored_from: "2026-01-13 17:00",
          stored_to: "2026-01-16 17:00",
          calculated_from: "2026-01-13 17:00",
          calculated_to: "2026-01-16 17:00",
          replayed: "2026-01-15 17:00",
          total_hours: 16,
          residual_hours: 8,
        },
        milestones: [],
        steps: [
          step("progress", 2, "2026-01-14 17:00", 8, ranking ? { ...ranking, measured: 0, shown: [] } : undefined),
          step("calendars", 0, "2026-01-14 17:00", 0),
          step("activities", 0, "2026-01-14 17:00", 0),
          step("logic", 1, "2026-01-13 17:00", -8, ranking ? { ...ranking, measured: 0, shown: [] } : undefined),
          step("durations", 1, "2026-01-15 17:00", 16, ranking),
          step("constraints", 0, "2026-01-15 17:00", 0),
          step("other", 0, "2026-01-15 17:00", 0),
        ],
        not_carried: [{ kind: "calendar", name: "Night shift", reason: "it is only in the earlier file" }],
      },
    ],
    unmatched_from: [],
    unmatched_to: [],
  };
}
