import { describe, expect, it } from "vitest";

import { golden } from "../api/schemas/golden";
import { amount, barsOf, supplyPath, topOf } from "./capacity";

type Line = (typeof golden)["portfolio-capacity-1"]["resources"][number];

function line(periods: [string, number, number | null, boolean][]): Line {
  const base = golden["portfolio-capacity-1"].resources[0];
  if (!base) throw new Error("the golden capacity has no resource");
  return { ...base, periods: periods.map(([start, demand, supply, over]) => ({ start, demand, supply, over })) };
}

describe("the capacity chart", () => {
  it("scales demand and supply together, the larger reaching the top", () => {
    const bars = barsOf(
      line([
        ["2026-01-05", 20, 40, false],
        ["2026-01-12", 80, 40, true],
      ]),
      200,
      100,
    );
    expect(bars.map((b) => [b.x, b.y, b.supplyY, b.over])).toEqual([
      [0, 75, 50, false],
      [100, 0, 50, true],
    ]);
  });

  it("leaves out the supply line where there's no limit", () => {
    const [bar] = barsOf(line([["2026-01-05", 10, null, false]]), 100, 100);
    expect(bar?.supplyY).toBeNull();
    expect(bar?.y).toBe(0);
  });

  it("draws the supply as one line stepping across the periods, broken where a period has none", () => {
    const periods = line([
      ["2026-01-05", 20, 40, false],
      ["2026-01-12", 80, 60, true],
      ["2026-01-19", 10, null, false],
      ["2026-01-26", 10, 40, false],
    ]);
    expect(topOf(periods)).toBe(80);
    expect(supplyPath(barsOf(periods, 200, 100), 200)).toBe("M0 50 H50 V25 H100 M150 50 H200");
    expect(supplyPath(barsOf(line([["2026-01-05", 10, null, false]]), 100, 100), 100)).toBe("");
  });

  it("writes amounts as a planner reads them", () => {
    expect(amount(12947.77)).toBe("12,948");
    expect(amount(2.25)).toBe("2.3");
  });
});
