//! What leveling checks each day: a resource's limit, an activity's demand,
//! and whether the demand fits beside the work already placed
//! (`docs/rules/TF-043-resource-leveling.md`, items 9 to 12).

use std::collections::{BTreeMap, BTreeSet};

use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    Assignment, Calendar, CalendarId, Date, DateTime, Resource, ResourceId, Schedule, TimeOfDay,
    WorkInterval, WorkWeek,
};

use crate::EngineError;
use crate::spread::{
    Distribution, Period, SpreadError, next_period, remaining_distribution, spread,
};

/// The most units a holder of rates can supply in the period beginning on
/// `first`: the maximum units per hour in force at each moment, times
/// `calendar`'s work hours, to the next period. Rates take effect at the
/// moments `effective` lists; one taking effect within the period limits the
/// rest of it. `None` if no maximum is in force at some moment of the period
/// (TF-043, item 10).
///
/// `query --usage` and `portfolio capacity` give limits by week and month
/// with it, and leveling by day.
pub fn period_limit(
    effective: impl Iterator<Item = DateTime>,
    per_hour_at: impl Fn(DateTime) -> Option<f64>,
    calendar: &WorkCalendar,
    first: Date,
    period: Period,
) -> Option<f64> {
    let at = |day: Date| day.at(TimeOfDay::MIDNIGHT);
    let start = at(first)?;
    let end = at(next_period(first, period)?)?;
    let mut cuts: Vec<DateTime> = effective
        .filter(|when| *when > start && *when < end)
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    if period == Period::Day && cuts.is_empty() {
        // One day at one rate: its work, as `work_between` its midnights
        // gives it, from one lookup.
        let per_hour = per_hour_at(start)?;
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes are far below 2^52"
        )]
        let hours = calendar.work_on(first).get() as f64 / 60.0;
        return Some(0.0 + per_hour * hours);
    }
    let mut total = 0.0;
    let mut from = start;
    for to in cuts.into_iter().chain([end]) {
        let per_hour = per_hour_at(from)?;
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes are far below 2^52"
        )]
        let hours = calendar.work_between(from, to).get() as f64 / 60.0;
        total += per_hour * hours;
        from = to;
    }
    Some(total)
}

/// A resource's limit in the period beginning on `first`: its maximum units
/// per hour in force (TF-001), times the work hours of `calendar`, the
/// resource's calendar (TF-043, item 10). `None` without a maximum.
#[must_use]
pub fn resource_limit(
    resource: &Resource,
    calendar: &WorkCalendar,
    first: Date,
    period: Period,
) -> Option<f64> {
    period_limit(
        resource.rates.iter().filter_map(|r| r.effective),
        |when| resource.rate_at(Some(when))?.max_units_per_hour,
        calendar,
        first,
        period,
    )
}

/// Units within this much of zero are none: a day an activity puts no units
/// on a resource needs no room on it.
pub(crate) const NONE: f64 = 1e-9;

/// How far, as a share of a value, floating-point error may leave it below
/// a half hundredth it is exactly and still round up: sixteen units in the
/// last place, which covers a few sums and products. A long sum can lose
/// more, and then its rounding follows the sum floating point gives.
pub(crate) const SLIP: f64 = 16.0 * f64::EPSILON;

/// A value to hundredths, as limits and demand are compared (TF-043, item 12).
/// A half hundredth rounds away from zero, and so does a value floating-point
/// error left just short of one: 2.2 plus 5.805 sums to 8.004999999999999,
/// and rounds to 8.01 as 8.005 does.
///
/// `query --usage` and `portfolio capacity` round with it too, so they call
/// a day over its limit where leveling does.
pub fn rounded(value: f64) -> f64 {
    (value * 100.0 * (1.0 + SLIP)).round() / 100.0
}

/// Whether `units` more, on top of `placed`, stay within `limit`, each
/// rounded to hundredths (TF-043, item 12). No limit isn't checked; a limit
/// that isn't a number refuses.
pub(crate) fn within(placed: f64, units: f64, limit: Option<f64>) -> bool {
    limit.is_none_or(|limit| rounded(placed + units) <= rounded(limit))
}

