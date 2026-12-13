//! The float check after the leveled backward pass
//! (`docs/rules/TF-043-resource-leveling.md`, item 24).
//!
//! Placement finds only the hand-offs into a delayed start. An activity
//! that ends before another starts on the same resource can still have
//! float the resource doesn't allow. Each activity with resource-aware
//! float is tried at later starts, with every other activity at its
//! leveled dates; the first working minute without room ends its float,
//! and the work that takes its room gets a link from it, or the resource
//! bounds its late start.
//!
//! The search doesn't step minute by minute. Measured in work time on the
//! leveling calendar, the activity's demand on each day is linear in its
//! start between breakpoints, the starts at which its start, its finish, a
//! curve twentieth's end (TF-039) or a typed stretch's end (TF-040) crosses
//! a day boundary, as in [`crate::level::search`]. Between two breakpoints
//! each day's room limits the start to an interval, so the starts with room
//! there are one interval: where the range's first and last whole minutes
//! have room, every minute between does, and otherwise the first without
//! room is found by halving.

use std::collections::{BTreeMap, BTreeSet};

use super::links::{Found, LinkGraph, Placing, room, shift};
use super::{Dates, Kind, Setup, minute_before, mover};
use crate::EngineError;
use crate::level::ResourceLinkSource;
use crate::level::capacity::{Demand, Misfit, NONE, Pool, Profile, demand, rounded, within};
use crate::level::search::Mover;
use crate::spread::Shape;
use totalfloat_model::{
    ActivityId, ActivityStatus, Date, DateTime, Minutes, ResourceId, TimeOfDay,
};

/// Where the float check bounds an activity's leveled late start (item 24,
/// step 3).
#[derive(Debug, Clone)]
pub(super) struct Bound {
    /// Its latest start with room.
    pub start: DateTime,
    /// The resource without room a working minute later.
    pub resource: ResourceId,
    /// The first day of its work without room on the resource then.
    pub day: Date,
    /// The activities using the resource that day, in ID order.
    pub using: Vec<ActivityId>,
}

/// The bounds on each activity, by unit and graph index, in resource ID
/// order.
pub(super) type Bounds = BTreeMap<(usize, usize), Vec<Bound>>;

/// What the check reads besides the placement: each activity's leveled late
/// dates and resource-aware float from item 23's pass.
pub(super) struct Passed<'p> {
    pub late: &'p [Vec<Option<Dates>>],
    pub floats: &'p [Vec<Option<Minutes>>],
}

/// Runs the float check (item 24) over every activity of `placing`'s units
/// that qualifies, the latest leveled finish first, then the highest ID,
/// and gives the links and bounds it finds. Links are added to `graph`.
pub(super) fn check(
    (placing, setups): (&Placing<'_, '_, '_>, &[Vec<Setup<'_>>]),
    passed: &Passed<'_>,
    pool: &mut Pool<'_>,
    graph: &mut LinkGraph,
) -> Result<(Vec<Found>, Bounds), EngineError> {
    let units = placing.units;
    let mut order = Vec::new();
    for (u, unit) in units.iter().enumerate() {
        for (i, a) in unit.ctx.graph.activities.iter().enumerate() {
            let setup = &setups[u][i];
            let positive = passed.floats[u][i].is_some_and(|f| f.get() > 0);
            if a.status == ActivityStatus::Completed
                || setup.kind == Kind::Span
                || !setup.uses.iter().any(|one| pool.limited(one.resource))
                || !positive
            {
                continue;
            }
            if let (Some(dates), Some(_)) = (&placing.dates[u][i], &passed.late[u][i]) {
                order.push((
                    std::cmp::Reverse(dates.finish),
                    std::cmp::Reverse(a.id),
                    u,
                    i,
                ));
            }
        }
    }
    order.sort_unstable();
    let (mut links, mut bounds) = (Vec::new(), Bounds::new());
    for (_, _, u, i) in order {
        let (found, bound) = check_one(placing, (u, i), passed, pool, graph)?;
        links.extend(found);
        if !bound.is_empty() {
            bounds.insert((u, i), bound);
        }
    }
    Ok((links, bounds))
}

