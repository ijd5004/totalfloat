// Spans and lags as the app shows them, in days of a calendar or in hours,
// kept apart from the inspector's components so the edit controller can use
// them too.

import type { Rows, Summary } from "../api";
import { indexOf } from "../edit/cells";
import { hours, unitsShown } from "../grid/columns";

/** A span or float with its unit: days of the activity's calendar, or hours. */
export function spanLabel(value: number | null | undefined, perDay: number | null | undefined): string {
  if (value === null || value === undefined) return "";
  if (unitsShown() === "days" && perDay) return `${hours(value / perDay)}d`;
  return `${hours(value)}h`;
}

/**
 * The hours in a day a link's lag is counted in, by its project's lag
 * calendar option, as the engine counts it: the predecessor's calendar, the
 * successor's, or 24 hours. Null where the day isn't known here, as for the
 * project's default calendar, so the lag shows in hours.
 */
export function lagDay(rows: Rows, predecessor: number, successor: number, summary: Summary | null): number | null {
  const after = indexOf(rows, successor);
  const project = after === undefined ? undefined : rows.project[after];
  const option = summary?.inspect.projects.find((p) => p.id === project)?.options.lag_calendar ?? "predecessor";
  const dayOf = (id: number) => {
    const at = indexOf(rows, id);
    return at === undefined ? null : (rows.hours_per_day?.[at] ?? null);
  };
  switch (option) {
    case "predecessor":
      return dayOf(predecessor);
    case "successor":
      return dayOf(successor);
    case "24-hour":
      return 24;
    default:
      return null;
  }
}
