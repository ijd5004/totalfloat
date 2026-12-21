// "Why the finish moved", under the History view's Compare: how progress and
// each kind of revision moved the finish between the two points compared, as
// `totalfloat attribute` reports it. The attribution is asked for when the
// section opens; the changes ranked inside each step take longer, so they're
// asked for when a step opens. Clicking a ranked change selects its activity.

import { useEffect, useRef, useState } from "react";

import { type Api, type Attribution, type Rows, type Summary, failure } from "../api";
import { moveText } from "../dates";
import { hours, spanWords, unitsShown } from "../grid/columns";
import { Icon } from "../shell/icons";
import type { View } from "../view";
import { indexIn, nameIn } from "./Comparison";
import {
  type Bar,
  type ProjectAttribution,
  type Ranked,
  barsOf,
  finishesOf,
  kindWords,
  subjectActivity,
  subjectWords,
  wayOf,
  worthShowing,
} from "./waterfall";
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
 * The finish's movement in words, saying it's in working time: "7 working days later", "56 working hours
 * earlier". Compare's summary above gives the same movement in calendar days, so this one names its days.
 */
export function finishMovedWords(moved: number | null | undefined, perDay: number | null): string {
  if (moved === null || moved === undefined || moved === 0) return movedWords(moved, perDay);
  const size = Math.abs(moved);
  const way = moved > 0 ? "later" : "earlier";
  if (unitsShown() === "days" && perDay) {
    const days = hours(size / perDay);
    return `${days} working ${days === "1" ? "day" : "days"} ${way}`;
  }
  const count = hours(size);
  return `${count} working ${count === "1" ? "hour" : "hours"} ${way}`;
}

const percent = (share: number) => `${(share * 100).toFixed(2)}%`;

/** A bar's place on the track. */
const across = (x: number, width: number) => ({ left: percent(x), width: percent(width) });

/** A label at a share of the track, kept inside it: flush left at 0, flush right at 1. */
const placed = (share: number) => ({ left: percent(share), transform: `translateX(-${percent(share)})` });

