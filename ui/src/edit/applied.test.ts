import { afterEach, describe, expect, it } from "vitest";

import type { Summary } from "../api";
import { showUnits } from "../grid/columns";
import { appliedText } from "./applied";
import { sample } from "./fixture";

/** A1 and A2 on 8-hour days, A3 on a 10-hour day. */
const rows = sample({ hours_per_day: [8, 8, 10] });

afterEach(() => showUnits("days"));

describe("what an edit did, in the units shown", () => {
  it("gives a duration change in days of the activity's calendar", () => {
    showUnits("days");
    expect(appliedText("A2 duration: original 40h to 48h, remaining 16h to 16h", rows, null)).toBe(
      "A2 duration: original 5d to 6d, remaining 2d to 2d",
    );
    expect(appliedText("A3 duration: original 15h to 10h, remaining 15h to 10h", rows, null)).toBe(
      "A3 duration: original 1.5d to 1d, remaining 1.5d to 1d",
    );
    expect(appliedText("A1 is in progress, with 12h remaining", rows, null)).toBe("A1 is in progress, with 1.5d remaining");
    // What follows a duration change stays as the engine wrote it.
    expect(appliedText("A2 duration: original 40h to 48h, remaining 16h to 16h; CC: budgeted units per hour 1 to 0", rows, null)).toBe(
      "A2 duration: original 5d to 6d, remaining 2d to 2d; CC: budgeted units per hour 1 to 0",
    );
    expect(appliedText("A1 added, 16h long, with no links yet", rows, null)).toBe("A1 added, 2d long, with no links yet");
    expect(appliedText("A1 type changed, and its 8h duration is now zero", rows, null)).toBe("A1 type changed, and its 1d duration is now zero");
  });

  it("keeps hours when hours are chosen", () => {
    showUnits("hours");
    expect(appliedText("A2 duration: original 40h to 48h, remaining 16h to 16h", rows, null)).toBe(
      "A2 duration: original 40h to 48h, remaining 16h to 16h",
    );
  });

  it("gives a lag in days of the link's lag calendar", () => {
    showUnits("days");
    expect(appliedText("A1 to A3 FS added, lag 8h", rows, null)).toBe("A1 to A3 FS added, lag 1d");
    expect(appliedText("A1 to A3 is now SS, lag -1.33h", rows, null)).toBe("A1 to A3 is now SS, lag -0.17d");
    expect(appliedText("A1 to A3 is now FS, lag 0h", rows, null)).toBe("A1 to A3 is now FS, lag 0");
    // Counted on the successor's calendar where its project says so.
    const summary = { inspect: { projects: [{ id: 7, options: { lag_calendar: "successor" } }] } } as unknown as Summary;
    expect(appliedText("A1 to A3 FS added, lag 10h", rows, summary)).toBe("A1 to A3 FS added, lag 1d");
  });

  it("keeps lines without a span, an activity it can't find, and a span in a name", () => {
    showUnits("days");
    for (const line of [
      "A2 deleted, with 1 link and 0 assignments",
      "A9 duration: original 40h to 48h, remaining 16h to 16h",
      "A1 renamed to Shift 8h",
    ]) {
      expect(appliedText(line, rows, null)).toBe(line);
    }
    expect(appliedText("A2 duration: original 40h to 48h, remaining 16h to 16h", null, null)).toBe(
      "A2 duration: original 40h to 48h, remaining 16h to 16h",
    );
  });
});