/// The links and bounds the check of activity `(u, i)` gives.
fn check_one(
    placing: &Placing<'_, '_, '_>,
    (u, i): (usize, usize),
    passed: &Passed<'_>,
    pool: &mut Pool<'_>,
    graph: &mut LinkGraph,
) -> Result<(Vec<Found>, Vec<Bound>), EngineError> {
    let ctx = &placing.units[u].ctx;
    let setup = &placing.setups[u][i];
    let checked = mover(ctx, setup, i)?;
    let missing = || EngineError::InvalidInput("an activity checked without its dates");
    let dates = placing.dates[u][i].as_ref().ok_or_else(missing)?;
    let late = passed.late[u][i].as_ref().ok_or_else(missing)?;
    // Its own demand, as placement added it, comes off.
    let own = demand(
        &setup.uses,
        (dates.start, dates.finish.max(dates.start)),
        checked.calendar,
        checked.data_date,
    )
    .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?;
    let without = Without {
        own: &own,
        profile: placing.profile,
    };
    // Only an activity with room where it is is checked.
    if without.fits(&checked.demand(dates.start)?, pool).is_err() {
        return Ok((Vec::new(), Vec::new()));
    }
    let Some(first) = first_misfit(&checked, (dates.start, late.start), &without, pool)? else {
        return Ok((Vec::new(), Vec::new()));
    };
    let latest = minute_before(checked.calendar, first)?;
    let finish = checked.finish(latest)?;
    let at_first = checked.demand(first)?;
    let at_latest = checked.demand(latest)?;
    let resources: BTreeSet<ResourceId> = setup.uses.iter().map(|u| u.resource).collect();
    let from = graph.node((u, i));
    let (mut links, mut bounds) = (Vec::new(), Vec::new());
    for resource in resources {
        // The first day of its work without room on the resource, started at
        // the first minute without room.
        let Some(day) = at_first.iter().find_map(|(&(day, r), &units)| {
            (r == resource && units.abs() > NONE && !without.room(r, day, units, pool))
                .then_some(day)
        }) else {
            continue;
        };
        let users = placing.users.get(&(resource, day));
        let trial = Trial {
            from: (u, i),
            resource,
            day,
            finish,
            mine: units_on(&at_latest, resource),
            own: units_on(&own, resource),
        };
        let chosen = trial.chosen(placing, users, pool, graph)?;
        if chosen.is_empty() {
            // Its own work isn't what left it without room.
            let me = placing.units[u].ctx.graph.activities[i].id;
            let mut using: Vec<ActivityId> = users
                .into_iter()
                .flatten()
                .copied()
                .filter(|&id| id != me)
                .collect();
            using.sort_unstable();
            bounds.push(Bound {
                start: latest,
                resource,
                day,
                using,
            });
            continue;
        }
        for place in chosen {
            let theirs = placing.dates[place.0][place.1]
                .as_ref()
                .ok_or_else(missing)?;
            let lag = checked.calendar.work_between(finish, theirs.start);
            graph.add(from, graph.node(place));
            links.push(Found {
                predecessor: (u, i),
                successor: place,
                resource,
                day,
                lag,
                source: ResourceLinkSource::FloatCheck,
                driving: false,
            });
        }
    }
    Ok((links, bounds))
}

/// The trials for one resource without room at a checked activity's first
/// minute without room (item 24, step 2).
struct Trial {
    /// The checked activity.
    from: (usize, usize),
    resource: ResourceId,
    /// The first day of its work without room on the resource.
    day: Date,
    /// Its finish from its latest start with room.
    finish: DateTime,
    /// Its units on the resource by day at its latest start with room, and
    /// at its leveled dates.
    mine: BTreeMap<Date, f64>,
    own: BTreeMap<Date, f64>,
}

