// The theme's colours that carry meaning, measured from the tokens in
// styles.css: contrast on the backgrounds they're drawn on, and the pairs
// that must stay apart. Vitest hands CSS imports over empty, so the file is
// read as text.

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { DIMMED, PAPER_COLOURS } from "./gantt/draw";

// With Unix line ends, as a Windows checkout may not have them.
const css = readFileSync(new URL("./styles.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");

/** The custom properties set in the first block after `opening`. */
function tokens(opening: string): Map<string, string> {
  const start = css.indexOf(opening);
  const end = css.indexOf("}", start);
  const found = new Map<string, string>();
  for (const [, name, value] of css.slice(start, end).matchAll(/(--[\w-]+):\s*([^;]+);/g)) found.set(name ?? "", (value ?? "").trim());
  return found;
}

const light = tokens(":root {");
const dark = new Map([...light, ...tokens("@media (prefers-color-scheme: dark) {\n  :root {")]);

function token(theme: Map<string, string>, name: string): string {
  const value = theme.get(name);
  if (value === undefined || !/^#[0-9a-f]{6}$/i.test(value)) throw new Error(`${name} is ${value}, not a colour`);
  return value;
}

function rgb(hex: string): [number, number, number] {
  return [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];
}

function linear(channel: number): number {
  const c = channel / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function luminance(hex: string): number {
  const [r, g, b] = rgb(hex).map(linear) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio. */
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

/** `top` drawn at `alpha` over `under`, as the canvas draws it. */
function over(top: string, under: string, alpha: number): string {
  const [t, u] = [rgb(top), rgb(under)];
  return `#${t.map((c, i) => Math.round(alpha * c + (1 - alpha) * (u[i] ?? 0)).toString(16).padStart(2, "0")).join("")}`;
}

/** CIE 1976 colour difference, in CIELAB. */
function difference(a: string, b: string): number {
  const lab = (hex: string) => {
    const [r, g, bl] = rgb(hex).map(linear) as [number, number, number];
    const xyz = [
      (0.4124 * r + 0.3576 * g + 0.1805 * bl) / 0.95047,
      0.2126 * r + 0.7152 * g + 0.0722 * bl,
      (0.0193 * r + 0.1192 * g + 0.9505 * bl) / 1.08883,
    ].map((t) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116)) as [number, number, number];
    return [116 * xyz[1] - 16, 500 * (xyz[0] - xyz[1]), 200 * (xyz[1] - xyz[2])];
  };
  const [p, q] = [lab(a), lab(b)];
  return Math.hypot(...p.map((v, i) => v - (q[i] ?? 0)));
}

/** The page, a band and a selected row: the backgrounds the Gantt draws marks on. */
function backgrounds(theme: Map<string, string>): string[] {
  return ["--bg", "--bg-raised", "--bg-chosen"].map((name) => token(theme, name));
}

/** The lowest contrast of `colour` over `theme`'s backgrounds, at `alpha`. */
function lowest(theme: Map<string, string>, colour: string, alpha = 1): number {
  return Math.min(...backgrounds(theme).map((under) => contrast(over(colour, under, alpha), under)));
}

describe("the theme's colours", () => {
  it("draws critical bars in a bright red of their own in light, 3:1 on the page, a band and a selected row", () => {
    expect(token(light, "--critical")).toBe("#e02020");
    expect(token(light, "--critical")).not.toBe(token(light, "--bad"));
    expect(lowest(light, token(light, "--critical"))).toBeGreaterThanOrEqual(3);
    expect(lowest(dark, token(dark, "--critical"))).toBeGreaterThanOrEqual(3);
  });

  it("keeps critical bars off a highlighted path at 3:1, faded", () => {
    expect(lowest(light, token(light, "--critical"), DIMMED)).toBeGreaterThanOrEqual(3);
    expect(lowest(dark, token(dark, "--critical"), DIMMED)).toBeGreaterThanOrEqual(3);
  });

  it("keeps red text at 4.5:1, apart from the bars' brighter red", () => {
    expect(lowest(light, token(light, "--bad"))).toBeGreaterThanOrEqual(4.5);
    expect(lowest(dark, token(dark, "--bad"))).toBeGreaterThanOrEqual(4.5);
  });

  it("prints critical work in the light theme's critical red", () => {
    expect(PAPER_COLOURS.critical).toBe(token(light, "--critical"));
  });

  it("draws the driving path in bright gold in light, with a dark edge at 3:1 on the page, a band and a selected row", () => {
    expect(token(light, "--driving-line")).toBe("#ffb000");
    expect(token(light, "--driving-line")).toBe(token(light, "--driving"));
    // Gold alone doesn't reach 3:1 on light paper; the edge does.
    expect(lowest(light, token(light, "--driving-line"))).toBeLessThan(3);
    expect(lowest(light, token(light, "--driving-edge"))).toBeGreaterThanOrEqual(3);
    // And the edge sets the gold apart from itself.
    expect(contrast(token(light, "--driving-edge"), token(light, "--driving-line"))).toBeGreaterThanOrEqual(3);
  });

  it("leaves the dark theme's driving path gold with no edge", () => {
    expect(token(dark, "--driving-line")).toBe("#ffb000");
    expect(dark.get("--driving-edge")).toBe("transparent");
    expect(lowest(dark, token(dark, "--driving-line"))).toBeGreaterThanOrEqual(3);
  });

  it("keeps critical red apart from the resource critical path's colour", () => {
    for (const theme of [light, dark]) {
      expect(difference(token(theme, "--critical"), token(theme, "--leveled-critical"))).toBeGreaterThanOrEqual(20);
    }
  });

  it("keeps the focus outline apart from the driving path", () => {
    // In light, the focused outline is near-black and the path gold: far apart in lightness too.
    expect(contrast(token(light, "--focus"), token(light, "--driving-line"))).toBeGreaterThanOrEqual(3);
    for (const theme of [light, dark]) {
      expect(difference(token(theme, "--focus"), token(theme, "--driving-line"))).toBeGreaterThanOrEqual(20);
    }
  });
});
