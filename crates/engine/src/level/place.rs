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
    shifts_on, uses_of,
};
use crate::level::search::Mover;
use crate::level::{CalendarWarning, Held, LevelingReport, Overload, OverloadUse};
use crate::{DateField, DateProvenance, EngineError, ScheduleResult};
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
}

impl LevelCalendars {
    /// Activity `i`'s leveling calendar.
    pub fn calendar(&self, i: usize) -> &WorkCalendar {
        &self.calendars[self.of[i]]
    }
}

/// Refuses leveling this version can't do yet.
pub(in crate::cpm) fn check_options(
    input: &Schedule,
    options: &ScheduleOptions,
    (projects, opened_finish): (&[Schedule], Option<DateTime>),
) -> Result<(), EngineError> {
    // Other projects open together show in `projects`, or only in their
    // finish.
    if options.leveling != Leveling::Off
        && (opened_finish.is_some() || projects.iter().any(|p| p.project.id != input.project.id))
    {
        return Err(EngineError::Unsupported(
            "leveling projects opened together",
        ));
    }
    Ok(())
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

/// Levels the project whose plain CPM result is `output`, with `plain` the
/// early dates of that pass, and adds the leveled dates and the report to
/// `output` (TF-043).
pub(in crate::cpm) fn level(
    ctx: &mut Context<'_>,
    plain: &[Dates],
    output: &mut ScheduleResult,
) -> Result<(), EngineError> {
    let input = ctx.input;
    let opened = [input];
    let mut pool = Pool::new(&opened)?;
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
        let theirs = resource_calendars_of(mine.iter().copied(), &pool);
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
        let values = &output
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
    });
    let placed = place(ctx, plain, &setups, &mut pool);
    let level = ctx.level.take();
    let placed = placed?;
    let level = level.ok_or(EngineError::InvalidInput("leveling calendars missing"))?;
    finish(ctx, plain, (&setups, &level), placed, output, &mut pool)
}

