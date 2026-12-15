// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Api, type Attribution, type Summary } from "../api";
import { inspectOf } from "../api/testing";
import { Registry } from "../commands";
import { sample } from "../edit/fixture";
import { View } from "../view";
import { WhyFinish } from "./WhyFinish";
import { attribution } from "./whyFixture";

afterEach(cleanup);

/** A value the fixture has, or a failed test. */
function must<T>(value: T | null | undefined): T {
  if (value === null || value === undefined) throw new Error("the fixture is missing a value");
  return value;
}

const SUMMARY: Summary = {
  schema: "totalfloat.summary/1",
  location: "plant.tfdb",
  branch: "main",
  head: "h",
  writable: true,
  calculated: true,
  inspect: inspectOf("plant.tfdb@main", [{ id: 7, short_name: "rel-fs-positive", name: null, data_date: null, finish: null, activities: 3 }]),
};

async function settle() {
  await act(async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
  });
}

/** The section over a server that answers with `plain`, or `ranked` when asked to rank. */
async function section(plain: Attribution = attribution(), ranked: Attribution = attribution(true), rows = sample()) {
  const asked: string[] = [];
  const fetcher: typeof fetch = (input) => {
    const url = String(input);
    asked.push(url);
    const body = url.includes("rank=true") ? ranked : plain;
    return Promise.resolve(new Response(JSON.stringify(body), { status: 200 }));
  };
  const api = new Api(null, fetcher);
  const view = new View();
  const reveal = vi.spyOn(view, "reveal");
  const element = (open: boolean, expandAll: number) => (
    <WhyFinish
      api={api}
      points={{ from: "abc", to: "main" }}
      open={open}
      onToggle={() => {}}
      expandAll={expandAll}
      rows={rows}
      summary={SUMMARY}
      view={view}
      say={() => {}}
    />
  );
  const { rerender } = render(element(false, 0));
  await settle();
  return {
    asked,
    reveal,
    show: async (open: boolean, expandAll = 0) => {
      rerender(element(open, expandAll));
      await settle();
    },
  };
}

