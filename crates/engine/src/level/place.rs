//! Serial placement: leveling places activities one at a time, in a fixed
//! order, each at the earliest working minute where its resources have room
//! (`docs/rules/TF-043-resource-leveling.md`, items 1 to 16).
//!
//! The plain CPM pass runs first and its results don't change. Leveling then
//! runs the forward pass's rules for one activity at a time over the leveled
//! dates of its predecessors, and checks resources day by day with
//! [`crate::level::capacity`].

use std::collections::{BTreeMap, BTreeSet};

use super::{Context, Dates, Shape, adjust, spans_impl};
use crate::level::capacity::{
    Pool, Profile, Use, calendar_ids, demand, leveling_calendar, resource_calendars_of, rounded,
    shifts_on, uses_of, within,
};
use crate::level::search::Mover;
use crate::level::{CalendarWarning, Held, LevelingReport, Overload, OverloadUse, Smoothing};
use crate::{DateField, DateProvenance, EngineError, ScheduleResult};
use links::{Found, LinkGraph, Placing};
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, Calendar, CalendarId, ConstraintType, Date,
    DateTime, Leveling, Minutes, ResourceId, Schedule, ScheduleOptions, TimeOfDay,
};

/// Each activity's leveling calendar, while leveling places work.
pub(in crate::cpm) struct LevelCalendars {
    /// The distinct leveling calendars.
    calendars: Vec<WorkCalendar>,
    /// For each activity of the graph, its leveling calendar in `calendars`.
    of: Vec<usize>,
    /// The activity whose dates the forward-pass rules are working out on
    /// its leveling calendar, if any.
    pub now: Option<usize>,
    /// The leveled start and finish of activities placed in other projects
    /// opened together, which links from them read (item 19).
    pub others: BTreeMap<ActivityId, (DateTime, DateTime)>,
    /// Whether the backward pass over leveled dates is running, so every
    /// activity's late dates are worked out on its leveling calendar (item
    /// 23).
    pub late: bool,
    /// The leveled late start and finish of activities in other projects
    /// opened together, which links to them read in that pass.
    pub late_others: BTreeMap<ActivityId, (DateTime, DateTime)>,
}

impl LevelCalendars {
    /// Activity `i`'s leveling calendar.
    pub fn calendar(&self, i: usize) -> &WorkCalendar {
        &self.calendars[self.of[i]]
    }
}

/// Refuses leveling a project opened with others that aren't loaded: their
/// demand on shared resources can't be counted (item 19).
pub(in crate::cpm) fn check_options(
    input: &Schedule,
    options: &ScheduleOptions,
    (projects, opened_finish): (&[Schedule], Option<DateTime>),
) -> Result<(), EngineError> {
    if options.leveling != Leveling::Off
        && opened_finish.is_some()
        && !projects.iter().any(|p| p.project.id != input.project.id)
    {
        return Err(EngineError::Unsupported(
            "leveling with projects opened together that aren't loaded",
        ));
    }
    Ok(())
}

/// Levels `input` with the other projects in `projects`, all opened
/// together, as one network (item 19), once their plain CPM results have
/// settled, and adds `input`'s leveled dates and report to `output`, its
/// plain CPM result. Every project in `projects` counts as opened. Each
/// other project is calculated with its own options and the finish its
/// stored dates give the others, and `input` with `options` and
/// `opened_finish`; leveling each project of a set gives results that agree
/// when those are each project's own, as the settled rounds of scheduling
/// several projects give them. [`level_open_together`] does the leveling, so
/// it gives every project the result this gives each one.
pub(in crate::cpm) fn level_together(
    input: &Schedule,
    options: &ScheduleOptions,
    (projects, opened_finish): (&[Schedule], Option<DateTime>),
    output: &mut ScheduleResult,
) -> Result<(), EngineError> {
    let mut opened: Vec<Schedule> = projects
        .iter()
        .filter(|p| p.project.id != input.project.id)
        .cloned()
        .collect();
    opened.push(input.clone());
    let own = opened.len() - 1;
    let own_options: Vec<ScheduleOptions> = opened
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let mut own_options = if k == own {
                options.clone()
            } else {
                p.project.options.clone()
            };
            own_options.ignore_external_relationships |= options.ignore_external_relationships;
            own_options.leveling = Leveling::Off;
            own_options
        })
        .collect();
    // `input`'s plain result reads `opened_finish`; the others' read their
    // stored dates, as `level_open_together` calculates them.
    let (plain, _) = super::calculate_reusing(
        &opened[own],
        &own_options[own],
        (&opened, opened_finish),
        None,
        false,
    )?;
    let each: Vec<crate::OpenProject<'_>> = own_options
        .iter()
        .enumerate()
        .map(|(k, options)| crate::OpenProject {
            options,
            plain: (k == own).then_some(&plain),
        })
        .collect();
    let mut leveled = level_open_together(&opened, &each, options.leveling)?;
    let leveled = leveled.swap_remove(own);
    for (id, result) in &mut output.activities {
        let Some(from) = leveled.activities.get(id) else {
            continue;
        };
        result.leveled_start = from.leveled_start;
        result.leveled_finish = from.leveled_finish;
        result.level_float = from.level_float;
        result.leveled_late_start = from.leveled_late_start;
        result.leveled_late_finish = from.leveled_late_finish;
        result.resource_aware_float = from.resource_aware_float;
        result.on_resource_critical_path = from.on_resource_critical_path;
        result.leveled_critical = from.leveled_critical;
        for field in [
            DateField::LeveledStart,
            DateField::LeveledFinish,
            DateField::LeveledLateStart,
            DateField::LeveledLateFinish,
        ] {
            result.provenance.remove(&field);
            if let Some(cause) = from.provenance.get(&field) {
                result.provenance.insert(field, cause.clone());
            }
        }
    }
    output.project.leveled_finish = leveled.project.leveled_finish;
    output.leveling = leveled.leveling;
    Ok(())
}

