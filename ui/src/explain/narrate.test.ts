import { describe, expect, it } from "vitest";

import type { ExplainStep, Explanation, Rows } from "../api";
import report from "./e1040.fixture.json";
import { type Stop, because, chainsTold, days, listWords, narrate, readable, warningWords } from "./narrate";
import { type DateFormat, showDates } from "../dates";
import { chainOf } from "../inspector/Why";

// With times, so the steps say the hour each date falls at.
const WITH_TIMES: DateFormat = { style: "dd mmm yy", time: true };
showDates(WITH_TIMES);

// The demo plant's activities the chain names, by task_id.
const ACTIVITIES: [number, string, string][] = [
  [6, "C1020", "Mass excavation"],
  [8, "C1040", "Pour basin foundations"],
  [9, "C1050", "Cure foundations"],
  [12, "S1010", "Erect clarifier walls"],
  [17, "E1010", "Install pumps"],
  [18, "E1020", "Process piping"],
  [20, "E1040", "Terminate and test"],
];
const rows = { id: ACTIVITIES.map((a) => a[0]), code: ACTIVITIES.map((a) => a[1]), name: ACTIVITIES.map((a) => a[2]) } as unknown as Rows;
const index = new Map(ACTIVITIES.map((a, i) => [a[0], i]));

describe("an explanation in a scheduler's words", () => {
  const told = narrate(report as Explanation, 0, rows, index);

  it("asks the question the panel answers", () => {
    expect(told.question).toBe("Why does E1040 start on 25 Jun 26?");
  });

  it("makes one numbered stop per activity, back to where the chain starts", () => {
    expect(told.stops.map((s: Stop) => `${s.n} ${s.code}`)).toEqual([
      "1 E1040",
      "2 E1020",
      "3 E1010",
      "4 S1010",
      "5 C1050",
      "6 C1040",
      "7 C1020",
    ]);
  });

  it("says why each activity is where it is, plainly", () => {
    const why = told.stops.map((s: Stop) => s.why);
    expect(why[0]).toBe("It can't finish until 2 days after E1020 Process piping finishes. Its start follows from that and its duration.");
    expect(why[1]).toBe("It can't start until 5 days after E1010 Install pumps starts.");
    expect(why[2]).toBe("It can't start until S1010 Erect clarifier walls finishes.");
    expect(why[6]).toBe("Its work can't start before the data date.");
    expect(told.stops[0]?.date).toBe("Finishes 08 Jul 26 17:00");
    expect(told.stops[6]?.date).toBe("Starts 23 Mar 26 08:00");
  });

  it("collects the relationships it runs along, for the Gantt", () => {
    expect(told.relationships.size).toBe(6);
  });
});