/** A ranked change's subject: each activity's ID, then its name when the schedule shown has it. */
function Subject({ item, name }: { item: Ranked; name: (id: string) => string | null }) {
  const subject = item.subject;
  const end = (id: string) => {
    const named = name(id);
    return (
      <>
        <span className="why-id">{id}</span>
        {named && <span className="why-name"> {named}</span>}
      </>
    );
  };
  return (
    <span className="why-label">
      {subject.kind === "activity" ? (
        end(subject.activity)
      ) : (
        <>
          {end(subject.predecessor)} → {end(subject.successor)} {subject.link_type}
        </>
      )}
    </span>
  );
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
    const bars = barsOf(attribution).filter(worthShowing);
    const at = finishesOf(attribution);
    const [fromDate, toDate] = moveText(finish.calculated_from, finish.calculated_to);
    // From the earlier calculated finish to the later one: the steps, then the residual.
    const moved =
      finish.total_hours === null || finish.total_hours === undefined || finish.residual_hours === null || finish.residual_hours === undefined
        ? null
        : finish.total_hours + finish.residual_hours;
    let note: string | undefined;
    return (
      <div key={code} className="why-project">
        {many && <h5>{code}</h5>}
        <div className="why-scale" aria-hidden="true">
          <span className="why-track">
            {at.from !== null && at.to !== null && Math.abs(at.to - at.from) >= 0.3 && (
              <>
                <span className="why-date why-end" style={placed(at.from)}>
                  {fromDate}
                </span>
                <span className="why-date why-end" style={placed(at.to)}>
                  {toDate}
                </span>
              </>
            )}
            {(at.from !== null || at.to !== null) && (
              <span
                className={`why-date${at.from !== null && at.to !== null && Math.abs(at.to - at.from) >= 0.3 ? " why-joined" : ""}`}
                style={placed(((at.from ?? at.to ?? 0) + (at.to ?? at.from ?? 0)) / 2)}
              >
                {[...new Set([fromDate, toDate].filter(Boolean))].join(" to ")}
              </span>
            )}
          </span>
        </div>
        <ol className="why-steps" aria-label={`Steps for ${code}`}>
          <li className="why-step why-finish-row">
            <div className="why-row">
              <span className="why-label">
                Finish
                <span className="visually-hidden">
                  {" "}
                  {fromDate || "unknown"} to {toDate || "unknown"}
                </span>
              </span>
              <span className={`why-effect why-${wayOf(moved)}`}>{finishMovedWords(moved, perDay)}</span>
              <span className="why-track" aria-hidden="true">
                {at.from !== null && at.to !== null && (
                  <>
                    <span className="why-span" style={across(Math.min(at.from, at.to), Math.abs(at.to - at.from))} />
                    <span className="why-diamond" style={{ left: percent(at.from) }} />
                    <span className="why-diamond" style={{ left: percent(at.to) }} />
                  </>
                )}
              </span>
            </div>
          </li>
          {bars.map((bar) => {
            const id = `${code}/${bar.kind}`;
            const opens = bar.kind !== "residual" && (bar.edits ?? 0) > 0;
            const isOpen = opens && opened.has(id);
            const ranking = isOpen ? rankedStep(code, bar.kind) : undefined;
            if (ranking && note === undefined) note = ranking.note;
            const label = kindWords(bar.kind);
            const cells = (
              <>
                <span className="why-label">
                  {opens && <Icon name="right" size={12} className="why-chevron" />}
                  <span className="why-text">{label}</span>
                </span>
                <span className={`why-effect why-${bar.way}`}>{movedWords(bar.hours, perDay)}</span>
                <span className="why-edits">{bar.edits ? (bar.edits === 1 ? "1 edit" : `${bar.edits} edits`) : ""}</span>
                <span className="why-track" aria-hidden="true">
                  {bar.dated && (
                    <>
                      <span className="why-drop" style={{ left: percent(bar.start) }} />
                      <span className={`why-bar why-${bar.way}${bar.kind === "residual" ? " why-residual" : ""}`} style={across(bar.x, bar.width)} />
                    </>
                  )}
                </span>
              </>
            );
            return (
              <li key={id} className="why-step">
                {opens ? (
                  <button type="button" className="why-row" aria-expanded={isOpen} onClick={() => toggleStep(id)}>
                    {cells}
                  </button>
                ) : (
                  <div className="why-row">{cells}</div>
                )}
                {isOpen && (
                  <ul className="why-ranked" aria-label={`Ranked changes: ${label}`}>
                    {ranked && "message" in ranked && (
                      <li className="history-failed" role="alert">
                        {ranked.message} <span className="muted">{ranked.hint}</span>
                      </li>
                    )}
                    {!ranked && <li className="muted">Ranking the changes…</li>}
                    {ranking && ranking.measured === 0 && <li className="muted">No activity or link to rank.</li>}
                    {ranking?.shown.map((item) => (
                      <li key={subjectWords(item)}>
                        <button type="button" className="why-change" onClick={() => select(code, subjectActivity(item))}>
                          <Subject item={item} name={(id) => nameIn(rows, summary, code, id)} />
                          <span className={`why-effect why-${wayOf(item.finish_hours ?? null)}`}>
                            {movedWords(item.finish_hours, perDay)}
                          </span>
                          <span className="why-refusal">{item.refusal}</span>
                        </button>
                      </li>
                    ))}
                    {ranking && ranking.measured > ranking.shown.length && (
                      <li className="muted">{ranking.measured - ranking.shown.length} more</li>
                    )}
                    {ranking && ranking.unmeasured > 0 && <li className="muted">{ranking.unmeasured} not measured</li>}
                  </ul>
                )}
              </li>
            );
          })}
        </ol>
        {note && <p className="why-note">{note}</p>}
        {attribution.not_carried.length > 0 && (
          <p className="why-not-carried" aria-label={`Not carried for ${code}`}>
            Not carried: {attribution.not_carried.map((item) => `${item.kind} ${item.name}, ${item.reason}`).join("; ")}
          </p>
        )}
      </div>
    );
  };

  return (
    <section className="why-finish" aria-label="Why the finish moved">
      <h4 className="why-heading">
        <button type="button" aria-expanded={open} onClick={onToggle}>
          <Icon name="right" size={14} className="why-chevron" />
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
