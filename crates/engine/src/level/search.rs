//! Where an activity leveling may move starts: the earliest working minute
//! on its leveling calendar at which it fits
//! (`docs/rules/TF-043-resource-leveling.md`, item 8).
//!
//! The search goes day by day. A day's first candidate takes one fit check.
//! Where that fails, the rest of the day is searched without stepping minute
//! by minute: measured in work time on the leveling calendar, the activity's
//! demand on each day is linear in its start between breakpoints, the starts
//! at which its finish, a curve twentieth's end (TF-039) or a typed
//! stretch's end (TF-040) crosses a day boundary. Between two breakpoints
//! each day's room limits the start to an interval; the smallest whole
//! minute in their overlap is confirmed with the fit check.
//!
//! What every searched day needs is built once per search: each use's
//! shape, and the work time to the end of each day the search reaches.

use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{Date, DateTime, Minutes, ResourceId, TimeOfDay};

use super::capacity::{Demand, Misfit, NONE, Pool, Profile, SLIP, Use, demand, rounded, within};
use crate::EngineError;
use crate::spread::Shape;

/// How many whole minutes the overlap of a range is tried at before the
/// search moves on: floating-point error can leave its first few just
/// outside.
const TRIES: usize = 4;

/// An activity being placed.
pub(crate) struct Mover<'a> {
    /// Its remaining units on resources.
    pub uses: &'a [Use<'a>],
    /// Its leveling calendar (TF-043, item 9).
    pub calendar: &'a WorkCalendar,
    /// Its duration, kept from the plain CPM pass.
    pub duration: Minutes,
    /// An unstarted task with no duration, which finishes at the working
    /// time before its start, as the passes put it.
    pub zero_task: bool,
    /// Its project's data date. Demand before it isn't counted.
    pub data_date: Option<DateTime>,
}

fn calendar_error(e: totalfloat_calendar::CalendarError) -> EngineError {
    EngineError::Calendar(e)
}

fn spread_error(_: crate::SpreadError) -> EngineError {
    EngineError::InvalidInput("assignment units that can't be spread")
}

fn midnight(day: Date) -> Result<DateTime, EngineError> {
    day.at(TimeOfDay::MIDNIGHT).ok_or(EngineError::Calendar(
        totalfloat_calendar::CalendarError::OutOfRange,
    ))
}

fn next_day(day: Date) -> Result<Date, EngineError> {
    day.checked_add_days(1).ok_or(EngineError::Calendar(
        totalfloat_calendar::CalendarError::OutOfRange,
    ))
}

/// What one search keeps from day to day.
struct Kept {
    /// Each use's shape, made on the first day searched within.
    shapes: Option<Vec<Shape>>,
    /// Each use's place among the distinct resources the uses name, and
    /// those resources, in the order the uses first name them.
    slots: Vec<usize>,
    resources: Vec<ResourceId>,
    /// The search's first day, its midnight, and for each day from it the
    /// work time from that midnight to the day's end, as far as reached.
    first: Date,
    origin: DateTime,
    ends: Vec<i64>,
    /// The days ahead of the day searched, with the work time from its
    /// midnight to each one's end, rebuilt for each day from `ends`.
    ahead: Vec<(Date, f64)>,
    /// Units by day and resource at a range's two ends, reused.
    at_a: Vec<f64>,
    at_b: Vec<f64>,
    /// By day from the search's first and resource slot, the demand placed
    /// and the resource's limit, which stay as they are while one activity
    /// is searched for.
    placed: Vec<Option<(f64, Option<f64>)>>,
}

