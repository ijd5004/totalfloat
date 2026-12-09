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

use std::collections::BTreeMap;

use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{Date, DateTime, Minutes, ResourceId, TimeOfDay};

use super::capacity::{Demand, Misfit, NONE, Pool, Profile, Use, demand, rounded};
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
        while first < end {
            if self.fits(first, profile, pool)?.is_ok() {
                return Ok(Some(first));
            }
            if let Some(found) = self.within_day(first, end, profile, pool)? {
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
        profile: &Profile,
        pool: &mut Pool<'_>,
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
        let days = self.days_ahead(day, last + duration)?;
        let shapes = self
            .uses
            .iter()
            .map(|u| Shape::new(u.distribution).map_err(spread_error))
            .collect::<Result<Vec<_>, _>>()?;
        #[allow(
            clippy::cast_precision_loss,
            reason = "work minutes stay far below 2^52"
        )]
        let (x0f, lastf, total) = (x0 as f64, last as f64, duration as f64);
        let mut breaks: Vec<f64> = vec![x0f, lastf];
        for shape in &shapes {
            for knot in shape.knots() {
                for &(_, boundary) in &days {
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
                self.room_between((a, b), (&days, &shapes, total), profile, pool);
            // A day whose demand begins at `a` has none there, so needs no
            // room at `a` itself.
            if zero_at_a && a.fract() == 0.0 && a > x0f && a <= lastf {
                #[allow(clippy::cast_possible_truncation, reason = "a whole minute")]
                let x = a as i64;
                let start = at(x)?;
                if self.fits(start, profile, pool)?.is_ok() {
                    return Ok(Some(start));
                }
            }
            if low > high {
                if zero_at_b && final_range {
                    return self.last_minute(at(last)?, profile, pool);
                }
                continue;
            }
            #[allow(clippy::cast_possible_truncation, reason = "minutes in a day")]
            let from = (low.ceil() as i64).max(x0 + 1);
            #[allow(clippy::cast_possible_truncation, reason = "minutes in a day")]
            let to = (high.floor() as i64).min(last);
            for x in (from..=to).take(TRIES) {
                let start = at(x)?;
                if self.fits(start, profile, pool)?.is_ok() {
                    return Ok(Some(start));
                }
            }
            // The day's last minute ends the last range and begins none, so
            // a day with no demand there is checked at it.
            if zero_at_b && final_range {
                return self.last_minute(at(last)?, profile, pool);
            }
        }
        Ok(None)
    }

    /// `start` if the activity fits there.
    fn last_minute(
        &self,
        start: DateTime,
        profile: &Profile,
        pool: &mut Pool<'_>,
    ) -> Result<Option<DateTime>, EngineError> {
        Ok(self.fits(start, profile, pool)?.is_ok().then_some(start))
    }

    /// Each day from `day` on, with the work time from `day`'s midnight to
    /// the day's end, until that reaches `reach`.
    fn days_ahead(&self, day: Date, reach: i64) -> Result<Vec<(Date, f64)>, EngineError> {
        let base = midnight(day)?;
        let mut days = Vec::new();
        let mut current = day;
        loop {
            let following = next_day(current)?;
            let end = self.calendar.work_between(base, midnight(following)?).get();
            #[allow(
                clippy::cast_precision_loss,
                reason = "work minutes stay far below 2^52"
            )]
            days.push((current, end as f64));
            if end >= reach {
                return Ok(days);
            }
            current = following;
        }
    }

    /// Units by day index and resource with the start `x` work minutes after
    /// the first day's midnight, for any real `x` in the first day.
    fn demand_at(
        &self,
        x: f64,
        (days, shapes, total): (&[(Date, f64)], &[Shape], f64),
    ) -> BTreeMap<(usize, ResourceId), f64> {
        let mut units = BTreeMap::new();
        for (one, shape) in self.uses.iter().zip(shapes) {
            let mut before = 0.0;
            for (k, &(_, end)) in days.iter().enumerate() {
                let done = (end - x).clamp(0.0, total);
                let through = shape.fraction_at(done, total);
                *units.entry((k, one.resource)).or_insert(0.0) += one.units * (through - before);
                before = through;
                if done >= total {
                    break;
                }
            }
        }
        units
    }

    /// Between starts `a` and `b`, which no breakpoint separates, the
    /// starts at which every day has room: an interval `[low, high]`, empty
    /// when `low > high`. Also whether some day with no room has no demand
    /// at `a` itself, and at `b`.
    fn room_between(
        &self,
        (a, b): (f64, f64),
        shape: (&[(Date, f64)], &[Shape], f64),
        profile: &Profile,
        pool: &mut Pool<'_>,
    ) -> (f64, f64, (bool, bool)) {
        let days = shape.0;
        let at_a = self.demand_at(a, shape);
        let at_b = self.demand_at(b, shape);
        let (mut low, mut high) = (a, b);
        let (mut zero_at_a, mut zero_at_b) = (false, false);
        let keys: std::collections::BTreeSet<(usize, ResourceId)> =
            at_a.keys().chain(at_b.keys()).copied().collect();
        for (k, resource) in keys {
            let ua = at_a.get(&(k, resource)).copied().unwrap_or(0.0);
            let ub = at_b.get(&(k, resource)).copied().unwrap_or(0.0);
            if ua.abs() <= NONE && ub.abs() <= NONE {
                continue;
            }
            let date = days[k].0;
            if self.data_date.is_some_and(|d| date < d.date()) {
                continue;
            }
            let Some(limit) = pool.limit(resource, date) else {
                continue;
            };
            // Rounded to hundredths, the total is within the limit while it
            // stays below half a hundredth over it.
            let room = rounded(limit) + 0.005 - profile.on(resource, date);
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
        (low, high, (zero_at_a, zero_at_b))
    }
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
