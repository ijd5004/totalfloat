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
//!
//! What a start costs to try is kept low, without changing what it finds.
//! Each activity's units on a day come from the work time to the day's end
//! by the arithmetic the spread uses (item 11), so they are the spread's to
//! the last bit; only the days that could lack room are checked; and the
//! demand placed and the limits, which stay as they are through the check,
//! are looked up once for each resource and day. The links the check adds
//! run forward in time, so the graph that finds loops is first put in
//! leveled-date order, where they seldom need it reordered.

use std::collections::{BTreeMap, BTreeSet};

use super::links::{Found, LinkGraph, Placing, room, shift};
use super::{Dates, Kind, Setup, minute_before, mover};
use crate::EngineError;
use crate::level::ResourceLinkSource;
use crate::level::capacity::{Demand, Misfit, NONE, Pool, Profile, demand, rounded, within};
use crate::level::search::Mover;
use crate::spread::Shape;
use totalfloat_calendar::WorkCalendar;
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
    // Each link the check adds runs from work that finishes by the time the
    // other starts, so with the graph in leveled-date order it seldom needs
    // the graph reordered.
    graph.reorder(|(u, i)| placing.dates[u][i].as_ref().map(|d| (d.start, d.finish)));
    let (mut links, mut bounds) = (Vec::new(), Bounds::new());
    // Every walk begins on the day of a checked activity's leveled start.
    let first = order
        .iter()
        .filter_map(|&(_, _, u, i)| placing.dates[u][i].as_ref())
        .map(|d| d.start.date())
        .min();
    let Some(first) = first else {
        return Ok((links, bounds));
    };
    let mut table = Table {
        profile: placing.profile,
        first,
        places: BTreeMap::new(),
        days: Vec::new(),
    };
    for (_, _, u, i) in order {
        let (found, bound) = check_one(placing, (u, i), passed, (&mut table, pool), graph)?;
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
    (table, pool): (&mut Table<'_>, &mut Pool<'_>),
    graph: &mut LinkGraph,
) -> Result<(Vec<Found>, Vec<Bound>), EngineError> {
    let ctx = &placing.units[u].ctx;
    let setup = &placing.setups[u][i];
    let checked = mover(ctx, setup, i)?;
    let missing = || EngineError::InvalidInput("an activity checked without its dates");
    let dates = placing.dates[u][i].as_ref().ok_or_else(missing)?;
    let late = passed.late[u][i].as_ref().ok_or_else(missing)?;
    // Starts are measured in work time from the midnight before its
    // leveled start; it is tried up to its leveled late start.
    let origin = midnight(dates.start.date())?;
    let x0 = checked.calendar.work_between(origin, dates.start).get();
    let last = checked.calendar.work_between(origin, late.start).get();
    if last <= x0 {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut walk = Walk::new(&checked, origin, last)?;
    // Its own demand, as placement added it, comes off. Placement spread it
    // from its leveled start to its leveled finish, which is the finish its
    // duration gives unless it was placed otherwise.
    let given = checked.finish(dates.start)?.max(dates.start) == dates.finish.max(dates.start);
    let from_walk = given && walk.at(x0).is_ok_and(|start| start == dates.start);
    let own = if from_walk {
        walk.demand(x0)?
    } else {
        demand(
            &setup.uses,
            (dates.start, dates.finish.max(dates.start)),
            checked.calendar,
            checked.data_date,
        )
        .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))?
    };
    walk.take_off(&own);
    let without = Without {
        own: &own,
        profile: placing.profile,
    };
    let mut look = Look {
        without: &without,
        table,
        pool,
    };
    // Only an activity with room where it is is checked. Its demand there
    // is its own, unless its leveled finish isn't the one its duration gives.
    let room = if from_walk {
        walk.fits(x0, &mut look)?
    } else if given {
        without.fits(&own, look.pool).is_ok()
    } else {
        without
            .fits(&checked.demand(dates.start)?, look.pool)
            .is_ok()
    };
    if !room {
        return Ok((Vec::new(), Vec::new()));
    }
    let found = first_misfit(&mut walk, x0, &mut look)?;
    let Some(x) = found else {
        return Ok((Vec::new(), Vec::new()));
    };
    let first = walk.at(x)?;
    let latest = minute_before(checked.calendar, first)?;
    let ends = Ends {
        at_first: walk.demand(x)?,
        at_latest: if walk.at(x - 1).is_ok_and(|start| start == latest) {
            walk.demand(x - 1)?
        } else {
            checked.demand(latest)?
        },
        latest,
        finish: checked.finish(latest)?,
    };
    links_and_bounds(
        placing,
        (u, i),
        &ends,
        (&without, checked.calendar),
        look.pool,
        graph,
    )
}