impl Kept {
    fn new(uses: &[Use<'_>], first: Date) -> Result<Self, EngineError> {
        let mut resources: Vec<ResourceId> = Vec::new();
        let slots = uses
            .iter()
            .map(|u| {
                resources
                    .iter()
                    .position(|&r| r == u.resource)
                    .unwrap_or_else(|| {
                        resources.push(u.resource);
                        resources.len() - 1
                    })
            })
            .collect();
        Ok(Self {
            shapes: None,
            slots,
            resources,
            first,
            origin: midnight(first)?,
            ends: Vec::new(),
            ahead: Vec::new(),
            at_a: Vec::new(),
            at_b: Vec::new(),
            placed: Vec::new(),
        })
    }

    /// The demand placed on `resource` on `day` and its limit there, looked
    /// up once in the search.
    fn placed(
        &mut self,
        (resource, day): (ResourceId, Date),
        (profile, pool): (&Profile, &mut Pool<'_>),
    ) -> (f64, Option<f64>) {
        let slot = self.resources.iter().position(|&r| r == resource);
        let (Ok(offset), Some(slot)) = (usize::try_from(day.days_since(self.first)), slot) else {
            return (profile.on(resource, day), pool.limit(resource, day));
        };
        let at = offset * self.resources.len() + slot;
        if self.placed.len() <= at {
            self.placed.resize(at + 1, None);
        }
        *self.placed[at]
            .get_or_insert_with(|| (profile.on(resource, day), pool.limit(resource, day)))
    }

    /// Fills [`Self::ahead`]: each day from `day` on, with the work time
    /// from `day`'s midnight to the day's end, until that reaches `reach`.
    fn days_ahead(
        &mut self,
        calendar: &WorkCalendar,
        day: Date,
        reach: i64,
    ) -> Result<(), EngineError> {
        // The search only moves forward, so `day` is never before its first.
        let from = usize::try_from(day.days_since(self.first)).map_err(|_| {
            EngineError::InvalidInput("a leveling search went back before its first day")
        })?;
        // The work time to `day`'s midnight, from the search's first.
        let base = match from.checked_sub(1) {
            Some(before) => self.ends_through(calendar, before)?,
            None => 0,
        };
        self.ahead.clear();
        let mut index = from;
        let mut current = day;
        loop {
            let end = self.ends_through(calendar, index)? - base;
            #[allow(
                clippy::cast_precision_loss,
                reason = "work minutes stay far below 2^52"
            )]
            self.ahead.push((current, end as f64));
            if end >= reach {
                return Ok(());
            }
            current = next_day(current)?;
            index += 1;
        }
    }

    /// The work time from the search's first midnight to the end of day
    /// `index` after its first day.
    fn ends_through(&mut self, calendar: &WorkCalendar, index: usize) -> Result<i64, EngineError> {
        while self.ends.len() <= index {
            let days = i32::try_from(self.ends.len() + 1).map_err(|_| {
                EngineError::Calendar(totalfloat_calendar::CalendarError::OutOfRange)
            })?;
            let following = self
                .first
                .checked_add_days(days)
                .ok_or(EngineError::Calendar(
                    totalfloat_calendar::CalendarError::OutOfRange,
                ))?;
            let end = calendar
                .work_between(self.origin, midnight(following)?)
                .get();
            self.ends.push(end);
        }
        Ok(self.ends[index])
    }
}