describe("why the finish moved", () => {
  it("asks for the attribution only once opened, and draws the finish and a row per step that says something", async () => {
    const { asked, show } = await section();
    expect(asked).toEqual([]);
    await show(true);
    expect(asked).toEqual(["/api/1/history/attribute?from=abc&to=main"]);
    const steps = screen.getByLabelText("Steps for rel-fs-positive");
    const rows = within(steps).getAllByRole("listitem");
    // Steps with no edits and no movement are left out.
    expect(rows.map((row) => row.querySelector(".why-label")?.textContent)).toEqual([
      "Finish 13 Jan 26 to 16 Jan 26",
      "Progress",
      "Logic",
      "Durations",
      "Not carried by the steps",
    ]);
    const effect = (k: number) => rows[k]?.querySelector(".why-effect")?.textContent;
    const edits = (k: number) => rows[k]?.querySelector(".why-edits")?.textContent;
    // Hours, as the sample rows don't say how long a day is.
    // The finish moved by the steps and the residual together, between the dates a screen reader hears.
    // The finish says it's in working time, as Compare's summary above it gives calendar days.
    expect(effect(0)).toBe("24 working hours later");
    expect(rows[0]?.querySelector(".visually-hidden")).toBeTruthy();
    expect([effect(1), edits(1)]).toEqual(["8 h later", "2 edits"]);
    expect([effect(2), edits(2)]).toEqual(["8 h earlier", "1 edit"]);
    // The finish runs between its two diamonds.
    expect(rows[0]?.querySelectorAll(".why-diamond")).toHaveLength(2);
    // Each bar is coloured by which way it went, and the words say the same.
    expect(rows[1]?.querySelector(".why-bar")?.className).toContain("why-later");
    expect(rows[2]?.querySelector(".why-bar")?.className).toContain("why-earlier");
    expect(rows[2]?.querySelector(".why-effect")?.className).toContain("why-earlier");
    expect((rows[3]?.querySelector(".why-bar") as HTMLElement).style.width).toBe("66.67%");
    expect(rows[4]?.querySelector(".why-bar")?.className).toContain("why-residual");
    // Only steps with edits open.
    expect(within(must(rows[4])).queryByRole("button")).toBeNull();
    expect(within(must(rows[1])).getByRole("button").getAttribute("aria-expanded")).toBe("false");
  });

  it("gives the finish's movement in working days, so it can't be read as the summary's calendar days", async () => {
    // Every activity of the project works 8-hour days.
    const { show } = await section(attribution(), attribution(true), { ...sample(), hours_per_day: [8, 8, 8] });
    await show(true);
    const rows = within(screen.getByLabelText("Steps for rel-fs-positive")).getAllByRole("listitem");
    const effect = (k: number) => rows[k]?.querySelector(".why-effect")?.textContent;
    expect(effect(0)).toBe("3 working days later");
    // The steps under it are in the same days.
    expect(effect(1)).toBe("1 day later");
  });

  it("names the two finishes over the scale, once when they're the same", async () => {
    const { show } = await section();
    await show(true);
    const dates = () => [...document.querySelectorAll(".why-date")].map((d) => d.textContent);
    expect(dates()).toEqual(["13 Jan 26", "16 Jan 26", "13 Jan 26 to 16 Jan 26"]);
    const still = attribution();
    must(still.projects[0]).finish.calculated_to = "2026-01-13 17:00";
    cleanup();
    const same = await section(still);
    await same.show(true);
    expect(dates()).toEqual(["13 Jan 26"]);
  });

  it("shows the residual and what wasn't carried only when there are any", async () => {
    const { show } = await section();
    await show(true);
    expect(screen.getByLabelText("Not carried for rel-fs-positive").textContent).toBe(
      "Not carried: calendar Night shift, it is only in the earlier file",
    );
    const still = attribution();
    must(still.projects[0]).finish.residual_hours = 0;
    must(still.projects[0]).not_carried = [];
    cleanup();
    const quiet = await section(still);
    await quiet.show(true);
    expect(screen.getByLabelText("Why the finish moved").textContent).not.toContain("Not carried");
    expect(screen.queryByLabelText("Not carried for rel-fs-positive")).toBeNull();
  });

  it("ranks a step's changes when it opens, and a click selects the activity", async () => {
    const { asked, reveal, show } = await section();
    await show(true);
    fireEvent.click(screen.getByRole("button", { name: /^Durations/ }));
    await settle();
    expect(asked.at(-1)).toBe("/api/1/history/attribute?from=abc&to=main&rank=true&top=10");
    const ranked = screen.getByLabelText("Ranked changes: Durations");
    // Each activity is named beside its ID, from the schedule shown.
    const first = within(ranked).getByRole("button", { name: /^A2 ?Name A2/ });
    expect(first.querySelector(".why-label")?.textContent).toBe("A2 Name A2");
    expect(first.querySelector(".why-effect")?.textContent).toBe("16 h later");
    expect(first.querySelector(".why-effect")?.className).toContain("why-later");
    fireEvent.click(first);
    expect(reveal).toHaveBeenCalledWith(2);
    // A link selects its successor.
    fireEvent.click(within(ranked).getByRole("button", { name: /^A1 ?Name A1 → A3 ?Name A3 FS/ }));
    expect(reveal).toHaveBeenCalledWith(3);
    // Opening another step uses the ranking already asked for.
    fireEvent.click(screen.getByRole("button", { name: /^Logic/ }));
    await settle();
    expect(asked.filter((url) => url.includes("rank=true"))).toHaveLength(1);
    // The note on what the ranked movements mean is said once.
    const text = screen.getByLabelText("Why the finish moved").textContent ?? "";
    expect(text.split("need not add up to the step's movement")).toHaveLength(2);
    // A step whose ranking measured nothing says so.
    expect(screen.getByLabelText("Ranked changes: Logic").textContent).toContain("No activity or link to rank.");
  });

  it("opens every step with edits when its action asks", async () => {
    const { show } = await section();
    await show(true);
    await show(true, 1);
    const open = screen
      .getAllByRole("button", { expanded: true })
      .map((b) => (b.querySelector(".why-label") ?? b).textContent);
    expect(open).toEqual(["Why the finish moved", "Progress", "Logic", "Durations"]);
  });
});


describe("its actions", () => {
  it("are registered with keys while the History panel is shown", async () => {
    const { HistoryPanel } = await import("./HistoryPanel");
    const registry = new Registry();
    const api = new Api(null, () => Promise.resolve(new Response("{}", { status: 404 })));
    const element = (active: boolean) => (
      <HistoryPanel
        api={api}
        summary={SUMMARY}
        rows={sample()}
        view={new View()}
        onClose={() => {}}
        onChanged={() => Promise.resolve()}
        say={() => {}}
        onCompared={() => {}}
        active={active}
        registry={registry}
      />
    );
    const { rerender } = render(element(true));
    await settle();
    expect(registry.forKey("alt+w")?.id).toBe("history.why-finish");
    expect(registry.forKey("alt+k")?.id).toBe("history.rank-steps");
    // Nothing compared yet, so the palette leaves them out.
    expect(registry.search("why the finish moved")).toEqual([]);
    rerender(element(false));
    await settle();
    expect(registry.forKey("alt+w")).toBeUndefined();
  });
});
