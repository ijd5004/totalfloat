//! Tests for serial placement (`docs/rules/TF-043-resource-leveling.md`).
//! Monday 2026-01-05 08:00 is the data date; the five-day calendar works
//! 08:00 to 16:00, and each resource has a limit of one unit an hour unless
//! a test says otherwise.

use super::capacity::{Pool, Profile, demand, leveling_calendar, resource_calendars, uses};
use super::fixture::*;
use crate::{
    CalendarWarning, DateField, DateProvenance, EngineError, Held, OpenProject, ScheduleResult,
    schedule,
};
use proptest::prelude::*;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    ActivityId, ActivityStatus, ActivityType, Calendar, CalendarId, Constraint, ConstraintType,
    Date, DateTime, Leveling, Minutes, RelationshipType, ResourceId, Schedule, ScheduleOptions,
};

pub(super) fn level(s: &Schedule) -> Result<ScheduleResult, EngineError> {
    level_by(s, Leveling::ResourceLimited)
}

pub(super) fn level_by(s: &Schedule, leveling: Leveling) -> Result<ScheduleResult, EngineError> {
    let mut options = s.project.options.clone();
    options.leveling = leveling;
    schedule(s, &options)
}

/// Marks activity `id` in progress since the Friday before the data date.
fn in_progress(s: &mut Schedule, id: u64) {
    let a = s.activities.get_mut(&ActivityId(id)).unwrap();
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-02 08:00"));
}

/// An overload as (resource, day, demand, limit, [(activity, held)]).
type Over = (u64, Date, f64, f64, Vec<(u64, Option<Held>)>);

/// The overloads.
fn overloads(r: &ScheduleResult) -> Vec<Over> {
    r.leveling
        .as_ref()
        .unwrap()
        .overloads
        .iter()
        .map(|o| {
            (
                o.resource.0,
                o.day,
                o.demand,
                o.limit,
                o.activities
                    .iter()
                    .map(|u| (u.activity.0, u.held))
                    .collect(),
            )
        })
        .collect()
}

pub(super) fn leveled(r: &ScheduleResult, id: u64) -> (DateTime, DateTime) {
    let a = &r.activities[&ActivityId(id)];
    (a.leveled_start.unwrap(), a.leveled_finish.unwrap())
}

pub(super) fn dates(start: &str, finish: &str) -> (DateTime, DateTime) {
    (at(start), at(finish))
}

/// A task of `hours` on resource 1 at `per_hour` units an hour.
pub(super) fn crewed(s: &mut Schedule, id: u64, hours: i64, per_hour: f64) {
    task(s, id, hours);
    #[allow(clippy::cast_precision_loss, reason = "small numbers")]
    assign(s, id, id, Some(1), hours as f64 * per_hour);
}

/// TF-043, items 8 and 13: two activities on a resource with a limit of
/// one; the second starts when the first stops using it.
#[test]
fn the_second_activity_waits_for_the_resource() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    // Tuesday 08:00 is also a start at the day's start on its calendar.
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
    // The plain CPM dates don't change (item 1).
    let plain = schedule(&s, &s.project.options).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].values,
        plain.activities[&ActivityId(2)].values
    );
    assert_eq!(plain.activities[&ActivityId(2)].leveled_start, None);
    assert_eq!(plain.leveling, None);
}

/// TF-043, item 8: a start inside a day, where no placed activity ends,
/// because only then are the hours left on its first day few enough to fit.
#[test]
fn a_start_inside_a_day_where_no_work_ends() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // A1, at half a unit an hour, runs to Tuesday 12:00: 4 units Monday, 2
    // Tuesday. A3 follows it, so A1 comes first.
    crewed(&mut s, 1, 12, 0.5);
    crewed(&mut s, 2, 16, 1.0);
    task(&mut s, 3, 8);
    link(&mut s, 1, 1, 3, RelationshipType::FinishToStart, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-05 08:00", "2026-01-06 12:00")
    );
    // Any start Monday puts 8 units on Tuesday, which has room for 6. From
    // Tuesday 10:00 it puts 6 on Tuesday, 8 on Wednesday and 2 on Thursday.
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 10:00", "2026-01-08 10:00")
    );
}

/// TF-043, item 6: the order is late start, then total float, then ID.
#[test]
fn order_is_late_start_then_total_float_then_id() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // A6 sets the finish at Friday 16:00.
    task(&mut s, 6, 40);
    // A2 has a 16-hour successor: the earliest late start.
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 4, 16);
    link(&mut s, 1, 2, 4, RelationshipType::FinishToStart, 0);
    // A3 waits four hours for A5: the same late start as A1 and A7, Friday
    // 08:00, with less float.
    task(&mut s, 5, 4);
    crewed(&mut s, 3, 8, 1.0);
    link(&mut s, 2, 5, 3, RelationshipType::FinishToStart, 0);
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 7, 8, 1.0);
    let r = level(&s).unwrap();
    let starts: Vec<_> = [2, 3, 1, 7].map(|id| leveled(&r, id).0).into();
    assert_eq!(
        starts,
        [
            at("2026-01-05 08:00"),
            at("2026-01-06 08:00"),
            at("2026-01-07 08:00"),
            at("2026-01-08 08:00"),
        ]
    );
}

/// TF-043, item 12: every resource on an activity is checked together.
#[test]
fn two_resources_on_one_activity_are_checked_together() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 9, 40);
    // A1 uses R1 on Monday, A2 R2 on Monday and Tuesday; both lead to A9.
    crewed(&mut s, 1, 8, 1.0);
    task(&mut s, 2, 16);
    assign(&mut s, 2, 2, Some(2), 16.0);
    link(&mut s, 1, 1, 9, RelationshipType::FinishToStart, 0);
    link(&mut s, 2, 2, 9, RelationshipType::FinishToStart, 0);
    // A3 needs both: R1 is free Tuesday, R2 only on Wednesday.
    task(&mut s, 3, 8);
    assign(&mut s, 3, 3, Some(1), 8.0);
    assign(&mut s, 4, 3, Some(2), 8.0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 3),
        dates("2026-01-07 08:00", "2026-01-07 16:00")
    );
}