/// Measures spans from the leveled dates of the work they span (item 4),
/// and writes the leveled dates, level float, the project's leveled finish
/// and the report into `output`.
fn finish(
    ctx: &Context<'_>,
    plain: &[Dates],
    (setups, level): (&[Setup<'_>], &LevelCalendars),
    placed: Placed,
    output: &mut ScheduleResult,
    pool: &mut Pool<'_>,
) -> Result<(), EngineError> {
    let Placed {
        mut leveled,
        mut earliest,
        over,
        profile,
    } = placed;
    ctx.measure_leveled_spans(&mut leveled, plain)?;
    for (i, setup) in setups.iter().enumerate() {
        if setup.kind == Kind::Span {
            earliest[i] = leveled[i].as_ref().map(|d| d.start);
        }
    }
    let warnings = record(ctx, setups, (&leveled, &earliest), output)?;
    output.project.leveled_finish = output
        .activities
        .values()
        .filter_map(|a| a.leveled_finish)
        .max();
    let overloads = overloads(ctx, (setups, level), (&leveled, &over), (profile, pool))?;
    output.leveling = Some(LevelingReport {
        overloads,
        warnings,
    });
    Ok(())
}

/// Each resource and day over its limit after leveling, from all work,
/// spans included (item 16), with why leveling left each activity there.
fn overloads(
    ctx: &Context<'_>,
    (setups, level): (&[Setup<'_>], &LevelCalendars),
    (leveled, over): (&[Option<Dates>], &[bool]),
    (mut profile, pool): (Profile, &mut Pool<'_>),
) -> Result<Vec<Overload>, EngineError> {
    let data_date = ctx.input.project.data_date;
    let mut users: BTreeMap<(ResourceId, Date), Vec<OverloadUse>> = BTreeMap::new();
    for (i, a) in ctx.graph.activities.iter().enumerate() {
        let (setup, Some(dates)) = (&setups[i], &leveled[i]) else {
            continue;
        };
        if a.status == ActivityStatus::Completed || setup.uses.is_empty() {
            continue;
        }
        let held = held(a, setup.kind, over[i]);
        let span = (dates.start, dates.finish.max(dates.start));
        let units = demand(&setup.uses, span, level.calendar(i), data_date)
            .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?;
        // Spans weren't placed; their demand joins the placed demand here.
        if setup.kind == Kind::Span {
            profile.add(&units);
        }
        // In ID order, since the graph holds activities in ID order.
        for ((day, resource), units) in units {
            users.entry((resource, day)).or_default().push(OverloadUse {
                activity: a.id,
                units,
                held,
            });
        }
    }
    let mut overloads = Vec::new();
    for ((resource, day), using) in users {
        // Totals as placement summed them, so the report and the fit checks
        // agree at a hundredth's edge.
        let demand = profile.on(resource, day);
        let Some(limit) = pool.limit(resource, day) else {
            continue;
        };
        if rounded(demand) <= rounded(limit) {
            continue;
        }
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

/// What placement found, by graph index.
struct Placed {
    /// Leveled dates; none yet for spans.
    leveled: Vec<Option<Dates>>,
    /// The earliest start each activity was placed from (item 7).
    earliest: Vec<Option<DateTime>>,
    /// Under `time_limited`, placed at its late start, or its later earliest
    /// start, over a limit (item 14).
    over: Vec<bool>,
    /// The demand placed, summed in the order the fit checks read it.
    profile: Profile,
}

/// Places every activity but spans, in order (items 5 to 15).
fn place(
    ctx: &mut Context<'_>,
    plain: &[Dates],
    setups: &[Setup<'_>],
    pool: &mut Pool<'_>,
) -> Result<Placed, EngineError> {
    let count = setups.len();
    let data_date = ctx.input.project.data_date;
    // Links into or out of spans, and links progress has dropped, take no
    // part (item 5), as in the plain passes.
    let mut waiting = vec![0_usize; count];
    for e in 0..ctx.graph.edges.len() {
        if ctx.link_applies(e) {
            waiting[ctx.graph.ends[e].1] += 1;
        }
    }
    // Unstarted work with a mandatory date is ready from the start: links
    // into it don't move it.
    let early_ready: Vec<bool> = ctx
        .graph
        .activities
        .iter()
        .map(|a| a.status == ActivityStatus::NotStarted && mandatory(a))
        .collect();
    let mut ready: BTreeSet<(Rank, usize)> = (0..count)
        .filter(|&i| setups[i].kind != Kind::Span && (waiting[i] == 0 || early_ready[i]))
        .map(|i| (setups[i].rank, i))
        .collect();
    // Activities not yet placed hold their plain early dates, which only
    // work ready from the start reads, and a mandatory date overrides.
    let mut dates: Vec<Option<Dates>> = plain.iter().cloned().map(Some).collect();
    let mut done = vec![false; count];
    let mut earliest = vec![None; count];
    let mut over = vec![false; count];
    // Under `time_limited`, the search stops at the remaining late start
    // (item 14).
    let time_limited = ctx.options.leveling == Leveling::TimeLimited;
    let mut load = Load::default();
    let (anchor, cause) = ctx.project_anchor()?;
    while let Some((_, i)) = ready.pop_first() {
        let setup = &setups[i];
        let fixed = setup.kind == Kind::Fixed;
        // The earliest start, on the activity's own calendar (item 7). An
        // as-late-as-possible activity starts no earlier than its plain CPM
        // start (TF-017).
        let early = ctx.early_at(i, &dates, (anchor, &cause))?;
        let floor = (setup.as_late_as_possible && plain[i].start > early.start).then(|| &plain[i]);
        let found = floor.map_or(early, Clone::clone);
        earliest[i] = Some(found.start);
        // Work that may not move goes where the forward-pass rules put it
        // on its leveling calendar (items 3 and 9). Finished work has no
        // work left to put on it.
        let a = ctx.graph.activities[i];
        let found = if fixed && a.status != ActivityStatus::Completed {
            on_leveling_calendar(ctx, i, floor, (&dates, anchor, &cause))?
        } else {
            found
        };
        let calendar = ctx
            .level
            .as_ref()
            .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
            .calendar(i);
        let leveled = if fixed {
            found
        } else {
            let mover = Mover {
                uses: &setup.uses,
                calendar,
                duration: ctx.durations[i],
                zero_task: Shape::of(a, ctx.durations[i]) == Shape::ZeroTask,
                data_date,
            };
            let end = search_end(found.start, setup, &load.last_use, pool)?;
            let stop = setup.rank.1.filter(|_| time_limited);
            let (dates, late) = delay(
                (a.id, ctx.calendar_ids[i]),
                &mover,
                found,
                (end, stop),
                (&load.profile, &load.users, pool),
            )?;
            over[i] = late;
            dates
        };
        if a.status != ActivityStatus::Completed && !setup.uses.is_empty() {
            load.add(a.id, &setup.uses, (&leveled, calendar), data_date)?;
        }
        dates[i] = Some(leveled);
        done[i] = true;
        for &e in &ctx.graph.outgoing[i] {
            if !ctx.link_applies(e) {
                continue;
            }
            let b = ctx.graph.ends[e].1;
            waiting[b] -= 1;
            if waiting[b] == 0 && !done[b] && !early_ready[b] && setups[b].kind != Kind::Span {
                ready.insert((setups[b].rank, b));
            }
        }
    }
    let leveled = dates
        .into_iter()
        .zip(&done)
        .map(|(d, &done)| d.filter(|_| done))
        .collect();
    Ok(Placed {
        leveled,
        earliest,
        over,
        profile: load.profile,
    })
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
        let before = mover
            .calendar
            .prev_work_instant(start)?
            .checked_add(Minutes(-1))
            .ok_or(EngineError::Calendar(
                totalfloat_calendar::CalendarError::OutOfRange,
            ))?;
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
