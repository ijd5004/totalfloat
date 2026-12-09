// What an edit did, as the edit report's `applied` lines say it, in the units
// the app shows. The edit engine writes each span in hours ("A4 duration:
// original 32h to 24h, …"); here a span follows the Hours or days setting, in
// days of the activity's calendar, and a lag in days of its link's lag
// calendar, as the grid and inspector show them. Only the lines that carry a
// span are rewritten, by their known forms; any other line is kept as it is.

import type { Rows, Summary } from "../api";
import { lagDay, spanLabel } from "../inspector/spans";

/** A span as the engine writes it: hours, up to two decimals. */
const SPAN = /(-?\d+(?:\.\d+)?)h\b/g;

/** Lines about one activity whose spans count in its calendar's days. */
const ACTIVITY = [
  /^duration: original \S+ to \S+, remaining \S+ to \S+$/,
  /^is [^,]+, with \S+ remaining$/,
  /^added, \S+ long, with no links yet$/,
  /^type changed, and its \S+ duration is now zero$/,
  /^type changed, with a duration of \S+$/,
];

/** A link added or changed: `A1 to A2 SS added, lag 8h`, `A1 to A2 is now FS, lag 0h`. */
const LINK = /^(\S+) to (\S+) (.+ added|is now [^,]+), lag (-?\d+(?:\.\d+)?)h$/;

/** An activity's `task_id` and hours in a day, by its Activity ID, which a link to another project prefixes with its project. */
function find(rows: Rows, named: string): { id: number; perDay: number | null } | null {
  const code = named.includes(":") ? named.slice(named.indexOf(":") + 1) : named;
  const at = rows.code.indexOf(code);
  if (at < 0) return null;
  return { id: rows.id[at] ?? -1, perDay: rows.hours_per_day?.[at] ?? null };
}

/**
 * `line` with its spans in the units shown, using `rows` for each activity's
 * day and `summary` for a project's lag calendar. What the engine adds after
 * a `; `, such as the units that followed a duration, is kept as it is.
 */
export function appliedText(line: string, rows: Rows | null, summary: Summary | null): string {
  if (!rows) return line;
  const cut = line.indexOf("; ");
  const [head, tail] = cut < 0 ? [line, ""] : [line.slice(0, cut), line.slice(cut)];
  return `${spansIn(head, rows, summary)}${tail}`;
}

function spansIn(line: string, rows: Rows, summary: Summary | null): string {
  const link = LINK.exec(line);
  if (link) {
    const [, from = "", to = "", what = "", lag = "0"] = link;
    const [before, after] = [find(rows, from), find(rows, to)];
    const perDay = before && after ? lagDay(rows, before.id, after.id, summary) : null;
    const hours = Number(lag);
    return `${from} to ${to} ${what}, lag ${hours === 0 ? "0" : spanLabel(hours, perDay)}`;
  }
  const space = line.indexOf(" ");
  const rest = line.slice(space + 1);
  if (space < 0 || !ACTIVITY.some((form) => form.test(rest))) return line;
  const code = line.slice(0, space);
  const perDay = find(rows, code)?.perDay ?? null;
  return `${code} ${rest.replace(SPAN, (_, hours: string) => spanLabel(Number(hours), perDay))}`;
}