/// TF-043, item 10: a limit that rises during the project.
#[test]
fn a_limit_that_rises() {
    let mut s = project();
    // One unit an hour, two from Wednesday.
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0))
        .rates
        .push(rate(11, Some(at("2026-01-07 00:00")), Some(2.0)));
    task(&mut s, 9, 24);
    crewed(&mut s, 1, 8, 1.0);
    link(&mut s, 1, 1, 9, RelationshipType::FinishToStart, 0);
    // Three units an hour for eight hours. Tuesday holds 8 at most, so it
    // needs 16 on Wednesday: from 13:20 Tuesday, 8 fall on Tuesday and 16 on
    // Wednesday.
    crewed(&mut s, 2, 8, 3.0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 13:20", "2026-01-07 13:20")
    );
}

/// TF-043, item 8: an activity starts at its own calendar's first working
/// minute of the day, though the resource's day starts later.
#[test]
fn a_start_at_a_day_s_start_on_the_activity_s_calendar() {
    let mut s = project();
    s.project.planned_start = Some(at("2026-01-05 07:00"));
    s.project.data_date = s.project.planned_start;
    s.calendars.insert(
        CalendarId(3),
        calendar(3, "Long days", &[1, 2, 3, 4, 5], (7, 17)),
    );
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 10).calendar = CalendarId(3);
    assign(&mut s, 1, 1, Some(1), 8.0);
    task(&mut s, 2, 10).calendar = CalendarId(3);
    assign(&mut s, 2, 2, Some(1), 8.0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-05 07:00", "2026-01-05 17:00")
    );
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 07:00", "2026-01-06 17:00")
    );
}

/// TF-043, items 3 and 6: movable work is fitted around the demand of work
/// in progress.
#[test]
fn movable_work_is_fitted_around_work_in_progress() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // A2 has the earlier late start, but A1 is in progress and goes first.
    task(&mut s, 9, 16);
    crewed(&mut s, 2, 8, 1.0);
    link(&mut s, 1, 2, 9, RelationshipType::FinishToStart, 0);
    crewed(&mut s, 1, 8, 1.0);
    let a1 = s.activities.get_mut(&ActivityId(1)).unwrap();
    a1.status = ActivityStatus::InProgress;
    a1.actual_start = Some(at("2026-01-02 08:00"));
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
}

/// TF-043, items 2 and 3: leveling doesn't move a mandatory date, and links
/// into it don't either.
#[test]
fn a_mandatory_date_doesn_t_move() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    task(&mut s, 3, 8);
    crewed(&mut s, 2, 8, 1.0);
    s.activities
        .get_mut(&ActivityId(2))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-05 08:00")),
    });
    link(&mut s, 1, 3, 2, RelationshipType::FinishToStart, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
}

/// TF-043, item 3: a milestone follows a delayed predecessor.
#[test]
fn a_milestone_follows_a_delayed_predecessor() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 3, 0).activity_type = ActivityType::FinishMilestone;
    link(&mut s, 1, 2, 3, RelationshipType::FinishToStart, 0);
    let r = level(&s).unwrap();
    assert_eq!(leveled(&r, 2).1, at("2026-01-06 16:00"));
    assert_eq!(
        leveled(&r, 3),
        dates("2026-01-06 16:00", "2026-01-06 16:00")
    );
}

/// TF-043, item 7: a start-to-start link with a negative lag reads its
/// predecessor's leveled start.
#[test]
fn a_start_to_start_link_with_a_negative_lag() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 3, 8);
    link(&mut s, 1, 2, 3, RelationshipType::StartToStart, -4);
    let r = level(&s).unwrap();
    assert_eq!(leveled(&r, 2).0, at("2026-01-06 08:00"));
    assert_eq!(
        leveled(&r, 3),
        dates("2026-01-05 12:00", "2026-01-06 12:00")
    );
}

/// TF-043, item 7: with nothing to wait for, leveled dates are the early
/// dates, a finish a link holds at a later moment of the same work position
/// included.
#[test]
fn undelayed_work_keeps_its_early_dates() {
    let mut s = project();
    s.calendars
        .insert(FIVE_DAY, calendar(1, "Five-day", &[1, 2, 3, 4, 5], (8, 17)));
    s.calendars.insert(
        SEVEN_DAY,
        calendar(2, "Every hour", &[0, 1, 2, 3, 4, 5, 6], (0, 24)),
    );
    s.project.data_date = Some(at("2026-01-09 16:00"));
    task(&mut s, 1, 1);
    task(&mut s, 2, 1).calendar = SEVEN_DAY;
    s.activities
        .get_mut(&ActivityId(2))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::FinishOnOrAfter,
        date: Some(at("2026-01-12 08:00")),
    });
    task(&mut s, 3, 1);
    link(&mut s, 1, 1, 3, RelationshipType::FinishToFinish, 0);
    link(&mut s, 2, 2, 3, RelationshipType::FinishToFinish, 0);
    let r = level(&s).unwrap();
    // C finishes at Friday 17:00's work position, at Monday 08:00 as B does.
    assert_eq!(
        leveled(&r, 3),
        dates("2026-01-09 16:00", "2026-01-12 08:00")
    );
    for a in r.activities.values() {
        assert_eq!(
            (a.leveled_start, a.leveled_finish),
            (a.values.early_start, a.values.early_finish)
        );
    }
}

/// TF-043, item 13: an activity that fits at no working minute refuses the
/// project, naming a resource and a day it doesn't fit on at the last
/// minute searched.
#[test]
fn an_activity_that_fits_nowhere_is_refused() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // Three units an hour on a resource with one.
    crewed(&mut s, 1, 8, 3.0);
    // The search ends a week after Monday's midnight; its last minute is
    // Monday 2026-01-12 15:59, which puts nearly all 24 units on Tuesday.
    assert_eq!(
        level(&s).unwrap_err(),
        EngineError::NoRoom {
            activity: ActivityId(1),
            resource: ResourceId(1),
            day: day("2026-01-13"),
        }
    );
}

/// TF-043, items 9 and 16: a seven-day activity with a five-day resource
/// skips the weekend, its finish moves out, and it gets a calendar warning.
#[test]
fn a_seven_day_activity_with_a_five_day_resource_skips_the_weekend() {
    let mut s = project();
    s.project.planned_start = Some(at("2026-01-09 08:00"));
    s.project.data_date = s.project.planned_start;
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 24, 1.0);
    s.activities.get_mut(&ActivityId(1)).unwrap().calendar = SEVEN_DAY;
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(1)].values.early_finish,
        Some(at("2026-01-11 16:00"))
    );
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-09 08:00", "2026-01-13 16:00")
    );
    assert_eq!(
        r.leveling.unwrap().warnings,
        [CalendarWarning {
            activity: ActivityId(1),
            resource: ResourceId(1),
            activity_calendar: SEVEN_DAY,
            resource_calendar: FIVE_DAY,
            first_day: day("2026-01-10"),
        }]
    );
}

