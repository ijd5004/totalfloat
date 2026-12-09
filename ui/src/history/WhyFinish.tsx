// "Why the finish moved", under the History view's Compare: how progress and
// each kind of revision moved the finish between the two points compared, as
// `totalfloat attribute` reports it. The attribution is asked for when the
// section opens; the changes ranked inside each step take longer, so they're
// asked for when a step opens. Clicking a ranked change selects its activity.

import { useEffect, useRef, useState } from "react";

import { type Api, type Attribution, type Rows, type Summary, failure } from "../api";
import { spanWords } from "../grid/columns";
import type { View } from "../view";
import { indexIn } from "./Comparison";
import { type Bar, type ProjectAttribution, barsOf, kindWords, subjectActivity, subjectWords } from "./waterfall";
import type { Say } from "./words";

/** How many ranked changes each step lists. */
export const RANKED = 10;

/** The two points compared, as the server names them. */
export interface Points {
  from: string;
  to: string;
}

type Answer = Attribution | { message: string; hint: string };

/**
 * The working day, in hours, to show a project's finish movement in days:
 * the one every activity of the project shown shares. Attribution measures
 * in working hours on the project's default calendar, which the app doesn't
 * know, so where the activities' days differ it's shown in hours.
 */
export function dayOf(rows: Rows | null, summary: Summary | null, code: string): number | null {
  if (!rows?.hours_per_day) return null;
  const id = summary?.inspect.projects.find((p) => p.short_name === code)?.id;
  const days = new Set<number | null | undefined>();
  rows.hours_per_day.forEach((day, k) => {
    if (id === undefined || rows.project[k] === id) days.add(day);
  });
  const [only] = [...days];
  return days.size === 1 && only ? only : null;
}

/** A movement in words, in the units the app shows: "2 days later", "4 h earlier", "no change". */
export function movedWords(hours: number | null | undefined, perDay: number | null): string {
  if (hours === null || hours === undefined) return "not measured";
  if (hours === 0) return "no change";
  return `${spanWords(Math.abs(hours), perDay)} ${hours > 0 ? "later" : "earlier"}`;
}

/**
 * The section for one pair of points. Give it a `key` of the pair, so a new
 * pair starts over.
 */