/// Levels `projects`, all opened together, as one network once (item 19),
/// and gives each one's result, in the order given: its plain CPM result,
/// from `each`, with the leveled dates and report added. Under
/// [`Leveling::Off`] that is the plain CPM result alone.
pub(in crate::cpm) fn level_open_together(
    projects: &[Schedule],
    each: &[crate::OpenProject<'_>],
    leveling: Leveling,
) -> Result<Vec<ScheduleResult>, EngineError> {
    if projects.len() != each.len() {
        return Err(EngineError::InvalidInput(
            "a project opened together without its options",
        ));
    }
    // Leveling runs in project ID order, so the order given doesn't matter.
    let mut order: Vec<usize> = (0..projects.len()).collect();
    order.sort_by_key(|&k| projects[k].project.id);
    if order
        .windows(2)
        .any(|w| projects[w[0]].project.id == projects[w[1]].project.id)
    {
        return Err(EngineError::InvalidInput("a project opened together twice"));
    }
    let options: Vec<(ScheduleOptions, ScheduleOptions)> = each
        .iter()
        .map(|e| {
            let plain = ScheduleOptions {
                leveling: Leveling::Off,
                ..e.options.clone()
            };
            let level = ScheduleOptions {
                leveling,
                ..plain.clone()
            };
            (plain, level)
        })
        .collect();
    let mut results = Vec::with_capacity(order.len());
    for &k in &order {
        let project = &projects[k];
        results.push(if let Some(plain) = each[k].plain {
            plain.clone()
        } else {
            let finish = super::stored_finish(project, projects);
            super::calculate_reusing(project, &options[k].0, (projects, finish), None, false)?.0
        });
    }
    if leveling != Leveling::Off {
        let (mut contexts, mut plains) = (Vec::new(), Vec::new());
        for (&k, result) in order.iter().zip(&results) {
            let mut ctx = Context::new(&projects[k], &options[k].1, projects)?;
            // The durations the plain pass leaves, expected finishes included.
            if !ctx.graph.activities.is_empty() {
                ctx.early_dates(None)?;
            }
            plains.push(plain_dates(&ctx, result)?);
            contexts.push(ctx);
        }
        let mut units: Vec<Unit<'_, '_>> = contexts
            .iter_mut()
            .zip(&plains)
            .zip(results.iter_mut())
            .map(|((ctx, plain), output)| Unit { ctx, plain, output })
            .collect();
        level(&mut units)?;
    }
    let mut given: Vec<Option<ScheduleResult>> = vec![None; order.len()];
    for (k, result) in order.into_iter().zip(results) {
        given[k] = Some(result);
    }
    Ok(given.into_iter().flatten().collect())
}

/// The plain CPM early dates of each activity of `ctx`, read back from its
/// plain result.
fn plain_dates(ctx: &Context<'_>, result: &ScheduleResult) -> Result<Vec<Dates>, EngineError> {
    let missing = || EngineError::InvalidInput("activity missing from the result");
    ctx.graph
        .activities
        .iter()
        .map(|a| {
            let r = result.activities.get(&a.id).ok_or_else(missing)?;
            Ok(Dates {
                start: r.values.early_start.ok_or_else(missing)?,
                finish: r.values.early_finish.ok_or_else(missing)?,
                start_cause: r
                    .provenance
                    .get(&DateField::EarlyStart)
                    .cloned()
                    .ok_or_else(missing)?,
                finish_cause: r
                    .provenance
                    .get(&DateField::EarlyFinish)
                    .cloned()
                    .ok_or_else(missing)?,
            })
        })
        .collect()
}

/// What leveling does with an activity (TF-043, item 2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// Work leveling may not move: it goes where the forward-pass rules put
    /// it (item 3).
    Fixed,
    /// Work leveling may delay.
    Movable,
    /// Level of effort and WBS summary, measured after placement (item 4).
    Span,
}

fn mandatory(a: &Activity) -> bool {
    a.primary_constraint.is_some_and(|c| {
        matches!(
            c.kind,
            ConstraintType::MandatoryStart | ConstraintType::MandatoryFinish
        )
    })
}

fn kind_of(a: &Activity) -> Kind {
    if spans_impl::is_span(a) {
        Kind::Span
    } else if a.status == ActivityStatus::NotStarted
        && matches!(
            a.activity_type,
            ActivityType::TaskDependent | ActivityType::ResourceDependent
        )
        && !mandatory(a)
    {
        Kind::Movable
    } else {
        Kind::Fixed
    }
}

/// Where an activity comes in the order (item 6): work that may not move
/// first, then the smallest plain CPM remaining late start, the smallest
/// total float and the lowest ID.
type Rank = (Kind, Option<DateTime>, Option<Minutes>, ActivityId);

/// What leveling worked out about one activity before placing any.
struct Setup<'a> {
    kind: Kind,
    rank: Rank,
    /// Its remaining units on resources.
    uses: Vec<Use<'a>>,
    /// The calendars of the resources assigned to it, by resource.
    theirs: BTreeMap<ResourceId, &'a Calendar>,
    /// The latest calendar exception on its leveling calendar.
    last_exception: Option<Date>,
    /// Unstarted, with an as-late-as-possible constraint.
    as_late_as_possible: bool,
}

/// The working time of a leveling calendar's week, if it has any.
fn week_works(calendar: &Calendar) -> bool {
    calendar.work_week.0.iter().any(|day| !day.is_empty())
}

fn midnight(day: Date) -> Result<DateTime, EngineError> {
    day.at(TimeOfDay::MIDNIGHT).ok_or(EngineError::Calendar(
        totalfloat_calendar::CalendarError::OutOfRange,
    ))
}

/// One of the projects leveled together (item 19): its calculation, its
/// plain CPM early dates, and its result, which gets the leveled dates.
pub(in crate::cpm) struct Unit<'u, 'a> {
    /// The project's calculation, after its plain CPM pass.
    pub ctx: &'u mut Context<'a>,
    /// Its plain CPM early dates, by graph index.
    pub plain: &'u [Dates],
    /// Its plain CPM result.
    pub output: &'u mut ScheduleResult,
}

/// Levels `units`, the projects opened together, as one network with one
/// pool of resources (TF-043, item 19), and adds the leveled dates and the
/// report to each one's result. `units` are in project ID order.
pub(in crate::cpm) fn level(units: &mut [Unit<'_, '_>]) -> Result<(), EngineError> {
    let opened: Vec<&Schedule> = units.iter().map(|u| u.ctx.input).collect();
    let mut pool = Pool::new(&opened)?;
    let mut setups = Vec::with_capacity(units.len());
    for unit in units.iter_mut() {
        setups.push(prepare(unit, &pool)?);
    }
    let placed = place_all(units, &setups, &mut pool);
    let levels: Vec<Option<LevelCalendars>> =
        units.iter_mut().map(|u| u.ctx.level.take()).collect();
    let (placed, smoothing) = placed?;
    let levels = levels
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineError::InvalidInput("leveling calendars missing"))?;
    finish(units, (&setups, levels), (placed, smoothing), &mut pool)
}

/// Places every activity (items 5 to 15), and under smoothed leveling
/// smooths the result and places again from the smoothed starts, keeping
/// the time-limited result when placing again breaks what smoothing
/// promises (`docs/rules/TF-045-resource-smoothing.md`, items 1, 8 and 9).
fn place_all<'a>(
    units: &mut [Unit<'_, 'a>],
    setups: &[Vec<Setup<'a>>],
    pool: &mut Pool<'_>,
) -> Result<(Placed, Option<Smoothing>), EngineError> {
    let placed = place(units, setups, pool, &Floors::new())?;
    let smoothed = units
        .first()
        .is_some_and(|u| u.ctx.options.leveling == Leveling::Smoothed);
    if !smoothed {
        return Ok((placed, None));
    }
    let (floors, mut report) = smooth::smooth(units, setups, &placed, pool)?;
    if floors.is_empty() {
        return Ok((placed, Some(report)));
    }
    let again = place(units, setups, pool, &floors)?;
    if holds(units, (&placed, &again), pool)? {
        return Ok((again, Some(report)));
    }
    // The time-limited dates stand. Placing them again gives their causes
    // and links back to work from other projects that read the smoothed
    // dates (item 9).
    report.dropped = true;
    Ok((place(units, setups, pool, &Floors::new())?, Some(report)))
}

