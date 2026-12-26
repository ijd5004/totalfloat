import type { ServerEvent } from "../api";

/** A point shown, its branch and head as one key; null when no head names it. */
export function pointOf(branch: string | null | undefined, head: string | null | undefined): string | null {
  return head ? `${branch ?? ""}\u0000${head}` : null;
}

/**
 * Whether a live feed event needs what's shown fetched again. `aimed` is the
 * point the latest load shows or is fetching, if known, and `branch` the
 * branch shown. A `view` of that point adds nothing: a page that just recorded
 * an edit is already fetching it. The branch shown moving moves the view too,
 * and the `view` event that follows fetches it.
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
