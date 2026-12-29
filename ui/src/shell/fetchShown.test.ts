import { describe, expect, it } from "vitest";
import { Api, ApiError } from "../api";
import { golden } from "../api/schemas/golden";
import { fetchShown } from "./Shell";

/** What the fake server answers a read: its body, status and view number. */
interface Answer {
  status?: number;
  body: unknown;
  view?: string | null;
}

const BODIES: Record<string, unknown> = {
  "/api/1/summary": golden["summary-1"],
  "/api/1/rows": golden["rows-1"],
  "/api/1/links": golden["links-1"],
  "/api/1/wbs": golden["wbs-1"],
  "/api/1/fields": golden["fields-1"],
};

const MOVED: Answer = {
  status: 409,
  body: {
    schema: "totalfloat.error/1",
    error: { code: "view-moved", message: "the view shown is no longer view 1", hint: "read what's shown again", problems: [] },
  },
};

/**
 * A server that shows view `views[n]` from the nth summary read on (the last
 * once they run out), and refuses a read for any other view, as `serve` does.
 * `refuse` refuses other reads too.
 */
function server(views: (string | null)[], refuse: (path: string, query: URLSearchParams) => Answer | null = () => null) {
  const asked: string[] = [];
  let summaries = 0;
  const fetcher = ((input: RequestInfo | URL) => {
    const url = new URL(String(input), "http://localhost");
    asked.push(url.pathname + url.search);
    if (url.pathname === "/api/1/summary") summaries += 1;
    const view = views[Math.min(summaries, views.length) - 1] ?? null;
    const asks = url.searchParams.get("view");
    const answer: Answer = refuse(url.pathname, url.searchParams) ??
      (asks !== null && asks !== view ? MOVED : { body: BODIES[url.pathname], view });
    const headers: Record<string, string> = { "content-type": "application/json" };
    if (answer.view) headers["x-totalfloat-view"] = answer.view;
    return Promise.resolve(new Response(JSON.stringify(answer.body), { status: answer.status ?? 200, headers }));
  }) as typeof fetch;
  return { api: new Api(null, fetcher), asked, summaries: () => summaries };
}

describe("fetchShown", () => {
  it("reads everything from the view the summary came from", async () => {
    const { api, asked } = server(["7"]);
    const shown = await fetchShown(api);
    expect(shown).not.toBeInstanceOf(ApiError);
    expect(shown instanceof ApiError ? null : shown.unpinned).toBe(false);
    expect(asked[0]).toBe("/api/1/summary");
    expect(asked.slice(1).sort()).toEqual(["/api/1/fields?view=7", "/api/1/links?view=7", "/api/1/rows?view=7", "/api/1/wbs?view=7"]);
  });

  it("reads without a view from a server that numbers none", async () => {
    const { api, asked } = server([null]);
    expect(await fetchShown(api)).not.toBeInstanceOf(ApiError);
    expect(asked.slice(1).sort()).toEqual(["/api/1/fields", "/api/1/links", "/api/1/rows", "/api/1/wbs"]);
  });

  it.each(["/api/1/rows", "/api/1/links", "/api/1/wbs", "/api/1/fields"])(
    "starts again from the summary when the view moves before %s is read",
    async (path) => {
      // Everything but `path` is read before the server moves on to view 2.
      let moved = false;
      const { api, summaries } = server(["1", "2"], (at, query) => {
        if (at === path && query.get("view") === "1") moved = true;
        return moved && query.get("view") === "1" ? MOVED : null;
      });
      const shown = await fetchShown(api);
      expect(shown).not.toBeInstanceOf(ApiError);
      expect(summaries()).toBe(2);
    },
  );

  it("starts again when the view moves before the leveled rows are read, keeping leveling on", async () => {
    // The server moves on to view 2 just before the leveled rows of view 1
    // are read; the plain rows of view 1 could still be read.
    const { api, asked, summaries } = server(["1", "2"], (at, query) =>
      at === "/api/1/rows" && query.get("level") !== null && query.get("view") === "1" ? MOVED : null,
    );
    const shown = await fetchShown(api, "resource_limited");
    expect(shown).not.toBeInstanceOf(ApiError);
    if (shown instanceof ApiError) return;
    expect(shown.levelRefused).toBeNull();
    expect(summaries()).toBe(2);
    expect(asked).toContain("/api/1/rows?view=2&level=resource_limited");
  });

  it("reads whatever is shown after three loads the view moved under", async () => {
    // Every read naming a view finds the server has moved on.
    const { api, asked, summaries } = server(["1"], (_, query) => (query.get("view") !== null ? MOVED : null));
    const shown = await fetchShown(api);
    expect(shown).not.toBeInstanceOf(ApiError);
    expect(summaries()).toBe(4);
    expect(asked.slice(-4).sort()).toEqual(["/api/1/fields", "/api/1/links", "/api/1/rows", "/api/1/wbs"]);
    // It says so, so the live feed's notices aren't skipped for it (#317).
    expect(shown instanceof ApiError ? null : shown.unpinned).toBe(true);
  });
});
