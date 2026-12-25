// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Api, type TrendReport } from "../api";
import { showUnits } from "../grid/columns";
import { onePoint, threeUpdates } from "./fixture";
import { TrendPanel, trendMemory } from "./TrendPanel";

afterEach(() => {
  cleanup();
  showUnits("days");
});

async function settle() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
  });
}

/** The view over a server answering `report`, noting each URL asked. */
async function trend(report: TrendReport = threeUpdates(), memory = trendMemory(), dayOf?: (code: string) => number | null) {
  const asked: string[] = [];
  const api = new Api(null, (input) => {
    asked.push(String(input));
    return Promise.resolve(new Response(JSON.stringify(report), { status: 200 }));
  });
  const onCompare = vi.fn();
  const element = (head: string) => (
    <TrendPanel api={api} head={head} memory={memory} onClose={() => {}} onCompare={onCompare} {...(dayOf ? { dayOf } : {})} />
  );
  const { rerender } = render(element("plant.tfdb@1"));
  await settle();
  return {
    asked,
    onCompare,
    memory,
    show: async (head: string) => {
      rerender(element(head));
      await settle();
    },
  };
}

const rows = () => within(screen.getByRole("table")).getAllByRole("row").slice(1);

describe("the Trend view", () => {
  it("draws a series of three points, with the table holding every number the chart draws", async () => {
    const { asked } = await trend();
    expect(asked).toEqual(["/api/1/trend"]);
    const chart = screen.getByRole("img", { name: "Forecast finish at each data date" });
    expect(chart.querySelectorAll("circle")).toHaveLength(3);
    // Each line is labelled in text at its end.
    expect(within(chart as unknown as HTMLElement).getByText("Project finish")).toBeTruthy();
    expect(rows().map((row) => [...row.querySelectorAll("td")].slice(0, 6).map((cell) => cell.textContent))).toEqual([
      ["2026-01-05 08:00", "2026-02-02 17:00", "", "2", "-8", "1"],
      ["2026-01-12 08:00", "2026-02-03 17:00", "+1", "2", "-16", "2"],
      ["2026-01-19 08:00", "2026-02-05 17:00", "+2", "2", "-24", "3"],
    ]);
  });

  it("gives lowest float in the units the app shows: days by default, hours when chosen", async () => {
    const lowest = () => rows().map((row) => row.querySelectorAll("td")[4]?.textContent);
    const asked: string[] = [];
    await trend(threeUpdates(), trendMemory(), (code) => {
      asked.push(code);
      return 8;
    });
    expect(asked).toContain("PLANT");
    expect(screen.getByRole("columnheader", { name: "Lowest float (days)" })).toBeTruthy();
    expect(lowest()).toEqual(["-1", "-2", "-3"]);
    cleanup();
    showUnits("hours");
    await trend(threeUpdates(), trendMemory(), () => 8);
    expect(screen.getByRole("columnheader", { name: "Lowest float (h)" })).toBeTruthy();
    expect(lowest()).toEqual(["-8", "-16", "-24"]);
  });

  it("gives lowest float in hours, and says so, where the project's working day isn't known", async () => {
    await trend(threeUpdates(), trendMemory(), () => null);
    expect(screen.getByRole("columnheader", { name: "Lowest float (h)" })).toBeTruthy();
    expect(rows().map((row) => row.querySelectorAll("td")[4]?.textContent)).toEqual(["-8", "-16", "-24"]);
  });

  it("shows one point, with nothing to compare it with", async () => {
    await trend(onePoint());
    expect(screen.getByText(/One update so far/)).toBeTruthy();
    expect(screen.getByRole("img").querySelectorAll("circle")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /Compare/ })).toBeNull();
  });

  it("adds and removes a milestone, asking again and keeping it for next time", async () => {
    const { asked, memory } = await trend();
    fireEvent.change(screen.getByLabelText("Milestone Activity ID"), { target: { value: " M1 " } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await settle();
    expect(asked.at(-1)).toBe("/api/1/trend?milestone=M1");
    expect(memory.milestones).toEqual(["M1"]);
    const chart = screen.getByRole("img", { name: "Forecast finish and milestones at each data date" });
    expect(chart.querySelectorAll("circle")).toHaveLength(6);
    expect(within(chart as unknown as HTMLElement).getByText("M1")).toBeTruthy();
    expect(rows().map((row) => row.querySelectorAll("td")[6]?.textContent)).toEqual([
      "2026-01-20 17:00",
      "2026-01-21 17:00",
      "2026-01-21 17:00",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Remove milestone M1" }));
    await settle();
    expect(asked.at(-1)).toBe("/api/1/trend");
    expect(memory.milestones).toEqual([]);
    // Several at once, separated by commas.
    fireEvent.change(screen.getByLabelText("Milestone Activity ID"), { target: { value: "M1, M2,,M1" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await settle();
    expect(memory.milestones).toEqual(["M1", "M2"]);
  });

  it("ends an achieved milestone's line at an achieved mark and keeps its dates in the table", async () => {
    const report = threeUpdates();
    for (const point of report.projects[0]?.points.slice(1) ?? []) {
      const m1 = point.milestones[0];
      if (m1) m1.achieved = true;
    }
    await trend(report, { location: null, milestones: ["M1"] });
    const chart = screen.getByRole("img", { name: "Forecast finish and milestones at each data date" });
    // Three finish dots, and M1's two: the second is the achieved mark.
    expect(chart.querySelectorAll("circle")).toHaveLength(5);
    const marks = chart.querySelectorAll("circle.trend-dot-achieved");
    expect(marks).toHaveLength(1);
    expect(marks[0]?.getAttribute("r")).toBe("5");
    expect(marks[0]?.textContent).toBe("M1: achieved 2026-01-21 17:00 at data date 2026-01-12 08:00");
    expect(rows().map((row) => row.querySelectorAll("td")[6]?.textContent)).toEqual([
      "2026-01-20 17:00",
      "2026-01-21 17:00",
      "2026-01-21 17:00",
    ]);
  });

  it("starts with the milestones in its memory, as a layout sets them", async () => {
    const { asked } = await trend(threeUpdates(), { location: null, milestones: ["M1"] });
    expect(asked).toEqual(["/api/1/trend?milestone=M1"]);
    expect(screen.getByRole("button", { name: "Remove milestone M1" })).toBeTruthy();
  });

  it("puts away milestones chosen for another location", async () => {
    const memory = { location: "bridge.tfdb", milestones: ["B7"] };
    const { asked } = await trend(threeUpdates(), memory);
    expect(asked).toEqual(["/api/1/trend"]);
    expect(memory.milestones).toEqual([]);
  });

  it("opens Compare between a point and the one before it", async () => {
    const { onCompare } = await trend();
    const dots = screen.getByRole("img").querySelectorAll("circle");
    // The first point has none before it.
    fireEvent.click(dots[0] as Element);
    expect(onCompare).not.toHaveBeenCalled();
    fireEvent.click(dots[2] as Element);
    expect(onCompare).toHaveBeenCalledWith("2".repeat(64), "3".repeat(64));
    fireEvent.click(screen.getByRole("button", { name: "Compare the update of 2026-01-12 08:00 with the one before" }));
    expect(onCompare).toHaveBeenLastCalledWith("1".repeat(64), "2".repeat(64));
  });

  it("asks again when a new update is shown", async () => {
    const { asked, show } = await trend();
    await show("plant.tfdb@2");
    expect(asked).toEqual(["/api/1/trend", "/api/1/trend"]);
  });
});