/// Whether placing again from the smoothed starts keeps what smoothing
/// promises (`docs/rules/TF-045-resource-smoothing.md`, item 9): no
/// project's finish later, span activities included; no resource over its
/// limit on a day it wasn't, or further over on a day it was; no work
/// placed over a limit that fit before, and work placed over a limit where
/// it was; and demand no less even than time-limited placement left it.
fn holds(
    units: &mut [Unit<'_, '_>],
    (before, again): (&Placed, &Placed),
    pool: &mut Pool<'_>,
) -> Result<bool, EngineError> {
    let (was, is) = (finishes(units, before)?, finishes(units, again)?);
    if is.iter().zip(&was).any(|(is, was)| is > was) {
        return Ok(false);
    }
    // Each resource-day over its limit, with its demand.
    let over = |placed: &Placed, pool: &mut Pool<'_>| -> BTreeMap<(ResourceId, Date), f64> {
        placed
            .profile
            .days()
            .filter(|&(resource, day, units)| !within(units, 0.0, pool.limit(resource, day)))
            .map(|(resource, day, units)| ((resource, day), rounded(units)))
            .collect()
    };
    let was_over = over(before, pool);
    let more = over(again, pool)
        .into_iter()
        .any(|(day, units)| was_over.get(&day).is_none_or(|&was| units > was));
    if more {
        return Ok(false);
    }
    let start =
        |placed: &Placed, u: usize, i: usize| placed.leveled[u][i].as_ref().map(|d| d.start);
    for (u, flags) in before.over.iter().enumerate() {
        for (i, &was) in flags.iter().enumerate() {
            let is = again.over[u][i];
            if (was && start(again, u, i) != start(before, u, i)) || (is && !was) {
                return Ok(false);
            }
        }
    }
    Ok(!smooth::less_even(&before.profile, &again.profile, pool))
}

/// Each unit's latest leveled finish, with its spans measured over the
/// leveled dates as [`finish`] measures them: with the leveling calendars
/// put aside, so a span linked to another project doesn't read the dates
/// the latest placement left in `others`.
fn finishes(
    units: &mut [Unit<'_, '_>],
    placed: &Placed,
) -> Result<Vec<Option<DateTime>>, EngineError> {
    let mut all = Vec::with_capacity(units.len());
    for (u, unit) in units.iter_mut().enumerate() {
        let level = unit.ctx.level.take();
        let mut leveled = placed.leveled[u].clone();
        let measured = unit.ctx.measure_leveled_spans(&mut leveled, unit.plain);
        unit.ctx.level = level;
        measured?;
        all.push(leveled.iter().flatten().map(|d| d.finish).max());
    }
    Ok(all)
}

/// The smoothed start of each activity smoothing moved, by unit and graph
/// index (`docs/rules/TF-045-resource-smoothing.md`, item 8).
type Floors = BTreeMap<(usize, usize), smooth::Floor>;

/// Each activity's setup in `unit`, and its leveling calendars, which go
/// into its calculation.
fn prepare<'a>(unit: &mut Unit<'_, 'a>, pool: &Pool<'a>) -> Result<Vec<Setup<'a>>, EngineError> {
    let ctx = &mut *unit.ctx;
    let input = ctx.input;
    let count = ctx.graph.activities.len();
    let mut setups = Vec::with_capacity(count);
    let mut calendars = Vec::new();
    let mut models: Vec<Calendar> = Vec::new();
    let mut known: BTreeMap<(CalendarId, Vec<CalendarId>), usize> = BTreeMap::new();
    let mut of = Vec::with_capacity(count);
    let mut assigned: BTreeMap<ActivityId, Vec<&totalfloat_model::Assignment>> = BTreeMap::new();
    for assignment in input.assignments.values() {
        assigned
            .entry(assignment.activity)
            .or_default()
            .push(assignment);
    }
    for i in 0..count {
        let a = ctx.graph.activities[i];
        let own_id = ctx.calendar_ids[i];
        let own = input
            .calendars
            .get(&own_id)
            .ok_or(EngineError::InvalidInput("missing activity calendar"))?;
        let mine = assigned.get(&a.id).map_or(&[][..], Vec::as_slice);
        let theirs = resource_calendars_of(mine.iter().copied(), pool);
        let ids = calendar_ids(theirs.values().copied());
        let key = (own_id, ids.clone());
        let index = if let Some(&index) = known.get(&key) {
            index
        } else {
            let calendars_of: Vec<&Calendar> = theirs.values().copied().collect();
            let model = leveling_calendar(own, &calendars_of);
            let index = calendars.len();
            // A week with no work can't be compiled; the activity is refused
            // below if leveling needs its calendar.
            calendars.push(if week_works(&model) {
                Some(WorkCalendar::new(&model)?)
            } else {
                None
            });
            models.push(model);
            known.insert(key, index);
            index
        };
        if calendars[index].is_none() && a.status != ActivityStatus::Completed {
            return Err(EngineError::LevelingCalendar {
                activity: a.id,
                calendar: own_id,
                resource_calendars: ids,
            });
        }
        of.push(index);
        let values = &unit
            .output
            .activities
            .get(&a.id)
            .ok_or(EngineError::InvalidInput(
                "activity missing from the result",
            ))?
            .values;
        let kind = kind_of(a);
        setups.push(Setup {
            kind,
            rank: (
                kind,
                values.remaining_late_start.or(values.late_start),
                values.total_float,
                a.id,
            ),
            uses: uses_of(input, mine.iter().copied()),
            theirs,
            last_exception: models[index].exceptions.keys().next_back().copied(),
            as_late_as_possible: a.status == ActivityStatus::NotStarted
                && [a.primary_constraint, a.secondary_constraint]
                    .into_iter()
                    .flatten()
                    .any(|c| c.kind == ConstraintType::AsLateAsPossible),
        });
    }
    // Only finished work can have a leveling calendar with no working week.
    // Its dates are worked out on its own calendar, and it puts no demand
    // anywhere, so nothing reads the continuous calendar standing in.
    let calendars: Vec<WorkCalendar> = calendars
        .into_iter()
        .map(|c| c.map_or_else(WorkCalendar::continuous, Ok))
        .collect::<Result<_, _>>()?;
    ctx.level = Some(LevelCalendars {
        calendars,
        of,
        now: None,
        others: BTreeMap::new(),
        late: false,
        late_others: BTreeMap::new(),
    });
    Ok(setups)
}