impl Mover<'_> {
    /// Its finish when it starts at `start`.
    pub fn finish(&self, start: DateTime) -> Result<DateTime, EngineError> {
        if self.zero_task {
            return self
                .calendar
                .prev_work_instant(start)
                .map_err(calendar_error);
        }
        self.calendar
            .add_work(start, self.duration)
            .map_err(calendar_error)
    }

    /// Its demand when it starts at `start` (TF-043, item 11).
    pub fn demand(&self, start: DateTime) -> Result<Demand, EngineError> {
        let finish = self.finish(start)?;
        demand(self.uses, (start, finish), self.calendar, self.data_date).map_err(spread_error)
    }

    /// Whether it fits at `start` (TF-043, item 12).
    pub fn fits(
        &self,
        start: DateTime,
        profile: &Profile,
        pool: &mut Pool<'_>,
    ) -> Result<Result<(), Misfit>, EngineError> {
        Ok(profile.fits(&self.demand(start)?, pool))
    }

    /// [`Self::fits`], with the demand placed and the limits kept for the
    /// search: whether every resource it uses has room on every day of it
    /// (TF-043, item 12).
    fn fits_kept(
        &self,
        start: DateTime,
        (profile, pool): (&Profile, &mut Pool<'_>),
        kept: &mut Kept,
    ) -> Result<bool, EngineError> {
        for (&(day, resource), &units) in &self.demand(start)? {
            if units.abs() <= NONE {
                continue;
            }
            let (on, limit) = kept.placed((resource, day), (profile, pool));
            if !within(on, units, limit) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The earliest working minute on its leveling calendar at or after
    /// `from` and before `end` at which it fits, or `None` if there is none.
    pub fn search(
        &self,
        (from, end): (DateTime, DateTime),
        profile: &Profile,
        pool: &mut Pool<'_>,
    ) -> Result<Option<DateTime>, EngineError> {
        let mut first = self
            .calendar
            .next_work_instant(from)
            .map_err(calendar_error)?;
        let mut kept = Kept::new(self.uses, first.date())?;
        while first < end {
            if self.fits_kept(first, (profile, pool), &mut kept)? {
                return Ok(Some(first));
            }
            if let Some(found) = self.within_day(first, end, (profile, pool), &mut kept)? {
                return Ok(Some(found));
            }
            let following = midnight(next_day(first.date())?)?;
            first = self
                .calendar
                .next_work_instant(following)
                .map_err(calendar_error)?;
        }
        Ok(None)
    }

    /// The earliest working minute after `first` on its day, and before
    /// `end`, at which it fits.
    fn within_day(
        &self,
        first: DateTime,
        end: DateTime,
        (profile, pool): (&Profile, &mut Pool<'_>),
        kept: &mut Kept,
    ) -> Result<Option<DateTime>, EngineError> {
        let day = first.date();
        let base = midnight(day)?;
        let work = |to: DateTime| self.calendar.work_between(base, to).get();
        let following = midnight(next_day(day)?)?;
        let x0 = work(first);
        let last = work(following).min(work(end.max(base))) - 1;
        let duration = self.duration.get();
        // A start with no duration puts all of its units on its first day.
        if self.zero_task || duration <= 0 || last <= x0 {
            return Ok(None);
        }
        kept.days_ahead(self.calendar, day, last + duration)?;
        if kept.shapes.is_none() {
            kept.shapes = Some(
                self.uses
                    .iter()
                    .map(|u| Shape::new(u.distribution).map_err(spread_error))
                    .collect::<Result<Vec<_>, _>>()?,
            );
        }
        let Kept {
            shapes: Some(shapes),
            ahead: days,
            ..
        } = &*kept
        else {
            return Ok(None);
        };
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes stay far below 2^52"
        )]
        let (x0f, lastf, total) = (x0 as f64, last as f64, duration as f64);
        let mut breaks: Vec<f64> = vec![x0f, lastf];
        for shape in shapes {
            for knot in shape.knots() {
                for &(_, boundary) in days {
                    let at = boundary - knot * total;
                    if at > x0f && at < lastf {
                        breaks.push(at);
                    }
                }
            }
        }
        breaks.sort_by(f64::total_cmp);
        breaks.dedup();
        let at = |x: i64| -> Result<DateTime, EngineError> {
            self.calendar
                .spot(base)
                .plus(Minutes(x))
                .and_then(totalfloat_calendar::Spot::start)
                .map_err(calendar_error)
        };
        let ranges = breaks.len() - 1;
        for (index, range) in breaks.windows(2).enumerate() {
            let (a, b) = (range[0], range[1]);
            let final_range = index + 1 == ranges;
            let (low, high, (zero_at_a, zero_at_b)) =
                self.room_between((a, b), total, (profile, pool), kept);
            // A day whose demand begins at `a` has none there, so needs no
            // room at `a` itself.
            if zero_at_a && a.fract() == 0.0 && a > x0f && a <= lastf {
                #[allow(clippy::cast_possible_truncation, reason = "a whole minute")]
                let x = a as i64;
                let start = at(x)?;
                if self.fits_kept(start, (profile, pool), kept)? {
                    return Ok(Some(start));
                }
            }
            if low > high {
                if zero_at_b && final_range {
                    return self.last_minute(at(last)?, (profile, pool), kept);
                }
                continue;
            }
            #[allow(clippy::cast_possible_truncation, reason = "minutes in a day")]
            let from = (low.ceil() as i64).max(x0 + 1);
            #[allow(clippy::cast_possible_truncation, reason = "minutes in a day")]
            let to = (high.floor() as i64).min(last);
            for x in (from..=to).take(TRIES) {
                let start = at(x)?;
                if self.fits_kept(start, (profile, pool), kept)? {
                    return Ok(Some(start));
                }
            }
            // The day's last minute ends the last range and begins none, so
            // a day with no demand there is checked at it.
            if zero_at_b && final_range {
                return self.last_minute(at(last)?, (profile, pool), kept);
            }
        }
        Ok(None)
    }

    /// `start` if the activity fits there.
    fn last_minute(
        &self,
        start: DateTime,
        (profile, pool): (&Profile, &mut Pool<'_>),
        kept: &mut Kept,
    ) -> Result<Option<DateTime>, EngineError> {
        Ok(self
            .fits_kept(start, (profile, pool), kept)?
            .then_some(start))
    }

    /// Units by day index and resource slot, `units[k * resources + slot]`,
    /// with the start `x` work minutes after the first day's midnight, for
    /// any real `x` in the first day. A day and resource no use reaches is
    /// left at zero.
    fn demand_at(
        &self,
        x: f64,
        (days, shapes, total): (&[(Date, f64)], &[Shape], f64),
        (slots, resources): (&[usize], usize),
        units: &mut Vec<f64>,
    ) {
        units.clear();
        units.resize(days.len() * resources, 0.0);
        for ((one, shape), &slot) in self.uses.iter().zip(shapes).zip(slots) {
            let mut before = 0.0;
            for (k, &(_, end)) in days.iter().enumerate() {
                let done = (end - x).clamp(0.0, total);
                let through = shape.fraction_at(done, total);
                units[k * resources + slot] += one.units * (through - before);
                before = through;
                if done >= total {
                    break;
                }
            }
        }
    }

    /// Between starts `a` and `b`, which no breakpoint separates, the
    /// starts at which every day has room: an interval `[low, high]`, empty
    /// when `low > high`. Also whether some day with no room has no demand
    /// at `a` itself, and at `b`.
    fn room_between(
        &self,
        (a, b): (f64, f64),
        total: f64,
        (profile, pool): (&Profile, &mut Pool<'_>),
        kept: &mut Kept,
    ) -> (f64, f64, (bool, bool)) {
        let mut at_a = std::mem::take(&mut kept.at_a);
        let mut at_b = std::mem::take(&mut kept.at_b);
        let count = kept.resources.len();
        if let Some(shapes) = &kept.shapes {
            let shape = (kept.ahead.as_slice(), shapes.as_slice(), total);
            self.demand_at(a, shape, (&kept.slots, count), &mut at_a);
            self.demand_at(b, shape, (&kept.slots, count), &mut at_b);
        } else {
            // `within_day` makes the shapes first; without them, no demand.
            at_a.clear();
            at_b.clear();
        }
        let (mut low, mut high) = (a, b);
        let (mut zero_at_a, mut zero_at_b) = (false, false);
        for (key, (&ua, &ub)) in at_a.iter().zip(at_b.iter()).enumerate() {
            if ua.abs() <= NONE && ub.abs() <= NONE {
                continue;
            }
            let (k, resource) = (key / count, kept.resources[key % count]);
            let date = kept.ahead[k].0;
            if self.data_date.is_some_and(|d| date < d.date()) {
                continue;
            }
            let (on, limit) = kept.placed((resource, date), (profile, pool));
            let Some(limit) = limit else {
                continue;
            };
            // Rounded to hundredths, the total is within the limit while it
            // stays below half a hundredth over it, less what `rounded`
            // allows for floating-point error.
            let room = (rounded(limit) + 0.005) / (1.0 + SLIP) - on;
            let (fits_a, fits_b) = (ua < room, ub < room);
            if ua.abs() <= NONE && !fits_a {
                zero_at_a = true;
            }
            if ub.abs() <= NONE && !fits_b {
                zero_at_b = true;
            }
            match (fits_a, fits_b) {
                (true, true) => {}
                (false, false) => {
                    low = f64::INFINITY;
                }
                (true, false) => {
                    let cross = a + (room - ua) * (b - a) / (ub - ua);
                    high = high.min(cross);
                }
                (false, true) => {
                    let cross = a + (room - ua) * (b - a) / (ub - ua);
                    low = low.max(cross);
                }
            }
        }
        kept.at_a = at_a;
        kept.at_b = at_b;
        (low, high, (zero_at_a, zero_at_b))
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