/// Where a checked activity's float ends (item 24, step 1): its demand at
/// its first minute without room and at its latest start with room, that
/// start, and its finish from it.
struct Ends {
    at_first: Demand,
    at_latest: Demand,
    latest: DateTime,
    finish: DateTime,
}

/// The links from checked activity `(u, i)` and the bounds on it, for each
/// resource without room where its float `ends` (item 24, steps 2 and 3).
/// `calendar` is its leveling calendar.
fn links_and_bounds(
    placing: &Placing<'_, '_, '_>,
    (u, i): (usize, usize),
    ends: &Ends,
    (without, calendar): (&Without<'_>, &WorkCalendar),
    pool: &mut Pool<'_>,
    graph: &mut LinkGraph,
) -> Result<(Vec<Found>, Vec<Bound>), EngineError> {
    let missing = || EngineError::InvalidInput("an activity checked without its dates");
    let Ends {
        at_first,
        at_latest,
        latest,
        finish,
    } = ends;
    let (latest, finish) = (*latest, *finish);
    let setup = &placing.setups[u][i];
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
            mine: units_on(at_latest, resource),
            own: units_on(without.own, resource),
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
            let lag = calendar.work_between(finish, theirs.start);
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
    /// `on`, the demand placed on `resource` on `day`, with the activity's
    /// own taken off.
    fn less_own(&self, on: f64, resource: ResourceId, day: Date) -> f64 {
        on - self.own.get(&(day, resource)).copied().unwrap_or(0.0)
    }

    /// Whether `units` more of `resource` on `day` stay within its limit.
    fn room(&self, resource: ResourceId, day: Date, units: f64, pool: &mut Pool<'_>) -> bool {
        let placed = self.less_own(self.profile.on(resource, day), resource, day);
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

/// The demand placed on a resource on a day, and its limit there.
type Known = (f64, Option<f64>);

/// The demand placed on each resource by day, and its limit, looked up once
/// in the whole check: neither changes while it runs.
struct Table<'t> {
    profile: &'t Profile,
    /// The first day held; days before it are looked up each time.
    first: Date,
    /// Each resource's place in `days`.
    places: BTreeMap<ResourceId, usize>,
    /// By resource place and day from `first`.
    days: Vec<Vec<Option<Known>>>,
}

impl Table<'_> {
    /// The resource's place in the table.
    fn place(&mut self, resource: ResourceId) -> usize {
        let next = self.places.len();
        let place = *self.places.entry(resource).or_insert(next);
        if place == next {
            self.days.push(Vec::new());
        }
        place
    }

    /// The demand placed on the resource at `place` on `day`, and its
    /// limit there.
    fn get(
        &mut self,
        (place, resource, day): (usize, ResourceId, Date),
        pool: &mut Pool<'_>,
    ) -> (f64, Option<f64>) {
        let profile = self.profile;
        let look = |pool: &mut Pool<'_>| (profile.on(resource, day), pool.limit(resource, day));
        let Ok(offset) = usize::try_from(day.days_since(self.first)) else {
            return look(pool);
        };
        let row = &mut self.days[place];
        if row.len() <= offset {
            row.resize(offset + 1, None);
        }
        *row[offset].get_or_insert_with(|| look(pool))
    }
}

/// What a search of one activity's float looks room up in.
struct Look<'l, 't, 'p> {
    without: &'l Without<'l>,
    table: &'l mut Table<'t>,
    pool: &'l mut Pool<'p>,
}

fn calendar_error(e: totalfloat_calendar::CalendarError) -> EngineError {
    EngineError::Calendar(e)
}

fn midnight(day: Date) -> Result<DateTime, EngineError> {
    day.at(TimeOfDay::MIDNIGHT).ok_or(calendar_error(
        totalfloat_calendar::CalendarError::OutOfRange,
    ))
}