impl Trial {
    /// The candidates that get a link from the checked activity: each one
    /// moved a working minute earlier that takes its room alone, or else
    /// the one picked when they all do together.
    fn chosen(
        &self,
        placing: &Placing<'_, '_, '_>,
        users: Option<&BTreeSet<ActivityId>>,
        pool: &mut Pool<'_>,
        graph: &LinkGraph,
    ) -> Result<Vec<(usize, usize)>, EngineError> {
        let (resource, day) = (self.resource, self.day);
        let mut candidates = Vec::new();
        for id in users.into_iter().flatten() {
            let Some(&place) = placing.places.get(id) else {
                continue;
            };
            let Some(theirs) = &placing.dates[place.0][place.1] else {
                continue;
            };
            if place == self.from || theirs.start < self.finish {
                continue;
            }
            let before = placing.units_on(place, resource, 0)?;
            let after = placing.units_on(place, resource, -1)?;
            candidates.push((place, theirs, before, after));
        }
        // Its own demand at its leveled dates comes off the demand placed.
        let mut base = BTreeMap::new();
        shift(&mut base, &self.own, &BTreeMap::new());
        let from = graph.node(self.from);
        let loops = |place| graph.closes_loop(from, graph.node(place));
        let mut chosen = Vec::new();
        for (place, _, before, after) in &candidates {
            let mut moved = base.clone();
            shift(&mut moved, before, after);
            if !room(&self.mine, resource, (placing.profile, &moved), pool) && !loops(*place) {
                chosen.push(*place);
            }
        }
        if !chosen.is_empty() {
            return Ok(chosen);
        }
        candidates.retain(|(place, ..)| !loops(*place));
        let mut moved = base;
        for (_, _, before, after) in &candidates {
            shift(&mut moved, before, after);
        }
        if candidates.is_empty() || room(&self.mine, resource, (placing.profile, &moved), pool) {
            return Ok(chosen);
        }
        // The most units on the resource that day, then the earliest leveled
        // start, then the lowest activity ID.
        let id = |(v, j): (usize, usize)| placing.units[v].ctx.graph.activities[j].id;
        let units =
            |c: &(_, _, BTreeMap<Date, f64>, _)| rounded(c.2.get(&day).copied().unwrap_or(0.0));
        let best = candidates.iter().max_by(|a, b| {
            units(a)
                .total_cmp(&units(b))
                .then(b.1.start.cmp(&a.1.start))
                .then(id(b.0).cmp(&id(a.0)))
        });
        chosen.extend(best.map(|best| best.0));
        Ok(chosen)
    }
}

/// An activity's units on `resource` by day.
fn units_on(demand: &Demand, resource: ResourceId) -> BTreeMap<Date, f64> {
    demand
        .iter()
        .filter(|&(&(_, r), _)| r == resource)
        .map(|(&(day, _), &units)| (day, units))
        .collect()
}

/// The demand placed with one activity's own demand taken off.
struct Without<'w> {
    own: &'w Demand,
    profile: &'w Profile,
}

impl Without<'_> {
    /// Whether `units` more of `resource` on `day` stay within its limit.
    fn room(&self, resource: ResourceId, day: Date, units: f64, pool: &mut Pool<'_>) -> bool {
        let placed =
            self.profile.on(resource, day) - self.own.get(&(day, resource)).copied().unwrap_or(0.0);
        within(placed, units, pool.limit(resource, day))
    }

    /// Whether `demand` fits (item 12): the first day without room, and on
    /// it the lowest resource ID, if not.
    fn fits(&self, demand: &Demand, pool: &mut Pool<'_>) -> Result<(), Misfit> {
        for (&(day, resource), &units) in demand {
            if units.abs() > NONE && !self.room(resource, day, units, pool) {
                return Err(Misfit { day, resource });
            }
        }
        Ok(())
    }
}

fn calendar_error(e: totalfloat_calendar::CalendarError) -> EngineError {
    EngineError::Calendar(e)
}

fn midnight(day: Date) -> Result<DateTime, EngineError> {
    day.at(TimeOfDay::MIDNIGHT).ok_or(calendar_error(
        totalfloat_calendar::CalendarError::OutOfRange,
    ))
}