/// TF-043, items 3, 9 and 16: a mandatory start on the resource's day off
/// is read on the leveling calendar, with a warning.
#[test]
fn a_mandatory_start_on_the_resource_s_day_off() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    let a = s.activities.get_mut(&ActivityId(1)).unwrap();
    a.calendar = SEVEN_DAY;
    a.primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-10 08:00")),
    });
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(1)].values.early_start,
        Some(at("2026-01-10 08:00"))
    );
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-12 08:00", "2026-01-12 16:00")
    );
    let warnings = r.leveling.unwrap().warnings;
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].first_day, day("2026-01-10"));
}

/// TF-043, items 3 and 9: an in-progress activity's remaining work skips
/// the resource's days off.
#[test]
fn in_progress_work_skips_the_resource_s_days_off() {
    let mut s = project();
    s.project.data_date = Some(at("2026-01-09 08:00"));
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 16, 1.0);
    let a = s.activities.get_mut(&ActivityId(1)).unwrap();
    a.calendar = SEVEN_DAY;
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-08 08:00"));
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(1)].values.remaining_early_finish,
        Some(at("2026-01-10 16:00"))
    );
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-09 08:00", "2026-01-12 16:00")
    );
    assert_eq!(r.leveling.unwrap().warnings[0].first_day, day("2026-01-10"));
}

/// TF-043, item 9: a leveling calendar with no working time in its week
/// refuses the project, naming the activity and the calendars.
#[test]
fn a_leveling_calendar_with_no_working_time_is_refused() {
    let mut s = project();
    s.calendars
        .insert(CalendarId(3), calendar(3, "Weekends", &[0, 6], (8, 16)));
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    s.activities.get_mut(&ActivityId(1)).unwrap().calendar = CalendarId(3);
    assert_eq!(
        level(&s).unwrap_err(),
        EngineError::LevelingCalendar {
            activity: ActivityId(1),
            calendar: CalendarId(3),
            resource_calendars: vec![FIVE_DAY],
        }
    );
}

/// TF-043, item 19: a project opened with others that aren't loaded, known
/// only by their finish, is refused: their demand can't be counted.
#[test]
fn leveling_with_other_projects_open_is_refused() {
    let mut s = project();
    task(&mut s, 1, 8);
    let mut options = s.project.options.clone();
    options.leveling = Leveling::ResourceLimited;
    assert!(matches!(
        crate::schedule_open_together(&s, &options, &[], Some(at("2026-02-02 16:00"))),
        Err(EngineError::Unsupported(_))
    ));
}

/// TF-043, items 3 and 9: finished work whose leveling calendar has no
/// working week keeps the dates its own calendar gives it.
#[test]
fn finished_work_keeps_its_own_calendar() {
    let mut s = project();
    s.calendars
        .insert(CalendarId(3), calendar(3, "Weekends", &[0, 6], (8, 16)));
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 8);
    let done = task(&mut s, 2, 8);
    done.calendar = CalendarId(3);
    done.status = ActivityStatus::Completed;
    done.actual_start = Some(at("2026-01-03 08:00"));
    done.actual_finish = Some(at("2026-01-03 16:00"));
    assign(&mut s, 1, 2, Some(1), 0.0);
    // Out of sequence: A2 finished before A1 started, and retained logic
    // holds it.
    link(&mut s, 1, 1, 2, RelationshipType::FinishToStart, 0);
    let r = level(&s).unwrap();
    let a2 = &r.activities[&ActivityId(2)];
    assert_eq!(
        (a2.leveled_start, a2.leveled_finish),
        (a2.values.early_start, a2.values.early_finish)
    );
}

/// TF-043, item 4: a level of effort is measured from the leveled dates of
/// the work it spans.
#[test]
fn a_level_of_effort_spans_a_delayed_activity() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 3, 8).activity_type = ActivityType::LevelOfEffort;
    link(&mut s, 1, 1, 3, RelationshipType::StartToStart, 0);
    link(&mut s, 2, 2, 3, RelationshipType::FinishToFinish, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(3)].values.early_finish,
        Some(at("2026-01-05 16:00"))
    );
    assert_eq!(
        leveled(&r, 3),
        dates("2026-01-05 08:00", "2026-01-06 16:00")
    );
}

/// TF-043, item 4: a WBS summary is measured over the leveled dates of the
/// work below it.
#[test]
fn a_wbs_summary_spans_delayed_work() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 3, 0).activity_type = ActivityType::WbsSummary;
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 3),
        dates("2026-01-05 08:00", "2026-01-06 16:00")
    );
}

/// TF-043, item 7: an as-late-as-possible activity starts no earlier than
/// its plain CPM start.
#[test]
fn an_as_late_as_possible_activity_stays_at_its_plain_start() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 16);
    crewed(&mut s, 2, 8, 1.0);
    s.activities
        .get_mut(&ActivityId(2))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::AsLateAsPossible,
        date: None,
    });
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].values.early_start,
        Some(at("2026-01-06 08:00"))
    );
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
}

/// TF-043, item 17: level float is the plain late finish less the leveled
/// finish, positive, zero or negative, and the project's leveled finish is
/// the latest leveled finish.
#[test]
fn level_float_and_the_project_s_leveled_finish() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 3, 4);
    let r = level(&s).unwrap();
    let float = |id| r.activities[&ActivityId(id)].level_float;
    // A1 keeps Monday; A2 moves to Tuesday, a day past its late finish;
    // A3 finishes at noon, four hours before its late finish.
    assert_eq!(float(1), Some(Minutes::ZERO));
    assert_eq!(float(2), Some(Minutes(-8 * 60)));
    assert_eq!(float(3), Some(Minutes(4 * 60)));
    assert_eq!(r.project.leveled_finish, Some(at("2026-01-06 16:00")));
    assert_eq!(r.project.scheduled_finish, Some(at("2026-01-05 16:00")));
    let plain = schedule(&s, &s.project.options).unwrap();
    assert_eq!(plain.project.leveled_finish, None);
    assert_eq!(plain.activities[&ActivityId(2)].level_float, None);
}

/// TF-043, item 14: under `time_limited`, an activity that fits inside its
/// float is placed where it fits.
#[test]
fn time_limited_work_that_fits_inside_its_float() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 3, 24);
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
    assert_eq!(overloads(&r), []);
}

