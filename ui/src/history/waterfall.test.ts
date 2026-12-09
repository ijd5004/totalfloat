import { describe, expect, it } from "vitest";

import { barsOf, finishesOf, minutesOf, subjectActivity, subjectWords, worthShowing } from "./waterfall";
import { attribution } from "./whyFixture";

/** A value the fixture has, or a failed test. */
function must<T>(value: T | null | undefined): T {
  if (value === null || value === undefined) throw new Error("the fixture is missing a value");
  return value;
}

describe("the waterfall", () => {
  const project = must(attribution(true).projects[0]);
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
    near(must(progress).x, 0);
    near(must(progress).width, day);
    // Logic goes back from 14 Jan to 13 Jan: the bar starts at the earlier date.
    near(must(logic).x, 0);
    near(must(logic).width, day);
    near(must(durations).x, 0);
    near(must(durations).width, 2 * day);
    near(must(residual).x, 2 * day);
    near(must(residual).width, day);
    // A step that moved nothing is a tick at its date.
    near(must(bars[1]).x, day);
    near(must(bars[1]).width, 0);
    // Each bar starts where the finish was before its step, whichever way it went.
    near(must(logic).start, day);
    near(must(logic).end, 0);
    near(must(durations).start, 0);
    near(must(durations).end, 2 * day);
  });

  it("places the two finishes compared on the same scale", () => {
    expect(finishesOf(project)).toEqual({ from: 0, to: 1 });
    const undated = { ...project, finish: { ...project.finish, calculated_to: null } };
    expect(finishesOf(undated).to).toBeNull();
    // A finish past every step's date, with no residual row to reach it, is still on the scale.
    const past = { ...project, finish: { ...project.finish, residual_hours: 0, calculated_to: "2026-01-19 17:00" } };
    expect(finishesOf(past)).toEqual({ from: 0, to: 1 });
  });

  it("shows a step with edits or movement, and leaves out one with neither", () => {
    expect(bars.filter(worthShowing).map((bar) => bar.kind)).toEqual(["progress", "logic", "durations", "residual"]);
    const unmeasured = { ...must(bars[1]), hours: null };
    expect(worthShowing(unmeasured)).toBe(true);
  });

  it("leaves out a residual of zero, and draws no bar without dates", () => {
    const still = { ...project, finish: { ...project.finish, residual_hours: 0 } };
    expect(barsOf(still).map((bar) => bar.kind)).not.toContain("residual");
    const undated = { ...project, finish: { ...project.finish, calculated_from: null }, steps: project.steps.slice(0, 1) };
    const [first] = barsOf({ ...undated, finish: { ...undated.finish, residual_hours: null } });
    expect(must(first).dated).toBe(false);
  });

  it("reads civil dates and names ranked subjects", () => {
    expect(minutesOf("1970-01-02 00:00")).toBe(1440);
    expect(minutesOf("soon")).toBeNull();
    const [activity, link] = must(must(project.steps[4]).ranking).shown;
    expect(subjectWords(must(activity))).toBe("A2");
    expect(subjectWords(must(link))).toBe("A1 → A3 FS");
    expect(subjectActivity(must(link))).toBe("A3");
  });
});