/// The first working minute after `from`, up to `to`, at which `mover`
/// has no room beside `without`, or `None` (item 24, step 1). Days are
/// walked in order; only starts whose work reaches a day that could lack
/// room are tried, and the walk stops at the first start without room.
fn first_misfit(
    mover: &Mover<'_>,
    (from, to): (DateTime, DateTime),
    without: &Without<'_>,
    pool: &mut Pool<'_>,
) -> Result<Option<DateTime>, EngineError> {
    let origin = midnight(from.date())?;
    let x0 = mover.calendar.work_between(origin, from).get();
    let last = mover.calendar.work_between(origin, to).get();
    if last <= x0 {
        return Ok(None);
    }
    let mut walk = Walk::new(mover, origin, (x0, last))?;
    // The starts tried so far run up to this one.
    let mut tried = x0;
    let mut index: usize = 0;
    loop {
        let (before, end) = (walk.end(index.checked_sub(1))?, walk.end(Some(index))?);
        let day = walk.day(index)?;
        if end > before && walk.short(day, end - before, without, pool) {
            // The starts whose work reaches this day, from the first not
            // tried yet. Days come in order, so these come in order too.
            let low = (before - walk.duration - 1).max(tried + 1);
            let high = (end + 1).min(last);
            if low <= high {
                if let Some(found) = walk.search((low, high), without, pool)? {
                    return Ok(Some(found));
                }
                tried = high;
            }
        }
        if end > last + walk.duration || tried >= last {
            break;
        }
        index += 1;
    }
    Ok(None)
}

/// What the search of one activity's float keeps as it walks its days.
struct Walk<'w, 'm> {
    mover: &'w Mover<'m>,
    origin: DateTime,
    last: i64,
    /// Its duration in work minutes; none for a task with no duration.
    duration: i64,
    /// Where its shapes change slope, as shares of its work.
    knots: Vec<f64>,
    /// For each resource the activity uses: the most units it can put on a
    /// day as work begins, the most more per minute of the day's work, from
    /// each shape's steepest part, and all its units.
    steepest: Vec<(ResourceId, f64, f64, f64)>,
    /// The work time from `origin` to the end of each day walked.
    ends: Vec<i64>,
}

