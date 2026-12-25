// The Trend view: how the forecast finish and chosen milestones moved across
// the updates on the branch shown, as `totalfloat trend` reports them. The
// milestone trend chart has the data date along the bottom and the forecast
// date up the side; the table under it holds every number the chart draws.
// Clicking a point opens the History view's Compare between that update and
// the one before it. No date here is worked out in the page.

import { type FormEvent, useEffect, useState } from "react";

import { type Api, type TrendReport, failure } from "../api";
import { hours, unitsShown } from "../grid/columns";
import { type ProjectTrend, chartOf } from "./chart";

const WIDTH = 560;
const HEIGHT = 220;
/** Room for the forecast dates on the left and the lines' labels on the right. */
const LEFT = 112;
const RIGHT = 140;
const TOP = 12;
const BOTTOM = 34;

/** What the view keeps while it's closed: the milestones chosen, for the location shown. */
export interface TrendMemory {
  location: string | null;
  milestones: string[];
}

export function trendMemory(): TrendMemory {
  return { location: null, milestones: [] };
}

type Answer = TrendReport | { message: string; hint: string };

/** A movement in calendar days, signed: "+2", "-0.5", "0". */
function days(value: number | null | undefined): string {
  if (value === null || value === undefined) return "";
  const text = hours(value);
  return value > 0 ? `+${text}` : text;
}

export function TrendPanel({
  api,
  head,
  location = null,
  memory,
  onClose,
  onCompare,
  dayOf = () => null,
}: {
  api: Api;
  /** The store or file shown: milestones chosen for another are put away. */
  location?: string | null;
  /** What's shown, so a new update asks again. */
  head: string | null;
  memory: TrendMemory;
  onClose: () => void;
  /** Opens History's Compare from one changeset to another. */
  onCompare: (from: string, to: string) => void;
  /** A project's working day in hours, by its code, to show float in days; null where it isn't known. */
  dayOf?: (code: string) => number | null;
}) {
  const [milestones, setMilestones] = useState<string[]>(() => {
    if (memory.location !== location) Object.assign(memory, { location, milestones: [] });
    return memory.milestones;
  });
  const [typed, setTyped] = useState("");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [chosen, setChosen] = useState<string | null>(null);

  const asked = milestones.join(",");
  /** Chooses the milestones, kept in `memory` for when the view opens again. */
  const keep = (next: string[]) => {
    Object.assign(memory, { milestones: next });
    setMilestones(next);
  };
  useEffect(() => {
    let current = true;
    api.trend(asked ? { milestone: asked } : {}).then(
      (report) => {
        if (current) setAnswer(report);
      },
      (error: unknown) => {
        if (current) setAnswer(failure(error, "The trend couldn't be read."));
      },
    );
    return () => {
      current = false;
    };
  }, [api, head, asked]);

  const add = (event: FormEvent) => {
    event.preventDefault();
    // Several Activity IDs can be typed at once, separated by commas.
    const codes = typed
      .split(",")
      .map((code) => code.trim())
      .filter((code, k, all) => code && !milestones.includes(code) && all.indexOf(code) === k);
    if (codes.length) keep([...milestones, ...codes]);
    setTyped("");
  };
  const remove = (code: string) => keep(milestones.filter((m) => m !== code));

  const report = answer && "projects" in answer ? answer : null;
  const project = report?.projects.find((p) => p.code === chosen) ?? report?.projects[0] ?? null;

  return (
    <section className="trend" aria-label="Schedule trend">
      <header className="explain-head">
        <h2>Schedule trend</h2>
        <button type="button" className="explain-close" aria-label="Close the panel" onClick={onClose}>
          ×
        </button>
      </header>
      <form className="trend-milestones" aria-label="Milestones to follow" onSubmit={add}>
        <label>
          <span>Milestone</span>
          <input
            value={typed}
            placeholder="Activity ID"
            aria-label="Milestone Activity ID"
            onChange={(event) => setTyped(event.target.value)}
          />
        </label>
        <button type="submit" disabled={!typed.trim()}>
          Add
        </button>
        {milestones.map((code) => (
          <span key={code} className="trend-chip">
            {code}
            <button type="button" aria-label={`Remove milestone ${code}`} onClick={() => remove(code)}>
              ×
            </button>
          </span>
        ))}
      </form>
      {answer && "message" in answer && (
        <p className="history-failed" role="alert">
          {answer.message} <span className="muted">{answer.hint}</span>
        </p>
      )}
      {!answer && <p className="muted">Reading the updates…</p>}
      {report && report.projects.length > 1 && (
        <label className="trend-project">
          <span>Project</span>
          <select aria-label="Project" value={project?.code ?? ""} onChange={(event) => setChosen(event.target.value)}>
            {report.projects.map((p) => (
              <option key={p.code} value={p.code}>
                {p.code}
              </option>
            ))}
          </select>
        </label>
      )}
      {report && !project && <p className="muted">No project has stored results to follow.</p>}
      {project && <Trend project={project} milestones={milestones} onCompare={onCompare} perDay={dayOf(project.code)} />}
      {report?.warnings.map((warning) => (
        <p key={warning} className="muted">
          {warning}
        </p>
      ))}
    </section>
  );
}