/// The first working minute after `x0`, up to the walk's last, at which
/// the walked activity has no room beside the demand `look` holds, or
/// `None` (item 24, step 1), in work time from the walk's origin. Days are
/// walked in order; only starts whose work reaches a day that could lack
/// room are tried, and the walk stops at the first start without room.
fn first_misfit(
    walk: &mut Walk<'_, '_>,
    x0: i64,
    look: &mut Look<'_, '_, '_>,
) -> Result<Option<i64>, EngineError> {
    let last = walk.last;
    // The starts tried so far run up to this one.
    let mut tried = x0;
    let mut index: usize = 0;
    loop {
        let (before, end) = (walk.end(index.checked_sub(1))?, walk.end(Some(index))?);
        if walk.short(index, look) {
            // The starts whose work reaches this day, from the first not
            // tried yet. Days come in order, so these come in order too.
            let low = (before - walk.duration - 1).max(tried + 1);
            let high = (end + 1).min(last);
            if low <= high {
                if let Some(found) = walk.search((low, high), look)? {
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
    /// Each use's shape, and its place among `steepest`'s resources.
    shapes: Vec<Shape>,
    slots: Vec<usize>,
    /// For each resource the activity uses, in the order the uses first
    /// name them: the most units it can put on a day as work begins, the
    /// most more per minute of the day's work, from each shape's steepest
    /// part, and all its units.
    steepest: Vec<(ResourceId, f64, f64, f64)>,
    /// Each of those resources' place in the [`Table`], once looked up.
    places: Vec<Option<usize>>,
    /// The work time from `origin` to the end of each day walked, and the
    /// day.
    ends: Vec<i64>,
    days: Vec<Date>,
    /// By day from the origin's and resource slot, the demand placed with
    /// the activity's own taken off, and the resource's limit, which stay as
    /// they are while one activity is checked.
    placed: Vec<Option<(f64, Option<f64>)>>,
    /// The activity's own demand, by day from the origin's and resource
    /// slot, as the demand placed holds it.
    own: Vec<f64>,
    /// Whether each day walked could lack room, once worked out.
    shorts: Vec<Option<bool>>,
    /// Each resource's units on a day, reused from one fit check to the
    /// next.
    sums: Vec<f64>,
}

impl<'w, 'm> Walk<'w, 'm> {
    fn new(mover: &'w Mover<'m>, origin: DateTime, last: i64) -> Result<Self, EngineError> {
        let duration = if mover.zero_task {
            0
        } else {
            mover.duration.get().max(0)
        };
        let mut knots: Vec<f64> = vec![0.0, 1.0];
        let mut steepest: Vec<(ResourceId, f64, f64, f64)> = Vec::new();
        let (mut shapes, mut slots) = (Vec::new(), Vec::new());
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
            shapes.push(shape);
            // With no duration, all of it at once.
            let (begin, per_minute) = if total > 0.0 {
                (one.units * begins, one.units * slope / total)
            } else {
                (one.units, 0.0)
            };
            if let Some(slot) = steepest.iter().position(|(r, ..)| *r == one.resource) {
                let (_, b, p, all) = &mut steepest[slot];
                *b += begin;
                *p += per_minute;
                *all += one.units;
                slots.push(slot);
            } else {
                slots.push(steepest.len());
                steepest.push((one.resource, begin, per_minute, one.units));
            }
        }
        knots.sort_by(f64::total_cmp);
        knots.dedup();
        let sums = vec![0.0; steepest.len()];
        let places = vec![None; steepest.len()];
        Ok(Self {
            mover,
            origin,
            last,
            duration,
            knots,
            shapes,
            slots,
            steepest,
            places,
            ends: Vec::new(),
            days: Vec::new(),
            placed: Vec::new(),
            own: Vec::new(),
            shorts: Vec::new(),
            sums,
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
    #[inline]
    fn end(&mut self, index: Option<usize>) -> Result<i64, EngineError> {
        let Some(index) = index else {
            return Ok(0);
        };
        if let Some(&end) = self.ends.get(index) {
            return Ok(end);
        }
        self.walk_to(index)
    }

    /// Walks the days up to day `index`, and gives the end of it.
    fn walk_to(&mut self, index: usize) -> Result<i64, EngineError> {
        while self.ends.len() <= index {
            // Each day's work added to the end of the day before: the work
            // time from the origin to the next midnight.
            let day = self.day(self.ends.len())?;
            let end =
                self.ends.last().copied().unwrap_or(0) + self.mover.calendar.work_on(day).get();
            self.ends.push(end);
            self.days.push(day);
        }
        Ok(self.ends[index])
    }

    /// Keeps `own`, the activity's own demand as placement added it, which
    /// comes off the demand placed.
    fn take_off(&mut self, own: &Demand) {
        let first = self.origin.date();
        for (&(day, resource), &units) in own {
            let slot = self.steepest.iter().position(|s| s.0 == resource);
            if let (Ok(index), Some(slot)) = (usize::try_from(day.days_since(first)), slot) {
                let at = index * self.steepest.len() + slot;
                if self.own.len() <= at {
                    self.own.resize(at + 1, 0.0);
                }
                self.own[at] = units;
            }
        }
    }

    /// The demand placed on the resource in `slot` on day `index`, with the
    /// activity's own taken off, and the resource's limit there, looked up
    /// once in the check. Day `index` must be walked.
    #[inline]
    fn placed(
        &mut self,
        (index, slot): (usize, usize),
        look: &mut Look<'_, '_, '_>,
    ) -> (f64, Option<f64>) {
        let at = index * self.steepest.len() + slot;
        if let Some(&Some(known)) = self.placed.get(at) {
            return known;
        }
        self.look_up((index, slot), look)
    }

    /// [`Self::placed`], looked up and kept.
    fn look_up(
        &mut self,
        (index, slot): (usize, usize),
        look: &mut Look<'_, '_, '_>,
    ) -> (f64, Option<f64>) {
        let at = index * self.steepest.len() + slot;
        if self.placed.len() <= at {
            self.placed.resize(at + 1, None);
        }
        let (resource, day) = (self.steepest[slot].0, self.days[index]);
        let place = *self.places[slot].get_or_insert_with(|| look.table.place(resource));
        let (on, limit) = look.table.get((place, resource, day), look.pool);
        // As `Without::less_own` gives it, from the activity's own demand
        // by day, kept in the walk.
        let own = self.own.get(at).copied().unwrap_or(0.0);
        let known = (on - own, limit);
        #[cfg(test)]
        assert_eq!(
            known.0.to_bits(),
            look.without.less_own(on, resource, day).to_bits()
        );
        self.placed[at] = Some(known);
        known
    }

    /// Whether day `index`, walked, could lack room: the most the activity
    /// can put on it, from the steepest part of each shape, doesn't fit
    /// beside `without`. A day with no work can't. Kept for the search: a
    /// day that can't lack room has room for any start.
    #[inline]
    fn short(&mut self, index: usize, look: &mut Look<'_, '_, '_>) -> bool {
        if let Some(&Some(known)) = self.shorts.get(index) {
            return known;
        }
        self.work_out_short(index, look)
    }

    /// [`Self::short`], worked out and kept.
    fn work_out_short(&mut self, index: usize, look: &mut Look<'_, '_, '_>) -> bool {
        let before = index.checked_sub(1).map_or(0, |b| self.ends[b]);
        let work = self.ends[index] - before;
        let short = work > 0 && self.could_lack(index, work, look);
        if self.shorts.len() <= index {
            self.shorts.resize(index + 1, None);
        }
        self.shorts[index] = Some(short);
        short
    }

    /// Whether day `index`, with `work` minutes of work, could lack room.
    fn could_lack(&mut self, index: usize, work: i64, look: &mut Look<'_, '_, '_>) -> bool {
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes stay far below 2^52"
        )]
        let work = work as f64;
        (0..self.steepest.len()).any(|slot| {
            let (_, begin, per_minute, all) = self.steepest[slot];
            let most = (begin + per_minute * work).min(all) * 1.000_001 + 1e-6;
            let (placed, limit) = self.placed((index, slot), look);
            !within(placed, most, limit)
        })
    }

    /// The first start without room from `low` to `high`, whole minutes in
    /// work time from the origin.
    fn search(
        &mut self,
        (low, high): (i64, i64),
        look: &mut Look<'_, '_, '_>,
    ) -> Result<Option<i64>, EngineError> {
        let breaks = self.breakpoints((low, high))?;
        let mut a = low - 1;
        for b in breaks.into_iter().chain([high]) {
            // The whole minutes after the last range up to this breakpoint.
            let (first, last) = (a + 1, b);
            a = b;
            if first > last {
                continue;
            }
            if !self.fits(first, look)? {
                return Ok(Some(first));
            }
            if self.fits(last, look)? {
                continue;
            }
            // The minutes with room run from `first` to some minute before
            // `last`: halve to the first without.
            let (mut good, mut bad) = (first, last);
            while bad - good > 1 {
                let middle = good + (bad - good) / 2;
                if self.fits(middle, look)? {
                    good = middle;
                } else {
                    bad = middle;
                }
            }
            return Ok(Some(bad));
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
    /// origin, as [`Without::fits`] finds for its demand spread there.
    ///
    /// With a duration, only the days that could lack room
    /// ([`Self::short`]) are checked, since the others have room for any
    /// start, and its units on each are worked out by [`Self::units`],
    /// with no calendar to consult and no demand to build.
    fn fits(&mut self, x: i64, look: &mut Look<'_, '_, '_>) -> Result<bool, EngineError> {
        if self.duration <= 0 {
            return self.fits_spread(x, look);
        }
        let fits = self.fits_by_day(x, look)?;
        // Tests hold it to the spread at every start the check tries.
        #[cfg(test)]
        assert_eq!(fits, self.fits_spread(x, look)?, "start {x}");
        Ok(fits)
    }

    /// [`Self::fits`] for an activity with a duration, day by day.
    fn fits_by_day(&mut self, x: i64, look: &mut Look<'_, '_, '_>) -> Result<bool, EngineError> {
        let (begins, ends) = self.span(x)?;
        let first = self.mover.data_date.map(DateTime::date);
        for index in begins..=ends {
            // A day that can't lack room has room for whatever falls on it.
            if !self.short(index, look) || first.is_some_and(|first| self.days[index] < first) {
                continue;
            }
            self.sums.fill(0.0);
            for j in 0..self.mover.uses.len() {
                let units = self.units(j, x, (begins, index, ends));
                if units.abs() > NONE {
                    self.sums[self.slots[j]] += units;
                }
            }
            for slot in 0..self.sums.len() {
                let units = self.sums[slot];
                if units.abs() > NONE {
                    let (placed, limit) = self.placed((index, slot), look);
                    if !within(placed, units, limit) {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    /// The days, by index, that the work started `x` work minutes after the
    /// origin begins and ends on: the first whose end is past `x`, and the
    /// first whose end is at or past `x` plus its duration, which must be
    /// more than none. Both are walked.
    fn span(&mut self, x: i64) -> Result<(usize, usize), EngineError> {
        let finish = x + self.duration;
        while self.ends.last().is_none_or(|&end| end < finish) {
            self.end(Some(self.ends.len()))?;
        }
        Ok((
            self.ends.partition_point(|&end| end <= x),
            self.ends.partition_point(|&end| end < finish),
        ))
    }

    /// Use `j`'s units on day `index` with the work started `x` work minutes
    /// after the origin, on days `begins` to `ends`, as
    /// [`crate::spread::spread`] works them out: the units through the end
    /// of the day less those through the end of the day before, none before
    /// the first day, and on the last day what's left. The same arithmetic
    /// on the same whole minutes, so the same units, to the last bit.
    fn units(&self, j: usize, x: i64, (begins, index, ends): (usize, usize, usize)) -> f64 {
        let (one, shape) = (&self.mover.uses[j], &self.shapes[j]);
        let through = |end: i64| one.units * shape.fraction(end - x, self.duration);
        let before = if index == begins {
            0.0
        } else {
            through(self.ends[index - 1])
        };
        if index == ends {
            one.units - before
        } else {
            through(self.ends[index]) - before
        }
    }

    /// The activity's demand started `x` work minutes after the origin, as
    /// [`Mover::demand`] gives it, with no calendar to consult.
    fn demand(&mut self, x: i64) -> Result<Demand, EngineError> {
        if self.duration <= 0 {
            return self.mover.demand(self.at(x)?);
        }
        let (begins, ends) = self.span(x)?;
        let first = self.mover.data_date.map(DateTime::date);
        let mut demand = Demand::new();
        for index in begins..=ends {
            let day = self.days[index];
            if first.is_some_and(|first| day < first) {
                continue;
            }
            for (j, one) in self.mover.uses.iter().enumerate() {
                let units = self.units(j, x, (begins, index, ends));
                if units.abs() > NONE {
                    *demand.entry((day, one.resource)).or_default() += units;
                }
            }
        }
        // Tests hold it to the spread, to the bit.
        #[cfg(test)]
        {
            let spread = self.mover.demand(self.at(x)?)?;
            let bits =
                |d: &Demand| -> Vec<_> { d.iter().map(|(k, v)| (*k, v.to_bits())).collect() };
            assert_eq!(bits(&demand), bits(&spread), "start {x}");
        }
        Ok(demand)
    }

    /// [`Self::fits`], from the demand spread at the start: what it works
    /// out for a task with no duration, and what it is tested against.
    fn fits_spread(&self, x: i64, look: &mut Look<'_, '_, '_>) -> Result<bool, EngineError> {
        let demand = self.mover.demand(self.at(x)?)?;
        Ok(look.without.fits(&demand, look.pool).is_ok())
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
        let mut breaks = Vec::new();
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
                        breaks.push(x);
                    }
                }
            }
            if end > high + self.duration || end > self.last + self.duration {
                break;
            }
            index += 1;
        }
        breaks.sort_unstable();
        breaks.dedup();
        Ok(breaks)
    }
}

#[cfg(test)]
#[path = "check_walk_tests.rs"]
mod tests;