impl<'w, 'm> Walk<'w, 'm> {
    fn new(
        mover: &'w Mover<'m>,
        origin: DateTime,
        (_, last): (i64, i64),
    ) -> Result<Self, EngineError> {
        let duration = if mover.zero_task {
            0
        } else {
            mover.duration.get().max(0)
        };
        let mut knots: Vec<f64> = vec![0.0, 1.0];
        let mut steepest: Vec<(ResourceId, f64, f64, f64)> = Vec::new();
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes stay far below 2^52"
        )]
        let total = duration as f64;
        for one in mover.uses {
            let shape = Shape::new(one.distribution)
                .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?;
            let own = shape.knots();
            let begins = shape.fraction_at(1e-9, 1.0);
            let mut slope: f64 = 0.0;
            for pair in own.windows(2) {
                let (from, to) = (pair[0].max(1e-9), pair[1]);
                if to > from {
                    let rise = shape.fraction_at(to, 1.0) - shape.fraction_at(from, 1.0);
                    slope = slope.max(rise / (to - from));
                }
            }
            knots.extend(own);
            // With no duration, all of it at once.
            let (begin, per_minute) = if total > 0.0 {
                (one.units * begins, one.units * slope / total)
            } else {
                (one.units, 0.0)
            };
            match steepest.iter_mut().find(|(r, ..)| *r == one.resource) {
                Some((_, b, p, all)) => {
                    *b += begin;
                    *p += per_minute;
                    *all += one.units;
                }
                None => steepest.push((one.resource, begin, per_minute, one.units)),
            }
        }
        knots.sort_by(f64::total_cmp);
        knots.dedup();
        Ok(Self {
            mover,
            origin,
            last,
            duration,
            knots,
            steepest,
            ends: Vec::new(),
        })
    }

    /// The day `index` days after the origin's.
    fn day(&self, index: usize) -> Result<Date, EngineError> {
        let days = i32::try_from(index)
            .map_err(|_| calendar_error(totalfloat_calendar::CalendarError::OutOfRange))?;
        self.origin
            .date()
            .checked_add_days(days)
            .ok_or(calendar_error(
                totalfloat_calendar::CalendarError::OutOfRange,
            ))
    }

    /// The work time from the origin to the end of day `index`, or to the
    /// origin itself for none.
    fn end(&mut self, index: Option<usize>) -> Result<i64, EngineError> {
        let Some(index) = index else {
            return Ok(0);
        };
        while self.ends.len() <= index {
            let following = self.day(self.ends.len() + 1)?;
            let end = self
                .mover
                .calendar
                .work_between(self.origin, midnight(following)?)
                .get();
            self.ends.push(end);
        }
        Ok(self.ends[index])
    }

    /// Whether `day`, with `work` minutes of work, could lack room: the most
    /// the activity can put on it, from the steepest part of each shape,
    /// doesn't fit beside `without`.
    fn short(&self, day: Date, work: i64, without: &Without<'_>, pool: &mut Pool<'_>) -> bool {
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes stay far below 2^52"
        )]
        let work = work as f64;
        self.steepest
            .iter()
            .any(|&(resource, begin, per_minute, all)| {
                let most = (begin + per_minute * work).min(all) * 1.000_001 + 1e-6;
                !without.room(resource, day, most, pool)
            })
    }

    /// The first start without room from `low` to `high`, whole minutes in
    /// work time from the origin.
    fn search(
        &mut self,
        (low, high): (i64, i64),
        without: &Without<'_>,
        pool: &mut Pool<'_>,
    ) -> Result<Option<DateTime>, EngineError> {
        let breaks = self.breakpoints((low, high))?;
        let mut a = low - 1;
        for b in breaks.into_iter().chain([high]) {
            // The whole minutes after the last range up to this breakpoint.
            let (first, last) = (a + 1, b);
            a = b;
            if first > last {
                continue;
            }
            if !self.fits(first, without, pool)? {
                return self.at(first).map(Some);
            }
            if self.fits(last, without, pool)? {
                continue;
            }
            // The minutes with room run from `first` to some minute before
            // `last`: halve to the first without.
            let (mut good, mut bad) = (first, last);
            while bad - good > 1 {
                let middle = good + (bad - good) / 2;
                if self.fits(middle, without, pool)? {
                    good = middle;
                } else {
                    bad = middle;
                }
            }
            return self.at(bad).map(Some);
        }
        Ok(None)
    }

    /// The start `x` work minutes after the origin.
    fn at(&self, x: i64) -> Result<DateTime, EngineError> {
        self.mover
            .calendar
            .spot(self.origin)
            .plus(Minutes(x))
            .and_then(totalfloat_calendar::Spot::start)
            .map_err(calendar_error)
    }

    /// Whether the activity has room starting `x` work minutes after the
    /// origin.
    fn fits(
        &self,
        x: i64,
        without: &Without<'_>,
        pool: &mut Pool<'_>,
    ) -> Result<bool, EngineError> {
        Ok(without.fits(&self.mover.demand(self.at(x)?)?, pool).is_ok())
    }

    /// The whole minutes from `low` to before `high` at or below which a
    /// breakpoint falls: a start at which the start, the finish or a knot
    /// of a shape crosses a day boundary. Both minutes around one end a
    /// range, since the demand there can jump.
    fn breakpoints(&mut self, (low, high): (i64, i64)) -> Result<Vec<i64>, EngineError> {
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes stay far below 2^52"
        )]
        let total = self.duration as f64;
        let mut breaks = BTreeSet::new();
        // Day boundaries from the one ending the day `low` is in, to the
        // first past `high` plus the duration.
        let mut index = self
            .ends
            .partition_point(|&end| end < low)
            .saturating_sub(1);
        loop {
            let end = self.end(Some(index))?;
            #[allow(
                clippy::cast_precision_loss,
                reason = "work minutes stay far below 2^52"
            )]
            let boundary = end as f64;
            for &knot in &self.knots {
                #[allow(clippy::cast_possible_truncation, reason = "minutes in range")]
                let below = (boundary - knot * total).floor() as i64;
                for x in [below - 1, below] {
                    if x >= low && x < high {
                        breaks.insert(x);
                    }
                }
            }
            if end > high + self.duration || end > self.last + self.duration {
                break;
            }
            index += 1;
        }
        Ok(breaks.into_iter().collect())
    }
}
