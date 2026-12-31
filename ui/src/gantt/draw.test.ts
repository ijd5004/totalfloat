import { describe, expect, it } from "vitest";

import { sample } from "../edit/fixture";
import { type LineMode, type Logic, type Picture, barOf, doneIn, drawBody, milestoneRadius } from "./draw";
import { ZOOMS, minutesOf, scaleOf, timesOf, xOf } from "./time";

const scale = scaleOf(minutesOf("2026-01-01 00:00"), ZOOMS[3] ?? { pxPerDay: 8, top: "month", bottom: "week" });
const x = (text: string) => xOf(scale, minutesOf(text));

describe("an activity's bar", () => {
  it("runs from early start to early finish when not started, with float to the late finish", () => {
    const rows = sample({ late_finish: ["2026-01-14 17:00", null, "2026-01-09 17:00"], critical: [false, false, true] });
    const times = timesOf(rows);
    expect(barOf(rows, times, 0, scale, undefined)).toEqual({
      kind: "task",
      critical: false,
      remaining: [x("2026-01-05 08:00"), x("2026-01-09 17:00")],
      float: [x("2026-01-09 17:00"), x("2026-01-14 17:00")],
    });
    // No late dates, or none later than the early finish: no float bar.
    expect(barOf(rows, times, 1, scale, undefined).float).toBeUndefined();
    expect(barOf(rows, times, 2, scale, undefined)).toMatchObject({ critical: true });
    expect(barOf(rows, times, 2, scale, undefined).float).toBeUndefined();
  });

  it("carries the leveled dates while leveling is on, for unfinished work and milestones", () => {
    const rows = sample({
      type: ["task", "finish-milestone", "task"],
      status: ["not-started", "not-started", "completed"],
      actual_start: [null, null, "2026-01-02 08:00"],
      actual_finish: [null, null, "2026-01-03 17:00"],
      leveled_start: ["2026-01-08 08:00", "2026-01-13 17:00", "2026-01-02 08:00"],
      leveled_finish: ["2026-01-12 17:00", "2026-01-13 17:00", "2026-01-03 17:00"],
    } as never);
    const times = timesOf(rows);
    expect(barOf(rows, times, 0, scale, undefined).leveled).toEqual([x("2026-01-08 08:00"), x("2026-01-12 17:00")]);
    expect(barOf(rows, times, 1, scale, undefined).leveledAt).toBe(x("2026-01-13 17:00"));
    // Finished work has no leveled bar of its own.
    expect(barOf(rows, times, 2, scale, undefined).leveled).toBeUndefined();
    // The time axis reaches the latest leveled finish.
    expect(times.last).toBe(minutesOf("2026-01-13 17:00"));
    expect(barOf(sample(), timesOf(sample()), 0, scale, undefined).leveled).toBeUndefined();
  });

  it("marks a leveled bar on the resource critical path (TF-043, item 25)", () => {
    const rows = sample({
      leveling: "resource_limited",
      leveled_start: ["2026-01-08 08:00", "2026-01-05 08:00", null],
      leveled_finish: ["2026-01-12 17:00", "2026-01-07 17:00", null],
      on_resource_critical_path: [true, false, false],
    } as never);
    const times = timesOf(rows);
    expect(barOf(rows, times, 0, scale, undefined).resourceCritical).toBe(true);
    expect(barOf(rows, times, 1, scale, undefined).resourceCritical).toBeUndefined();
  });

  it("shows work done up to the data date, then what's left", () => {
    const rows = sample({
      status: ["in-progress", "completed", "not-started"],
      actual_start: ["2026-01-05 08:00", "2026-01-02 08:00", null],
      actual_finish: [null, "2026-01-03 17:00", null],
      early_start: ["2026-01-07 08:00", null, "2026-01-05 08:00"],
      early_finish: ["2026-01-09 17:00", null, "2026-01-09 17:00"],
    });
    const times = timesOf(rows);
    const dataDate = minutesOf("2026-01-07 08:00");
    expect(barOf(rows, times, 0, scale, dataDate)).toMatchObject({
      actual: [x("2026-01-05 08:00"), x("2026-01-07 08:00")],
      remaining: [x("2026-01-07 08:00"), x("2026-01-09 17:00")],
    });
    // Finished: all actual, nothing left and no float.
    expect(barOf(rows, times, 1, scale, dataDate)).toEqual({
      kind: "task",
      critical: false,
      actual: [x("2026-01-02 08:00"), x("2026-01-03 17:00")],
    });
  });

  it("draws milestones as a point: a start milestone at its start, a finish milestone at its finish", () => {
    const rows = sample({
      type: ["start-milestone", "finish-milestone", "finish-milestone"],
      actual_finish: [null, null, "2026-01-08 17:00"],
    });
    const times = timesOf(rows);
    expect(barOf(rows, times, 0, scale, undefined)).toEqual({ kind: "milestone", critical: false, at: x("2026-01-05 08:00") });
    expect(barOf(rows, times, 1, scale, undefined).at).toBe(x("2026-01-09 17:00"));
    expect(barOf(rows, times, 2, scale, undefined).at).toBe(x("2026-01-08 17:00"));
  });
});

