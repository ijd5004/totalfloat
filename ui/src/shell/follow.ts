import type { ServerEvent } from "../api";

/** A point shown, its branch and head as one key; null when no head names it. */
export function pointOf(branch: string | null | undefined, head: string | null | undefined): string | null {
  return head ? `${branch ?? ""}\u0000${head}` : null;
}

/**
 * Whether a live feed event needs what's shown fetched again. `aimed` is the
 * point the latest load shows or is fetching, if known, and `branch` the
 * branch shown. A `view` of that point adds nothing: a page that just recorded
 * an edit is already fetching it. The branch shown moving is left to the
 * `view` event: the server announces every view it shows, and the store can
 * move before the server shows its new head.
 */
export function eventLoads(event: ServerEvent, aimed: string | null, branch: string | null): boolean {
  switch (event.event) {
    case "view": {
      const point = pointOf(event.branch, event.head);
      return point === null || point !== aimed;
    }
    case "branch":
      return !(event.change === "moved" && branch !== null && event.name === branch);
    default:
      return false;
  }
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

  /**
   * A load started, for `point` if what asked for it knows the point. It
   * reads the summary after every notice heard so far, so the notices an
   * earlier load skipped are this one's to meet no longer.
   */
  started(point: string | null): void {
    this.aimed = point;
    this.out = true;
    this.skipped.clear();
  }

  /**
   * The latest load finished, showing the summary's `branch` and `head`, or
   * failed (`shown` false). Whether to load again, for a skipped notice it
   * didn't show. A load whose reads weren't `pinned` to the summary's view
   * may show a later view in its rows than its summary names, so it meets
   * no notice and the next of its point loads.
   */
  finished(shown: boolean, branch: string | null, head: string | null, pinned = true): boolean {
    this.out = false;
    const fetched = shown && pinned ? pointOf(branch, head) : null;
    const unmet = [...this.skipped].some((point) => point !== fetched);
    this.skipped.clear();
    if (unmet) return true;
    this.aimed = fetched;
    if (shown) this.branch = branch;
    return false;
  }

  /** A feed notice: whether to load, and for what point. */
  heard(event: ServerEvent): { load: boolean; point: string | null } {
    const point = event.event === "view" ? pointOf(event.branch, event.head) : null;
    if (eventLoads(event, this.aimed, this.branch)) return { load: true, point };
    if (point !== null && this.out) this.skipped.add(point);
    return { load: false, point: null };
  }

  /**
   * After a change whose answer named the server's `head`, and the `branch`
   * it recorded on if it names one: the point to load for, whether the load
   * still out is for it, and whether a finished load already shows it, so
   * none need start. A change that waits holds like a skipped notice: if
   * that load fails or shows another point, the page loads again. With no
   * branch named, a finished load isn't taken: the server may show another
   * branch at that head.
   */
  after(
    head: string | null | undefined,
    branch: string | null = null,
  ): { point: string | null; waits: boolean; shown: boolean } {
    const point = pointOf(this.branch, head);
    const waits = this.out && point !== null && point === this.aimed;
    if (waits) this.skipped.add(point);
    const shown = !this.out && branch !== null && branch === this.branch && point !== null && point === this.aimed;
    return { point, waits, shown };
  }
}
