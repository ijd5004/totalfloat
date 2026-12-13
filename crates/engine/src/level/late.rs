//! The backward pass over leveled dates: leveled late dates and
//! resource-aware total float (`docs/rules/TF-043-resource-leveling.md`,
//! item 23).
//!
//! The plain backward-pass rules run over each activity's leveled dates,
//! on its leveling calendar, through the relationships the plain pass uses
//! and every resource link, counting back from the leveled finish. The
//! projects opened together are one network.

use std::collections::BTreeMap;

use super::super::Inverse;
use super::links::{Found, LinkGraph};
use super::{Dates, Unit};
use crate::{DateField, DateProvenance, EngineError};
use totalfloat_model::{ActivityStatus, DateTime, FloatType, Minutes};

/// Each activity's leveled late dates, by unit and graph index, with spans
/// measured from the work they span.
pub(super) type Late = Vec<Vec<Option<Dates>>>;

/// The resource links out of each activity, by unit and graph index, in
/// the order their causes rank (item 27): by the other activity's ID, then
/// resource ID.
type Out<'f> = BTreeMap<(usize, usize), Vec<&'f Found>>;

/// Runs the backward pass over `leveled`, the leveled dates of `units`,
/// through their relationships and `links` (item 23). Each unit's
/// calculation must hold its leveling calendars.
pub(super) fn pass(
    units: &mut [Unit<'_, '_>],
    leveled: &[Vec<Option<Dates>>],
    (links, graph): (&[Found], &LinkGraph),
) -> Result<Late, EngineError> {
    let finishes: Vec<Option<DateTime>> = units
        .iter()
        .map(|u| u.output.project.leveled_finish)
        .collect();
    let latest = finishes.iter().flatten().max().copied();
    let mut out: Out<'_> = BTreeMap::new();
    for link in links {
        out.entry(link.predecessor).or_default().push(link);
    }
    for found in out.values_mut() {
        let id = |(u, i): (usize, usize)| units[u].ctx.graph.activities[i].id;
        found.sort_by_key(|l| (id(l.successor), l.resource));
    }
    let order = graph.backward().ok_or(EngineError::InvalidInput(
        "a loop among projects opened together",
    ))?;
    for unit in units.iter_mut() {
        if let Some(level) = &mut unit.ctx.level {
            level.late = true;
            level.late_others.clear();
        }
    }
    let result = run(units, leveled, (&out, &order), (&finishes, latest));
    for unit in units.iter_mut() {
        if let Some(level) = &mut unit.ctx.level {
            level.late = false;
        }
        unit.ctx.finish_cause = DateProvenance::ProjectFinish;
    }
    result
}