/// TF-043, items 8 and 14: under `time_limited`, an activity that fits only
/// at a minute inside a day, before its late start, goes there.
#[test]
fn time_limited_work_that_fits_inside_a_day() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // A4 sets the finish at Friday 16:00, so A2's late start is Thursday.
    task(&mut s, 4, 40);
    crewed(&mut s, 1, 12, 0.5);
    crewed(&mut s, 2, 16, 1.0);
    task(&mut s, 3, 8);
    link(&mut s, 1, 1, 3, RelationshipType::FinishToStart, 0);
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 10:00", "2026-01-08 10:00")
    );
}

/// TF-043, items 14 and 16: under `time_limited`, an activity that fits at
/// no minute up to its late start goes there, over the limit, and the
/// report marks it.
#[test]
fn time_limited_work_goes_over_at_its_late_start() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(
        overloads(&r),
        [(
            1,
            day("2026-01-05"),
            16.0,
            8.0,
            vec![(1, None), (2, Some(Held::LateStart))]
        )]
    );
    // Under `resource_limited` it waits instead, and nothing is over.
    let r = level(&s).unwrap();
    assert_eq!(leveled(&r, 2).0, at("2026-01-06 08:00"));
    assert_eq!(overloads(&r), []);
}

/// TF-043, item 14: under `time_limited`, an activity whose earliest start
/// is after its late start goes at its earliest start.
#[test]
fn time_limited_work_whose_earliest_start_is_after_its_late_start() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // A1 is fixed on Tuesday; A2 follows it but must finish by Monday.
    task(&mut s, 1, 8).primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-06 08:00")),
    });
    crewed(&mut s, 2, 8, 1.0);
    s.activities
        .get_mut(&ActivityId(2))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::FinishOnOrBefore,
        date: Some(at("2026-01-05 16:00")),
    });
    link(&mut s, 1, 1, 2, RelationshipType::FinishToStart, 0);
    // A3 holds the resource on Wednesday with a mandatory date.
    crewed(&mut s, 3, 8, 1.0);
    s.activities
        .get_mut(&ActivityId(3))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-07 08:00")),
    });
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].values.remaining_late_start,
        Some(at("2026-01-05 08:00"))
    );
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-07 08:00", "2026-01-07 16:00")
    );
    assert_eq!(
        overloads(&r),
        [(
            1,
            day("2026-01-07"),
            16.0,
            8.0,
            vec![(2, Some(Held::LateStart)), (3, Some(Held::MandatoryDate))]
        )]
    );
}

/// TF-043, item 16: two activities in progress can be over a limit under
/// `resource_limited`, and the report says why each stayed.
#[test]
fn work_in_progress_can_be_over_a_limit() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    in_progress(&mut s, 1);
    in_progress(&mut s, 2);
    let r = level(&s).unwrap();
    assert_eq!(
        overloads(&r),
        [(
            1,
            day("2026-01-05"),
            16.0,
            8.0,
            vec![(1, Some(Held::InProgress)), (2, Some(Held::InProgress))]
        )]
    );
}

/// TF-043, items 15 and 16: a level of effort's demand isn't placed, and
/// the report counts it.
#[test]
fn a_level_of_effort_over_a_limit() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    s.activities.get_mut(&ActivityId(2)).unwrap().activity_type = ActivityType::LevelOfEffort;
    link(&mut s, 1, 1, 2, RelationshipType::StartToStart, 0);
    link(&mut s, 2, 1, 2, RelationshipType::FinishToFinish, 0);
    let r = level(&s).unwrap();
    assert_eq!(leveled(&r, 1).0, at("2026-01-05 08:00"));
    assert_eq!(
        overloads(&r),
        [(
            1,
            day("2026-01-05"),
            16.0,
            8.0,
            vec![(1, None), (2, Some(Held::Span))]
        )]
    );
}

/// TF-043, item 16: the report runs by resource, then day, then activity.
#[test]
fn the_overload_report_s_order() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    // A3 and A1 hold R2 on Monday; A4 and A5 hold R1 on Monday and Tuesday.
    for id in [1, 3] {
        task(&mut s, id, 8);
        assign(&mut s, id, id, Some(2), 8.0);
        in_progress(&mut s, id);
    }
    for id in [4, 5] {
        crewed(&mut s, id, 16, 1.0);
        in_progress(&mut s, id);
    }
    let r = level(&s).unwrap();
    let order: Vec<_> = overloads(&r)
        .into_iter()
        .map(|(r, d, _, _, using)| (r, d, using.into_iter().map(|(a, _)| a).collect::<Vec<_>>()))
        .collect();
    assert_eq!(
        order,
        [
            (1, day("2026-01-05"), vec![4, 5]),
            (1, day("2026-01-06"), vec![4, 5]),
            (2, day("2026-01-05"), vec![1, 3]),
        ]
    );
}

/// What set a leveled date, and the explanation's lines.
fn why(
    s: &Schedule,
    r: &ScheduleResult,
    id: u64,
    field: DateField,
) -> (DateProvenance, Vec<String>) {
    let cause = r.activities[&ActivityId(id)].provenance[&field].clone();
    let explanation = crate::explain(s, r, ActivityId(id), field).unwrap();
    (cause, explanation.lines())
}

/// TF-043, item 18: a leveled start set by a relationship records it, read
/// from its predecessor's leveled finish, and the chain walks back through
/// leveled dates.
#[test]
fn a_leveled_start_from_a_relationship() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    task(&mut s, 3, 8);
    link(&mut s, 1, 2, 3, RelationshipType::FinishToStart, 0);
    // A4 makes A1 the more critical, so it goes first.
    task(&mut s, 4, 16);
    link(&mut s, 2, 1, 4, RelationshipType::FinishToStart, 0);
    let r = level(&s).unwrap();
    let (cause, lines) = why(&s, &r, 3, DateField::LeveledStart);
    assert!(matches!(
        cause.driver(),
        DateProvenance::Relationship {
            from: ActivityId(2),
            from_date: DateField::LeveledFinish,
            ..
        }
    ));
    assert_eq!(
        lines,
        [
            "A3 leveled start 2026-01-07 08:00: FS from A2 leveled finish, moved from 2026-01-06 \
             16:00 to working time on calendar 1",
            "A2 leveled finish 2026-01-06 16:00: its leveled start and its duration",
            "A2 leveled start 2026-01-06 08:00: waited for resource R1: a minute earlier it had \
             no room on 2026-01-05, used by A1; handed on by A1",
            "A1 leveled finish 2026-01-05 16:00: its leveled start and its duration",
            "A1 leveled start 2026-01-05 08:00: data date",
        ]
    );
}

