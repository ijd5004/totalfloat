// The finish and float the title block shows for the first project, and how
// the edits waiting move them. Nothing is calculated here: the float is the
// lowest total float the server gave an unfinished activity, and with edits
// waiting, the finish and the lowest float the preview gives.

import type { EditReport, Rows, Summary } from "../api";
import { minutesOf } from "../gantt/time";
import { spanText, unitsShown } from "../grid/columns";
import type { Outlook } from "./Bars";

/** How far a finish moved, in calendar days, or hours within a day: `+4d`, `−8h`. */
export function movedText(from: string | null | undefined, to: string | null | undefined): string | null {
  const minutes = minutesOf(to) - minutesOf(from);
  if (!Number.isFinite(minutes) || minutes === 0) return null;
  const sign = minutes > 0 ? "+" : "−";
  const size = Math.abs(minutes);
  return size < 24 * 60 ? `${sign}${Math.round(size / 6) / 10}h` : `${sign}${Math.round(size / (24 * 60))}d`;
}

/**
 * A float as the grid shows it: days of its activity's calendar, `perDay`
 * hours, or hours, with the unit the grid's title carries, and a minus sign
 * rather than a hyphen.
 */
function floatText(hours: number, perDay: number | null | undefined): string {
  const text = spanText(hours, perDay);
  const unit = text.endsWith("h") ? "" : unitsShown() === "hours" ? "h" : "d";
  return `${text.replace(/^-/, "−")}${unit}`;
}

/** The lowest total float among a project's unfinished activities. */
function lowest(rows: Rows, project: number): { text: string; hours: number } | null {
  let best: number | null = null;
  let at = -1;
  for (let i = 0; i < rows.count; i++) {
    if (rows.project[i] !== project || rows.status[i] === "completed") continue;
    const hours = rows.total_float_hours[i] ?? null;
    if (hours === null) continue;
    if (best === null || hours < best) {
      best = hours;
      at = i;
    }
  }
  return best === null ? null : { text: floatText(best, rows.hours_per_day?.[at]), hours: best };
}

export function outlookOf(rows: Rows | null, summary: Summary | null, preview: EditReport | null): Outlook {
  const project = summary?.inspect.projects[0];
  if (!rows || !project) return { float: null };
  const now = lowest(rows, project.id);
  const float = now?.text ?? null;
  const impact = preview?.projects.find((p) => p.id === project.id);
  if (!impact) return { float };
  // The float the edits leave, as the preview gives it.
  const after = impact.lowest_float;
  return {
    float,
    pending: {
      finish: impact.scheduled_finish,
      moved: movedText(impact.previous_finish, impact.scheduled_finish),
      float: after ? floatText(after.hours, after.hours_per_day) : null,
      lower: after !== null && now !== null && after.hours < now.hours,
    },
  };
}
