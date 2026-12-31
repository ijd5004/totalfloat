// Draws the Gantt: one bar per row on screen, from the dates the server sent,
// placed linearly on the time axis. Nothing is drawn off screen, so a frame
// costs the same at 50 or 50,000 activities.

import type { Links, Rows } from "../api";
import { fontOf, themeOf } from "../canvas";
import type { Arranged } from "../grid/model";
import { type LinkType, type Point, edgesOf, route } from "./lines";
import { type Scale, type Tick, type Times, minutesOf, xOf } from "./time";

export interface Colours {
  bg: string;
  band: string;
  chosen: string;
  line: string;
  text: string;
  muted: string;
  bar: string;
  critical: string;
  actual: string;
  float: string;
  summary: string;
  dataDate: string;
  today: string;
  font: string;
  /**
   * Gold for a driving path or an explain chain: `driving` fills a mark,
   * with `drivingInk` on it and round it; `drivingLine` outlines and joins
   * marks on the page, and `drivingEdge` edges those outlines and lines
   * about 1 px each side, where gold alone wouldn't read on light paper.
   * `transparent` or empty draws no edge.
   */
  driving: string;
  drivingInk: string;
  drivingLine: string;
  drivingEdge: string;
  /** Neutral, for what the explain panel points at. */
  focus: string;
  /** Leveled dates, drawn under the plain bar while leveling is on. */
  leveled: string;
  /** The resource critical path's leveled bars and the resource links on it. */
  leveledCritical: string;
}

/** How strongly what's off a highlighted path shows: fainter, with its bars still 3:1 on the page and on a selected row. */
export const DIMMED = 0.85;

/** The driving path's outlines and lines: gold this wide, and its edge this much wider, about 1 px each side. */
export const PATH_WIDTH = 3;
export const PATH_EDGE = 2;

/** Whether the theme edges the driving path. */
function edged(colours: Colours): boolean {
  return colours.drivingEdge !== "" && colours.drivingEdge !== "transparent";
}

/** The theme's colours, from the CSS variables on `element`. */
/**
 * Colours on paper, which is always light: the light theme's tokens (the top
 * of styles.css), whatever theme the screen is in.
 */
export const PAPER_COLOURS = {
  critical: "#e02020",
  other: "#44729f",
  actual: "#58606e",
  band: "#08111f",
  raised: "#f2f5fd",
  line: "#d0d6e4",
  muted: "#58606e",
  float: "#58606e",
  dataDate: "#08111f",
  /** The edge round critical work. */
  ink: "#08111f",
} as const;

export function coloursOf(element: Element): Colours {
  const v = themeOf(element);
  return {
    bg: v("--bg", "#fff"),
    band: v("--bg-raised", "#f2f5fd"),
    chosen: v("--bg-chosen", "#e6ecfa"),
    line: v("--line", "#d0d6e4"),
    text: v("--text", "#08111f"),
    muted: v("--muted", "#58606e"),
    bar: v("--steel", "#44729f"),
    critical: v("--critical", "#e02020"),
    actual: v("--graphite", "#58606e"),
    float: v("--muted", "#58606e"),
    summary: v("--text", "#08111f"),
    dataDate: v("--text", "#08111f"),
    today: v("--live", "#4a7300"),
    font: fontOf(v),
    driving: v("--driving", "#ffb000"),
    drivingInk: v("--driving-ink", "#3d2600"),
    drivingLine: v("--driving-line", "#ffb000"),
    drivingEdge: v("--driving-edge", "#4a3200"),
    focus: v("--focus", "#08111f"),
    leveled: v("--leveled", "#7b3fa0"),
    leveledCritical: v("--leveled-critical", "#c2185b"),
  };
}

export interface Picture {
  rows: Rows;
  arranged: Arranged;
  times: Times;
  scale: Scale;
  /** Scroll offsets: `top` is the grid's, `left` the Gantt's own. */
  top: number;
  left: number;
  width: number;
  height: number;
  rowHeight: number;
  active: number;
  /** Each project's data date, in minutes, by `proj_id`. */
  dataDates: ReadonlyMap<number, number>;
  /** Today's line, when it's turned on. */
  today: number | null;
  /** The bottom tier's cells, for faint gridlines. */
  grid: Tick[];
  /** Relationships to draw, when there are any. */
  logic?: Logic | undefined;
  /** Whether the rows carry leveled dates, which are drawn under the plain bars. */
  leveling?: boolean;
}