/// TF-043, item 18: a start counted back from a finish link keeps the link
/// as the finish's cause, so the chain reaches what drove it.
#[test]
fn a_finish_driven_start_keeps_its_driver() {
    let mut s = project();
    task(&mut s, 1, 8);
    task(&mut s, 2, 4);
    link(&mut s, 1, 1, 2, RelationshipType::FinishToFinish, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-05 12:00", "2026-01-05 16:00")
    );
    let chain: Vec<_> = r
        .driving_chain(ActivityId(2), DateField::LeveledStart)
        .into_iter()
        .map(|link| (link.activity.0, link.field))
        .collect();
    assert_eq!(
        chain,
        [
            (2, DateField::LeveledStart),
            (2, DateField::LeveledFinish),
            (1, DateField::LeveledFinish),
            (1, DateField::LeveledStart),
        ]
    );
    assert_eq!(
        r.activities[&ActivityId(1)].provenance[&DateField::LeveledStart],
        DateProvenance::DataDate
    );
}

/// TF-043, items 7 and 18: an as-late-as-possible activity held at its
/// plain start explains it from the plain dates it was moved by.
#[test]
fn an_as_late_as_possible_floor_reads_plain_dates() {
    let mut s = project();
    // A1 slides to A2's early start, which A3 sets.
    task(&mut s, 1, 4).primary_constraint = Some(Constraint {
        kind: ConstraintType::AsLateAsPossible,
        date: None,
    });
    task(&mut s, 2, 8);
    task(&mut s, 3, 16);
    link(&mut s, 1, 1, 2, RelationshipType::FinishToStart, 0);
    link(&mut s, 2, 3, 2, RelationshipType::FinishToStart, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-06 12:00", "2026-01-06 16:00")
    );
    let chain: Vec<_> = r
        .driving_chain(ActivityId(1), DateField::LeveledStart)
        .into_iter()
        .map(|link| (link.activity.0, link.field))
        .collect();
    assert!(chain.contains(&(2, DateField::EarlyStart)), "{chain:?}");
    let explanation = crate::explain(&s, &r, ActivityId(1), DateField::LeveledStart).unwrap();
    assert!(
        !matches!(explanation.origin(), Some(DateProvenance::Duration { .. })),
        "{:?}",
        explanation.lines()
    );
}

/// TF-043, items 9 and 18: a start moved off the resource's day off puts
/// the move down to the resource's calendar.
#[test]
fn a_move_off_a_resource_s_day_off_names_its_calendar() {
    let mut s = project();
    s.project.planned_start = Some(at("2026-01-10 08:00"));
    s.project.data_date = s.project.planned_start;
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    s.activities.get_mut(&ActivityId(1)).unwrap().calendar = SEVEN_DAY;
    let r = level(&s).unwrap();
    assert_eq!(leveled(&r, 1).0, at("2026-01-12 08:00"));
    assert_eq!(
        r.activities[&ActivityId(1)].provenance[&DateField::LeveledStart],
        DateProvenance::CalendarAdjustment {
            unadjusted: at("2026-01-10 08:00"),
            calendar: FIVE_DAY,
            cause: Box::new(DateProvenance::DataDate),
        }
    );
}

/// TF-043, item 18: a leveled start held by one activity on the resource.
#[test]
fn a_leveled_start_held_by_one_activity() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level(&s).unwrap();
    let (cause, lines) = why(&s, &r, 2, DateField::LeveledStart);
    assert_eq!(
        cause,
        DateProvenance::ResourceLimit {
            resource: ResourceId(1),
            day: day("2026-01-05"),
            using: vec![ActivityId(1)],
            links: vec![ActivityId(1)],
        }
    );
    assert_eq!(cause.origin_code(), "resource-limit");
    // The chain runs on through the resource link from A1 (item 27).
    assert_eq!(
        lines,
        [
            "A2 leveled start 2026-01-06 08:00: waited for resource R1: a minute earlier it had no \
          room on 2026-01-05, used by A1; handed on by A1",
            "A1 leveled finish 2026-01-05 16:00: its leveled start and its duration",
            "A1 leveled start 2026-01-05 08:00: data date",
        ]
    );
    // A1 starts where its earliest start puts it.
    let (cause, lines) = why(&s, &r, 1, DateField::LeveledStart);
    assert_eq!(cause, DateProvenance::DataDate);
    assert_eq!(lines, ["A1 leveled start 2026-01-05 08:00: data date"]);
}

/// TF-043, item 18: a leveled start held by two activities lists both.
#[test]
fn a_leveled_start_held_by_two_activities() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(2.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    crewed(&mut s, 3, 8, 2.0);
    let r = level(&s).unwrap();
    let (cause, lines) = why(&s, &r, 3, DateField::LeveledStart);
    assert_eq!(
        cause,
        DateProvenance::ResourceLimit {
            resource: ResourceId(1),
            day: day("2026-01-05"),
            using: vec![ActivityId(1), ActivityId(2)],
            links: vec![ActivityId(1), ActivityId(2)],
        }
    );
    assert!(
        lines[0].ends_with("used by A1 and A2; handed on by A1 and A2"),
        "{lines:?}"
    );
}

/// TF-043, item 18: where two resources have no room the same day, the
/// lowest resource ID is recorded.
#[test]
fn two_resources_without_room_record_the_lowest_id() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    task(&mut s, 2, 8);
    assign(&mut s, 2, 2, Some(2), 8.0);
    task(&mut s, 3, 8);
    assign(&mut s, 3, 3, Some(1), 8.0);
    assign(&mut s, 4, 3, Some(2), 8.0);
    let r = level(&s).unwrap();
    let (cause, _) = why(&s, &r, 3, DateField::LeveledStart);
    assert_eq!(
        cause,
        DateProvenance::ResourceLimit {
            resource: ResourceId(1),
            day: day("2026-01-05"),
            using: vec![ActivityId(1)],
            links: vec![ActivityId(1), ActivityId(2)],
        }
    );
}

/// TF-043, items 14 and 18: under time-limited leveling, a start placed at
/// its late start over the limit says so.
#[test]
fn a_time_limited_start_at_the_late_start() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    let (cause, lines) = why(&s, &r, 2, DateField::LeveledStart);
    assert_eq!(
        cause,
        DateProvenance::LateStartReached {
            resource: ResourceId(1),
            day: day("2026-01-05"),
        }
    );
    assert_eq!(cause.origin_code(), "late-start-reached");
    assert_eq!(
        lines,
        [
            "A2 leveled start 2026-01-05 08:00: fit at no working minute up to its late start: \
         resource R1 is over its limit on 2026-01-05"
        ]
    );
}