/// A day's working time on `calendar`: its exception, or its weekday's shifts
/// (TF-013, item 2).
pub(crate) fn shifts_on(calendar: &Calendar, day: Date) -> &[WorkInterval] {
    calendar
        .exceptions
        .get(&day)
        .map_or_else(|| calendar.work_week.day(day.weekday()), Vec::as_slice)
}

/// An activity's leveling calendar (TF-043, item 9): `own`, its calendar,
/// with the working time of every day removed on which one of `theirs`, the
/// calendars of the resources assigned to it, has none. On the days left it
/// keeps `own`'s hours. It keeps `own`'s ID and name, since its hours are
/// `own`'s, so it must never be stored or looked up by that ID: two
/// activities on one calendar can have different leveling calendars.
///
/// With no resource calendars, or only `own`, it is `own`.
#[must_use]
pub(crate) fn leveling_calendar(own: &Calendar, theirs: &[&Calendar]) -> Calendar {
    let theirs: Vec<&Calendar> = theirs.iter().copied().filter(|c| c.id != own.id).collect();
    if theirs.is_empty() {
        return own.clone();
    }
    let mut calendar = own.clone();
    calendar.work_week = WorkWeek(std::array::from_fn(|weekday| {
        if theirs.iter().all(|c| !c.work_week.0[weekday].is_empty()) {
            own.work_week.0[weekday].clone()
        } else {
            Vec::new()
        }
    }));
    let dates: BTreeSet<Date> = std::iter::once(own)
        .chain(theirs.iter().copied())
        .flat_map(|c| c.exceptions.keys().copied())
        .collect();
    calendar.exceptions = dates
        .into_iter()
        .map(|day| {
            let all_work = theirs.iter().all(|c| !shifts_on(c, day).is_empty());
            let shifts = if all_work {
                shifts_on(own, day).to_vec()
            } else {
                Vec::new()
            };
            (day, shifts)
        })
        .collect();
    calendar
}

/// An activity's leveling calendar (TF-043, item 9), which leveling spreads
/// its demand on (item 11): its calendar (TF-028) with the working time of
/// every day removed on which a resource assigned to it doesn't work, each
/// resource on the calendar its limit is set by among `projects`, the
/// projects opened together (item 10). Assignments that name a role and no
/// resource add none. `projects` may include `schedule`; it's counted either
/// way.
///
/// `query --usage --level` spreads remaining units on it, so the usage
/// report agrees with leveling.
///
/// # Errors
///
/// As [`crate::activity_calendar`], and [`EngineError::InvalidInput`] when the
/// schedule doesn't hold the activity's calendar.
pub fn activity_leveling_calendar(
    schedule: &Schedule,
    activity: &totalfloat_model::Activity,
    projects: &[Schedule],
) -> Result<Calendar, EngineError> {
    let own = crate::activity_calendar(schedule, activity)?;
    let own = schedule
        .calendars
        .get(&own)
        .ok_or(EngineError::InvalidInput("missing activity calendar"))?;
    let mut opened: Vec<&Schedule> = projects
        .iter()
        .filter(|p| p.project.id != schedule.project.id)
        .collect();
    opened.push(schedule);
    let theirs: BTreeMap<ResourceId, &Calendar> = schedule
        .assignments
        .values()
        .filter(|a| a.activity == activity.id)
        .filter_map(|a| {
            let id = a.resource?;
            Some((id, resource_calendar(&opened, id)?))
        })
        .collect();
    let theirs: Vec<&Calendar> = theirs.into_values().collect();
    Ok(leveling_calendar(own, &theirs))
}

/// The calendar a resource's limit is set by (TF-043, item 10): its own, or
/// the default calendar of the lowest-ID project in `projects` that holds it.
/// `None` if neither is there.
#[must_use]
pub(crate) fn resource_calendar<'a>(
    projects: &[&'a Schedule],
    id: ResourceId,
) -> Option<&'a Calendar> {
    let holders = || projects.iter().filter(|s| s.resources.contains_key(&id));
    let holder = holders().min_by_key(|s| s.project.id)?;
    let calendar = holder
        .resources
        .get(&id)?
        .calendar
        .map_or_else(|| holder.project.default_calendar, Some)?;
    let mut by_id: Vec<&&Schedule> = projects.iter().collect();
    by_id.sort_by_key(|s| s.project.id);
    holder
        .calendars
        .get(&calendar)
        .or_else(|| by_id.iter().find_map(|s| s.calendars.get(&calendar)))
}