/** Which logic lines to draw, and what to pick out. */
export type LineMode = "all" | "selected" | "none";

export interface Logic {
  /** The relationships, when they've been fetched. */
  links: Links | null;
  /** Each activity's relationships, by `task_id`. */
  index: ReadonlyMap<number, readonly number[]> | null;
  /** Where each activity is in the arrangement, by `task_id`. */
  lineOf: ReadonlyMap<number, number>;
  mode: LineMode;
  /** The selected activity's `task_id`, for `selected` mode. */
  selected: number | null;
  /** A highlighted driving path. */
  path: DrivingPath | null;
}

/**
 * A driving path or an explain chain: its activities, and the relationships
 * the chain runs along. Outlined in gold, with everything else dimmed.
 */
export interface DrivingPath {
  /** The explain panel's numbers for its activities, by `task_id`, shown as badges. */
  numbers?: ReadonlyMap<number, number>;
  /** The activity the explain panel points at, by `task_id`, shown most strongly. */
  focus?: number | null;
  /** By `task_id`. */
  ids: ReadonlySet<number>;
  /** The relationships the chain names, by `task_pred_id`. */
  relationships: ReadonlySet<number>;
  /** Steps between activities that name no relationship, as `pred>succ` by `task_id`. */
  edges: ReadonlySet<string>;
  /**
   * Steps a resource set, which run along resource links (TF-043, item 27),
   * as `pred>succ` and `succ>pred` by `task_id`. Kept apart from `edges`, so
   * a relationship between the same activities isn't shown as the step.
   */
  handOffs?: ReadonlySet<string>;
}

/** What was drawn where, for hovering and clicking. */
export interface Drawn {
  lines: { points: Point[]; link: number }[];
  /** Resource links drawn, by their place in the rows' `resource_links`. */
  handOffs: { points: Point[]; link: number }[];
  /** Arrows at the edge for lines whose other end is off screen, and that end's `task_id`. */
  arrows: { x: number; y: number; to: number }[];
  /** The bars on screen, for clicking: their box and `task_id`. */
  bars: { left: number; right: number; top: number; bottom: number; id: number }[];
}

/**
 * A bar's ends on screen, before scrolling: from its earliest piece to its
 * latest. Logic lines meet the plain bar; `withLeveled` adds the leveled
 * piece, for clicking and outlining.
 */
export function endsOf(bar: Bar, withLeveled = false): { left: number; right: number } | null {
  const xs = [bar.actual, bar.remaining, withLeveled ? bar.leveled : undefined].flatMap((piece) => piece ?? []);
  if (bar.at !== undefined) xs.push(bar.at);
  if (withLeveled && bar.leveledAt !== undefined) xs.push(bar.leveledAt);
  if (xs.length === 0) return null;
  return { left: Math.min(...xs), right: Math.max(...xs) };
}

/** Where an activity's bar pieces fall, in screen x before scrolling. */
export interface Bar {
  kind: "task" | "milestone";
  critical: boolean;
  /** Work done: actual start to actual finish, or to the data date. */
  actual?: [number, number];
  /** Work left, or all of it if not started: early start to early finish. */
  remaining?: [number, number];
  /** Total float: early finish to late finish. */
  float?: [number, number];
  /** A milestone's point. */
  at?: number;
  /** Leveled start to leveled finish, while leveling is on. */
  leveled?: [number, number];
  /** A milestone's leveled point, while leveling is on. */
  leveledAt?: number;
  /** On the resource critical path, while leveling is on. */
  resourceCritical?: boolean;
}

const usable = (x: number) => Number.isFinite(x);

/** Half the height of a milestone's diamond in a row of height `h`: its centre to a tip. */
export function milestoneRadius(h: number): number {
  const pad = Math.max(3, Math.round(h * 0.25));
  return h / 2 - pad / 2;
}

/**
 * Where a task's plain bar sits in a row of height `h`: the row less its
 * padding, or while leveling is on (`split`), the top half, the leveled bar
 * taking the bottom half.
 */
function barBox(h: number, split: boolean): { top: number; height: number } {
  const pad = Math.max(3, Math.round(h * 0.25));
  if (!split) return { top: pad, height: h - 2 * pad };
  const inset = Math.max(2, pad - 3);
  return { top: inset, height: Math.floor((h - 2 * inset) / 2) - 1 };
}