/// TF-043, items 9, 16 and 18: a leveled finish moved out by a resource
/// calendar records its duration on the leveling calendar, and `explain`
/// gives its calendar warning.
#[test]
fn a_leveled_finish_moved_out_by_a_resource_calendar() {
    let mut s = project();
    s.project.planned_start = Some(at("2026-01-09 08:00"));
    s.project.data_date = s.project.planned_start;
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 24, 1.0);
    s.activities.get_mut(&ActivityId(1)).unwrap().calendar = SEVEN_DAY;
    let r = level(&s).unwrap();
    let (cause, lines) = why(&s, &r, 1, DateField::LeveledFinish);
    assert_eq!(
        cause,
        DateProvenance::Duration {
            from_date: DateField::LeveledStart
        }
    );
    assert_eq!(
        lines,
        [
            "A1 leveled finish 2026-01-13 16:00: its leveled start and its duration",
            "A1 leveled start 2026-01-09 08:00: data date",
            "calendar warning: A1 skips 2026-01-10, a day its calendar Seven-day works and \
             resource R1's calendar Five-day doesn't",
        ]
    );
    // The plain dates' explanations give no warning.
    let plain = crate::explain(&s, &r, ActivityId(1), DateField::EarlyFinish).unwrap();
    assert_eq!(plain.warnings.len(), 0);
}

/// Writes `s`'s plain CPM results into its activities, as scheduling
/// projects together does, so a link from another project can read them.
pub(super) fn store(s: &mut Schedule) {
    let r = schedule(s, &s.project.options).unwrap();
    for (id, a) in &mut s.activities {
        a.stored = r.activities[id].values.clone();
    }
}

/// Links `pred` in project `from` to `succ` in `s`.
pub(super) fn cross_link(s: &mut Schedule, id: u64, (from, pred): (u64, u64), succ: u64) {
    link(s, id, pred, succ, RelationshipType::FinishToStart, 0);
    s.relationships
        .get_mut(&totalfloat_model::RelationshipId(id))
        .unwrap()
        .predecessor_project = totalfloat_model::ProjectId(from);
}

/// Levels `s` opened with `projects`.
pub(super) fn level_with(s: &Schedule, projects: &[Schedule]) -> ScheduleResult {
    let mut options = s.project.options.clone();
    options.leveling = Leveling::ResourceLimited;
    crate::schedule_with_projects(s, &options, projects).unwrap()
}

/// Project 1 with A1 on resource R1, and project 2 with A101 on it.
pub(super) fn two_projects() -> (Schedule, Schedule) {
    let mut p1 = project();
    resource(&mut p1, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut p1, 1, 8, 1.0);
    let mut p2 = project_with_id(2);
    resource(&mut p2, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut p2, 101, 8);
    assign(&mut p2, 101, 101, Some(1), 8.0);
    (p1, p2)
}