describe("a bar's shape", () => {
  it("is thinner for work done, centred on work left", () => {
    // The row's whole bar, half of it while leveling is on, and the printed bar.
    expect(doneIn(10)).toEqual({ top: 2, height: 6 });
    expect(doneIn(7)).toEqual({ top: 1, height: 5 });
    expect(doneIn(6)).toEqual({ top: 1, height: 4 });
  });
});

describe("logic lines on the chart", () => {
  /** A canvas context that draws nothing and says what it was asked. */
  function recorder() {
    const dashes: number[][] = [];
    const ctx = new Proxy(
      { setLineDash: (d: number[]) => dashes.push(d), measureText: () => ({ width: 10 }) },
      { get: (target, key) => (key in target ? target[key as keyof typeof target] : () => {}), set: () => true },
    ) as unknown as CanvasRenderingContext2D;
    return { ctx, dashes };
  }
  const colours = {
    bg: "", band: "", chosen: "", line: "", text: "", muted: "", bar: "", critical: "", actual: "", float: "", summary: "", dataDate: "", today: "", font: "13px sans-serif", driving: "", drivingInk: "", drivingLine: "", drivingEdge: "", focus: "", leveled: "", leveledCritical: "",
  };

  function picture(height: number, mode: LineMode = "all"): Picture & { logic: Logic } {
    // A band, then A1 to A3: A1 drives A2, and A2 links to A3 without driving.
    const rows = sample();
    const arranged = { lines: Int32Array.from([-1, 0, 1, 2]), bands: [{ path: "P", label: "P", title: "P", spoken: "WBS P", depth: 0, count: 3, collapsed: false, start: null, finish: null }], matched: 3 };
    const links = { count: 2, id: [1, 2], predecessor: [1, 2], successor: [2, 3], type: ["FS", "SS"], lag_hours: [0, 8], driving: [true, false] } as unknown as import("../api").Links;
    const lineOf = new Map([
      [1, 1],
      [2, 2],
      [3, 3],
    ]);
    return {
      rows,
      arranged,
      times: timesOf(rows),
      scale,
      top: 0,
      left: 0,
      width: 800,
      height,
      rowHeight: 22,
      active: 1,
      dataDates: new Map<number, number>(),
      today: null,
      grid: [],
      logic: { links, index: new Map([[1, [0]], [2, [0, 1]], [3, [1]]]), lineOf, mode, selected: 1, path: null },
    };
  }

  it("draws resource links between leveled bars only with leveling and logic lines on (TF-043, item 22)", () => {
    const leveled = (mode: LineMode = "all") => {
      const shown = picture(400, mode);
      shown.rows = sample({
        leveling: "resource_limited",
        leveled_start: ["2026-01-05 08:00", "2026-01-08 08:00", "2026-01-12 08:00"],
        leveled_finish: ["2026-01-07 17:00", "2026-01-09 17:00", "2026-01-12 17:00"],
        on_resource_critical_path: [true, true, false],
        resource_links: [
          { predecessor: 1, successor: 2, resource: "CREW", day: "2026-01-07", lag_hours: 0, found_by: "placement", driving: true },
          { predecessor: 2, successor: 3, resource: "CREW", day: "2026-01-09", lag_hours: 8, found_by: "float_check", driving: false },
        ],
      } as never);
      shown.times = timesOf(shown.rows);
      shown.leveling = true;
      return shown;
    };
    const { ctx } = recorder();
    expect(drawBody(ctx, colours, leveled()).handOffs.map((d) => d.link)).toEqual([0, 1]);
    // Only the selected activity's, which is A1's link to A2.
    expect(drawBody(ctx, colours, leveled("selected")).handOffs.map((d) => d.link)).toEqual([0]);
    expect(drawBody(ctx, colours, leveled("none")).handOffs).toEqual([]);
    const plain = leveled();
    plain.leveling = false;
    expect(drawBody(ctx, colours, plain).handOffs).toEqual([]);
    // From A1's leveled finish, in the bottom half of its row, to A2's leveled start.
    const [first] = drawBody(ctx, colours, leveled()).handOffs;
    const [x0, y0] = first?.points[0] ?? [0, 0];
    expect(x0).toBeCloseTo(xOf(scale, minutesOf("2026-01-07 17:00")));
    expect(y0).toBeGreaterThan(22 + 11);
  });

  it("draws each relationship of the rows on screen once, driving solid and the rest dashed", () => {
    const { ctx, dashes } = recorder();
    const drawn = drawBody(ctx, colours, picture(400));
    expect(drawn.lines.map((l) => l.link)).toEqual([0, 1]);
    expect(dashes.slice(0, 4)).toEqual([[], [], [3, 3], []]);
    expect(drawn.arrows).toEqual([]);
  });

  it("meets a milestone's diamond at its tips, so no line crosses it (#324)", () => {
    const { ctx } = recorder();
    const shown = picture(400);
    // A2 is a finish milestone: A1 finishes into it, and A3 starts after it finishes.
    shown.rows = sample({ type: ["task", "finish-milestone", "task"] });
    shown.times = timesOf(shown.rows);
    const links = { count: 2, id: [1, 2], predecessor: [1, 2], successor: [2, 3], type: ["FS", "FS"], lag_hours: [0, 0], driving: [true, true] } as unknown as import("../api").Links;
    shown.logic = { ...shown.logic, links, path: { ids: new Set([1, 2, 3]), relationships: new Set([1, 2]), edges: new Set() } };
    const drawn = drawBody(ctx, { ...colours, drivingEdge: "edge" }, shown);
    const at = barOf(shown.rows, shown.times, 1, scale, undefined).at ?? Number.NaN;
    const r = milestoneRadius(shown.rowHeight);
    const mid = 2 * shown.rowHeight + shown.rowHeight / 2;
    const [into, out] = drawn.lines.map((l) => l.points);
    expect(into?.at(-1)).toEqual([at - r, mid]);
    expect(out?.[0]).toEqual([at + r, mid]);
    // No corner of either line is inside the diamond.
    for (const [px, py] of [...(into ?? []), ...(out ?? [])]) {
      expect(Math.abs(px - at) / r + Math.abs(py - mid) / r).toBeGreaterThanOrEqual(1);
    }
  });

  it("doglegs along the row boundary while leveling is on, clear of a milestone in the next row (#324)", () => {
    const { ctx } = recorder();
    const shown = picture(400);
    // A3 finishes with milestone A2, in the row above it, and drives A1, which starts earlier: its line doglegs up past A2.
    shown.rows = sample({
      type: ["task", "finish-milestone", "task"],
      early_start: ["2026-01-05 08:00", "2026-01-16 17:00", "2026-01-12 08:00"],
      early_finish: ["2026-01-09 17:00", "2026-01-16 17:00", "2026-01-16 17:00"],
    });
    shown.times = timesOf(shown.rows);
    shown.leveling = true;
    const links = { count: 1, id: [1], predecessor: [3], successor: [1], type: ["FS"], lag_hours: [0], driving: [true] } as unknown as import("../api").Links;
    shown.logic = { ...shown.logic, links, index: new Map([[1, [0]], [3, [0]]]) };
    const drawn = drawBody(ctx, colours, shown);
    const at = barOf(shown.rows, shown.times, 1, scale, undefined).at ?? Number.NaN;
    const r = milestoneRadius(shown.rowHeight);
    const mid = 2 * shown.rowHeight + shown.rowHeight / 2;
    const points = drawn.lines[0]?.points ?? [];
    expect(points.length).toBeGreaterThan(4);
    // Every point along the line, a quarter pixel apart, is outside A2's diamond.
    for (let n = 1; n < points.length; n++) {
      const [[x0, y0], [x1, y1]] = [points[n - 1] ?? [0, 0], points[n] ?? [0, 0]];
      const steps = Math.ceil(Math.hypot(x1 - x0, y1 - y0) * 4);
      for (let k = 0; k <= steps; k++) {
        const [px, py] = [x0 + ((x1 - x0) * k) / steps, y0 + ((y1 - y0) * k) / steps];
        expect(Math.abs(px - at) / r + Math.abs(py - mid) / r).toBeGreaterThanOrEqual(1);
      }
    }
  });

  it("ends a line whose other end is below the screen in an arrow leading to it", () => {
    const { ctx } = recorder();
    // Only two rows high: A3, on line 3, is off screen.
    const drawn = drawBody(ctx, colours, picture(60));
    expect(drawn.arrows).toHaveLength(1);
    expect(drawn.arrows[0]).toMatchObject({ to: 3 });
  });

  it("puts an arrow at each edge when both ends of a selected activity's line are off screen", () => {
    const { ctx } = recorder();
    // Scrolled so A1 is above and A3 below a one-row-high window on A2.
    const shown = { ...picture(22, "selected"), top: 44 };
    shown.logic = { ...shown.logic, selected: 2, index: new Map([[2, [0, 1]]]) };
    const drawn = drawBody(ctx, colours, shown);
    expect(drawn.arrows.map((a) => a.to).sort()).toEqual([1, 3]);
  });

  it("draws nothing for a line its index places on the wrong activity", () => {
    const { ctx } = recorder();
    const shown = picture(400);
    // An index left from another arrangement: A2 and A3 have swapped lines.
    shown.logic = { ...shown.logic, lineOf: new Map([[1, 1], [2, 3], [3, 2]]) };
    expect(drawBody(ctx, colours, shown).lines.map((l) => l.link)).toEqual([]);
  });

  it("weights only the relationships the engine's chain runs along as the path", () => {
    const { ctx } = recorder();
    const widths: number[] = [];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "lineWidth") widths.push(value as number);
        return true;
      },
      get: (target, key) => target[key as keyof CanvasRenderingContext2D],
    });
    const shown = picture(400);
    // All three on the path, which runs A1 to A2 only; A2 to A3 is beside it.
    shown.logic = { ...shown.logic, path: { ids: new Set([1, 2, 3]), relationships: new Set(), edges: new Set(["1>2"]) } };
    drawBody(watched, colours, shown);
    // One heavy line, and three outlined bars.
    expect(widths.filter((w) => w === 3)).toHaveLength(1 + 3);
  });

  it("weights only the relationship the chain names, of two parallel ones that both drive", () => {
    const { ctx } = recorder();
    const widths: number[] = [];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "lineWidth") widths.push(value as number);
        return true;
      },
      get: (target, key) => target[key as keyof CanvasRenderingContext2D],
    });
    const shown = picture(400, "all");
    // FS and SS+8h from A1 to A2 both drive; the chain names the FS, relationship 1.
    const links = { count: 2, id: [1, 2], predecessor: [1, 1], successor: [2, 2], type: ["FS", "SS"], lag_hours: [0, 8], driving: [true, true] } as unknown as import("../api").Links;
    shown.logic = { ...shown.logic, links, index: new Map([[1, [0, 1]], [2, [0, 1]]]), path: { ids: new Set([1, 2]), relationships: new Set([1]), edges: new Set() } };
    drawBody(watched, colours, shown);
    // One heavy line, and two outlined bars.
    expect(widths.filter((w) => w === 3)).toHaveLength(1 + 2);
  });

  it("outlines milestones on the path too", () => {
    const { ctx } = recorder();
    const widths: number[] = [];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "lineWidth") widths.push(value as number);
        return true;
      },
      get: (target, key) => target[key as keyof CanvasRenderingContext2D],
    });
    const shown = picture(400, "none");
    shown.rows = sample({ type: ["start-milestone", "finish-milestone", "task"] });
    shown.times = timesOf(shown.rows);
    shown.logic = { ...shown.logic, path: { ids: new Set([1, 2]), relationships: new Set(), edges: new Set() } };
    drawBody(watched, colours, shown);
    expect(widths.filter((w) => w === 3)).toHaveLength(2);
  });

  /** Each stroke: its style, width, alpha, and the half-height of the path stroked. */
  function strokes() {
    const { ctx } = recorder();
    const made: { style: string; width: number; alpha: number; size: number }[] = [];
    const widths: number[] = [];
    let [style, width, alpha] = ["", 1, 1];
    let ys: number[] = [];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "strokeStyle") style = value as string;
        if (key === "lineWidth") widths.push((width = value as number));
        if (key === "globalAlpha") alpha = value as number;
        return true;
      },
      get: (target, key) => {
        if (key === "beginPath") return () => (ys = []);
        if (key === "moveTo" || key === "lineTo") return (_x: number, y: number) => ys.push(y);
        if (key === "stroke") return () => made.push({ style, width, alpha, size: (Math.max(...ys) - Math.min(...ys)) / 2 });
        return target[key as keyof CanvasRenderingContext2D];
      },
    });
    return { ctx: watched, made, widths };
  }
  const marked = { ...colours, drivingLine: "amber", leveled: "purple", leveledCritical: "magenta" };

  it("outlines a milestone on the path last, outside the ring of a leveled point at the same place", () => {
    const { ctx, made } = strokes();
    const shown = picture(400, "none");
    // A2 is a finish milestone that leveling didn't delay, on the resource critical path.
    shown.rows = sample({
      type: ["task", "finish-milestone", "task"],
      leveling: "resource_limited",
      leveled_start: [null, "2026-01-09 17:00", null],
      leveled_finish: [null, "2026-01-09 17:00", null],
      on_resource_critical_path: [false, true, false],
    } as never);
    shown.times = timesOf(shown.rows);
    shown.leveling = true;
    shown.logic = { ...shown.logic, path: { ids: new Set([2]), relationships: new Set(), edges: new Set() } };
    drawBody(ctx, marked, shown);
    const ring = made.findIndex((s) => s.style === "magenta");
    const outline = made.findIndex((s) => s.style === "amber" && s.width === 3);
    expect(ring).toBeGreaterThanOrEqual(0);
    expect(outline).toBeGreaterThan(ring);
    // The outline's inner edge is outside the ring's outer edge.
    const [r, o] = [made[ring], made[outline]];
    expect((o?.size ?? 0) - (o?.width ?? 0) / 2).toBeGreaterThanOrEqual((r?.size ?? 0) + (r?.width ?? 0) / 2);
    // So is the edge's, where the theme draws one.
    const edged = strokes();
    drawBody(edged.ctx, { ...marked, drivingEdge: "edge" }, shown);
    const [r2, e] = [edged.made.find((s) => s.style === "magenta"), edged.made.find((s) => s.style === "edge")];
    expect(e).toBeDefined();
    expect((e?.size ?? 0) - (e?.width ?? 0) / 2).toBeGreaterThanOrEqual((r2?.size ?? 0) + (r2?.width ?? 0) / 2);
  });

  it("rings a milestone leveling didn't delay with a gap, and with none on the resource critical path", () => {
    const magentaFills = (critical: boolean) => {
      let style = "";
      let fills = 0;
      const ctx = new Proxy(recorder().ctx, {
        set: (_target, key, value) => {
          if (key === "fillStyle") style = value as string;
          return true;
        },
        get: (target, key) => (key === "fill" ? () => void (fills += style === "magenta" ? 1 : 0) : target[key as keyof CanvasRenderingContext2D]),
      });
      const shown = picture(400, "none");
      shown.rows = sample({
        type: ["task", "finish-milestone", "task"],
        leveling: "resource_limited",
        leveled_start: [null, "2026-01-09 17:00", null],
        leveled_finish: [null, "2026-01-09 17:00", null],
        on_resource_critical_path: [false, critical, false],
      } as never);
      shown.times = timesOf(shown.rows);
      shown.leveling = true;
      drawBody(ctx, marked, shown);
      return fills;
    };
    expect(magentaFills(true)).toBe(1);
    expect(magentaFills(false)).toBe(0);
  });

  it("shows a chain's step through a resource link on the link, not on a relationship between the same activities", () => {
    const { ctx, made, widths } = strokes();
    const shown = picture(400, "all");
    // A1 drives A2 by logic in the plain dates, and hands CREW on to it after leveling.
    shown.rows = sample({
      leveling: "resource_limited",
      leveled_start: ["2026-01-05 08:00", "2026-01-12 08:00", "2026-01-19 08:00"],
      leveled_finish: ["2026-01-09 17:00", "2026-01-16 17:00", "2026-01-23 17:00"],
      on_resource_critical_path: [true, true, false],
      resource_links: [{ predecessor: 1, successor: 2, resource: "CREW", day: "2026-01-09", lag_hours: 0, found_by: "placement", driving: true }],
    } as never);
    shown.times = timesOf(shown.rows);
    shown.leveling = true;
    shown.logic = { ...shown.logic, path: { ids: new Set([1, 2]), relationships: new Set(), edges: new Set(), handOffs: new Set(["1>2", "2>1"]) } };
    drawBody(ctx, marked, shown);
    // Two outlined bars and no heavy relationship line.
    expect(widths.filter((w) => w === 3)).toHaveLength(2);
    // The resource link is drawn in full.
    expect(made.filter((s) => s.style === "magenta" && s.width === 2.5).map((s) => s.alpha)).toEqual([1]);
  });

  it("records each bar on screen, for clicking", () => {
    const { ctx } = recorder();
    const drawn = drawBody(ctx, colours, picture(400));
    expect(drawn.bars.map((b) => b.id)).toEqual([1, 2, 3]);
  });

  it("puts an arrow at the right edge for a successor that starts beyond it", () => {
    const { ctx } = recorder();
    // A2 starts in February, past the right edge of a 200-pixel chart.
    const shown = { ...picture(400), width: 200 };
    shown.rows = sample({ early_start: ["2026-01-05 08:00", "2026-02-02 08:00", "2026-02-02 08:00"], early_finish: ["2026-01-09 17:00", "2026-02-04 17:00", "2026-02-04 17:00"] });
    shown.times = timesOf(shown.rows);
    shown.logic = { ...shown.logic, mode: "selected", selected: 1, index: new Map([[1, [0]]]) };
    const drawn = drawBody(ctx, colours, shown);
    expect(drawn.arrows.map((a) => a.to)).toEqual([2]);
  });

  it("draws no arrow where a line between two bars on screen strays past the edge", () => {
    const { ctx } = recorder();
    // Both bars start 4 px from the left edge; an SS line between them runs out to the left of it.
    const shown = { ...picture(400), left: x("2026-01-05 08:00") - 4 };
    const links = { count: 1, id: [1], predecessor: [1], successor: [2], type: ["SS"], lag_hours: [0], driving: [true] } as unknown as import("../api").Links;
    shown.logic = { ...shown.logic, mode: "selected", selected: 1, links, index: new Map([[1, [0]], [2, [0]]]) };
    const drawn = drawBody(ctx, colours, shown);
    expect(drawn.lines).toHaveLength(1);
    expect(drawn.arrows).toEqual([]);
  });

  it("dims what's off a highlighted chain, and numbers the bars on it as the explain panel does", () => {
    const { ctx } = recorder();
    const alphas: number[] = [];
    const texts: string[] = [];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "globalAlpha") alphas.push(value as number);
        return true;
      },
      get: (target, key) =>
        key === "fillText" ? (text: string) => texts.push(text) : target[key as keyof CanvasRenderingContext2D],
    });
    const shown = picture(400, "none");
    // The chain runs A3 back to A1; A2 isn't on it.
    shown.logic = {
      ...shown.logic,
      path: { ids: new Set([1, 3]), relationships: new Set(), edges: new Set(), numbers: new Map([[3, 1], [1, 2]]), focus: null },
    };
    drawBody(watched, colours, shown);
    expect(alphas).toContain(0.85);
    expect(texts.filter((t) => t === "1" || t === "2").sort()).toEqual(["1", "2"]);
  });

  it("edges the driving path's outlines, lines and heads under the gold, and the focused bar not at all", () => {
    /** Each outline or line stroked, and each head filled: its style and width, in order. */
    const record = (drivingEdge: string) => {
      const { ctx } = recorder();
      const made: string[] = [];
      let [stroke, fill, width] = ["", "", 1];
      const watched = new Proxy(ctx, {
        set: (_target, key, value) => {
          if (key === "strokeStyle") stroke = value as string;
          if (key === "fillStyle") fill = value as string;
          if (key === "lineWidth") width = value as number;
          return true;
        },
        get: (target, key) => {
          if (key === "stroke" || key === "strokeRect") return () => made.push(`${key} ${stroke} ${width}`);
          if (key === "fill") return () => made.push(`fill ${fill}`);
          return target[key as keyof CanvasRenderingContext2D];
        },
      });
      const shown = picture(400, "all");
      // A1 drives A2 along the chain; the explain panel points at A2.
      shown.logic = { ...shown.logic, path: { ids: new Set([1, 2]), relationships: new Set([1]), edges: new Set(), focus: 2 } };
      drawBody(watched, { ...colours, drivingLine: "gold", drivingEdge, focus: "ink", muted: "grey" }, shown);
      return made;
    };
    const made = record("edge");
    // A1's outline: the edge, 1 px wider each side, then the gold. A2's: the focus colour alone.
    expect(made.filter((m) => m.startsWith("strokeRect"))).toEqual(["strokeRect edge 5", "strokeRect gold 3", "strokeRect ink 3"]);
    // The chain's line: its edge and the edge round its head, then the gold line and head over them.
    const line = made.filter((m) => /edge|gold/.test(m) && !m.startsWith("strokeRect"));
    expect(line).toEqual(["stroke edge 5", "fill edge", "stroke edge 2", "stroke gold 3", "fill gold"]);
    // With no edge, as the dark theme has, only the gold.
    const plain = record("transparent");
    expect(plain.some((m) => m.includes("transparent"))).toBe(false);
    expect(plain.filter((m) => m.startsWith("strokeRect"))).toEqual(["strokeRect gold 3", "strokeRect ink 3"]);
  });

  it("fills a critical bar solid red with an ink edge, and an ordinary bar with no edge", () => {
    const { ctx } = recorder();
    const fills: { style: string; h: number }[] = [];
    const edges: { style: string; width: number; h: number }[] = [];
    let [fill, stroke, width] = ["", "", 1];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "fillStyle") fill = value as string;
        if (key === "strokeStyle") stroke = value as string;
        if (key === "lineWidth") width = value as number;
        return true;
      },
      get: (target, key) => {
        if (key === "fillRect") return (_x: number, _y: number, _w: number, h: number) => fills.push({ style: fill, h });
        if (key === "strokeRect") return (_x: number, _y: number, _w: number, h: number) => edges.push({ style: stroke, width, h });
        return target[key as keyof CanvasRenderingContext2D];
      },
    });
    const shown = picture(400, "none");
    shown.rows = sample({ critical: [true, false, false] });
    drawBody(watched, { ...colours, text: "ink", critical: "red", bar: "steel" }, shown);
    const red = fills.filter((f) => f.style === "red");
    const steel = fills.filter((f) => f.style === "steel");
    // One solid block each: the critical bar as tall as the others.
    expect(red).toHaveLength(1);
    expect(steel).toHaveLength(2);
    expect(red[0]?.h).toBe(steel[0]?.h);
    expect(edges).toEqual([{ style: "ink", width: 1, h: (red[0]?.h ?? 0) - 1 }]);
  });

  it("edges a critical bar too narrow for an outline along its top and bottom", () => {
    const { ctx } = recorder();
    const fills: { style: string; y: number; h: number }[] = [];
    let fill = "";
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "fillStyle") fill = value as string;
        return true;
      },
      get: (target, key) =>
        key === "fillRect" ? (_x: number, y: number, _w: number, h: number) => fills.push({ style: fill, y, h }) : target[key as keyof CanvasRenderingContext2D],
    });
    const shown = picture(400, "none");
    // One working hour: under a pixel wide at this scale.
    shown.rows = sample({ critical: [true, false, false], remaining_duration_hours: [1, 40, 40], early_finish: ["2026-01-05 09:00", "2026-01-09 17:00", "2026-01-09 17:00"] });
    shown.times = timesOf(shown.rows);
    drawBody(watched, { ...colours, text: "ink", critical: "red", bar: "steel" }, shown);
    const red = fills.find((f) => f.style === "red");
    const ink = fills.filter((f) => f.style === "ink");
    expect(ink).toHaveLength(2);
    expect(ink.map((f) => f.h)).toEqual([1, 1]);
    expect(ink[0]?.y).toBe(red?.y);
    expect((ink[1]?.y ?? 0) + 1).toBe((red?.y ?? 0) + (red?.h ?? 0));
  });

  it("leaves a critical bar narrower than a pixel showing inside the driving path's edge", () => {
    const { ctx } = recorder();
    const fills: { style: string; x: number; w: number }[] = [];
    const rects: { style: string; x: number; w: number; width: number }[] = [];
    let [fill, stroke, width] = ["", "", 1];
    const watched = new Proxy(ctx, {
      set: (_target, key, value) => {
        if (key === "fillStyle") fill = value as string;
        if (key === "strokeStyle") stroke = value as string;
        if (key === "lineWidth") width = value as number;
        return true;
      },
      get: (target, key) => {
        if (key === "fillRect") return (x: number, _y: number, w: number) => fills.push({ style: fill, x, w });
        if (key === "strokeRect") return (x: number, _y: number, w: number) => rects.push({ style: stroke, x, w, width });
        return target[key as keyof CanvasRenderingContext2D];
      },
    });
    const shown = picture(400, "none");
    // One working hour, under a pixel wide at this scale, and a task with no length: each painted 1 px wide.
    shown.rows = sample({ critical: [true, true, false], remaining_duration_hours: [1, 0, 40], early_finish: ["2026-01-05 09:00", "2026-01-05 08:00", "2026-01-09 17:00"] });
    shown.times = timesOf(shown.rows);
    shown.logic = { ...shown.logic, path: { ids: new Set([1, 2]), relationships: new Set(), edges: new Set() } };
    drawBody(watched, { ...colours, critical: "red", drivingLine: "gold", drivingEdge: "edge" }, shown);
    const reds = fills.filter((f) => f.style === "red");
    const edges = rects.filter((r) => r.style === "edge");
    expect(reds).toHaveLength(2);
    expect(edges).toHaveLength(2);
    reds.forEach((red, n) => {
      const edge = edges[n];
      // The edge's inner sides fall outside the painted bar.
      expect((edge?.x ?? 0) + (edge?.width ?? 0) / 2).toBeLessThanOrEqual(red.x);
      expect((edge?.x ?? 0) + (edge?.w ?? 0) - (edge?.width ?? 0) / 2).toBeGreaterThanOrEqual(red.x + red.w);
    });
  });

  it("draws only the selected activity's lines, or none", () => {
    const { ctx } = recorder();
    expect(drawBody(ctx, colours, picture(400, "selected")).lines.map((l) => l.link)).toEqual([0]);
    expect(drawBody(ctx, colours, picture(400, "none")).lines).toEqual([]);
  });
});
