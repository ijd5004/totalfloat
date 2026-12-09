// Scales for the Trend view's milestone trend chart: the data date along the
// bottom, the forecast date up the side, one line for the project finish and
// one for each milestone chosen. Pure functions, so the drawing is a plain
// map from these numbers; every date comes from the server's report.

import type { TrendReport } from "../api";
import { minutesOf } from "../history/waterfall";

export type ProjectTrend = TrendReport["projects"][number];
export type TrendPoint = ProjectTrend["points"][number];

/** One point of a line, in pixels, with the report's dates it stands for. */
export interface Dot {
  /** The point's index in the project's series. */
  index: number;
  dataDate: string;
  forecast: string;
  x: number;
  y: number;
}

export interface Line {
  /** `finish`, or a milestone's Activity ID. */
  key: string;
  label: string;
  dots: Dot[];
  /** An SVG path through the dots, broken where a point has no date. */
  path: string;
}

export interface Chart {
  lines: Line[];
  /** The earliest and latest data dates, and forecast dates, the scales run between. */
  x: { first: string; last: string } | null;
  y: { first: string; last: string } | null;
}

const round = (n: number) => Math.round(n * 100) / 100;

/**
 * The lines of `project`'s trend in a plot `width` by `height` pixels: data
 * dates from left to right, forecast dates from bottom to top. A single data
 * date sits in the middle, and so does a single forecast date.
 */
export function chartOf(project: ProjectTrend, milestones: string[], width: number, height: number): Chart {
  const series = [
    { key: "finish", label: "Project finish", at: (p: TrendPoint) => p.finish ?? null },
    ...milestones.map((code) => ({
      key: code,
      label: code,
      at: (p: TrendPoint) => p.milestones.find((m) => m.code === code)?.date ?? null,
    })),
  ];
  const xs: number[] = [];
  const ys: number[] = [];
  const raw = series.map((s) =>
    project.points.map((point, index) => {
      const x = minutesOf(point.data_date);
      const forecast = s.at(point);
      const y = minutesOf(forecast);
      if (x === null || y === null || forecast === null) return null;
      xs.push(x);
      ys.push(y);
      return { index, dataDate: point.data_date ?? "", forecast, x, y };
    }),
  );
  const scale = (values: number[], length: number, flip: boolean) => {
    if (values.length === 0) return () => length / 2;
    const low = Math.min(...values);
    const span = Math.max(...values) - low;
    return (v: number) => {
      const share = span === 0 ? 0.5 : (v - low) / span;
      return round((flip ? 1 - share : share) * length);
    };
  };
  const toX = scale(xs, width, false);
  const toY = scale(ys, height, true);
  const lines = series.map((s, k) => {
    const dots: Dot[] = [];
    let path = "";
    let pen = false;
    for (const at of raw[k] ?? []) {
      if (!at) {
        pen = false;
        continue;
      }
      const dot = { ...at, x: toX(at.x), y: toY(at.y) };
      dots.push(dot);
      path += `${pen ? "L" : "M"}${dot.x} ${dot.y} `;
      pen = true;
    }
    return { key: s.key, label: s.label, dots, path: path.trim() };
  });
  const text = (minutes: number[], dates: string[]) => {
    if (minutes.length === 0) return null;
    const low = Math.min(...minutes);
    const high = Math.max(...minutes);
    return { first: dates[minutes.indexOf(low)] ?? "", last: dates[minutes.indexOf(high)] ?? "" };
  };
  const all = raw.flat().filter((d): d is NonNullable<typeof d> => d !== null);
  return {
    lines,
    x: text(
      all.map((d) => d.x),
      all.map((d) => d.dataDate),
    ),
    y: text(
      all.map((d) => d.y),
      all.map((d) => d.forecast),
    ),
  };
}
