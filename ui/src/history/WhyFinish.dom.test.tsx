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
async function section(plain: Attribution = attribution(), ranked: Attribution = attribution(true)) {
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
      rows={sample()}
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
  it("asks for the attribution only once opened, and draws a row per step with its effect in words", async () => {
    const { asked, show } = await section();
    expect(asked).toEqual([]);
    await show(true);
    expect(asked).toEqual(["/api/1/history/attribute?from=abc&to=main"]);
    const steps = screen.getByLabelText("Steps for rel-fs-positive");
    const rows = within(steps).getAllByRole("listitem");
    expect(rows.map((row) => row.querySelector(".why-label")?.textContent)).toEqual([
      "Progress",
      "Calendars",
      "Added and deleted activities",
      "Logic",
      "Durations",
      "Constraints",
      "Other changes",
      "Not carried by the steps",
    ]);
    // Hours, as the sample rows don't say how long a day is.
    expect(rows[0]?.textContent).toContain("8 h later, 2 edits");
    expect(rows[3]?.textContent).toContain("8 h earlier, 1 edit");
    expect(rows[1]?.textContent).toContain("no change, 0 edits");
    // Each bar is coloured by which way it went, and the words say the same.
    expect(rows[0]?.querySelector(".why-bar")?.className).toContain("why-later");
    expect(rows[3]?.querySelector(".why-bar")?.className).toContain("why-earlier");
    expect((rows[4]?.querySelector(".why-bar") as HTMLElement).style.width).toBe("66.67%");
    // Only steps with edits open.
    expect(within(must(rows[1])).queryByRole("button")).toBeNull();
  });

  it("shows the residual and what wasn't carried", async () => {
    const { show } = await section();
    await show(true);
    const text = screen.getByLabelText("Why the finish moved").textContent ?? "";
    expect(text).toContain("differs from the replayed steps by 8 h later");
    expect(screen.getByLabelText("Not carried for rel-fs-positive").textContent).toContain(
      "calendar Night shift: it is only in the earlier file",
    );
    const still = attribution();
    must(still.projects[0]).finish.residual_hours = 0;
    must(still.projects[0]).not_carried = [];
    cleanup();
    const quiet = await section(still);
    await quiet.show(true);
    expect(screen.getByLabelText("Why the finish moved").textContent).not.toContain("replayed steps by");
    expect(screen.queryByLabelText("Not carried for rel-fs-positive")).toBeNull();
  });

  it("ranks a step's changes when it opens, and a click selects the activity", async () => {
    const { asked, reveal, show } = await section();
    await show(true);
    fireEvent.click(screen.getByRole("button", { name: "Durations" }));
    await settle();
    expect(asked.at(-1)).toBe("/api/1/history/attribute?from=abc&to=main&rank=true&top=10");
    const ranked = screen.getByLabelText("Ranked changes: Durations");
    expect(ranked.textContent).toContain("Withheld effect: 16 h later");
    expect(screen.getByLabelText("Why the finish moved").textContent).toContain("need not add up to the step's movement");
    fireEvent.click(within(ranked).getByRole("button", { name: /^A2/ }));
    expect(reveal).toHaveBeenCalledWith(2);
    // A link selects its successor.
    fireEvent.click(within(ranked).getByRole("button", { name: /A1 → A3 FS/ }));
    expect(reveal).toHaveBeenCalledWith(3);
    // Opening another step uses the ranking already asked for.
    fireEvent.click(screen.getByRole("button", { name: "Logic" }));
    await settle();
    expect(asked.filter((url) => url.includes("rank=true"))).toHaveLength(1);
  });

  it("opens every step with edits when its action asks", async () => {
    const { show } = await section();
    await show(true);
    await show(true, 1);
    const open = screen.getAllByRole("button", { expanded: true }).map((b) => b.textContent);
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