/** The width of the ink edge round critical work's solid red, so it doesn't rest on red alone. */
const CRITICAL_EDGE = 1;

/** Fills a bar, solid; critical work then takes an ink edge inside it, or on a bar too narrow for one, along its top and bottom. */
function fillBar(ctx: CanvasRenderingContext2D, colours: Colours, x: number, y: number, w: number, h: number, critical: boolean): void {
  ctx.fillRect(x, y, w, h);
  if (!critical) return;
  if (w < 3) {
    ctx.fillStyle = colours.text;
    ctx.fillRect(x, y, w, CRITICAL_EDGE);
    ctx.fillRect(x, y + h - CRITICAL_EDGE, w, CRITICAL_EDGE);
    return;
  }
  ctx.strokeStyle = colours.text;
  ctx.lineWidth = CRITICAL_EDGE;
  ctx.strokeRect(x + CRITICAL_EDGE / 2, y + CRITICAL_EDGE / 2, w - CRITICAL_EDGE, h - CRITICAL_EDGE);
  ctx.lineWidth = 1;
}

/** Where work done sits in a bar `height` tall: thinner than work left, so the two don't differ in colour alone. */
export function doneIn(height: number): { top: number; height: number } {
  const inset = Math.max(1, Math.round(height * 0.2));
  return { top: inset, height: height - 2 * inset };
}

/** The pieces of activity `i`'s bar, all from dates the server sent. */
export function barOf(rows: Rows, times: Times, i: number, scale: Scale, dataDate: number | undefined): Bar {
  const critical = rows.critical[i] === true;
  const type = rows.type[i] ?? "task";
  const as = times.actualStart[i] ?? Number.NaN;
  const af = times.actualFinish[i] ?? Number.NaN;
  const es = times.earlyStart[i] ?? Number.NaN;
  const ef = times.earlyFinish[i] ?? Number.NaN;
  const lf = times.lateFinish[i] ?? Number.NaN;
  const x = (m: number) => xOf(scale, m);
  const ls = times.leveledStart[i] ?? Number.NaN;
  const lf2 = times.leveledFinish[i] ?? Number.NaN;
  if (type === "start-milestone" || type === "finish-milestone") {
    const point = type === "start-milestone" ? (usable(as) ? as : es) : usable(af) ? af : ef;
    const milestone: Bar = usable(point) ? { kind: "milestone", critical, at: x(point) } : { kind: "milestone", critical };
    if (rows.on_resource_critical_path?.[i] === true) milestone.resourceCritical = true;
    const leveled = type === "start-milestone" ? ls : lf2;
    if (!usable(af) && usable(leveled)) milestone.leveledAt = x(leveled);
    return milestone;
  }
  const bar: Bar = { kind: "task", critical };
  if (rows.on_resource_critical_path?.[i] === true) bar.resourceCritical = true;
  if (!usable(af) && usable(ls) && usable(lf2)) bar.leveled = [x(ls), x(lf2)];
  if (usable(as)) {
    // Done up to its finish, or so far, up to the data date.
    const end = usable(af) ? af : dataDate !== undefined && dataDate > as ? dataDate : as;
    bar.actual = [x(as), x(end)];
  }
  if (!usable(af) && usable(es) && usable(ef)) bar.remaining = [x(es), x(ef)];
  if (!usable(af) && usable(ef) && usable(lf) && lf > ef) bar.float = [x(ef), x(lf)];
  return bar;
}

/** The time axis's two tiers. */
export function drawHeader(
  ctx: CanvasRenderingContext2D,
  colours: Colours,
  tiers: { top: Tick[]; bottom: Tick[] },
  left: number,
  width: number,
  height: number,
): void {
  ctx.fillStyle = colours.band;
  ctx.fillRect(0, 0, width, height);
  ctx.font = colours.font;
  ctx.textBaseline = "middle";
  const half = Math.floor(height / 2);
  for (const [cells, y, h] of [
    [tiers.top, 0, half],
    [tiers.bottom, half, height - half],
  ] as const) {
    for (const cell of cells) {
      const x = cell.x - left;
      ctx.fillStyle = colours.line;
      ctx.fillRect(Math.round(x), y, 1, h);
      // A cell cut off at the left edge keeps its label in view, if it fits.
      const from = Math.max(x, 0) + 4;
      if (ctx.measureText(cell.label).width <= x + cell.width - from - 2) {
        ctx.fillStyle = colours.muted;
        ctx.fillText(cell.label, from, y + h / 2);
      }
    }
    ctx.fillStyle = colours.line;
    ctx.fillRect(0, y + h - 1, width, 1);
  }
}

