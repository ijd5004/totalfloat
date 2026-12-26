import type { ServerEvent } from "../api";

/** A point shown, its branch and head as one key; null when no head names it. */
export function pointOf(branch: string | null | undefined, head: string | null | undefined): string | null {
  return head ? `${branch ?? ""}\u0000${head}` : null;
}

/**
 * The point a live feed event names for what's shown: a `view`'s, or the
 * branch shown's new head when it moves. Null for any other event.
 */
function eventPoint(event: ServerEvent, branch: string | null): string | null {
  if (event.event === "view") return pointOf(event.branch, event.head);
  if (event.event === "branch" && event.change === "moved" && branch !== null && event.name === branch) {
    return pointOf(event.name, event.head);
  }
  return null;
}

/**
 * Whether a live feed event needs what's shown fetched again. `aimed` is the
 * point the latest load shows or is fetching, if known, and `branch` the
 * branch shown. A `view` of that point, or the branch shown moving to it,
 * adds nothing: a page that just recorded an edit is already fetching it.
 * Any other `view` or branch change loads.
 */
export function eventLoads(event: ServerEvent, aimed: string | null, branch: string | null): boolean {
  if (event.event !== "view" && event.event !== "branch") return false;
  const point = eventPoint(event, branch);
  return point === null || point !== aimed;
}

/**
 * What the page knows of its loads and of the live feed's notices, so each
 * point is fetched once. A notice skipped while a load is out holds only if
 * that load shows its point; otherwise, or if the load fails, the page loads
 * again. A load fetches the summary first, so the rest is of the point the
 * summary names or a later one.
 */
export class Following {
  /** The point the latest load shows or is fetching, once known. */
  private aimed: string | null = null;
  /** The branch shown, for the point an edit's answer names. */
  private branch: string | null = null;
  /** Whether the latest load is still out. */
  private out = false;
  /** Notices skipped while the latest load was out, by point. */
  private readonly skipped = new Set<string>();

  /** A load started, for `point` if what asked for it knows the point. */
  started(point: string | null): void {
    this.aimed = point;
    this.out = true;
  }

  /**
   * The latest load finished, showing the summary's `branch` and `head`, or
   * failed (`shown` false). Whether to load again, for a skipped notice it
   * didn't show.
   */
  finished(shown: boolean, branch: string | null, head: string | null): boolean {
    this.out = false;
    const fetched = shown ? pointOf(branch, head) : null;
    const unmet = [...this.skipped].some((point) => point !== fetched);
    this.skipped.clear();
    if (unmet) return true;
    this.aimed = fetched;
    if (shown) this.branch = branch;
    return false;
  }

  /** A feed notice: whether to load, and for what point. */
  heard(event: ServerEvent): { load: boolean; point: string | null } {
    const point = eventPoint(event, this.branch);
    if (eventLoads(event, this.aimed, this.branch)) return { load: true, point };
    if (point !== null && this.out) this.skipped.add(point);
    return { load: false, point: null };
  }

  /**
   * After a change whose answer named the server's `head`: the point to load
   * for, and whether the load still out is for it, so none need start. A
   * change that waits holds like a skipped notice: if that load fails or
   * shows another point, the page loads again.
   */
  after(head: string | null | undefined): { point: string | null; waits: boolean } {
    const point = pointOf(this.branch, head);
    const waits = this.out && point !== null && point === this.aimed;
    if (waits) this.skipped.add(point);
    return { point, waits };
  }
}
