// The rows of "Why the finish moved": each step of an attribution as a bar
// from the finish before it to the finish after it, on one date scale, so
// the rows read as a waterfall from the first finish to the last. Pure
// functions, so the drawing is a plain map from these numbers.

import type { Attribution } from "../api";

export type ProjectAttribution = Attribution["projects"][number];
export type Step = ProjectAttribution["steps"][number];
export type Ranked = NonNullable<NonNullable<Step["ranking"]>["shown"]>[number];

/** Which way a row moved the finish. */
export type Way = "later" | "earlier" | "none" | "unknown";

export interface Bar {
  /** The step's kind, or `residual` for the movement the steps didn't carry. */
  kind: Step["kind"] | "residual";
  /** Edits in the step; none for the residual. */
  edits: number | null;
  /** Working hours on the project calendar. Positive is later. */
  hours: number | null;
  before: string | null;
  after: string | null;
  way: Way;
  /** Whether both its dates are known, so it has a bar. */
  dated: boolean;
  /** Left edge and width, as shares of the scale from 0 to 1. */
  x: number;
  width: number;
}

/** Minutes since 1970 of a civil date written `YYYY-MM-DD HH:MM`, or null. */
export function minutesOf(date: string | null | undefined): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2})$/.exec(date ?? "");
  if (!m) return null;
  const [, y, mo, d, h, mi] = m.map(Number) as [number, number, number, number, number, number];
  return Date.UTC(y, mo - 1, d, h, mi) / 60000;
}

function wayOf(hours: number | null): Way {
  if (hours === null) return "unknown";
  if (hours > 0) return "later";
  if (hours < 0) return "earlier";
  return "none";
}

/**
 * One bar per step, then the residual when there is one, each from the
 * finish before it to the finish after it. The scale runs from the earliest
 * of those dates to the latest; a row whose dates aren't known has no bar.
 */
export function barsOf(project: ProjectAttribution): Bar[] {
  const rows: Omit<Bar, "x" | "width" | "dated">[] = [];
  let before = project.finish.calculated_from ?? null;
  for (const step of project.steps) {
    const after = step.finish.date ?? null;
    const hours = step.finish.moved_hours ?? null;
    rows.push({ kind: step.kind, edits: step.edits, hours, before, after, way: wayOf(hours) });
    before = after;
  }
  const residual = project.finish.residual_hours ?? null;
  if (residual !== null && residual !== 0) {
    const after = project.finish.calculated_to ?? null;
    rows.push({ kind: "residual", edits: null, hours: residual, before: project.finish.replayed ?? before, after, way: wayOf(residual) });
  }
  const known = rows.flatMap((row) => [minutesOf(row.before), minutesOf(row.after)]).filter((m): m is number => m !== null);
  const low = known.length ? Math.min(...known) : 0;
  const high = known.length ? Math.max(...known) : 0;
  const span = high - low;
  return rows.map((row) => {
    const a = minutesOf(row.before);
    const b = minutesOf(row.after);
    if (a === null || b === null) return { ...row, dated: false, x: 0, width: 0 };
    if (span === 0) return { ...row, dated: true, x: 0, width: 0 };
    return { ...row, dated: true, x: (Math.min(a, b) - low) / span, width: Math.abs(b - a) / span };
  });
}

/** A ranked subject as words: an activity's ID, or a link as `A → B FS`. */
export function subjectWords(ranked: Ranked): string {
  const subject = ranked.subject;
  return subject.kind === "activity"
    ? subject.activity
    : `${subject.predecessor} → ${subject.successor} ${subject.link_type}`;
}

/** The activity a ranked subject selects: the activity, or a link's successor. */
export function subjectActivity(ranked: Ranked): string {
  const subject = ranked.subject;
  return subject.kind === "activity" ? subject.activity : subject.successor;
}

/** A step's kind as words. */
export function kindWords(kind: Bar["kind"]): string {
  const words: Record<Bar["kind"], string> = {
    progress: "Progress",
    calendars: "Calendars",
    activities: "Added and deleted activities",
    logic: "Logic",
    durations: "Durations",
    constraints: "Constraints",
    other: "Other changes",
    edits: "Edits",
    changeset: "Changeset",
    residual: "Not carried by the steps",
  };
  return words[kind];
}