describe("plain words", () => {
  it("read dates in the format chosen, with the time where it's shown and asked for", () => {
    expect(readable("2026-06-25 08:00")).toBe("25 Jun 26 08:00");
    expect(readable("2026-06-25 08:00", false)).toBe("25 Jun 26");
    expect(readable(null)).toBe("no date");
    showDates({ style: "yyyy-mm-dd", time: false });
    expect(readable("2026-06-25 08:00")).toBe("2026-06-25");
    showDates(WITH_TIMES);
  });

  it("say days as people do", () => {
    expect(days(1)).toBe("1 day");
    expect(days(0.5)).toBe("half a day");
    expect(days(2)).toBe("2 days");
    expect(days(0.125)).toBe("0.13 days");
  });

  it("put each kind of cause in words, forward and backward", () => {
    const other = (id: number) => `A${id}`;
    const step = (field: string, cause: object) => ({ activity: 1, code: "A1", field, date: null, text: "", cause }) as never;
    expect(because(step("early_start", { kind: "relationship", from: 2, link: "FS", lag_hours: 16, lag_days: 2 }), other)).toBe(
      "It can't start until 2 days after A2 finishes.",
    );
    expect(because(step("early_start", { kind: "relationship", from: 2, link: "FS", lag_hours: -8, lag_days: -1 }), other)).toBe(
      "It can't start until 1 day before A2 finishes.",
    );
    expect(because(step("late_finish", { kind: "relationship", from: 3, link: "FS", lag_hours: 0 }), other)).toBe(
      "It must finish before A3 starts.",
    );
    expect(because(step("early_start", { kind: "constraint", constraint: "start-on-or-after", date: "2026-01-15 08:00" }), other)).toBe(
      "It can't start before 15 Jan 26 08:00.",
    );
    // Toward a successor, a negative lag lets it run past the successor's date.
    expect(
      because(step("late_finish", { kind: "relationship", from: 2, from_role: "successor", link: "FS", lag_hours: -1, lag_days: -0.125 }), other),
    ).toBe("It can finish no later than 0.13 days after A2 starts.");
    expect(
      because(step("late_finish", { kind: "relationship", from: 2, from_role: "successor", link: "FS", lag_hours: 8, lag_days: 1 }), other),
    ).toBe("It must finish 1 day before A2 starts.");
    // An early date pushed as late as possible is bounded by its successor.
    expect(
      because(
        step("early_start", { kind: "relationship", from: 2, from_role: "successor", as_late_as_possible: true, link: "FS", lag_hours: 8, lag_days: 1 }),
        other,
      ),
    ).toBe("Set as late as possible: It must finish 1 day before A2 starts.");
    expect(because(step("late_finish", { kind: "project-finish" }), other)).toBe(
      "Nothing after it holds it sooner, so the project's finish sets it.",
    );
    expect(because(step("late_finish", { kind: "opened-projects-finish" }), other)).toBe(
      "Nothing after it holds it sooner, so the latest finish of the projects open with it sets it.",
    );
  });
});

// `explain leveling.xer A2 --level --json`, the synthetic fixture's report.
const LEVELED = {
  schema: "totalfloat.explain/1",
  file: "leveling.xer",
  project: 1,
  activity: { id: 103, code: "A2" },
  field: "leveled",
  leveling: "resource_limited",
  total_float_hours: null,
  chains: [
    {
      field: "leveled_start",
      date: "2026-01-08 08:00",
      origin: "resource-limit",
      total_steps: 1,
      steps: [
        {
          activity: 103,
          code: "A2",
          field: "leveled_start",
          hours_per_day: 8,
          date: "2026-01-08 08:00",
          text: "",
          cause: { kind: "resource-limit", resource: "CREW", day: "2026-01-07", using: ["A1"] },
        },
      ],
    },
    {
      field: "leveled_finish",
      date: "2026-01-12 17:00",
      origin: "resource-limit",
      total_steps: 2,
      steps: [
        {
          activity: 103,
          code: "A2",
          field: "leveled_finish",
          hours_per_day: 8,
          date: "2026-01-12 17:00",
          text: "",
          cause: { kind: "duration", from_field: "leveled_start" },
        },
        {
          activity: 103,
          code: "A2",
          field: "leveled_start",
          hours_per_day: 8,
          date: "2026-01-08 08:00",
          text: "",
          cause: { kind: "resource-limit", resource: "CREW", day: "2026-01-07", using: ["A1"] },
        },
      ],
    },
  ],
  calendar_warnings: [
    { resource: "CREW", activity_calendar: "Synthetic six-day week", resource_calendar: "Synthetic workweek", first_day: "2026-01-10" },
  ],
} as unknown as Explanation;

