import { describe, expect, it } from "vitest";

import { barsOf, minutesOf, subjectActivity, subjectWords } from "./waterfall";
import { attribution } from "./whyFixture";

describe("the waterfall", () => {
  const project = attribution(true).projects[0]!;
  const bars = barsOf(project);

  it("has a row per step, then the residual", () => {
    expect(bars.map((bar) => bar.kind)).toEqual([
      "progress",
      "calendars",
      "activities",
      "logic",
      "durations",
      "constraints",
      "other",
      "residual",
    ]);
    expect(bars.map((bar) => bar.way)).toEqual(["later", "none", "none", "earlier", "later", "none", "none", "later"]);
  });

  it("runs each bar from the finish before the step to the finish after it", () => {
    // The scale is 13 Jan 17:00 to 16 Jan 17:00: three days.
    const day = 1 / 3;
    const near = (a: number, b: number) => expect(a).toBeCloseTo(b, 6);
    const [progress, , , logic, durations, , , residual] = bars;
    near(progress!.x, 0);
    near(progress!.width, day);
    // Logic goes back from 14 Jan to 13 Jan: the bar starts at the earlier date.
    near(logic!.x, 0);
    near(logic!.width, day);
    near(durations!.x, 0);
    near(durations!.width, 2 * day);
    near(residual!.x, 2 * day);
    near(residual!.width, day);
    // A step that moved nothing is a tick at its date.
    near(bars[1]!.x, day);
    near(bars[1]!.width, 0);
  });

  it("leaves out a residual of zero, and draws no bar without dates", () => {
    const still = { ...project, finish: { ...project.finish, residual_hours: 0 } };
    expect(barsOf(still).map((bar) => bar.kind)).not.toContain("residual");
    const undated = { ...project, finish: { ...project.finish, calculated_from: null }, steps: project.steps.slice(0, 1) };
    const [first] = barsOf({ ...undated, finish: { ...undated.finish, residual_hours: null } });
    expect(first!.width).toBe(0);
  });

  it("reads civil dates and names ranked subjects", () => {
    expect(minutesOf("1970-01-02 00:00")).toBe(1440);
    expect(minutesOf("soon")).toBeNull();
    const [activity, link] = project.steps[4]!.ranking!.shown;
    expect(subjectWords(activity!)).toBe("A2");
    expect(subjectWords(link!)).toBe("A1 → A3 FS");
    expect(subjectActivity(link!)).toBe("A3");
  });
});
