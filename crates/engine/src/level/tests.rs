//! Tests for serial placement (`docs/rules/TF-043-resource-leveling.md`).
//! Monday 2026-01-05 08:00 is the data date; the five-day calendar works
//! 08:00 to 16:00, and each resource has a limit of one unit an hour unless
//! a test says otherwise.

use super::capacity::{Pool, Profile, demand, leveling_calendar, resource_calendars, uses};
use super::fixture::*;
use crate::{CalendarWarning, EngineError, ScheduleResult, schedule};
use proptest::prelude::*;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    ActivityId, ActivityStatus, ActivityType, Calendar, CalendarId, Constraint, ConstraintType,
    DateTime, Leveling, Minutes, RelationshipType, ResourceId, Schedule,
};

fn level(s: &Schedule) -> Result<ScheduleResult, EngineError> {
    let mut options = s.project.options.clone();
    options.leveling = Leveling::ResourceLimited;
    schedule(s, &options)
}

fn leveled(r: &ScheduleResult, id: u64) -> (DateTime, DateTime) {
    let a = &r.activities[&ActivityId(id)];
    (a.leveled_start.unwrap(), a.leveled_finish.unwrap())
}

fn dates(start: &str, finish: &str) -> (DateTime, DateTime) {
    (at(start), at(finish))
}

/// A task of `hours` on resource 1 at `per_hour` units an hour.
fn crewed(s: &mut Schedule, id: u64, hours: i64, per_hour: f64) {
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

/// TF-043: time-limited leveling, and leveling several projects, aren't
/// implemented yet.
#[test]
fn unimplemented_leveling_is_refused() {
    let s = project();
    let mut options = s.project.options.clone();
    options.leveling = Leveling::TimeLimited;
    assert!(matches!(
        schedule(&s, &options),
        Err(EngineError::Unsupported(_))
    ));
    options.leveling = Leveling::ResourceLimited;
    let other = project_with_id(2);
    assert!(matches!(
        crate::schedule_with_projects(&s, &options, &[s.clone(), other]),
        Err(EngineError::Unsupported(_))
    ));
}

/// TF-043: leveling one of several projects open together is refused until
/// it levels them as one network, even when only their finish is given.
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

/// One activity of a random network: its hours, whether it uses the
/// resource, and links from earlier activities.
type Spec = (i64, bool, Vec<(usize, u8, i64)>);

fn any_network() -> impl Strategy<Value = Vec<Spec>> {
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
        let mut s = project();
        resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
        let mut next_link = 1;
        for (n, (hours, crewed_here, links)) in network.iter().enumerate() {
            let id = u64::try_from(n).unwrap() + 1;
            task(&mut s, id, *hours);
            if *crewed_here {
                #[allow(clippy::cast_precision_loss, reason = "small numbers")]
                assign(&mut s, id, id, Some(1), *hours as f64 * f64::from(tenths) / 10.0);
            }
            for &(from, k, lag) in links {
                if from >= n {
                    continue;
                }
                let pred = u64::try_from(from).unwrap() + 1;
                if s.relationships.values().any(|r| r.predecessor.0 == pred && r.successor.0 == id) {
                    continue;
                }
                link(&mut s, next_link, pred, id, kind(k), lag);
                next_link += 1;
            }
        }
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
}