describe("a leveled explanation", () => {
  const leveledRows = {
    id: [102, 103],
    project: [1, 1],
    code: ["A1", "A2"],
    name: ["Excavate", "Pour"],
  } as unknown as Rows;
  const leveledIndex = new Map([
    [102, 0],
    [103, 1],
  ]);

  it("tells the finish's chain once, as it runs back through the start's", () => {
    expect(chainsTold(LEVELED)).toEqual([1]);
    expect(chainsTold(report as Explanation)).toEqual([0]);
  });

  it("names the resource that held it back and the activity using it", () => {
    const told = narrate(LEVELED, 1, leveledRows, leveledIndex);
    expect(told.question).toBe("Why does A2 finish on 12 Jan 26 after leveling?");
    expect(told.stops).toHaveLength(1);
    expect(told.stops[0]?.date).toBe("Leveled start 08 Jan 26 08:00");
    expect(told.stops[0]?.why).toBe(
      "It waits for resource CREW: starting any earlier would put CREW over its limit on 07 Jan 26, when A1 Excavate is using it. Its leveled finish follows from that and its duration.",
    );
  });

  it("says when time-limited leveling put it over a limit at its latest start", () => {
    const step = { activity: 1, code: "A1", field: "leveled_start", date: null, text: "", cause: { kind: "late-start-reached", resource: "CREW", day: "2026-01-05" } } as never;
    expect(because(step, String)).toBe(
      "It found no room for its work up to its latest start, so time-limited leveling placed it anyway, with CREW over its limit on 05 Jan 26.",
    );
  });

  it("lists the work using a resource, and the days it skips", () => {
    expect(listWords(["A1"])).toBe("A1");
    expect(listWords(["A1", "A2"])).toBe("A1 and A2");
    expect(listWords(["A1", "A2", "A3"])).toBe("A1, A2 and A3");
    expect(listWords(["A1", "A2", "A3", "A4", "A5"])).toBe("A1, A2, A3 and 2 more");
    const [warning] = LEVELED.calendar_warnings ?? [];
    expect(warning && warningWords(warning)).toBe(
      "From 10 Jan 26, its work skips days its calendar Synthetic six-day week works and CREW's calendar Synthetic workweek doesn't.",
    );
  });
});

describe("leveled late dates (TF-043, items 23 to 27)", () => {
  const late = (field: string, date: string, cause: Record<string, unknown>) => ({
    activity: 103,
    code: "A2",
    field,
    hours_per_day: 8,
    date,
    text: "",
    cause,
  });
  const lateFinish = late("leveled_late_finish", "2026-01-12 17:00", { kind: "project-finish" });
  const lateStart = late("leveled_late_start", "2026-01-08 08:00", { kind: "duration", from_field: "leveled_late_finish" });
  const FOUR = {
    ...LEVELED,
    chains: [
      ...LEVELED.chains,
      { field: "leveled_late_start", date: "2026-01-08 08:00", origin: "project-finish", total_steps: 2, steps: [lateStart, lateFinish] },
      { field: "leveled_late_finish", date: "2026-01-12 17:00", origin: "project-finish", total_steps: 1, steps: [lateFinish] },
    ],
  } as unknown as Explanation;

  it("tells each chain once: the finish's and the late start's", () => {
    expect(chainsTold(FOUR)).toEqual([1, 2]);
  });

  it("names the hand-off behind a late finish", () => {
    const step = late("leveled_late_finish", "2026-01-07 17:00", {
      kind: "resource-link",
      from: 104,
      from_field: "leveled_late_start",
      from_role: "successor",
      resource: "CREW",
      lag_hours: 0,
    }) as unknown as ExplainStep;
    expect(because(step, () => "A3")).toBe("It hands CREW on to A3, so it must finish before A3 starts.");
  });

  it("records the resource link a chain runs along, for the Gantt", () => {
    const report = {
      ...LEVELED,
      chains: [
        {
          field: "leveled_late_finish",
          date: "2026-01-07 17:00",
          origin: "project-finish",
          total_steps: 2,
          steps: [
            late("leveled_late_finish", "2026-01-07 17:00", { kind: "resource-link", from: 104, from_role: "successor", resource: "CREW", lag_hours: 0 }),
            { ...late("leveled_late_start", "2026-01-08 08:00", { kind: "project-finish" }), activity: 104, code: "A3" },
          ],
        },
      ],
    } as unknown as Explanation;
    const rows = { id: [103, 104], code: ["A2", "A3"], name: ["", ""] } as unknown as Rows;
    const told = narrate(report, 0, rows, new Map([[103, 0], [104, 1]]));
    expect([...told.handOffs].sort()).toEqual(["103>104", "104>103"]);
    // The Gantt shows the step on the resource link alone, so no relationship between them is lit.
    const chain = chainOf(told, null);
    expect(chain.edges.size).toBe(0);
    expect(chain.handOffs).toBe(told.handOffs);
  });

  it("reads an open end on a leveled late date backward", () => {
    const step = late("leveled_late_finish", "2026-01-13 17:00", { kind: "open-end" }) as unknown as ExplainStep;
    expect(because(step, () => "")).toBe("Nothing follows it, so it can finish as late as the project does.");
  });

  it("names the day a float-check bound has no room", () => {
    const step = late("leveled_late_start", "2026-01-06 08:00", {
      kind: "float-check-bound",
      resource: "CREW",
      day: "2026-01-07",
      using: ["A3"],
    }) as unknown as ExplainStep;
    expect(because(step, () => "")).toContain("over its limit");
    expect(because(step, () => "")).toContain("when A3 is using it");
  });
});