/// How many days one block of [`ByDay`] holds.
const BLOCK: usize = 64;

/// Values by day, which leveling reads many times for each day: blocks of
/// [`BLOCK`] days from the first block's first day, each made when a day
/// in it is first held. Days far apart cost a block each and an empty place
/// for each block between.
#[derive(Debug, Clone)]
struct ByDay<T> {
    first: Option<Date>,
    blocks: Vec<Option<Box<[Option<T>; BLOCK]>>>,
}

impl<T> Default for ByDay<T> {
    fn default() -> Self {
        Self {
            first: None,
            blocks: Vec::new(),
        }
    }
}

impl<T: Copy> ByDay<T> {
    /// Day `day`'s block and place in it, if it falls at or after the first
    /// day.
    fn place(&self, day: Date) -> Option<(usize, usize)> {
        let offset = usize::try_from(day.days_since(self.first?)).ok()?;
        Some((offset / BLOCK, offset % BLOCK))
    }

    /// The value held for `day`.
    #[inline]
    fn get(&self, day: Date) -> Option<T> {
        let (block, at) = self.place(day)?;
        self.blocks.get(block)?.as_ref()?[at]
    }

    /// Holds `value` for `day`.
    fn put(&mut self, day: Date, value: T) {
        let first = *self.first.get_or_insert(day);
        if day < first {
            // Blocks are added in front, as many again as there are, so days
            // added going back cost little each.
            let back = usize::try_from(first.days_since(day)).unwrap_or(0);
            let more = back.div_ceil(BLOCK).max(self.blocks.len());
            let new_first = i32::try_from(more * BLOCK)
                .ok()
                .and_then(|days| first.checked_add_days(-days));
            if let Some(new_first) = new_first {
                self.blocks
                    .splice(0..0, std::iter::repeat_with(|| None).take(more));
                self.first = Some(new_first);
            } else {
                // So near the civil range's start that whole blocks can't go
                // in front: the days held are laid out again from `day`.
                let held: Vec<(Date, T)> = self.days().collect();
                *self = Self::default();
                self.first = Some(day);
                for (held_day, held_value) in held {
                    self.put(held_day, held_value);
                }
            }
        }
        let Some((block, at)) = self.place(day) else {
            return;
        };
        if self.blocks.len() <= block {
            self.blocks.resize_with(block + 1, || None);
        }
        self.blocks[block].get_or_insert_with(|| Box::new([None; BLOCK]))[at] = Some(value);
    }

    /// The days held and their values, in day order.
    fn days(&self) -> impl Iterator<Item = (Date, T)> + '_ {
        let first = self.first;
        self.blocks
            .iter()
            .enumerate()
            .filter_map(|(block, values)| Some((block, values.as_ref()?)))
            .flat_map(move |(block, values)| {
                values.iter().enumerate().filter_map(move |(at, value)| {
                    let offset = i32::try_from(block * BLOCK + at).ok()?;
                    Some((first?.checked_add_days(offset)?, (*value)?))
                })
            })
    }
}

/// One resource as leveling checks it.
pub(crate) struct Supply<'a> {
    resource: &'a Resource,
    /// The calendar its limit is set by, and the model it was compiled from.
    calendar: (&'a Calendar, WorkCalendar),
    /// Limits worked out so far, by day.
    limits: ByDay<Option<f64>>,
}

impl Supply<'_> {
    /// The resource's limit on `day`, or `None` with no maximum in force.
    fn limit(&mut self, day: Date) -> Option<f64> {
        if let Some(known) = self.limits.get(day) {
            return known;
        }
        let limit = resource_limit(self.resource, &self.calendar.1, day, Period::Day);
        self.limits.put(day, limit);
        limit
    }
}

/// The resources of the projects leveled together, with their limits.
pub(crate) struct Pool<'a> {
    supplies: BTreeMap<ResourceId, Supply<'a>>,
}