export function drawBody(ctx: CanvasRenderingContext2D, colours: Colours, p: Picture): Drawn {
  const { rows, arranged, times, scale, top, left, width, height, rowHeight: h } = p;
  ctx.fillStyle = colours.bg;
  ctx.fillRect(0, 0, width, height);
  // Faint lines at the bottom tier's cells.
  ctx.fillStyle = colours.line;
  for (const cell of p.grid) {
    const x = Math.round(cell.x - left);
    if (x >= 0 && x <= width) ctx.fillRect(x, 0, 1, height);
  }
  const first = Math.max(0, Math.floor(top / h));
  const last = Math.min(arranged.lines.length - 1, Math.ceil((top + height) / h));
  const pad = Math.max(3, Math.round(h * 0.25));
  const bars: Drawn["bars"] = [];
  for (let line = first; line <= last; line++) {
    const y = line * h - top;
    const value = arranged.lines[line] ?? 0;
    if (line === p.active) {
      ctx.fillStyle = colours.chosen;
      ctx.fillRect(0, y, width, h);
    }
    if (value < 0) {
      const band = arranged.bands[-value - 1];
      // An Add activity or new WBS node line has nothing to draw.
      if (!band || band.adds !== undefined || band.newWbs !== undefined) continue;
      if (line !== p.active) {
        ctx.fillStyle = colours.band;
        ctx.fillRect(0, y, width, h);
      }
      const from = minutesOf(band.start);
      const to = minutesOf(band.finish);
      if (usable(from) && usable(to)) {
        const x0 = xOf(scale, from) - left;
        const x1 = xOf(scale, to) - left;
        const mid = y + h / 2;
        ctx.fillStyle = colours.summary;
        ctx.fillRect(x0, mid - 2, Math.max(x1 - x0, 1), 4);
        // End caps, as summary bars have.
        for (const x of [x0, x1]) {
          ctx.beginPath();
          ctx.moveTo(x - 4, mid - 2);
          ctx.lineTo(x + 4, mid - 2);
          ctx.lineTo(x, mid + 4);
          ctx.closePath();
          ctx.fill();
        }
      }
      continue;
    }
    const bar = barOf(rows, times, value, scale, p.dataDates.get(rows.project[value] ?? -1));
    const colour = bar.critical ? colours.critical : colours.bar;
    const id = rows.id[value] ?? -1;
    const path = p.logic?.path ?? null;
    const onPath = path?.ids.has(id) === true;
    // Off a highlighted path, faint; on it, as bright as the theme allows.
    ctx.globalAlpha = path && !onPath ? DIMMED : 1;
    if (bar.kind === "milestone") {
      const mid = y + h / 2;
      const r = milestoneRadius(h);
      const trace = (x: number, size: number) => {
        ctx.moveTo(x, mid - size);
        ctx.lineTo(x + size, mid);
        ctx.lineTo(x, mid + size);
        ctx.lineTo(x - size, mid);
        ctx.closePath();
      };
      const diamond = (x: number, size: number) => {
        ctx.beginPath();
        trace(x, size);
      };
      // Whether the leveled point rings the plain one.
      const same = bar.at !== undefined && bar.leveledAt !== undefined && Math.abs(bar.at - bar.leveledAt) < 1;
      if (bar.at !== undefined) {
        const x = bar.at - left;
        ctx.fillStyle = colour;
        diamond(x, r);
        ctx.fill();
        // Critical: solid, with an ink edge, as a critical bar has.
        if (bar.critical) {
          ctx.strokeStyle = colours.text;
          ctx.lineWidth = CRITICAL_EDGE;
          ctx.stroke();
          ctx.lineWidth = 1;
        }
      }
      if (bar.leveledAt !== undefined) {
        // The leveled point, after the plain one so it isn't covered: a
        // hollow diamond in the leveled colour, filled on the resource
        // critical path. Where the plain point is at the same place, it
        // rings it instead, with a gap, or on the resource critical path
        // with none.
        const x = bar.leveledAt - left;
        ctx.strokeStyle = bar.resourceCritical ? colours.leveledCritical : colours.leveled;
        ctx.lineWidth = 2;
        diamond(x, same ? r + 3 : r);
        if (bar.resourceCritical) {
          if (same) trace(x, r);
          ctx.fillStyle = colours.leveledCritical;
          ctx.fill("evenodd");
          diamond(x, same ? r + 3 : r);
        }
        ctx.stroke();
        ctx.lineWidth = 1;
      }
      if (bar.at !== undefined && onPath && path) {
        // Outlined in gold, as a bar on the path is: last, and outside a
        // leveled ring, so neither covers the other.
        const x = bar.at - left;
        const focused = path.focus === id;
        const edge = !focused && edged(colours);
        // Round a leveled ring, the edge's extra width moves out too, so it stays clear of the ring.
        diamond(x, same ? r + 5.5 + (edge ? PATH_EDGE / 2 : 0) : r + 3);
        // The edge first, under the gold; what the explain panel points at has none.
        if (edge) {
          ctx.strokeStyle = colours.drivingEdge;
          ctx.lineWidth = PATH_WIDTH + PATH_EDGE;
          ctx.stroke();
        }
        ctx.strokeStyle = focused ? colours.focus : colours.drivingLine;
        ctx.lineWidth = PATH_WIDTH;
        ctx.stroke();
        ctx.lineWidth = 1;
        badge(ctx, colours, path, id, x - r, mid);
      }
      ctx.globalAlpha = 1;
      const xs = [bar.at, bar.leveledAt].flatMap((v) => (v === undefined ? [] : [v - left]));
      if (xs.length > 0) bars.push({ left: Math.min(...xs) - r, right: Math.max(...xs) + r, top: y, bottom: y + h, id });
      continue;
    }
    // While leveling is on, the plain bar takes the row's top half and the
    // leveled bar its bottom half, so a delay shows as the two pulling apart.
    const split = p.leveling === true;
    const box = barBox(h, split);
    const barTop = y + box.top;
    const barHeight = box.height;
    if (bar.float && !split) {
      ctx.fillStyle = colours.float;
      const [a, b] = bar.float;
      ctx.fillRect(a - left, y + h - pad - 2, b - a, 2);
    }
    if (bar.remaining) {
      ctx.fillStyle = colour;
      const [a, b] = bar.remaining;
      fillBar(ctx, colours, a - left, barTop, Math.max(b - a, 1), barHeight, bar.critical);
    }
    if (bar.actual) {
      ctx.fillStyle = colours.actual;
      const [a, b] = bar.actual;
      const done = doneIn(barHeight);
      ctx.fillRect(a - left, barTop + done.top, Math.max(b - a, 1), done.height);
    }
    if (bar.leveled && split) {
      // On the resource critical path: the critical-after-leveling colour.
      ctx.fillStyle = bar.resourceCritical ? colours.leveledCritical : colours.leveled;
      const [a, b] = bar.leveled;
      const leveledTop = barTop + barHeight + 2;
      fillBar(ctx, colours, a - left, leveledTop, Math.max(b - a, 1), barHeight, bar.resourceCritical === true);
    }
    const ends = endsOf(bar, true);
    if (ends) bars.push({ left: ends.left - left, right: ends.right - left, top: y, bottom: y + h, id });
    // On the highlighted path: outlined in gold, numbered for the explain panel.
    if (onPath && path && ends) {
      const focused = path.focus === id;
      const tall = split ? 2 * barHeight + 2 : barHeight;
      // Round the bar as painted, each piece at least 1 px wide, so the edge leaves a short bar showing.
      const right = Math.max(ends.right, ...[bar.actual, bar.remaining, split ? bar.leveled : undefined].flatMap((piece) => (piece ? [piece[0] + 1] : [])));
      const outline = [ends.left - left - 2.5, barTop - 2.5, right - ends.left + 5, tall + 5] as const;
      // The edge first, under the gold; what the explain panel points at has none.
      if (!focused && edged(colours)) {
        ctx.strokeStyle = colours.drivingEdge;
        ctx.lineWidth = PATH_WIDTH + PATH_EDGE;
        ctx.strokeRect(...outline);
      }
      ctx.strokeStyle = focused ? colours.focus : colours.drivingLine;
      ctx.lineWidth = PATH_WIDTH;
      ctx.strokeRect(...outline);
      ctx.lineWidth = 1;
      badge(ctx, colours, path, id, ends.left - left, y + h / 2);
    }
    ctx.globalAlpha = 1;
  }
  // Resource links first, so a highlighted path's lines stay on top.
  const handOffs = p.logic && p.logic.mode !== "none" && p.leveling === true ? drawHandOffs(ctx, colours, p, p.logic, first, last) : [];
  const drawn: Drawn =
    p.logic && p.logic.mode !== "none" ? drawLines(ctx, colours, p, p.logic, first, last) : { lines: [], handOffs: [], arrows: [], bars: [] };
  drawn.handOffs = handOffs;
  drawn.bars = bars;
  // The data dates, and today when asked for.
  const seen = new Set<number>();
  ctx.setLineDash([4, 3]);
  for (const date of p.dataDates.values()) {
    if (seen.has(date)) continue;
    seen.add(date);
    const x = Math.round(xOf(scale, date) - left) + 0.5;
    ctx.strokeStyle = colours.dataDate;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, height);
    ctx.stroke();
  }
  ctx.setLineDash([]);
  if (p.today !== null) {
    const x = Math.round(xOf(scale, p.today) - left) + 0.5;
    ctx.strokeStyle = colours.today;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, height);
    ctx.stroke();
  }
  return drawn;
}