describe("a chain that ends in another project (TF-030, item 10)", () => {
  const twoProjects = {
    id: [101, 102, 201],
    project: [1, 1, 2],
    code: ["A10", "A20", "U10"],
    name: ["Dig", "Pour", "Bring in site power"],
  } as unknown as Rows;
  const twoIndex = new Map([
    [101, 0],
    [102, 1],
    [201, 2],
  ]);
  const ACROSS = {
    schema: "totalfloat.explain/1",
    project: 1,
    activity: { id: 102, code: "A20" },
    field: "early_start",
    chains: [
      {
        field: "early_start",
        date: "2027-01-11 08:00",
        origin: null,
        total_steps: 2,
        steps: [
          {
            activity: 102,
            code: "A20",
            field: "early_start",
            hours_per_day: 8,
            date: "2027-01-11 08:00",
            text: "",
            relationship: 1,
            cause: { kind: "relationship", from: 201, from_field: "early_finish", from_role: "predecessor", link: "FS", lag_hours: 0 },
          },
          {
            activity: 201,
            code: "U10",
            field: "early_finish",
            date: "2027-01-08 17:00",
            text: "SYN2: U10 early finish 2027-01-08 17:00: as project SYN2 gives it; the trace ends at the link to another project",
          },
        ],
      },
    ],
  } as unknown as Explanation;

  it("names the other project's activity and gives the date the link used", () => {
    const told = narrate(ACROSS, 0, twoProjects, twoIndex);
    expect(told.stops.map((s: Stop) => `${s.code} ${s.name}`)).toEqual(["A20 Pour", "U10 Bring in site power"]);
    expect(told.stops[0]?.why).toBe("It can't start until U10 Bring in site power finishes.");
    expect(told.stops[1]?.date).toBe("Finishes 08 Jan 27 17:00");
    expect(told.stops[1]?.why).toBe("It's in another project, so the explanation stops at the link to it.");
  });

  // U10 has started, so the link read its actual start (#221).
  const started = (field: "actual_start" | "actual_finish", link: string, lag: number): Explanation => {
    const [first, last] = ACROSS.chains[0]?.steps ?? [];
    const date = "2027-01-04 08:00";
    const steps = [
      { ...first, cause: { ...first?.cause, from_field: field, link, lag_hours: lag, lag_days: lag / 8 } },
      { ...last, field, date, text: `SYN2: U10 ${field.replace("_", " ")} ${date}: as project SYN2 gives it; the trace ends at the link to another project` },
    ];
    return { ...ACROSS, chains: [{ ...ACROSS.chains[0], steps }] } as unknown as Explanation;
  };

  it("says when the other project's activity actually started", () => {
    const told = narrate(started("actual_start", "SS", 40), 0, twoProjects, twoIndex);
    expect(told.stops[0]?.why).toBe("It can't start until 5 days after U10 Bring in site power started.");
    expect(told.stops[1]?.date).toBe("Started 04 Jan 27 08:00");
    expect(told.stops[1]?.why).toBe("It's in another project, so the explanation stops at the link to it.");
  });

  it("says when the other project's activity actually finished", () => {
    const told = narrate(started("actual_finish", "FS", 0), 0, twoProjects, twoIndex);
    expect(told.stops[0]?.why).toBe("It can't start until U10 Bring in site power finished.");
    expect(told.stops[1]?.date).toBe("Finished 04 Jan 27 08:00");
  });
});
