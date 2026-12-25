import { describe, expect, it } from "vitest";

import { chartOf } from "./chart";
import { onePoint, threeUpdates } from "./fixture";

function must<T>(value: T | null | undefined): T {
  if (value === null || value === undefined) throw new Error("the fixture is missing a value");
  return value;
}

describe("the milestone trend chart", () => {
  const project = must(threeUpdates().projects[0]);

  it("puts the data date along the bottom and the forecast date up the side", () => {
    // Data dates 5, 12 and 19 Jan: 0, half and all the width. Forecasts run
    // from M1's 20 Jan 17:00 (the bottom) to the finish's 5 Feb 17:00 (the top).
    const chart = chartOf(project, ["M1"], 200, 160);
    const [finish, m1] = chart.lines;
    expect(must(finish).label).toBe("Project finish");
    expect(must(m1).label).toBe("M1");
    expect(must(finish).dots.map((d) => d.x)).toEqual([0, 100, 200]);
    expect(must(finish).dots.at(-1)?.y).toBe(0);
    expect(must(m1).dots[0]?.y).toBe(160);
    // 2 Feb is 13 of the 16 days up from 20 Jan.
    expect(must(finish).dots[0]?.y).toBe(30);
    expect(must(finish).path).toBe("M0 30 L100 20 L200 0");
    expect(chart.x).toEqual({ first: "2026-01-05 08:00", last: "2026-01-19 08:00" });
    expect(chart.y).toEqual({ first: "2026-01-20 17:00", last: "2026-02-05 17:00" });
  });

  it("breaks a line where a point has no date, and keeps each dot's point", () => {
    const gap = threeUpdates();
    const points = must(gap.projects[0]).points;
    must(points[1]).finish = null;
    const [finish] = chartOf(must(gap.projects[0]), [], 200, 160).lines;
    expect(must(finish).dots.map((d) => d.index)).toEqual([0, 2]);
    expect(must(finish).path).toBe("M0 160 M200 0");
  });

  it("moves labels apart where lines end together", () => {
    const same = threeUpdates();
    for (const point of must(same.projects[0]).points) must(point.milestones[0]).date = point.finish ?? null;
    const [finish, m1] = chartOf(must(same.projects[0]), ["M1"], 200, 160).lines;
    // Both end at the top; the second label goes a line of text lower.
    expect(must(finish).labelY).toBe(4);
    expect(must(m1).labelY).toBe(18);
  });

  it("keeps labels within the plot where lines end together at the bottom", () => {
    const low = threeUpdates();
    // The finish ends at the lowest forecast, with M1 and M2 there too.
    for (const point of must(low.projects[0]).points) {
      point.milestones = [
        { code: "M1", date: "2026-01-01 08:00", total_float_hours: 0, achieved: false },
        { code: "M2", date: "2026-01-01 08:00", total_float_hours: 0, achieved: false },
      ];
    }
    must(must(low.projects[0]).points[2]).finish = "2026-01-01 08:00";
    const ys = chartOf(must(low.projects[0]), ["M1", "M2"], 200, 160)
      .lines.map((line) => must(line.labelY))
      .sort((a, b) => a - b);
    const [a, b, c] = [must(ys[0]), must(ys[1]), must(ys[2])];
    expect(c).toBeLessThanOrEqual(164);
    expect(b - a).toBeGreaterThanOrEqual(14);
    expect(c - b).toBeGreaterThanOrEqual(14);
  });

  it("centres a single point", () => {
    const [finish] = chartOf(must(onePoint().projects[0]), [], 200, 160).lines;
    expect(must(finish).dots).toEqual([
      { index: 0, dataDate: "2026-01-05 08:00", forecast: "2026-02-02 17:00", x: 100, y: 80, achieved: false },
    ]);
  });

  it("ends an achieved milestone's line at the point it was achieved, with an achieved mark", () => {
    const done = threeUpdates();
    const points = must(done.projects[0]).points;
    // M1 is achieved at the second update; the third still carries its date.
    must(must(points[1]).milestones[0]).achieved = true;
    must(must(points[2]).milestones[0]).achieved = true;
    const [finish, m1] = chartOf(must(done.projects[0]), ["M1"], 200, 160).lines;
    expect(must(m1).dots.map((d) => d.index)).toEqual([0, 1]);
    expect(must(m1).dots.map((d) => d.achieved)).toEqual([false, true]);
    expect(must(m1).path).toBe("M0 160 L100 150");
    // Its label sits at the achieved mark, and the finish runs on as before.
    expect(must(m1).labelY).toBe(154);
    expect(must(finish).dots.map((d) => d.achieved)).toEqual([false, false, false]);
    expect(must(finish).path).toBe("M0 30 L100 20 L200 0");
  });

  it("ends the line at the update where the milestone was achieved even when that update has no date", () => {
    const done = threeUpdates();
    const points = must(done.projects[0]).points;
    must(must(points[1]).milestones[0]).date = null;
    must(must(points[1]).milestones[0]).achieved = true;
    must(must(points[2]).milestones[0]).achieved = true;
    const [, m1] = chartOf(must(done.projects[0]), ["M1"], 200, 160).lines;
    expect(must(m1).dots.map((d) => d.index)).toEqual([0]);
    expect(must(m1).dots.map((d) => d.achieved)).toEqual([false]);
  });

  it("draws a milestone not yet achieved across every update", () => {
    const [, m1] = chartOf(project, ["M1"], 200, 160).lines;
    expect(must(m1).dots.map((d) => d.index)).toEqual([0, 1, 2]);
    expect(must(m1).dots.every((d) => !d.achieved)).toBe(true);
    expect(must(m1).path).toBe("M0 160 L100 150 L200 150");
  });

  it("draws no line for a milestone with no dates", () => {
    const chart = chartOf(must(onePoint().projects[0]), ["M1"], 200, 160);
    expect(chart.lines[1]?.dots).toEqual([]);
    expect(chart.lines[1]?.path).toBe("");
  });
});