/// TF-043, item 19: two projects opened together share a resource, and work
/// in one waits for work in the other.
#[test]
fn two_projects_share_a_resource() {
    let (mut p1, mut p2) = two_projects();
    store(&mut p1);
    store(&mut p2);
    let all = [p1.clone(), p2.clone()];
    let r1 = level_with(&p1, &all);
    let r2 = level_with(&p2, &all);
    assert_eq!(
        leveled(&r1, 1),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(
        leveled(&r2, 101),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
    // Each project's leveled finish comes from its own work.
    assert_eq!(r1.project.leveled_finish, Some(at("2026-01-05 16:00")));
    assert_eq!(r2.project.leveled_finish, Some(at("2026-01-06 16:00")));
    let (cause, _) = why(&p2, &r2, 101, DateField::LeveledStart);
    assert_eq!(
        cause,
        DateProvenance::ResourceLimit {
            resource: ResourceId(1),
            day: day("2026-01-05"),
            using: vec![ActivityId(1)],
            links: vec![ActivityId(1)],
        }
    );
}

/// TF-043, item 19: a link between projects carries a resource delay
/// upstream through to the other project.
#[test]
fn a_link_between_projects_carries_a_delay() {
    let mut p1 = project();
    resource(&mut p1, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut p1, 1, 8, 1.0);
    crewed(&mut p1, 2, 8, 1.0);
    store(&mut p1);
    let mut p2 = project_with_id(2);
    task(&mut p2, 101, 8);
    cross_link(&mut p2, 1, (1, 2), 101);
    store_with(&mut p2, &[p1.clone()]);
    let all = [p1.clone(), p2.clone()];
    let r1 = level_with(&p1, &all);
    let r2 = level_with(&p2, &all);
    assert_eq!(
        leveled(&r1, 2),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
    assert_eq!(
        r2.activities[&ActivityId(101)].values.early_start,
        Some(at("2026-01-06 08:00"))
    );
    assert_eq!(
        leveled(&r2, 101),
        dates("2026-01-07 08:00", "2026-01-07 16:00")
    );
    let (cause, _) = why(&p2, &r2, 101, DateField::LeveledStart);
    assert!(matches!(
        cause.driver(),
        DateProvenance::Relationship {
            from: ActivityId(2),
            from_date: DateField::LeveledFinish,
            ..
        }
    ));
}

/// [`store`] for a project linked to others.
pub(super) fn store_with(s: &mut Schedule, others: &[Schedule]) {
    let r = crate::schedule_with_projects(s, &s.project.options, others).unwrap();
    for (id, a) in &mut s.activities {
        a.stored = r.activities[id].values.clone();
    }
}

/// TF-043, item 19: demand from a project that isn't opened isn't counted.
#[test]
fn demand_from_a_project_that_isnt_opened_isnt_counted() {
    let (mut p1, mut p2) = two_projects();
    store(&mut p1);
    store(&mut p2);
    // Project 3 uses R1 all Monday, but isn't opened.
    let mut p3 = project_with_id(3);
    resource(&mut p3, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut p3, 201, 8);
    assign(&mut p3, 201, 201, Some(1), 8.0);
    let opened = [p1.clone(), p2.clone()];
    let r2 = level_with(&p2, &opened);
    assert_eq!(leveled(&r2, 101).0, at("2026-01-06 08:00"));
    let r1 = level_with(&p1, &opened);
    assert_eq!(leveled(&r1, 1).0, at("2026-01-05 08:00"));
}

/// TF-043, item 19: the result is the same whichever project is listed
/// first, and each project keeps its own data date.
#[test]
fn the_order_projects_are_listed_in_doesnt_matter() {
    let (mut p1, mut p2) = two_projects();
    // Project 2's data date is Tuesday.
    p2.project.planned_start = Some(at("2026-01-06 08:00"));
    p2.project.data_date = p2.project.planned_start;
    crewed(&mut p1, 2, 8, 1.0);
    store(&mut p1);
    store(&mut p2);
    let forward = [p1.clone(), p2.clone()];
    let backward = [p2.clone(), p1.clone()];
    for s in [&p1, &p2] {
        assert_eq!(level_with(s, &forward), level_with(s, &backward));
    }
    // A1 and A2 have the earliest late start, Monday, and go first; A101
    // can't start before its project's Tuesday data date, and waits for A2.
    let r1 = level_with(&p1, &forward);
    let r2 = level_with(&p2, &forward);
    assert_eq!(leveled(&r1, 1).0, at("2026-01-05 08:00"));
    assert_eq!(leveled(&r1, 2).0, at("2026-01-06 08:00"));
    assert_eq!(leveled(&r2, 101).0, at("2026-01-07 08:00"));
    assert_eq!(
        r2.activities[&ActivityId(101)].values.early_start,
        Some(at("2026-01-06 08:00"))
    );
}

/// Two projects sharing resource R1, with a link from project 1's A1 to
/// project 2's A101, and their stored dates settled.
fn linked_projects() -> [Schedule; 2] {
    let mut p1 = project();
    resource(&mut p1, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut p1, 1, 8, 1.0);
    crewed(&mut p1, 2, 16, 1.0);
    store(&mut p1);
    let mut p2 = project_with_id(2);
    resource(&mut p2, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut p2, 101, 8);
    assign(&mut p2, 101, 101, Some(1), 8.0);
    cross_link(&mut p2, 1, (1, 1), 101);
    store_with(&mut p2, &[p1.clone()]);
    [p1, p2]
}

/// TF-043, item 19: leveling the projects opened together once gives each
/// project the result calculating it with the others does, with or without
/// their plain results given, in either order.
#[test]
fn leveling_once_gives_every_project_s_result() {
    let [p1, p2] = linked_projects();
    for leveling in [Leveling::ResourceLimited, Leveling::TimeLimited] {
        let forward = [p1.clone(), p2.clone()];
        let backward = [p2.clone(), p1.clone()];
        let each_alone = |s: &Schedule| {
            let options = ScheduleOptions {
                leveling,
                ..s.project.options.clone()
            };
            crate::schedule_with_projects(s, &options, &forward).unwrap()
        };
        let plain = |s: &Schedule| crate::schedule_with_projects(s, &s.project.options, &forward);
        let plains = [plain(&p1).unwrap(), plain(&p2).unwrap()];
        let expected = [each_alone(&p1), each_alone(&p2)];
        for all in [&forward, &backward] {
            let flip = all[0].project.id != p1.project.id;
            let none: Vec<OpenProject<'_>> = all
                .iter()
                .map(|s| OpenProject {
                    options: &s.project.options,
                    plain: None,
                })
                .collect();
            let given: Vec<OpenProject<'_>> = all
                .iter()
                .map(|s| OpenProject {
                    options: &s.project.options,
                    plain: Some(&plains[usize::from(s.project.id != p1.project.id)]),
                })
                .collect();
            for each in [none, given] {
                let mut results = crate::level_open_together(all, &each, leveling).unwrap();
                if flip {
                    results.reverse();
                }
                assert_eq!(results, expected, "{leveling:?}, flipped {flip}");
            }
        }
        // R1 delays work in both projects.
        for r in &expected {
            assert!(
                r.activities
                    .values()
                    .any(|a| a.leveled_start > a.values.early_start),
                "{leveling:?}"
            );
        }
    }
}

/// TF-043, item 19: leveling once refuses options missing for a project,
/// and a project given twice.
#[test]
fn leveling_once_refuses_a_mismatch() {
    fn open(s: &Schedule) -> OpenProject<'_> {
        OpenProject {
            options: &s.project.options,
            plain: None,
        }
    }
    let [p1, p2] = linked_projects();
    let all = [p1.clone(), p2.clone()];
    assert!(matches!(
        crate::level_open_together(&all, &[open(&p1)], Leveling::ResourceLimited),
        Err(EngineError::InvalidInput(_))
    ));
    let twice = [p1.clone(), p1.clone()];
    assert!(matches!(
        crate::level_open_together(&twice, &[open(&p1), open(&p1)], Leveling::ResourceLimited),
        Err(EngineError::InvalidInput(_))
    ));
}

/// TF-043, item 19: a loop of links between projects opened together is
/// refused, naming the loop.
#[test]
fn a_loop_between_projects_is_refused() {
    let (mut p1, mut p2) = two_projects();
    cross_link(&mut p2, 1, (1, 1), 101);
    cross_link(&mut p1, 2, (2, 101), 1);
    // Stored dates, as a file holds them, stand in for each other end.
    for s in [&mut p1, &mut p2] {
        for a in s.activities.values_mut() {
            a.stored.early_start = Some(at("2026-01-05 08:00"));
            a.stored.early_finish = Some(at("2026-01-05 16:00"));
        }
    }
    let all = [p1.clone(), p2.clone()];
    let mut options = p1.project.options.clone();
    options.leveling = Leveling::ResourceLimited;
    assert!(crate::schedule_with_projects(&p1, &p1.project.options, &all).is_ok());
    assert_eq!(
        crate::schedule_with_projects(&p1, &options, &all),
        Err(EngineError::Cycle(vec![
            ActivityId(101),
            ActivityId(1),
            ActivityId(101)
        ]))
    );
}

/// One activity of a random network: its hours, whether it uses the
/// resource, and links from earlier activities.
pub(super) type Spec = (i64, bool, Vec<(usize, u8, i64)>);

pub(super) fn any_network() -> impl Strategy<Value = Vec<Spec>> {
    proptest::collection::vec(
        (
            1_i64..24,
            any::<bool>(),
            proptest::collection::vec((0_usize..8, 0_u8..4, -8_i64..9), 0..3),
        ),
        2..8,
    )
}

fn kind(n: u8) -> RelationshipType {
    match n {
        0 => RelationshipType::FinishToStart,
        1 => RelationshipType::StartToStart,
        2 => RelationshipType::FinishToFinish,
        _ => RelationshipType::StartToFinish,
    }
}

/// A schedule of `network` on the five-day calendar, with resource 1
/// used at `tenths` of a unit an hour; finish-to-start links only if
/// `fs_only`.
pub(super) fn build(network: &[Spec], tenths: u32, fs_only: bool) -> Schedule {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    let mut next_link = 1;
    for (n, (hours, crewed_here, links)) in network.iter().enumerate() {
        let id = u64::try_from(n).unwrap() + 1;
        task(&mut s, id, *hours);
        if *crewed_here {
            #[allow(clippy::cast_precision_loss, reason = "small numbers")]
            assign(
                &mut s,
                id,
                id,
                Some(1),
                *hours as f64 * f64::from(tenths) / 10.0,
            );
        }
        for &(from, k, lag) in links {
            if from >= n {
                continue;
            }
            let pred = u64::try_from(from).unwrap() + 1;
            if s.relationships
                .values()
                .any(|r| r.predecessor.0 == pred && r.successor.0 == id)
            {
                continue;
            }
            let kind = if fs_only {
                RelationshipType::FinishToStart
            } else {
                kind(k)
            };
            link(&mut s, next_link, pred, id, kind, lag);
            next_link += 1;
        }
    }
    s
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// TF-043, items 7, 8 and 12: on random networks every leveled start is
    /// at or after its early start, every relationship holds on leveled
    /// dates, and no resource is over its limit on any day.
    #[test]
    fn leveled_dates_keep_logic_and_limits(
        network in any_network(),
        tenths in 3_u32..11,
    ) {
        let s = build(&network, tenths, false);
        let r = level(&s).unwrap();
        let five = WorkCalendar::new(&s.calendars[&FIVE_DAY]).unwrap();
        for (id, a) in &r.activities {
            prop_assert!(a.leveled_start.unwrap() >= a.values.early_start.unwrap(), "{id:?}");
        }
        for edge in s.relationships.values() {
            let pred = &r.activities[&edge.predecessor];
            let succ = &r.activities[&edge.successor];
            let (from, to) = match edge.kind {
                RelationshipType::FinishToStart => (pred.leveled_finish, succ.leveled_start),
                RelationshipType::StartToStart => (pred.leveled_start, succ.leveled_start),
                RelationshipType::FinishToFinish => (pred.leveled_finish, succ.leveled_finish),
                RelationshipType::StartToFinish => (pred.leveled_start, succ.leveled_finish),
            };
            let bound = five.add_work(from.unwrap(), edge.lag).unwrap();
            prop_assert!(
                five.work_between(bound, to.unwrap()) >= Minutes::ZERO,
                "{:?} broken: {:?} to {:?}", edge.id, bound, to
            );
        }
        let mut pool = Pool::new(&[&s]).unwrap();
        let mut profile = Profile::default();
        for (id, a) in &r.activities {
            let activity = &s.activities[id];
            let theirs: Vec<&Calendar> =
                resource_calendars(&s, activity, &pool).into_values().collect();
            let calendar =
                WorkCalendar::new(&leveling_calendar(&s.calendars[&activity.calendar], &theirs))
                    .unwrap();
            let start = a.leveled_start.unwrap();
            let finish = a.leveled_finish.unwrap().max(start);
            let units = demand(&uses(&s, activity), (start, finish), &calendar, s.project.data_date)
                .unwrap();
            profile.add(&units);
        }
        for (resource, day, units) in profile.days() {
            let limit = pool.limit(resource, day).unwrap();
            // Units summed in another order than placement's can differ in
            // the last bits, which decides a total of exactly half a
            // hundredth over the limit.
            prop_assert!(
                super::capacity::rounded(units - 1e-9) <= super::capacity::rounded(limit),
                "{resource:?} on {day}: {units} over {limit}"
            );
        }
    }

    /// TF-043, items 13 and 16: under `resource_limited`, every overload
    /// involves work leveling may not move.
    #[test]
    fn resource_limited_overloads_involve_work_that_may_not_move(
        network in any_network(),
        tenths in 3_u32..11,
        fixed in proptest::collection::vec(0_u8..3, 8),
        days in proptest::collection::vec(0_i32..4, 8),
    ) {
        let mut s = build(&network, tenths, false);
        for (n, (&how, &days)) in fixed.iter().zip(&days).enumerate().take(network.len()) {
            let id = ActivityId(u64::try_from(n).unwrap() + 1);
            let linked_in = s.relationships.values().any(|r| r.successor == id);
            let a = s.activities.get_mut(&id).unwrap();
            match how {
                1 if !linked_in => {
                    a.status = ActivityStatus::InProgress;
                    a.actual_start = Some(at("2026-01-02 08:00"));
                }
                2 => {
                    a.primary_constraint = Some(Constraint {
                        kind: ConstraintType::MandatoryStart,
                        date: day("2026-01-05")
                            .checked_add_days(days)
                            .and_then(|d| d.at(totalfloat_model::TimeOfDay::from_hm(8, 0).unwrap())),
                    });
                }
                _ => {}
            }
        }
        let r = level(&s).unwrap();
        for overload in &r.leveling.unwrap().overloads {
            prop_assert!(
                overload.activities.iter().any(|u| u.held.is_some()),
                "{overload:?}"
            );
            prop_assert!(overload.activities.iter().all(|u| u.held != Some(Held::LateStart)));
        }
    }

    /// TF-043, item 14: under `time_limited`, no leveled start is after the
    /// later of its late start and its earliest start.
    #[test]
    fn time_limited_starts_stay_within_their_late_start(
        network in any_network(),
        tenths in 3_u32..11,
    ) {
        let s = build(&network, tenths, true);
        let r = level_by(&s, Leveling::TimeLimited).unwrap();
        let five = WorkCalendar::new(&s.calendars[&FIVE_DAY]).unwrap();
        for (id, a) in &r.activities {
            // The earliest start from the leveled finishes of its
            // predecessors, on the predecessors' calendar, as the forward
            // pass reads finish-to-start links.
            let mut earliest = s.project.data_date.unwrap();
            for edge in s.relationships.values().filter(|e| e.successor == *id) {
                let pred = r.activities[&edge.predecessor].leveled_finish.unwrap();
                earliest = earliest.max(five.add_work(pred, edge.lag).unwrap());
            }
            let late = a.values.remaining_late_start.unwrap();
            let bound = five.next_work_instant(late.max(earliest)).unwrap();
            prop_assert!(a.leveled_start.unwrap() <= bound, "{id:?}");
        }
    }
}