impl<'a> Pool<'a> {
    /// The resources assigned in `projects`, each as the lowest-ID project
    /// holding it has it, on the calendar [`resource_calendar`] gives.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidInput`] for an assigned resource with no calendar
    /// to measure its limit on: one that names a calendar no project in
    /// `projects` holds, or has none in a project with no default calendar.
    /// [`EngineError::Calendar`] for one that doesn't compile.
    pub fn new(projects: &[&'a Schedule]) -> Result<Self, EngineError> {
        let assigned: BTreeSet<ResourceId> = projects
            .iter()
            .flat_map(|s| s.assignments.values().filter_map(|a| a.resource))
            .collect();
        let mut supplies = BTreeMap::new();
        for id in assigned {
            let Some(resource) = projects
                .iter()
                .filter(|s| s.resources.contains_key(&id))
                .min_by_key(|s| s.project.id)
                .and_then(|s| s.resources.get(&id))
            else {
                continue;
            };
            let model = resource_calendar(projects, id).ok_or(EngineError::InvalidInput(
                "assigned resource with no calendar to measure its limit on",
            ))?;
            let calendar = (model, WorkCalendar::new(model)?);
            supplies.insert(
                id,
                Supply {
                    resource,
                    calendar,
                    limits: ByDay::default(),
                },
            );
        }
        Ok(Self { supplies })
    }

    /// The resource's limit on `day` (TF-043, item 10).
    pub fn limit(&mut self, id: ResourceId, day: Date) -> Option<f64> {
        self.supplies.get_mut(&id)?.limit(day)
    }

    /// The calendar the resource's limit is set by.
    pub fn calendar(&self, id: ResourceId) -> Option<&'a Calendar> {
        self.supplies.get(&id).map(|s| s.calendar.0)
    }

    /// Whether the resource has a maximum in any of its rates, so a limit
    /// on some day (TF-043, item 10).
    pub fn limited(&self, id: ResourceId) -> bool {
        self.supplies.get(&id).is_some_and(|s| {
            s.resource
                .rates
                .iter()
                .any(|r| r.max_units_per_hour.is_some())
        })
    }

    /// The moments the resource's limit changes: its rates' start dates.
    pub fn rate_changes(&self, id: ResourceId) -> impl Iterator<Item = DateTime> + '_ {
        self.supplies
            .get(&id)
            .into_iter()
            .flat_map(|s| s.resource.rates.iter().filter_map(|r| r.effective))
    }
}

/// One assignment's remaining units on a resource, as leveling counts them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Use<'a> {
    /// The resource.
    pub resource: ResourceId,
    /// Remaining units.
    pub units: f64,
    /// How the units are shaped (TF-039, TF-040).
    pub distribution: Distribution<'a>,
}

/// The remaining units `activity`'s assignments put on resources. Assignments
/// that name a role and no resource, or have no remaining units, add none
/// (TF-043, item 11).
#[cfg(test)]
pub(crate) fn uses<'a>(
    schedule: &'a Schedule,
    activity: &totalfloat_model::Activity,
) -> Vec<Use<'a>> {
    let assigned = schedule
        .assignments
        .values()
        .filter(|a| a.activity == activity.id);
    uses_of(schedule, assigned)
}

/// [`uses`], from the activity's assignments.
pub(crate) fn uses_of<'a>(
    schedule: &'a Schedule,
    assigned: impl IntoIterator<Item = &'a Assignment>,
) -> Vec<Use<'a>> {
    assigned
        .into_iter()
        .filter_map(|a| {
            let resource = a.resource?;
            let units = a.amounts.remaining_units.unwrap_or(0.0);
            (units > 0.0).then(|| Use {
                resource,
                units,
                distribution: remaining_distribution(schedule, a),
            })
        })
        .collect()
}

/// An activity's demand: units by day, then by resource.
pub(crate) type Demand = BTreeMap<(Date, ResourceId), f64>;