/**
 * The relationships of the activities on screen, or of the selected one: a
 * driving relationship solid, the others dashed, those along a highlighted
 * path heavier. A line whose other end is off screen ends in an arrow at the
 * edge.
 */
function drawLines(ctx: CanvasRenderingContext2D, colours: Colours, p: Picture, logic: Logic, first: number, last: number): Drawn {
  const { rows, arranged, times, scale, top, left, height, rowHeight: h } = p;
  const drawn: Drawn = { lines: [], handOffs: [], arrows: [], bars: [] };
  // Lines meet the plain bar's middle, which is the row's top half while leveling is on.
  const box = barBox(h, p.leveling === true);
  const middle = p.leveling === true ? box.top + box.height / 2 : h / 2;
  const ids: number[] = [];
  if (logic.mode === "selected") {
    if (logic.selected !== null) ids.push(logic.selected);
  } else {
    for (let line = first; line <= last; line++) {
      const value = arranged.lines[line] ?? -1;
      if (value >= 0) ids.push(rows.id[value] ?? -1);
    }
  }
  const { links, index } = logic;
  if (!links || !index) return drawn;
  const done = new Set<number>();
  const underneath: Line[] = [];
  const onTop: Line[] = [];
  const endsAt = (id: number) => {
    const line = logic.lineOf.get(id);
    const i = line === undefined ? undefined : arranged.lines[line];
    // The index is for this arrangement; a mismatch draws nothing rather than the wrong bar.
    if (line === undefined || i === undefined || i < 0 || rows.id[i] !== id) return null;
    const bar = barOf(rows, times, i, scale, p.dataDates.get(rows.project[i] ?? -1));
    const ends = endsOf(bar);
    if (!ends) return null;
    // A milestone stays centred in its row, and a line meets its diamond at
    // the left or right tip, so none crosses the diamond (#324).
    const milestone = bar.kind === "milestone";
    const row = line * h - top;
    const y = row + (milestone ? h / 2 : middle);
    const tip = milestone ? milestoneRadius(h) : 0;
    return { left: ends.left - left - tip, right: ends.right - left + tip, y, top: row };
  };
  for (const id of ids) {
    for (const k of index.get(id) ?? []) {
      if (done.has(k)) continue;
      done.add(k);
      const pred = links.predecessor[k] ?? -1;
      const succ = links.successor[k] ?? -1;
      // A relationship to work filtered out or under a collapsed band has nowhere to go.
      const from = endsAt(pred);
      const to = endsAt(succ);
      if (!from || !to) continue;
      const points = route((links.type[k] ?? "FS") as LinkType, from, to, h);
      // On the path: the relationship the engine's chain names, not one
      // parallel to it; where a step names none, a driving one between its activities.
      const path = logic.path;
      const onPath =
        path !== null &&
        (path.relationships.has(links.id[k] ?? -1) ||
          (links.driving[k] === true && path.edges.has(`${pred}>${succ}`)));
      // Lines on the path go on top, in gold, after the rest.
      (onPath ? onTop : underneath).push({ points, driving: links.driving[k] === true, onPath });
      drawn.lines.push({ points, link: k });
      for (const edge of edgesOf(points, height, p.width)) {
        // The arrow leads to the end the route reaches beyond that edge,
        // unless that end is on screen and the route only strays past the edge.
        const end = edge.toward === "from" ? from : to;
        if (end.y >= 0 && end.y <= height && end.right >= 0 && end.left <= p.width) continue;
        const away = edge.toward === "from" ? pred : succ;
        // A triangle pointing off the screen, its tip on the edge.
        const [dx, dy] = edge.edge === "top" ? [0, -1] : edge.edge === "bottom" ? [0, 1] : edge.edge === "left" ? [-1, 0] : [1, 0];
        const tip = { x: edge.x, y: edge.y };
        ctx.fillStyle = colours.bar;
        ctx.beginPath();
        ctx.moveTo(tip.x, tip.y);
        ctx.lineTo(tip.x - dx * 9 - dy * 6, tip.y - dy * 9 - dx * 6);
        ctx.lineTo(tip.x - dx * 9 + dy * 6, tip.y - dy * 9 + dx * 6);
        ctx.closePath();
        ctx.fill();
        drawn.arrows.push({ x: tip.x - (dx * 9) / 2, y: tip.y - (dy * 9) / 2, to: away });
      }
    }
  }
  ctx.globalAlpha = logic.path ? DIMMED : 1;
  for (const line of underneath) stroke(ctx, colours, line);
  ctx.globalAlpha = 1;
  // The path's edges, then its gold over them, so where its lines meet no edge crosses the gold.
  if (edged(colours)) for (const line of onTop) stroke(ctx, colours, line, true);
  for (const line of onTop) stroke(ctx, colours, line);
  return drawn;
}