export function WhyFinish({
  api,
  points,
  open,
  onToggle,
  expandAll,
  rows,
  summary,
  view,
  say,
}: {
  api: Api;
  points: Points;
  open: boolean;
  onToggle: () => void;
  /** Opens every step with edits each time it changes, as its action does. */
  expandAll: number;
  rows: Rows | null;
  summary: Summary | null;
  view: View;
  say: Say;
}) {
  const [report, setReport] = useState<Answer | null>(null);
  const [ranked, setRanked] = useState<Answer | null>(null);
  const [opened, setOpened] = useState<Set<string>>(new Set());
  const asked = useRef<string | null>(null);
  const rankAsked = useRef<string | null>(null);
  const key = `${points.from}..${points.to}`;

  useEffect(() => {
    if (!open || asked.current === key) return;
    asked.current = key;
    api.attribute({ from: points.from, to: points.to }).then(
      (answer) => {
        if (asked.current === key) setReport(answer);
      },
      (error: unknown) => {
        if (asked.current !== key) return;
        // Asked again when the section next opens.
        asked.current = null;
        setReport(failure(error, "The finish movement couldn't be measured."));
      },
    );
  }, [open, key, api, points.from, points.to]);

  const wantRanking = opened.size > 0;
  useEffect(() => {
    if (!wantRanking || rankAsked.current === key) return;
    rankAsked.current = key;
    api.attribute({ from: points.from, to: points.to, rank: true, top: RANKED }).then(
      (answer) => {
        if (rankAsked.current === key) setRanked(answer);
      },
      (error: unknown) => {
        if (rankAsked.current !== key) return;
        rankAsked.current = null;
        setRanked(failure(error, "The changes couldn't be ranked."));
      },
    );
  }, [wantRanking, key, api, points.from, points.to]);

  // The action that opens every step.
  // Applied once the attribution has come, so asking before it has still works.
  const expanded = useRef(expandAll);
  useEffect(() => {
    if (expandAll === expanded.current || !report || !("projects" in report)) return;
    expanded.current = expandAll;
    setOpened(
      new Set(
        report.projects.flatMap((project) =>
          project.steps.filter((step) => step.edits > 0).map((step) => `${project.code}/${step.kind}`),
        ),
      ),
    );
  }, [expandAll, report]);

  const toggleStep = (id: string) =>
    setOpened((now) => {
      const next = new Set(now);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const select = (project: string, code: string) => {
    const i = indexIn(rows, summary, project, code);
    if (!rows || i < 0) {
      say(`${code} isn't in the schedule shown.`, "info", "it may have been deleted since");
      return;
    }
    view.reveal(rows.id[i] ?? -1);
  };

  const rankedStep = (code: string, kind: Bar["kind"]) =>
    ranked && "projects" in ranked
      ? ranked.projects.find((p) => p.code === code)?.steps.find((s) => s.kind === kind)?.ranking
      : undefined;

  const project = (attribution: ProjectAttribution, many: boolean) => {
    const code = attribution.code;
    const perDay = dayOf(rows, summary, code);
    const finish = attribution.finish;
    return (
      <div key={code} className="why-project">
        {many && <h5>{code}</h5>}
        <p className="why-total">
          Calculated finish {finish.calculated_from ?? "unknown"} to {finish.calculated_to ?? "unknown"}. The steps moved
          it {movedWords(finish.total_hours, perDay)}.
        </p>
        <ol className="why-steps" aria-label={`Steps for ${code}`}>
          {barsOf(attribution).map((bar) => {
            const id = `${code}/${bar.kind}`;
            const opens = bar.kind !== "residual" && (bar.edits ?? 0) > 0;
            const isOpen = opens && opened.has(id);
            const ranking = isOpen ? rankedStep(code, bar.kind) : undefined;
            const label = kindWords(bar.kind);
            return (
              <li key={id} className="why-step">
                <div className="why-row">
                  {opens ? (
                    <button type="button" className="why-label" aria-expanded={isOpen} onClick={() => toggleStep(id)}>
                      {label}
                    </button>
                  ) : (
                    <span className="why-label">{label}</span>
                  )}
                  <span className="why-effect">
                    {movedWords(bar.hours, perDay)}
                    {bar.edits !== null && <span className="muted">, {bar.edits === 1 ? "1 edit" : `${bar.edits} edits`}</span>}
                  </span>
                  <span className="why-track" aria-hidden="true">
                    {bar.dated && (
                    <span
                      className={`why-bar why-${bar.way}`}
                      style={{ left: `${(bar.x * 100).toFixed(2)}%`, width: `${(bar.width * 100).toFixed(2)}%` }}
                    />
                    )}
                  </span>
                </div>
                {isOpen && (
                  <div className="why-ranked">
                    {ranked && "message" in ranked && (
                      <p className="history-failed" role="alert">
                        {ranked.message} <span className="muted">{ranked.hint}</span>
                      </p>
                    )}
                    {!ranked && <p className="muted">Ranking the changes…</p>}
                    {ranking && (
                      <>
                        <p className="muted">
                          {ranking.note} Measured {ranking.measured}
                          {ranking.unmeasured > 0 ? `, ${ranking.unmeasured} more not measured` : ""}.
                        </p>
                        {ranking.measured === 0 ? (
                          <p className="muted">The edits in this step have no activity or link to rank.</p>
                        ) : (
                          <ul className="history-changes" aria-label={`Ranked changes: ${label}`}>
                            {ranking.shown.map((item) => (
                              <li key={subjectWords(item)}>
                                <button
                                  type="button"
                                  className="history-activity"
                                  onClick={() => select(code, subjectActivity(item))}
                                >
                                  <strong>{subjectWords(item)}</strong>
                                  <span>Withheld effect: {movedWords(item.finish_hours, perDay)}</span>
                                  {item.refusal && <span className="muted">{item.refusal}</span>}
                                </button>
                              </li>
                            ))}
                          </ul>
                        )}
                      </>
                    )}
                  </div>
                )}
              </li>
            );
          })}
        </ol>
        {(finish.residual_hours ?? 0) !== 0 && (
          <p className="why-residual">
            The later update's own calculation differs from the replayed steps by{" "}
            {movedWords(finish.residual_hours, perDay)}.
          </p>
        )}
        {attribution.not_carried.length > 0 && (
          <>
            <p className="muted">Differences the steps couldn't carry:</p>
            <ul className="why-not-carried" aria-label={`Not carried for ${code}`}>
              {attribution.not_carried.map((item) => (
                <li key={`${item.kind}/${item.name}/${item.reason}`}>
                  {item.kind} {item.name}: {item.reason}
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    );
  };

  return (
    <section className="why-finish" aria-label="Why the finish moved">
      <h4 className="why-heading">
        <button type="button" aria-expanded={open} onClick={onToggle}>
          Why the finish moved
        </button>
      </h4>
      {open && !report && <p className="muted">Measuring each step…</p>}
      {open && report && "message" in report && (
        <p className="history-failed" role="alert">
          {report.message} <span className="muted">{report.hint}</span>
        </p>
      )}
      {open && report && "projects" in report && report.projects.map((p) => project(p, report.projects.length > 1))}
    </section>
  );
}