function Trend({
  project,
  milestones,
  onCompare,
  perDay,
}: {
  project: ProjectTrend;
  milestones: string[];
  onCompare: (from: string, to: string) => void;
  perDay: number | null;
}) {
  const chart = chartOf(project, milestones, WIDTH, HEIGHT);
  // Float in the units the app shows: in days where the project's working day is known, otherwise in hours.
  const day = unitsShown() === "days" ? perDay : null;
  const floatText = (value: number | null | undefined) => (value === null || value === undefined ? "" : hours(day ? value / day : value));
  const points = project.points;
  /** Compare a point with the one before it, where both are changesets. */
  const comparable = (index: number) => {
    const before = points[index - 1]?.changeset;
    const at = points[index]?.changeset;
    return before && at ? () => onCompare(before, at) : null;
  };
  return (
    <>
      <p className="muted">
        {points.length === 1
          ? "One update so far. Each update recorded adds a point."
          : `${points.length} updates. Click a point, or Compare in the table, to see what changed since the update before.`}
      </p>
      <svg
        className="trend-chart"
        role="img"
        aria-label={`Forecast finish${milestones.length ? " and milestones" : ""} at each data date`}
        width={LEFT + WIDTH + RIGHT}
        height={TOP + HEIGHT + BOTTOM}
        viewBox={`0 0 ${LEFT + WIDTH + RIGHT} ${TOP + HEIGHT + BOTTOM}`}
      >
        <g transform={`translate(${LEFT} ${TOP})`}>
          <line className="trend-axis-line" x1={0} y1={HEIGHT} x2={WIDTH} y2={HEIGHT} />
          <line className="trend-axis-line" x1={0} y1={0} x2={0} y2={HEIGHT} />
          {chart.y && (
            <>
              <text className="trend-axis" x={-6} y={chart.y.last === chart.y.first ? HEIGHT / 2 : HEIGHT} textAnchor="end">
                {chart.y.first}
              </text>
              {chart.y.last !== chart.y.first && (
                <text className="trend-axis" x={-6} y={8} textAnchor="end">
                  {chart.y.last}
                </text>
              )}
            </>
          )}
          {chart.x && (
            <>
              <text
                className="trend-axis"
                x={chart.x.last === chart.x.first ? WIDTH / 2 : 0}
                y={HEIGHT + 16}
                textAnchor={chart.x.last === chart.x.first ? "middle" : "start"}
              >
                {chart.x.first}
              </text>
              {chart.x.last !== chart.x.first && (
                <text className="trend-axis" x={WIDTH} y={HEIGHT + 16} textAnchor="end">
                  {chart.x.last}
                </text>
              )}
            </>
          )}
          <text className="trend-axis" x={WIDTH / 2} y={HEIGHT + 30} textAnchor="middle">
            Data date
          </text>
          <text className="trend-axis" transform={`translate(-100 ${HEIGHT / 2}) rotate(-90)`} textAnchor="middle">
            Forecast
          </text>
          {chart.lines.map((line, k) => {
            const end = line.dots.at(-1);
            return (
              <g key={line.key} className={`trend-line trend-line-${Math.min(k, 4)}`}>
                {line.path && <path d={line.path} fill="none" />}
                {line.dots.map((dot) => {
                  const open = comparable(dot.index);
                  const classes = ["trend-dot", dot.achieved && "trend-dot-achieved", open && "trend-dot-open"];
                  return (
                    <circle
                      key={dot.index}
                      cx={dot.x}
                      cy={dot.y}
                      r={dot.achieved ? 5 : 4}
                      className={classes.filter(Boolean).join(" ")}
                      onClick={open ?? undefined}
                    >
                      <title>
                        {dot.achieved
                          ? `${line.label}: achieved ${dot.forecast} at data date ${dot.dataDate}`
                          : `${line.label}: ${dot.forecast} at data date ${dot.dataDate}`}
                      </title>
                    </circle>
                  );
                })}
                {end && line.labelY !== null && (
                  <>
                    {Math.abs(line.labelY - (end.y + 4)) > 1 && (
                      <line className="trend-leader" x1={end.x + 4} y1={end.y} x2={end.x + 8} y2={line.labelY - 4} />
                    )}
                    <text className="trend-label" x={end.x + 10} y={line.labelY}>
                      {line.label}
                    </text>
                  </>
                )}
              </g>
            );
          })}
        </g>
      </svg>
      <table className="trend-table">
        <thead>
          <tr>
            <th>Data date</th>
            <th>Finish</th>
            <th>Movement (days)</th>
            <th>Critical</th>
            <th>{day ? "Lowest float (days)" : "Lowest float (h)"}</th>
            <th>Negative float</th>
            {milestones.map((code) => (
              <th key={code}>{code}</th>
            ))}
            <th>
              <span className="visually-hidden">Compare</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {points.map((point, index) => {
            const open = comparable(index);
            return (
              <tr key={point.changeset ?? point.source}>
                <td>{point.data_date ?? ""}</td>
                <td>{point.finish ?? ""}</td>
                <td>{days(point.finish_moved_days)}</td>
                <td>{point.critical ?? ""}</td>
                <td>{floatText(point.lowest_float_hours)}</td>
                <td>{point.negative_float ?? ""}</td>
                {milestones.map((code) => (
                  <td key={code}>{point.milestones.find((m) => m.code === code)?.date ?? ""}</td>
                ))}
                <td>
                  {open && (
                    <button type="button" aria-label={`Compare the update of ${point.data_date ?? ""} with the one before`} onClick={open}>
                      Compare
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </>
  );
}