interface Line {
  points: Point[];
  driving: boolean;
  onPath: boolean;
}

/**
 * The resource links of the activities on screen, or of the selected one,
 * while leveling is on: from the predecessor's leveled finish to the
 * successor's leveled start, in the leveled half of each row. Drawn apart
 * from logic: long dashes in the leveled colour, or heavier in the
 * critical-after-leveling colour where a driving link joins two activities
 * on the resource critical path (TF-043, items 22 and 25).
 */
function drawHandOffs(ctx: CanvasRenderingContext2D, colours: Colours, p: Picture, logic: Logic, first: number, last: number): Drawn["handOffs"] {
  const { rows, arranged, times, scale, top, left, rowHeight: h } = p;
  const drawn: Drawn["handOffs"] = [];
  const links = rows.resource_links ?? [];
  if (links.length === 0) return drawn;
  const box = barBox(h, true);
  const middle = box.top + box.height + 2 + box.height / 2;
  const shown = new Set<number>();
  if (logic.mode === "selected") {
    if (logic.selected !== null) shown.add(logic.selected);
  } else {
    for (let line = first; line <= last; line++) {
      const value = arranged.lines[line] ?? -1;
      if (value >= 0) shown.add(rows.id[value] ?? -1);
    }
  }
  const endsAt = (id: number) => {
    const line = logic.lineOf.get(id);
    const i = line === undefined ? undefined : arranged.lines[line];
    if (line === undefined || i === undefined || i < 0 || rows.id[i] !== id) return null;
    const bar = barOf(rows, times, i, scale, p.dataDates.get(rows.project[i] ?? -1));
    const xs = bar.leveled ?? (bar.leveledAt === undefined ? undefined : [bar.leveledAt, bar.leveledAt]);
    if (!xs) return null;
    const y = line * h - top + (bar.kind === "milestone" ? h / 2 : middle);
    return { left: xs[0] - left, right: xs[1] - left, y, critical: bar.resourceCritical === true };
  };
  links.forEach((link, k) => {
    if (!shown.has(link.predecessor) && !shown.has(link.successor)) return;
    const from = endsAt(link.predecessor);
    const to = endsAt(link.successor);
    if (!from || !to) return;
    const points = route("FS", from, to, h);
    const onPath = link.driving && from.critical && to.critical;
    // Faint off a highlighted driving path or explain chain, as the rest is.
    const highlighted = logic.path;
    // A chain through a resource link steps between its activities naming no
    // relationship; a late date's chain runs from successor to predecessor.
    const stepped = highlighted?.handOffs?.has(`${link.predecessor}>${link.successor}`) === true;
    ctx.globalAlpha = highlighted && !stepped ? DIMMED : 1;
    ctx.strokeStyle = onPath ? colours.leveledCritical : colours.leveled;
    ctx.fillStyle = ctx.strokeStyle;
    ctx.lineWidth = onPath ? 2.5 : 1.5;
    ctx.setLineDash([7, 3]);
    ctx.beginPath();
    points.forEach(([x, y], n) => (n === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.lineWidth = 1;
    // A square at the start, where the resource is handed on, and an
    // arrowhead at the successor.
    const [sx, sy] = points[0] ?? [0, 0];
    ctx.fillRect(sx - 2.5, sy - 2.5, 5, 5);
    const [x1, y1] = points[points.length - 1] ?? [0, 0];
    const [x0] = points[points.length - 2] ?? [0, 0];
    const way = Math.sign(x1 - x0) || 1;
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x1 - way * 6, y1 - 4);
    ctx.lineTo(x1 - way * 6, y1 + 4);
    ctx.closePath();
    ctx.fill();
    ctx.globalAlpha = 1;
    drawn.push({ points, link: k });
  });
  return drawn;
}

/**
 * A logic line and its arrowhead: driving solid, the rest dashed, the path's
 * in gold and heavier. With `edge`, the path line's edge instead: the same
 * line and head in the edge colour, 1 px wider each side, for the gold to go over.
 */
function stroke(ctx: CanvasRenderingContext2D, colours: Colours, line: Line, edge = false): void {
  const { points } = line;
  const colour = edge ? colours.drivingEdge : line.onPath ? colours.drivingLine : colours.muted;
  ctx.strokeStyle = colour;
  ctx.fillStyle = colour;
  ctx.lineWidth = line.onPath ? PATH_WIDTH + (edge ? PATH_EDGE : 0) : 1;
  ctx.setLineDash(line.driving ? [] : [3, 3]);
  // The arrowhead, pointing the way the line enters the successor.
  const [x1, y1] = points[points.length - 1] ?? [0, 0];
  const [x0] = points[points.length - 2] ?? [0, 0];
  const way = Math.sign(x1 - x0) || 1;
  const size = line.onPath ? 7 : 5;
  // An edged line stops inside its head, so its square end doesn't show past the tip.
  const short = line.onPath && edged(colours) ? Math.min(size / 2, Math.abs(x1 - x0)) : 0;
  ctx.beginPath();
  points.forEach(([x, y], n) => (n === 0 ? ctx.moveTo(x, y) : n === points.length - 1 ? ctx.lineTo(x - way * short, y) : ctx.lineTo(x, y)));
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x1 - way * size, y1 - size * 0.6);
  ctx.lineTo(x1 - way * size, y1 + size * 0.6);
  ctx.closePath();
  ctx.fill();
  if (edge) {
    ctx.lineWidth = PATH_EDGE;
    ctx.lineJoin = "round";
    ctx.stroke();
    ctx.lineJoin = "miter";
  }
  ctx.lineWidth = 1;
}

/**
 * The explain panel's number for an activity, in a gold badge just left of
 * its bar, kept on screen. The one the panel points at is inverted.
 */
function badge(ctx: CanvasRenderingContext2D, colours: Colours, path: DrivingPath, id: number, barLeft: number, mid: number): void {
  const n = path.numbers?.get(id);
  if (n === undefined) return;
  const r = 8;
  const x = Math.max(barLeft - r - 5, r + 1);
  const focused = path.focus === id;
  ctx.beginPath();
  ctx.arc(x, mid, r, 0, Math.PI * 2);
  ctx.fillStyle = focused ? colours.focus : colours.driving;
  ctx.fill();
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = colours.drivingInk;
  ctx.stroke();
  ctx.lineWidth = 1;
  ctx.fillStyle = focused ? colours.bg : colours.drivingInk;
  const font = ctx.font;
  ctx.font = `700 11px ${colours.font.split(" ").slice(1).join(" ")}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(String(n), x, mid + 0.5);
  ctx.textAlign = "left";
  ctx.font = font;
}