/// The demand of `uses` with the activity from `start` to `finish`, each
/// spread by day on `calendar`, its leveling calendar, in place of the
/// calendar TF-039 gives it (TF-043, item 11). Days before the data date,
/// and days with no units, are left out.
///
/// # Errors
///
/// [`SpreadError`] for a curve or typed spread that can't be spread.
pub(crate) fn demand(
    uses: &[Use<'_>],
    (start, finish): (DateTime, DateTime),
    calendar: &WorkCalendar,
    data_date: Option<DateTime>,
) -> Result<Demand, SpreadError> {
    let mut demand = Demand::new();
    let first = data_date.map(DateTime::date);
    for one in uses {
        // Work with no time between its dates puts its units on its first day.
        let finish = finish.max(start);
        for day in spread(
            one.units,
            start,
            finish,
            one.distribution,
            calendar,
            Period::Day,
        )? {
            if first.is_some_and(|first| day.start < first) || day.units.abs() <= NONE {
                continue;
            }
            *demand.entry((day.start, one.resource)).or_default() += day.units;
        }
    }
    Ok(demand)
}

/// Where a demand doesn't fit: its first day without room, and on that day
/// the lowest resource ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Misfit {
    /// The day.
    pub day: Date,
    /// The resource.
    pub resource: ResourceId,
}

/// The demand placed so far, by resource and day (TF-043, item 15).
#[derive(Debug, Clone, Default)]
pub(crate) struct Profile {
    placed: BTreeMap<ResourceId, ByDay<f64>>,
}

impl Profile {
    /// The demand placed on `resource` on `day`.
    pub fn on(&self, resource: ResourceId, day: Date) -> f64 {
        self.placed
            .get(&resource)
            .and_then(|days| days.get(day))
            .unwrap_or(0.0)
    }

    /// Adds `demand`, whether or not it fits.
    pub fn add(&mut self, demand: &Demand) {
        for (&(day, resource), units) in demand {
            let days = self.placed.entry(resource).or_default();
            days.put(day, days.get(day).unwrap_or(0.0) + units);
        }
    }

    /// The resources and days with demand placed, by resource and day.
    #[cfg(test)]
    pub fn days(&self) -> impl Iterator<Item = (ResourceId, Date, f64)> + '_ {
        self.placed
            .iter()
            .flat_map(|(&r, days)| days.days().map(move |(d, u)| (r, d, u)))
    }

    /// Whether `demand` fits (TF-043, item 12): on every day of it, every
    /// resource it uses has room, the demand placed plus its own at most the
    /// day's limit, each rounded to hundredths. A resource with no limit isn't
    /// checked, and neither is a day the activity puts no units on it.
    ///
    /// # Errors
    ///
    /// The first day without room, and on it the lowest resource ID.
    pub fn fits(&self, demand: &Demand, pool: &mut Pool<'_>) -> Result<(), Misfit> {
        for (&(day, resource), units) in demand {
            if units.abs() > NONE && !self.room(resource, day, *units, pool) {
                return Err(Misfit { day, resource });
            }
        }
        Ok(())
    }

    /// Whether `units` more of `resource` on `day` stay within its limit.
    pub fn room(&self, resource: ResourceId, day: Date, units: f64, pool: &mut Pool<'_>) -> bool {
        within(self.on(resource, day), units, pool.limit(resource, day))
    }
}

/// The calendars a resource assigned to `activity` adds to its leveling
/// calendar, by resource ID: those of resources it names, as `pool` sets
/// their limits by. Role-only assignments add none (TF-043, item 9).
#[cfg(test)]
pub(crate) fn resource_calendars<'a>(
    schedule: &Schedule,
    activity: &totalfloat_model::Activity,
    pool: &Pool<'a>,
) -> BTreeMap<ResourceId, &'a Calendar> {
    let assigned = schedule
        .assignments
        .values()
        .filter(|a| a.activity == activity.id);
    resource_calendars_of(assigned, pool)
}

/// [`resource_calendars`], from the activity's assignments.
pub(crate) fn resource_calendars_of<'a, 'b>(
    assigned: impl IntoIterator<Item = &'b Assignment>,
    pool: &Pool<'a>,
) -> BTreeMap<ResourceId, &'a Calendar> {
    assigned
        .into_iter()
        .filter_map(|a| {
            let id = a.resource?;
            Some((id, pool.calendar(id)?))
        })
        .collect()
}

/// The IDs of `calendars`, in ID order without repeats.
pub(crate) fn calendar_ids<'a>(calendars: impl Iterator<Item = &'a Calendar>) -> Vec<CalendarId> {
    let ids: BTreeSet<CalendarId> = calendars.map(|c| c.id).collect();
    ids.into_iter().collect()
}

#[cfg(test)]
#[path = "capacity_tests.rs"]
mod tests;