/// [`pass`], with the leveling calendars in force.
fn run(
    units: &mut [Unit<'_, '_>],
    leveled: &[Vec<Option<Dates>>],
    (out, order): (&Out<'_>, &[(usize, usize)]),
    (finishes, latest): (&[Option<DateTime>], Option<DateTime>),
) -> Result<Late, EngineError> {
    // Each project counts back from its leveled finish, or, with float not
    // from each project's own finish, the latest of the projects opened
    // together (TF-031, item 5).
    let opened = units.len() > 1;
    let mut ends = Vec::with_capacity(units.len());
    for (unit, own) in units.iter_mut().zip(finishes) {
        let together = opened && !unit.ctx.options.float_from_project_finish;
        let end = if together { latest } else { *own };
        if end > *own {
            unit.ctx.finish_cause = DateProvenance::OpenedProjectsFinish;
        }
        ends.push(end);
    }
    let mut late: Late = leveled.iter().map(|d| vec![None; d.len()]).collect();
    for &(u, i) in order {
        let (Some(early), Some(end)) = (&leveled[u][i], ends[u]) else {
            continue;
        };
        let dates = late_one(units, (u, i), early, (&late, out.get(&(u, i))), end)?;
        let id = units[u].ctx.graph.activities[i].id;
        for (v, unit) in units.iter_mut().enumerate() {
            if v != u
                && let Some(level) = &mut unit.ctx.level
            {
                // A link from another project reads this one's late dates.
                level.late_others.insert(id, (dates.start, dates.finish));
            }
        }
        late[u][i] = Some(dates);
    }
    for (u, unit) in units.iter().enumerate() {
        if let Some(end) = ends[u] {
            unit.ctx.measure_leveled_late_spans(&mut late[u], end)?;
        }
    }
    Ok(late)
}

/// Activity `(u, i)`'s leveled late dates (item 23): the backward-pass
/// rules over its leveled dates `early`, from its successors' leveled late
/// dates in `late`, through relationships, then resource links, then
/// constraints, counting back from `end`.
fn late_one(
    units: &[Unit<'_, '_>],
    (u, i): (usize, usize),
    early: &Dates,
    (late, out): (&Late, Option<&Vec<&Found>>),
    end: DateTime,
) -> Result<Dates, EngineError> {
    let ctx = &units[u].ctx;
    let deadline = ctx.input.project.must_finish_by;
    let linked = out.is_some_and(|out| !out.is_empty());
    let mut best = if ctx.open_ended(i) && !linked {
        let end = deadline.map_or(early.finish, |d| d.min(early.finish));
        ctx.to_project_end(i, end, DateProvenance::OpenEnd)?
    } else if let Some(deadline) = deadline {
        ctx.backward(i, deadline, true, DateProvenance::MustFinishBy)?
    } else {
        ctx.to_project_end(i, end, ctx.finish_cause.clone())?
    };
    // Every relationship, in this project or to another, with the lowest ID
    // first where they give the same date (TF-014, item 11).
    let mut relationships = ctx.late_external_links(i)?;
    for &e in &ctx.graph.outgoing[i] {
        if !ctx.limits_predecessor(e) {
            continue;
        }
        let b = ctx.graph.ends[e].1;
        let successor = late[u][b]
            .as_ref()
            .ok_or(EngineError::InvalidInput("invalid reverse order"))?;
        let candidate = ctx.late_link(e, successor, false, Inverse::AsSpelled)?;
        relationships.push((ctx.graph.edges[e].id, candidate));
    }
    if let Some((_, candidate)) = relationships
        .into_iter()
        .min_by_key(|(id, dates)| (dates.start, *id))
        .filter(|(_, dates)| dates.start <= best.start)
    {
        best = candidate;
    }
    best = ctx.late_external_date(i, best)?;
    let calendar = ctx
        .level
        .as_ref()
        .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
        .calendar(i);
    for link in out.into_iter().flatten() {
        let (v, j) = link.successor;
        let successor = late[v][j]
            .as_ref()
            .ok_or(EngineError::InvalidInput("invalid reverse order"))?;
        let back = calendar.add_work(successor.start, Minutes(-link.lag.get()))?;
        // As a relationship's lag does, a lag allows the whole nonworking
        // stretch before the successor's start.
        let bound = if link.lag.get() == 0 {
            back
        } else {
            calendar.next_work_instant(back)?
        };
        let cause = DateProvenance::ResourceLink {
            from: units[v].ctx.graph.activities[j].id,
            from_date: DateField::LeveledLateStart,
            resource: link.resource,
            lag: link.lag,
        };
        let candidate = ctx.backward(i, bound, true, cause)?;
        if candidate.start < best.start {
            best = candidate;
        }
    }
    let best = ctx.late_constraints(i, best)?;
    Ok(Dates {
        start_cause: leveled_late_cause(best.start_cause),
        finish_cause: leveled_late_cause(best.finish_cause),
        ..best
    })
}

/// `cause` with the late dates it reads read as leveled late dates.
fn leveled_late_cause(cause: DateProvenance) -> DateProvenance {
    let field = |field: DateField| match field {
        DateField::LateStart | DateField::RemainingLateStart => DateField::LeveledLateStart,
        DateField::LateFinish | DateField::RemainingLateFinish => DateField::LeveledLateFinish,
        other => other,
    };
    match cause {
        DateProvenance::Relationship {
            relationship,
            from,
            from_date,
            kind,
            lag,
            lag_calendar,
        } => DateProvenance::Relationship {
            relationship,
            from,
            from_date: field(from_date),
            kind,
            lag,
            lag_calendar,
        },
        DateProvenance::Duration { from_date } => DateProvenance::Duration {
            from_date: field(from_date),
        },
        DateProvenance::CalendarAdjustment {
            unadjusted,
            calendar,
            cause,
        } => DateProvenance::CalendarAdjustment {
            unadjusted,
            calendar,
            cause: Box::new(leveled_late_cause(*cause)),
        },
        other => other,
    }
}

/// Resource-aware total float (item 23): total float by the project's float
/// type (TF-015) from the leveled dates to the leveled late dates, in work
/// time on the activity's leveling calendar. Finished work has none.
pub(super) fn float(
    unit: &Unit<'_, '_>,
    i: usize,
    (early, late): (&Dates, &Dates),
) -> Result<Option<Minutes>, EngineError> {
    let ctx = &unit.ctx;
    if ctx.graph.activities[i].status == ActivityStatus::Completed {
        return Ok(None);
    }
    let calendar = ctx
        .level
        .as_ref()
        .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
        .calendar(i);
    let start = calendar.work_between(early.start, late.start);
    let finish = calendar.work_between(early.finish, late.finish);
    Ok(Some(match ctx.options.float_type {
        FloatType::StartFloat => start,
        FloatType::FinishFloat => finish,
        FloatType::SmallestFloat => start.min(finish),
    }))
}
