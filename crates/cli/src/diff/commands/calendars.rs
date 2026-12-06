//! Calendar edits: add the later file's new project calendars and match the
//! working time of calendars both files hold, before any activity uses them.

use totalfloat_edit::{Day, Edit, Period};
use totalfloat_model::{Calendar, CalendarId, CalendarType, Minutes, Schedule, WorkInterval};

use super::Replay;

const DAYS: [Day; 7] = [
    Day::Monday,
    Day::Tuesday,
    Day::Wednesday,
    Day::Thursday,
    Day::Friday,
    Day::Saturday,
    Day::Sunday,
];

/// The calendar in `schedule` with the same name and kind as `calendar`, one
/// of `later`'s: the only one when each file holds one, else the one with the
/// same ID.
pub(super) fn held(
    schedule: &Schedule,
    later: &Schedule,
    calendar: &Calendar,
) -> Option<CalendarId> {
    let named = |s: &Schedule| -> Vec<CalendarId> {
        s.calendars
            .values()
            .filter(|c| c.name == calendar.name && c.kind == calendar.kind)
            .map(|c| c.id)
            .collect()
    };
    let candidates = named(schedule);
    match candidates.as_slice() {
        [only] if named(later).len() == 1 => Some(*only),
        many if many.contains(&calendar.id) => Some(calendar.id),
        _ => None,
    }
}

/// How an edit names the calendar: its name when that is unambiguous, else its ID.
pub(super) fn address(schedule: &Schedule, id: CalendarId) -> String {
    match schedule.calendars.get(&id) {
        Some(c) if totalfloat_edit::calendars_named(schedule, &c.name) == [id] => c.name.clone(),
        _ => id.0.to_string(),
    }
}

/// Whether the calendar is built on another or is the base of one. Such a
/// calendar holds copies of its base's exceptions, so an edit can't tell its
/// own exceptions apart, and one batch can't change it with its base.
pub(super) fn in_base_chain(schedule: &Schedule, calendar: &Calendar) -> bool {
    calendar.base.is_some()
        || schedule
            .calendars
            .values()
            .any(|c| c.base == Some(calendar.id))
}

impl Replay {
    /// Differences the edits can't express stay for the final comparison to name.
    pub(super) fn calendar_edits(&mut self, to: &Schedule) {
        for b in to.calendars.values() {
            if in_base_chain(to, b) {
                continue;
            }
            let id = match held(&self.schedule, to, b) {
                Some(id) => id,
                None if b.kind == CalendarType::Project => {
                    let copy_of = closest(&self.schedule, b);
                    let added = Edit::AddCalendar {
                        name: b.name.clone(),
                        copy_of,
                    };
                    if !self.push(added, "calendar", &b.name) {
                        continue;
                    }
                    let Some(id) = held(&self.schedule, to, b) else {
                        continue;
                    };
                    id
                }
                None => continue,
            };
            if in_base_chain(&self.schedule, &self.schedule.calendars[&id]) {
                continue;
            }
            self.match_calendar(id, b);
        }
    }

    fn match_calendar(&mut self, id: CalendarId, b: &Calendar) {
        let Some(a) = self.schedule.calendars.get(&id).cloned() else {
            return;
        };
        let calendar = address(&self.schedule, id);
        // Add working days before removing any, so the week never runs out of work.
        let changed = DAYS.into_iter().filter(|day| {
            let day = (*day).into();
            a.work_week.day(day) != b.work_week.day(day)
        });
        let (working, idle): (Vec<_>, Vec<_>) =
            changed.partition(|day| !b.work_week.day((*day).into()).is_empty());
        for day in working.into_iter().chain(idle) {
            let edit = Edit::SetWorkWeek {
                calendar: calendar.clone(),
                day,
                shifts: shifts(b.work_week.day(day.into())),
            };
            self.push(edit, "calendar", &b.name);
        }
        for date in a
            .exceptions
            .keys()
            .filter(|d| !b.exceptions.contains_key(d))
        {
            let edit = Edit::RemoveCalendarException {
                calendar: calendar.clone(),
                date: date.to_string(),
            };
            self.push(edit, "calendar", &b.name);
        }
        for (date, held) in &b.exceptions {
            if a.exceptions.get(date) != Some(held) {
                let edit = Edit::AddCalendarException {
                    calendar: calendar.clone(),
                    date: date.to_string(),
                    shifts: shifts(held),
                };
                self.push(edit, "calendar", &b.name);
            }
        }
        let (before, after) = (a.hours_per_period, b.hours_per_period);
        if before.day != after.day
            && let Some(hours) = after.day.map(hours)
        {
            let edit = Edit::SetHoursPerDay {
                calendar: calendar.clone(),
                hours,
            };
            self.push(edit, "calendar", &b.name);
        }
        for (period, old, new) in [
            (Period::Week, before.week, after.week),
            (Period::Month, before.month, after.month),
            (Period::Year, before.year, after.year),
        ] {
            if old != new
                && let Some(hours) = new.map(hours)
            {
                let edit = Edit::SetHoursPerPeriod {
                    calendar: calendar.clone(),
                    period,
                    hours,
                };
                self.push(edit, "calendar", &b.name);
            }
        }
    }
}

/// The calendar to copy for a new one: the one sharing most of its week,
/// so the fewest edits follow. The edits after it set the rest.
fn closest(schedule: &Schedule, wanted: &Calendar) -> Option<String> {
    let shared = |c: &Calendar| {
        DAYS.into_iter()
            .filter(|day| c.work_week.day((*day).into()) == wanted.work_week.day((*day).into()))
            .count()
    };
    let mut best: Option<(&Calendar, usize)> = None;
    for c in schedule
        .calendars
        .values()
        .filter(|c| c.kind != CalendarType::Resource)
    {
        let score = shared(c);
        if best.is_none_or(|(_, held)| score > held) {
            best = Some((c, score));
        }
    }
    best.map(|(c, _)| address(schedule, c.id))
}

fn shifts(intervals: &[WorkInterval]) -> Vec<String> {
    intervals
        .iter()
        .map(|i| format!("{}-{}", i.start, i.finish))
        .collect()
}

fn hours(minutes: Minutes) -> f64 {
    #[allow(
        clippy::cast_precision_loss,
        reason = "a calendar period's minutes are small"
    )]
    let minutes = minutes.get() as f64;
    minutes / 60.0
}
