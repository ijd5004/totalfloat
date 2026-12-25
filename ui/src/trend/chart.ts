// Scales for the Trend view's milestone trend chart: the data date along the
// bottom, the forecast date up the side, one line for the project finish and
// one for each milestone chosen. Pure functions, so the drawing is a plain
// map from these numbers; every date, and whether a milestone was achieved,
// comes from the server's report.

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
  /** The milestone was achieved at this point, which ends its line. */
  achieved: boolean;
}

export interface Line {
  /** `finish`, or a milestone's Activity ID. */
  key: string;
  label: string;
  /** Where its label's baseline goes, moved apart from the others' where they'd meet. */
  labelY: number | null;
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

/** A label's baseline below its line's end, and the least room between two labels, in pixels. */
const LABEL_DROP = 4;
const LABEL_GAP = 14;

/**
 * The lines of `project`'s trend in a plot `width` by `height` pixels: data
 * dates from left to right, forecast dates from bottom to top. A single data
 * date sits in the middle, and so does a single forecast date. A milestone's
 * line ends at the first point where it was achieved, as `trend --html` draws it.
 */
export function chartOf(project: ProjectTrend, milestones: string[], width: number, height: number): Chart {
  const series = [
    { key: "finish", label: "Project finish", at: (p: TrendPoint) => ({ date: p.finish ?? null, achieved: false }) },
    ...milestones.map((code) => ({
      key: code,
      label: code,
      at: (p: TrendPoint) => {
        const reading = p.milestones.find((m) => m.code === code);
        return { date: reading?.date ?? null, achieved: reading?.achieved ?? false };
      },
    })),
  ];
  const xs: number[] = [];
  const ys: number[] = [];
  const raw = series.map((s) => {
    let ended = false;
    return project.points.map((point, index) => {
      if (ended) return null;
      const reading = s.at(point);
      ended = reading.achieved;
      const x = minutesOf(point.data_date);
      const forecast = reading.date;
      const y = minutesOf(forecast);
      if (x === null || y === null || forecast === null) return null;
      xs.push(x);
      ys.push(y);
      return { index, dataDate: point.data_date ?? "", forecast, x, y, achieved: reading.achieved };
    });
  });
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
    return { key: s.key, label: s.label, labelY: null as number | null, dots, path: path.trim() };
  });
  // Labels at the lines' ends, top to bottom, each at least a line of text
  // below the one above.
  const ends = lines.filter((line) => line.dots.length > 0).sort((a, b) => (a.dots.at(-1)?.y ?? 0) - (b.dots.at(-1)?.y ?? 0));
  let below = -Infinity;
  const placed = ends.map((line) => {
    below = Math.max((line.dots.at(-1)?.y ?? 0) + LABEL_DROP, below + LABEL_GAP);
    return below;
  });
  // Then up from the bottom, so none goes past the plot's foot.
  let above = height + LABEL_DROP;
  for (let k = placed.length - 1; k >= 0; k--) {
    above = Math.min(placed[k] ?? above, above);
    placed[k] = above;
    above -= LABEL_GAP;
  }
  ends.forEach((line, k) => {
    line.labelY = round(placed[k] ?? 0);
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