/// Measures spans from the leveled dates of the work they span (item 4),
/// and writes the leveled dates, level float, each project's leveled finish,
/// the leveled late dates and resource-aware float (item 23) and the report
/// into each unit's result.
fn finish<'a>(
    units: &mut [Unit<'_, 'a>],
    (setups, levels): (&[Vec<Setup<'a>>], Vec<LevelCalendars>),
    (placed, smoothing): (Placed, Option<Smoothing>),
    pool: &mut Pool<'_>,
) -> Result<(), EngineError> {
    let Placed {
        mut leveled,
        mut earliest,
        over,
        profile,
        mut links,
        mut graph,
        users,
        places,
    } = placed;
    let mut warnings = Vec::with_capacity(units.len());
    for (u, unit) in units.iter_mut().enumerate() {
        unit.ctx
            .measure_leveled_spans(&mut leveled[u], unit.plain)?;
        for (i, setup) in setups[u].iter().enumerate() {
            if setup.kind == Kind::Span {
                earliest[u][i] = leveled[u][i].as_ref().map(|d| d.start);
            }
        }
        warnings.push(record(
            unit.ctx,
            &setups[u],
            (&leveled[u], &earliest[u]),
            unit.output,
        )?);
        unit.output.project.leveled_finish = unit
            .output
            .activities
            .values()
            .filter_map(|a| a.leveled_finish)
            .max();
    }
    let placed_demand = profile.clone();
    let overloads = overloads(units, (setups, &levels), (&leveled, &over), (profile, pool))?;
    // The backward pass works out late dates on the leveling calendars.
    for (unit, level) in units.iter_mut().zip(levels) {
        unit.ctx.level = Some(level);
    }
    let placement = (leveled.as_slice(), &placed_demand, &users, &places);
    let late = late_dates(units, setups, placement, (&mut links, &mut graph), pool);
    let recorded = late
        .and_then(|late| record_late(units, setups, (&leveled, &late)))
        .and_then(|()| path::mark(units, &leveled, &mut links));
    for unit in units.iter_mut() {
        unit.ctx.level = None;
    }
    recorded?;
    let mut links: Vec<_> = links.iter().map(|l| l.link(units)).collect();
    links.sort_by_key(|l| (l.successor, l.predecessor, l.resource));
    for (unit, warnings) in units.iter_mut().zip(warnings) {
        // Each project lists the overloads and resource links its own work
        // is part of.
        let own = &unit.output.activities;
        unit.output.leveling = Some(LevelingReport {
            overloads: overloads
                .iter()
                .filter(|o| o.activities.iter().any(|u| own.contains_key(&u.activity)))
                .cloned()
                .collect(),
            warnings,
            resource_links: links
                .iter()
                .filter(|l| own.contains_key(&l.predecessor) || own.contains_key(&l.successor))
                .cloned()
                .collect(),
            smoothing,
        });
    }
    Ok(())
}

/// Each resource and day over its limit after leveling, from all work,
/// spans included (item 16), with why leveling left each activity there.
fn overloads(
    units: &[Unit<'_, '_>],
    (setups, levels): (&[Vec<Setup<'_>>], &[LevelCalendars]),
    (leveled, over): (&[Vec<Option<Dates>>], &[Vec<bool>]),
    (mut profile, pool): (Profile, &mut Pool<'_>),
) -> Result<Vec<Overload>, EngineError> {
    let mut users: BTreeMap<(ResourceId, Date), Vec<OverloadUse>> = BTreeMap::new();
    for (u, unit) in units.iter().enumerate() {
        let data_date = unit.ctx.input.project.data_date;
        for (i, a) in unit.ctx.graph.activities.iter().enumerate() {
            let (setup, Some(dates)) = (&setups[u][i], &leveled[u][i]) else {
                continue;
            };
            if a.status == ActivityStatus::Completed || setup.uses.is_empty() {
                continue;
            }
            let held = held(a, setup.kind, over[u][i]);
            let span = (dates.start, dates.finish.max(dates.start));
            let units = demand(&setup.uses, span, levels[u].calendar(i), data_date)
                .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?;
            // Spans weren't placed; their demand joins the placed demand here.
            if setup.kind == Kind::Span {
                profile.add(&units);
            }
            for ((day, resource), units) in units {
                users.entry((resource, day)).or_default().push(OverloadUse {
                    activity: a.id,
                    units,
                    held,
                });
            }
        }
    }
    let mut overloads = Vec::new();
    for ((resource, day), mut using) in users {
        // Totals as placement summed them, so the report and the fit checks
        // agree at a hundredth's edge.
        let demand = profile.on(resource, day);
        let Some(limit) = pool.limit(resource, day) else {
            continue;
        };
        if rounded(demand) <= rounded(limit) {
            continue;
        }
        using.sort_by_key(|u| u.activity);
        overloads.push(Overload {
            resource,
            day,
            demand: rounded(demand),
            limit: rounded(limit),
            activities: using
                .into_iter()
                .map(|u| OverloadUse {
                    units: rounded(u.units),
                    ..u
                })
                .collect(),
        });
    }
    Ok(overloads)
}

/// Why leveling left an activity where it is, if it may not move it or it
/// went over a limit at its late start (item 16).
fn held(a: &Activity, kind: Kind, over: bool) -> Option<Held> {
    match kind {
        Kind::Span => Some(Held::Span),
        Kind::Movable => over.then_some(Held::LateStart),
        Kind::Fixed if a.status == ActivityStatus::InProgress => Some(Held::InProgress),
        Kind::Fixed if mandatory(a) => Some(Held::MandatoryDate),
        Kind::Fixed => Some(Held::Milestone),
    }
}

/// Writes each activity's leveled dates and level float into `output`, and
/// returns the calendar warnings (items 16 and 17).
fn record(
    ctx: &Context<'_>,
    setups: &[Setup<'_>],
    (leveled, earliest): (&[Option<Dates>], &[Option<DateTime>]),
    output: &mut ScheduleResult,
) -> Result<Vec<CalendarWarning>, EngineError> {
    let input = ctx.input;
    let mut warnings = Vec::new();
    for (i, a) in ctx.graph.activities.iter().enumerate() {
        let setup = &setups[i];
        let Some(result) = output.activities.get_mut(&a.id) else {
            continue;
        };
        result.leveled_start = None;
        result.leveled_finish = None;
        result.level_float = None;
        result.provenance.remove(&DateField::LeveledStart);
        result.provenance.remove(&DateField::LeveledFinish);
        let (Some(dates), Some(from)) = (&leveled[i], earliest[i]) else {
            continue;
        };
        result.leveled_start = Some(dates.start);
        result.leveled_finish = Some(dates.finish);
        let local = |id| input.activities.contains_key(&id);
        let own = &input.calendars[&ctx.calendar_ids[i]];
        for (field, cause) in [
            (DateField::LeveledStart, &dates.start_cause),
            (DateField::LeveledFinish, &dates.finish_cause),
        ] {
            let cause = blame(leveled_cause(cause.clone(), &local), own, &setup.theirs);
            result.provenance.insert(field, cause);
        }
        if a.status == ActivityStatus::Completed {
            continue;
        }
        // Measured from the finish, on the activity's own calendar, whatever
        // float type the project uses.
        let values = &result.values;
        if let Some(late) = values.remaining_late_finish.or(values.late_finish) {
            result.level_float = Some(ctx.calendar_at(i)?.work_between(dates.finish, late));
        }
        let own = &input.calendars[&ctx.calendar_ids[i]];
        let from = input.project.data_date.map_or(from, |d| from.max(d));
        for (&resource, theirs) in &setup.theirs {
            if let Some(first_day) = first_day_off(own, theirs, from, dates.finish) {
                warnings.push(CalendarWarning {
                    activity: a.id,
                    resource,
                    activity_calendar: own.id,
                    resource_calendar: theirs.id,
                    first_day,
                });
            }
        }
    }
    Ok(warnings)
}

/// Each activity's leveled late dates (item 23), after the float check has
/// added its links and bounds (item 24), which go into `links` and `graph`.
fn late_dates<'a>(
    units: &mut [Unit<'_, 'a>],
    setups: &[Vec<Setup<'a>>],
    (leveled, profile, users, places): (&[Vec<Option<Dates>>], &Profile, &Users, &Places),
    (links, graph): (&mut Vec<Found>, &mut LinkGraph),
    pool: &mut Pool<'_>,
) -> Result<late::Late, EngineError> {
    let first = late::pass(units, leveled, (links, graph), &check::Bounds::new())?;
    let mut floats = Vec::with_capacity(units.len());
    for (u, unit) in units.iter().enumerate() {
        let mut each = Vec::with_capacity(leveled[u].len());
        for i in 0..leveled[u].len() {
            each.push(match (&leveled[u][i], &first[u][i]) {
                (Some(early), Some(dates)) => late::float(unit, i, (early, dates))?,
                _ => None,
            });
        }
        floats.push(each);
    }
    let placing = Placing {
        units,
        setups,
        dates: leveled,
        places,
        profile,
        users,
    };
    let passed = check::Passed {
        late: &first,
        floats: &floats,
    };
    let (found, bounds) = check::check((&placing, setups), &passed, pool, graph)?;
    if found.is_empty() && bounds.is_empty() {
        return Ok(first);
    }
    links.extend(found);
    late::pass(units, leveled, (links, graph), &bounds)
}

/// Writes each activity's leveled late dates and resource-aware float into
/// its unit's result (item 23).
fn record_late(
    units: &mut [Unit<'_, '_>],
    setups: &[Vec<Setup<'_>>],
    (leveled, late): (&[Vec<Option<Dates>>], &late::Late),
) -> Result<(), EngineError> {
    for (u, unit) in units.iter_mut().enumerate() {
        let input = unit.ctx.input;
        for (i, a) in unit.ctx.graph.activities.iter().enumerate() {
            let float = match (&leveled[u][i], &late[u][i]) {
                (Some(early), Some(dates)) => late::float(unit, i, (early, dates))?,
                _ => None,
            };
            let Some(result) = unit.output.activities.get_mut(&a.id) else {
                continue;
            };
            result.leveled_late_start = None;
            result.leveled_late_finish = None;
            result.resource_aware_float = None;
            result.provenance.remove(&DateField::LeveledLateStart);
            result.provenance.remove(&DateField::LeveledLateFinish);
            let Some(dates) = &late[u][i] else {
                continue;
            };
            result.leveled_late_start = Some(dates.start);
            result.leveled_late_finish = Some(dates.finish);
            result.resource_aware_float = float;
            let own = &input.calendars[&unit.ctx.calendar_ids[i]];
            for (field, cause) in [
                (DateField::LeveledLateStart, &dates.start_cause),
                (DateField::LeveledLateFinish, &dates.finish_cause),
            ] {
                let cause = blame(cause.clone(), own, &setups[u][i].theirs);
                result.provenance.insert(field, cause);
            }
        }
    }
    Ok(())
}

/// What placement found, by unit and graph index.
struct Placed {
    /// Leveled dates; none yet for spans.
    leveled: Vec<Vec<Option<Dates>>>,
    /// The earliest start each activity was placed from (item 7).
    earliest: Vec<Vec<Option<DateTime>>>,
    /// Under `time_limited`, placed at its late start, or its later earliest
    /// start, over a limit (item 14).
    over: Vec<Vec<bool>>,
    /// The demand placed, summed in the order the fit checks read it.
    profile: Profile,
    /// The resource links placement found (item 22).
    links: Vec<Found>,
    /// The relationships and resource links, as one graph.
    graph: LinkGraph,
    /// The placed activities using each resource on each day.
    users: Users,
    /// Where each activity is.
    places: Places,
}

/// Where each activity of the units is, by ID: its unit and graph index.
type Places = BTreeMap<ActivityId, (usize, usize)>;

/// The links from another opened project into activity `i` of unit `v`,
/// as (unit, index) of each predecessor, that progress hasn't broken.
fn links_in(
    units: &[Unit<'_, '_>],
    places: &Places,
    (v, i): (usize, usize),
) -> Vec<(usize, usize)> {
    let ctx = &units[v].ctx;
    let succ = ctx.graph.activities[i];
    ctx.graph
        .external_to
        .get(&succ.id)
        .into_iter()
        .flatten()
        .filter_map(|edge| {
            let &(u, j) = places.get(&edge.predecessor)?;
            let pred = units[u].ctx.graph.activities[j];
            (u != v && !ctx.link_broken(edge, pred, succ)).then_some((u, j))
        })
        .collect()
}

/// Where each activity of `units` is; for each, how many placements it
/// waits for; and the successors in other projects of each one.
fn network(units: &[Unit<'_, '_>]) -> Result<Network, EngineError> {
    let mut places = Places::new();
    for (u, unit) in units.iter().enumerate() {
        for (i, a) in unit.ctx.graph.activities.iter().enumerate() {
            if places.insert(a.id, (u, i)).is_some() {
                return Err(EngineError::InvalidInput(
                    "an activity in two projects opened together",
                ));
            }
        }
    }
    // Links into or out of spans, and links progress has dropped, take no
    // part (item 5), as in the plain passes; links between the projects are
    // ordinary links (item 19).
    let mut waiting: Vec<Vec<usize>> = Vec::with_capacity(units.len());
    let mut successors: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for (v, unit) in units.iter().enumerate() {
        let ctx = &unit.ctx;
        let mut counts = vec![0_usize; ctx.graph.activities.len()];
        for e in 0..ctx.graph.edges.len() {
            if ctx.link_applies(e) {
                counts[ctx.graph.ends[e].1] += 1;
            }
        }
        for (i, count) in counts.iter_mut().enumerate() {
            for pred in links_in(units, &places, (v, i)) {
                *count += 1;
                successors.entry(pred).or_default().push((v, i));
            }
        }
        waiting.push(counts);
    }
    Ok((places, waiting, successors))
}

/// [`network`]'s result.
type Network = (
    Places,
    Vec<Vec<usize>>,
    BTreeMap<(usize, usize), Vec<(usize, usize)>>,
);

/// Places every activity of `units` but spans, in order, as one network
/// (items 5 to 15 and 19).
fn place<'a>(
    units: &mut [Unit<'_, 'a>],
    setups: &[Vec<Setup<'a>>],
    pool: &mut Pool<'_>,
    floors: &Floors,
) -> Result<Placed, EngineError> {
    let (places, mut waiting, successors) = network(units)?;
    let mut graph = LinkGraph::new(units, &successors);
    let mut links = Vec::new();
    // Unstarted work with a mandatory date is ready from the start: links
    // into it don't move it.
    let early_ready = |a: &Activity| a.status == ActivityStatus::NotStarted && mandatory(a);
    let mut ready: BTreeSet<(Rank, usize, usize)> = BTreeSet::new();
    for (u, unit) in units.iter().enumerate() {
        for (i, a) in unit.ctx.graph.activities.iter().enumerate() {
            if setups[u][i].kind != Kind::Span && (waiting[u][i] == 0 || early_ready(a)) {
                ready.insert((setups[u][i].rank, u, i));
            }
        }
    }
    // Activities not yet placed hold their plain early dates, which only
    // work ready from the start reads, and a mandatory date overrides.
    let mut dates: Vec<Vec<Option<Dates>>> = units
        .iter()
        .map(|unit| unit.plain.iter().cloned().map(Some).collect())
        .collect();
    let mut done: Vec<Vec<bool>> = dates.iter().map(|d| vec![false; d.len()]).collect();
    let mut earliest: Vec<Vec<Option<DateTime>>> =
        dates.iter().map(|d| vec![None; d.len()]).collect();
    let mut over: Vec<Vec<bool>> = done.clone();
    let mut load = Load::default();
    while let Some((_, u, i)) = ready.pop_first() {
        let one = place_one(
            &mut units[u],
            (&setups[u][i], i),
            &mut dates[u],
            (&load, pool),
            floors.get(&(u, i)),
        )?;
        let found = settle(
            (units, setups),
            (&dates, &places),
            ((u, i), &one.dates),
            (&mut load, pool),
            &mut graph,
        )?;
        // The start names the resource links into it (item 27).
        let mut one = one;
        if let DateProvenance::ResourceLimit { links: into, .. } = &mut one.dates.start_cause {
            let id = |(v, j): (usize, usize)| units[v].ctx.graph.activities[j].id;
            *into = found.iter().map(|f| id(f.predecessor)).collect();
            into.sort_unstable();
            into.dedup();
        }
        links.extend(found);
        earliest[u][i] = Some(one.earliest);
        over[u][i] = one.over;
        done[u][i] = true;
        let (start, finish) = (one.dates.start, one.dates.finish);
        dates[u][i] = Some(one.dates);
        let ctx = &units[u].ctx;
        let id = ctx.graph.activities[i].id;
        let mut next: Vec<(usize, usize)> = ctx.graph.outgoing[i]
            .iter()
            .filter(|&&e| ctx.link_applies(e))
            .map(|&e| (u, ctx.graph.ends[e].1))
            .collect();
        next.extend(successors.get(&(u, i)).into_iter().flatten().copied());
        for (v, j) in next {
            if v != u
                && let Some(level) = &mut units[v].ctx.level
            {
                // A link from another project reads this one's leveled dates.
                level.others.insert(id, (start, finish));
            }
            waiting[v][j] -= 1;
            let b = units[v].ctx.graph.activities[j];
            if waiting[v][j] == 0
                && !done[v][j]
                && !early_ready(b)
                && setups[v][j].kind != Kind::Span
            {
                ready.insert((setups[v][j].rank, v, j));
            }
        }
    }
    // Within a project the graph has no loop, so work left unplaced waits on
    // a loop of links between projects.
    if let Some(start) = unplaced(&done, setups) {
        return Err(EngineError::Cycle(loop_from(units, &places, &done, start)));
    }
    let leveled = dates
        .into_iter()
        .zip(&done)
        .map(|(d, done)| {
            d.into_iter()
                .zip(done)
                .map(|(d, &done)| d.filter(|_| done))
                .collect()
        })
        .collect();
    Ok(Placed {
        leveled,
        earliest,
        over,
        profile: load.profile,
        links,
        graph,
        users: load.users,
        places,
    })
}

/// Records the resource links into activity `(u, i)`, just placed at
/// `new`, if a resource delayed it (item 22), then adds its demand to
/// `load`.
fn settle<'a>(
    (units, setups): (&[Unit<'_, 'a>], &[Vec<Setup<'a>>]),
    (dates, places): (&[Vec<Option<Dates>>], &Places),
    ((u, i), new): ((usize, usize), &Dates),
    (load, pool): (&mut Load, &mut Pool<'_>),
    graph: &mut LinkGraph,
) -> Result<Vec<Found>, EngineError> {
    // A start a resource delayed records the hand-offs into it, against the
    // demand placed before it.
    let found = if matches!(new.start_cause, DateProvenance::ResourceLimit { .. }) {
        let placing = Placing {
            units,
            setups,
            dates,
            places,
            profile: &load.profile,
            users: &load.users,
        };
        links::into_delayed(&placing, ((u, i), new), pool, graph)?
    } else {
        Vec::new()
    };
    let ctx = &units[u].ctx;
    let a = ctx.graph.activities[i];
    if a.status != ActivityStatus::Completed && !setups[u][i].uses.is_empty() {
        let calendar = ctx
            .level
            .as_ref()
            .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
            .calendar(i);
        load.add(
            a.id,
            &setups[u][i].uses,
            (new, calendar),
            ctx.input.project.data_date,
        )?;
    }
    Ok(found)
}

/// The first activity, by unit and index, that isn't a span and wasn't
/// placed.
fn unplaced(done: &[Vec<bool>], setups: &[Vec<Setup<'_>>]) -> Option<(usize, usize)> {
    done.iter().enumerate().find_map(|(u, done)| {
        let i = done
            .iter()
            .zip(&setups[u])
            .position(|(&done, setup)| !done && setup.kind != Kind::Span)?;
        Some((u, i))
    })
}

/// A loop of links among unplaced activities, reached from `start`, from
/// where it closes back to that activity, as [`EngineError::Cycle`] gives
/// loops.
fn loop_from(
    units: &[Unit<'_, '_>],
    places: &Places,
    done: &[Vec<bool>],
    start: (usize, usize),
) -> Vec<ActivityId> {
    let id = |(u, i): (usize, usize)| units[u].ctx.graph.activities[i].id;
    let mut path = vec![start];
    let mut at = start;
    loop {
        let (u, i) = at;
        let ctx = &units[u].ctx;
        let local = ctx.graph.incoming[i]
            .iter()
            .filter(|&&e| ctx.link_applies(e))
            .map(|&e| (u, ctx.graph.ends[e].0));
        let Some(next) = local
            .chain(links_in(units, places, (u, i)))
            .find(|&(v, j)| !done[v][j])
        else {
            return path.into_iter().map(id).collect();
        };
        if let Some(first) = path.iter().position(|&p| p == next) {
            // Walked against the links: reversed, it runs along them.
            let mut cycle: Vec<ActivityId> = path[first..].iter().rev().map(|&p| id(p)).collect();
            cycle.push(id(path[path.len() - 1]));
            return cycle;
        }
        path.push(next);
        at = next;
    }
}

/// One activity placed.
struct One {
    /// Its leveled dates.
    dates: Dates,
    /// Its earliest start (item 7).
    earliest: DateTime,
    /// Placed at its late start over a limit (item 14).
    over: bool,
}

/// Places activity `i` of `unit`, with its predecessors' leveled dates in
/// `dates` and the demand placed in `load`.
fn place_one(
    unit: &mut Unit<'_, '_>,
    (setup, i): (&Setup<'_>, usize),
    dates: &mut [Option<Dates>],
    (load, pool): (&Load, &mut Pool<'_>),
    smoothed: Option<&smooth::Floor>,
) -> Result<One, EngineError> {
    let ctx = &mut *unit.ctx;
    let plain = unit.plain;
    let (anchor, cause) = ctx.project_anchor()?;
    let fixed = setup.kind == Kind::Fixed;
    // The earliest start, on the activity's own calendar (item 7). An
    // as-late-as-possible activity starts no earlier than its plain CPM
    // start (TF-017).
    let early = ctx.early_at(i, dates, (anchor, &cause))?;
    let floor = (setup.as_late_as_possible && plain[i].start > early.start).then(|| &plain[i]);
    let found = floor.map_or(early, Clone::clone);
    let earliest = found.start;
    // Work that may not move goes where the forward-pass rules put it on its
    // leveling calendar (items 3 and 9). Finished work has no work left to
    // put on it.
    let a = ctx.graph.activities[i];
    let found = if fixed && a.status != ActivityStatus::Completed {
        on_leveling_calendar(ctx, i, floor, (dates, anchor, &cause))?
    } else {
        found
    };
    // Under `time_limited`, the search stops at the remaining late start
    // (item 14).
    let time_limited = matches!(
        ctx.options.leveling,
        Leveling::TimeLimited | Leveling::Smoothed
    );
    let (leveled, over) = if fixed {
        (found, false)
    } else {
        let mover = mover(ctx, setup, i)?;
        // A smoothed start later than the earliest holds the search there,
        // and is the start's cause where it fits (TF-045, item 8).
        let found = match smoothed {
            Some(to) if to.start > mover.calendar.next_work_instant(found.start)? => Dates {
                start: to.start,
                finish: mover.finish(to.start)?,
                start_cause: DateProvenance::Smoothed {
                    resource: to.resource,
                    from: to.from,
                },
                finish_cause: DateProvenance::Duration {
                    from_date: DateField::EarlyStart,
                },
            },
            _ => found,
        };
        let end = search_end(found.start, setup, &load.last_use, pool)?;
        let stop = setup.rank.1.filter(|_| time_limited);
        delay(
            (a.id, ctx.calendar_ids[i]),
            &mover,
            found,
            (end, stop),
            (&load.profile, &load.users, pool),
        )?
    };
    Ok(One {
        dates: leveled,
        earliest,
        over,
    })
}

/// Activity `i` of `ctx` as leveling moves it, on its leveling calendar.
fn mover<'m>(
    ctx: &'m Context<'_>,
    setup: &'m Setup<'_>,
    i: usize,
) -> Result<Mover<'m>, EngineError> {
    let a = ctx.graph.activities[i];
    Ok(Mover {
        uses: &setup.uses,
        calendar: ctx
            .level
            .as_ref()
            .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
            .calendar(i),
        duration: ctx.durations[i],
        zero_task: Shape::of(a, ctx.durations[i]) == Shape::ZeroTask,
        data_date: ctx.input.project.data_date,
    })
}

/// The working minute before `start` on `calendar`.
fn minute_before(calendar: &WorkCalendar, start: DateTime) -> Result<DateTime, EngineError> {
    calendar
        .prev_work_instant(start)?
        .checked_add(Minutes(-1))
        .ok_or(EngineError::Calendar(
            totalfloat_calendar::CalendarError::OutOfRange,
        ))
}

/// The demand placed so far, and who placed it.
#[derive(Default)]
struct Load {
    /// The demand placed (item 15).
    profile: Profile,
    /// When placed work stops using each resource.
    last_use: BTreeMap<ResourceId, DateTime>,
    /// Which placed activities use each resource on each day.
    users: Users,
}

impl Load {
    /// Adds `activity`'s demand at its leveled `dates` on `calendar`.
    fn add(
        &mut self,
        activity: ActivityId,
        uses: &[Use<'_>],
        (dates, calendar): (&Dates, &WorkCalendar),
        data_date: Option<DateTime>,
    ) -> Result<(), EngineError> {
        let span = (dates.start, dates.finish.max(dates.start));
        let units = demand(uses, span, calendar, data_date)
            .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?;
        self.profile.add(&units);
        for &(day, resource) in units.keys() {
            self.users
                .entry((resource, day))
                .or_default()
                .insert(activity);
        }
        for one in uses {
            let last = self.last_use.entry(one.resource).or_insert(span.1);
            *last = (*last).max(span.1);
        }
        Ok(())
    }
}

/// Work that may not move, at the dates the forward-pass rules give it on
/// its leveling calendar (items 3 and 9), from `floor`, its plain CPM start,
/// if it is as late as possible and that start is the later.
fn on_leveling_calendar(
    ctx: &mut Context<'_>,
    i: usize,
    floor: Option<&Dates>,
    (dates, anchor, cause): (&[Option<Dates>], DateTime, &DateProvenance),
) -> Result<Dates, EngineError> {
    if let Some(level) = &mut ctx.level {
        level.now = Some(i);
    }
    let found = match floor {
        // A plain start counted back from its finish takes the finish's
        // cause, so the chain doesn't loop through the activity.
        Some(floor) => {
            let cause = match floor.start_cause.driver() {
                DateProvenance::Duration { .. } => floor.finish_cause.clone(),
                _ => floor.start_cause.clone(),
            };
            ctx.forward(i, floor.start, false, cause)
        }
        None => ctx.early_at(i, dates, (anchor, cause)),
    };
    if let Some(level) = &mut ctx.level {
        level.now = None;
    }
    found
}

/// Where an activity leveling may move goes (items 8, 13 and 14): the
/// earliest working minute on its leveling calendar, from its earliest start
/// `found` and before `end`, at which it fits. Under `time_limited`, the
/// search stops at `stop`, its late start; with no fit by then, it goes at
/// the later of its late start and its earliest start, read on its leveling
/// calendar, and says whether that is over a limit. The start records what
/// set it (item 18).
fn delay(
    (activity, own): (ActivityId, CalendarId),
    mover: &Mover<'_>,
    found: Dates,
    (end, stop): (DateTime, Option<DateTime>),
    (profile, users, pool): (&Profile, &Users, &mut Pool<'_>),
) -> Result<(Dates, bool), EngineError> {
    let window = match stop {
        Some(stop) => end.min(stop.checked_add(Minutes(1)).unwrap_or(stop)),
        None => end,
    };
    let (start, over) = match (mover.search((found.start, window), profile, pool)?, stop) {
        (Some(start), _) => (start, false),
        (None, Some(stop)) => {
            let start = mover.calendar.next_work_instant(stop.max(found.start))?;
            (start, mover.fits(start, profile, pool)?.is_err())
        }
        (None, None) => return Err(refusal(activity, mover, end, profile, pool)?),
    };
    // Undelayed, it keeps a finish the forward pass put later on the clock
    // at the same work position, as a finish link or constraint can.
    let finish = mover.finish(start)?;
    let finish =
        if found.finish > finish && mover.calendar.work_between(finish, found.finish).get() == 0 {
            found.finish
        } else {
            finish
        };
    let read = mover.calendar.next_work_instant(found.start)?;
    let duration = DateProvenance::Duration {
        from_date: DateField::EarlyStart,
    };
    // At its earliest start, read on its leveling calendar: that start's own
    // cause. A start the forward pass counted back from a finish keeps the
    // finish's cause, where the finish stays; elsewhere the start takes it.
    let earliest = |found: Dates| {
        let from_finish = matches!(found.start_cause.driver(), DateProvenance::Duration { .. });
        if !from_finish {
            (
                adjust(found.start_cause, found.start, start, own),
                duration.clone(),
            )
        } else if finish == found.finish {
            (found.start_cause, found.finish_cause)
        } else {
            (
                adjust(found.finish_cause, found.start, start, own),
                duration.clone(),
            )
        }
    };
    let (start_cause, finish_cause) = if over {
        match mover.fits(start, profile, pool)? {
            Err(misfit) => (
                DateProvenance::LateStartReached {
                    resource: misfit.resource,
                    day: misfit.day,
                },
                duration,
            ),
            Ok(()) => earliest(found),
        }
    } else if start == read {
        earliest(found)
    } else {
        // Started a working minute earlier, the first day of its work
        // without room.
        let before = minute_before(mover.calendar, start)?;
        match mover.fits(before, profile, pool)? {
            Err(misfit) => (
                DateProvenance::ResourceLimit {
                    resource: misfit.resource,
                    day: misfit.day,
                    using: users
                        .get(&(misfit.resource, misfit.day))
                        .into_iter()
                        .flatten()
                        .copied()
                        .collect(),
                    links: Vec::new(),
                },
                duration,
            ),
            Ok(()) => earliest(found),
        }
    };
    let dates = Dates {
        start,
        finish,
        start_cause,
        finish_cause,
    };
    Ok((dates, over))
}

/// `cause`, with a move to working time that the activity's own calendar
/// didn't make put down to the first resource calendar, in resource ID
/// order, with no working time that day: the leveling calendar made it
/// (item 9).
fn blame(
    cause: DateProvenance,
    own: &Calendar,
    theirs: &BTreeMap<ResourceId, &Calendar>,
) -> DateProvenance {
    let DateProvenance::CalendarAdjustment {
        unadjusted,
        calendar,
        cause,
    } = cause
    else {
        return cause;
    };
    let day = unadjusted.date();
    let off = theirs
        .values()
        .find(|c| shifts_on(c, day).is_empty())
        .filter(|_| calendar == own.id && !shifts_on(own, day).is_empty());
    DateProvenance::CalendarAdjustment {
        unadjusted,
        calendar: off.map_or(calendar, |c| c.id),
        cause,
    }
}

/// The placed activities using each resource on each day.
type Users = BTreeMap<(ResourceId, Date), BTreeSet<ActivityId>>;

/// `cause` with the early dates it reads on this project's activities read
/// as their leveled dates, as leveling reads them (item 18). An
/// as-late-as-possible floor keeps the plain dates it reads.
fn leveled_cause(cause: DateProvenance, local: &impl Fn(ActivityId) -> bool) -> DateProvenance {
    let field = |field: DateField| match field {
        DateField::EarlyStart | DateField::RemainingEarlyStart => DateField::LeveledStart,
        DateField::EarlyFinish | DateField::RemainingEarlyFinish => DateField::LeveledFinish,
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
            from_date: if local(from) {
                field(from_date)
            } else {
                from_date
            },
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
            cause: Box::new(leveled_cause(*cause, local)),
        },
        // Only an as-late-as-possible activity's floor, its plain CPM start,
        // gives this cause under leveling (TF-017), so it reads plain dates.
        other => other,
    }
}

/// Where the search for an activity's start ends (item 13): seven days of
/// 24 hours after the midnight ending the day of the latest moment that can
/// change its room: its earliest start, the end of placed work on its
/// resources, a change in their limits, and a calendar exception on its
/// calendar or theirs.
fn search_end(
    earliest: DateTime,
    setup: &Setup<'_>,
    last_use: &BTreeMap<ResourceId, DateTime>,
    pool: &Pool<'_>,
) -> Result<DateTime, EngineError> {
    let mut latest = earliest;
    for one in &setup.uses {
        if let Some(&end) = last_use.get(&one.resource) {
            latest = latest.max(end);
        }
        if let Some(change) = pool.rate_changes(one.resource).max() {
            latest = latest.max(change);
        }
    }
    if let Some(day) = setup.last_exception {
        latest = latest.max(midnight(day)?);
    }
    let end = latest
        .date()
        .checked_add_days(1 + 7)
        .ok_or(EngineError::Calendar(
            totalfloat_calendar::CalendarError::OutOfRange,
        ))?;
    midnight(end)
}

/// The refusal for an activity that fits at no working minute before `end`
/// (item 13): a resource and a day it doesn't fit on at the last minute
/// searched.
fn refusal(
    activity: ActivityId,
    mover: &Mover<'_>,
    end: DateTime,
    profile: &Profile,
    pool: &mut Pool<'_>,
) -> Result<EngineError, EngineError> {
    let last = mover
        .calendar
        .prev_work_instant(end)?
        .checked_add(Minutes(-1))
        .ok_or(EngineError::Calendar(
            totalfloat_calendar::CalendarError::OutOfRange,
        ))?;
    match mover.fits(last, profile, pool)? {
        Err(misfit) => Ok(EngineError::NoRoom {
            activity,
            resource: misfit.resource,
            day: misfit.day,
        }),
        Ok(()) => Err(EngineError::InvalidInput(
            "leveling found no start where one fits",
        )),
    }
}

/// The first day from `start` to `finish` with working time on `own` within
/// those dates and none at all on `theirs` (TF-043, item 16).
fn first_day_off(
    own: &Calendar,
    theirs: &Calendar,
    start: DateTime,
    finish: DateTime,
) -> Option<Date> {
    if own.id == theirs.id || start >= finish {
        return None;
    }
    let mut day = start.date();
    while day <= finish.date() {
        let from = if day == start.date() {
            start.time().minutes()
        } else {
            0
        };
        let to = if day == finish.date() {
            finish.time().minutes()
        } else {
            24 * 60
        };
        let works = shifts_on(own, day)
            .iter()
            .any(|shift| shift.start.minutes() < to && shift.finish.minutes() > from);
        if works && shifts_on(theirs, day).is_empty() {
            return Some(day);
        }
        day = day.checked_add_days(1)?;
    }
    None
}

#[path = "check.rs"]
mod check;
#[path = "late.rs"]
mod late;
#[path = "links.rs"]
mod links;
#[path = "path.rs"]
mod path;
#[path = "smooth.rs"]
mod smooth;
