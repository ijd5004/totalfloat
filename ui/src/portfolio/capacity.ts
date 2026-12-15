// Scales for the Projects view's capacity chart: each period's
// demand as a bar against its supply as a line, over-allocated bars marked.

import type { CapacityReport } from "../api";

type Line = CapacityReport["resources"][number];

export interface Bar {
  start: string;
  demand: number;
  supply: number | null;
  over: boolean;
  x: number;
  width: number;
  /** Top of the demand bar; the bottom is the chart's height. */
  y: number;
  /** The supply's height, or null without a supply. */
  supplyY: number | null;
}

/** What the top of the chart stands for: the larger of the tallest demand and supply. */
export function topOf(line: Line): number {
  return Math.max(...line.periods.map((p) => Math.max(p.demand, p.supply ?? 0)), 0);
}

/** Bars scaled so the larger of the tallest demand and supply reaches the top. */
export function barsOf(line: Line, width: number, height: number): Bar[] {
  const periods = line.periods;
  const step = width / Math.max(periods.length, 1);
  const top = topOf(line);
  const scale = (v: number) => (top > 0 ? height - (v / top) * height : height);
  return periods.map((p, k) => ({
    start: p.start,
    demand: p.demand,
    supply: p.supply ?? null,
    over: p.over,
    x: k * step,
    width: Math.max(step - 1, 1),
    y: scale(p.demand),
    supplyY: p.supply == null ? null : scale(p.supply),
  }));
}

/**
 * The supply as an SVG path: a level step across each period that has one,
 * joined to the next period's step, and broken where a period has none, as
 * the Resources view draws a limit.
 */
export function supplyPath(bars: readonly Bar[], width: number): string {
  const step = width / Math.max(bars.length, 1);
  return bars
    .map((b, k) => {
      if (b.supplyY === null) return "";
      const joined = bars[k - 1]?.supplyY != null;
      return `${joined ? `V${b.supplyY}` : `M${b.x} ${b.supplyY}`} H${b.x + step}`;
    })
    .filter((part) => part !== "")
    .join(" ");
}

/** A number as a planner reads it: whole above 10, else to one place. */
export function amount(n: number): string {
  return Math.abs(n) >= 10 ? Math.round(n).toLocaleString("en-US") : n.toFixed(1);
}
