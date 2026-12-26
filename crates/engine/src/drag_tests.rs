//! Tests for critical path drag, from `docs/rules/TF-046-critical-path-drag.md`.
use super::*;
use std::collections::BTreeMap;
use totalfloat_model::*;

fn at(text: &str) -> DateTime {
    text.parse().unwrap()
}

/// A calendar working `start` to `finish` minutes on `days` (0 is Monday).
fn calendar(id: u64, days: &[usize], start: u16, finish: u16) -> Calendar {
    Calendar {
        id: CalendarId(id),
        name: format!("Authored calendar {id}"),
        kind: CalendarType::Global,
        project: None,
        base: None,
        is_default: false,
        hours_per_period: HoursPerPeriod::default(),
        work_week: WorkWeek(std::array::from_fn(|i| {
            if days.contains(&i) {
                vec![
                    WorkInterval::new(
                        TimeOfDay::from_minutes(start).unwrap(),
                        TimeOfDay::from_minutes(finish).unwrap(),
                    )
                    .unwrap(),
                ]
            } else {
                vec![]
            }
        })),
        exceptions: BTreeMap::new(),
        source: None,
    }
}

/// Activities 1, 2, … with these durations in minutes, on a calendar that
/// works every minute, from Monday 2026-01-05 08:00. Calendar 2 works
/// weekdays 08:00 to 16:00.
fn network(durations: &[i64]) -> Schedule {
    let mut project = Project::new(ProjectId(1), "AUTHORED");
    project.planned_start = Some(at("2026-01-05 08:00"));
    project.data_date = project.planned_start;
    project.default_calendar = Some(CalendarId(1));
    let mut s = Schedule::new(project);
    s.calendars
        .insert(CalendarId(1), calendar(1, &[0, 1, 2, 3, 4, 5, 6], 0, 1440));
    s.calendars
        .insert(CalendarId(2), calendar(2, &[0, 1, 2, 3, 4], 480, 960));
    for (i, d) in durations.iter().enumerate() {
        let id = ActivityId(u64::try_from(i).unwrap() + 1);
        let mut a = Activity::new(
            id,
            ProjectId(1),
            WbsId(1),
            CalendarId(1),
            format!("A{}", id.0),
            "Authored task",
        );
        a.remaining_duration = Minutes(*d);
        a.original_duration = Minutes(*d);
        s.activities.insert(id, a);
    }
    s
}

fn edge(s: &mut Schedule, id: u64, a: u64, b: u64, kind: RelationshipType, lag: i64) {
    s.relationships.insert(
        RelationshipId(id),
        Relationship {
            id: RelationshipId(id),
            predecessor: ActivityId(a),
            successor: ActivityId(b),
            predecessor_project: s.project.id,
            successor_project: s.project.id,
            kind,
            lag: Minutes(lag),
            source: None,
        },
    );
}

fn drags(s: &Schedule) -> BTreeMap<u64, Option<i64>> {
    drag(s, &s.project.options, &[])
        .unwrap()
        .into_iter()
        .map(|(id, d)| (id.0, d.map(|m| m.0)))
        .collect()
}

#[test]
fn drag_is_the_least_of_the_duration_and_the_parallel_float() {
    // TF-046, items 2, 4 and 7. A (600) and B (450) both lead to C (100), and
    // a finish milestone D follows C. B has 150 minutes of float, so taking A
    // away gains only 150; nothing runs beside C, so C's drag is its
    // duration. B is off the longest path, and the milestone takes no time.
    let mut s = network(&[600, 450, 100, 0]);
    s.activities.get_mut(&ActivityId(4)).unwrap().activity_type = ActivityType::FinishMilestone;
    edge(&mut s, 1, 1, 3, RelationshipType::FinishToStart, 0);
    edge(&mut s, 2, 2, 3, RelationshipType::FinishToStart, 0);
    edge(&mut s, 3, 3, 4, RelationshipType::FinishToStart, 0);
    assert_eq!(
        drags(&s),
        BTreeMap::from([(1, Some(150)), (2, Some(0)), (3, Some(100)), (4, Some(0))])
    );
    let one = |id| drag_of(&s, &s.project.options, &[], ActivityId(id)).unwrap();
    assert_eq!(one(1), Some(Minutes(150)));
    assert_eq!(one(9), None);
}

#[test]
fn where_two_paths_tie_neither_has_drag() {
    // TF-046, item 7. A and B (600 each) both lead to C (100): taking either
    // away leaves the other holding C's start, so only C has drag.
    let mut s = network(&[600, 600, 100]);
    edge(&mut s, 1, 1, 3, RelationshipType::FinishToStart, 0);
    edge(&mut s, 2, 2, 3, RelationshipType::FinishToStart, 0);
    assert_eq!(
        drags(&s),
        BTreeMap::from([(1, Some(0)), (2, Some(0)), (3, Some(100))])
    );
}

#[test]
fn drag_counts_only_what_the_finish_gains_through_start_and_finish_links() {
    // TF-046, items 2 and 8. A (1200) drives C (600); B (300) starts 600
    // after A starts and also leads to C. Without A's work, B still can't
    // finish before 900, so the finish comes 300 earlier: A's drag is 300.
    let mut s = network(&[1200, 300, 600]);
    edge(&mut s, 1, 1, 3, RelationshipType::FinishToStart, 0);
    edge(&mut s, 2, 1, 2, RelationshipType::StartToStart, 600);
    edge(&mut s, 3, 2, 3, RelationshipType::FinishToStart, 0);
    assert_eq!(drags(&s)[&1], Some(300));

    // E (1800) holds F's (600) finish back through a finish-to-finish link.
    // Without E's work F finishes at 600, so E's drag is 1200 of its 1800.
    let mut s = network(&[1800, 600]);
    edge(&mut s, 1, 1, 2, RelationshipType::FinishToFinish, 0);
    assert_eq!(drags(&s), BTreeMap::from([(1, Some(1200)), (2, Some(0))]));
}

#[test]
fn drag_is_working_time_on_the_activitys_calendar() {
    // TF-046, item 2. A works five 8-hour weekdays and B one more day, both on
    // calendar 2. Without A the finish comes a week earlier on the clock, and
    // 40 working hours earlier on A's calendar.
    let mut s = network(&[2400, 480]);
    for a in s.activities.values_mut() {
        a.calendar = CalendarId(2);
    }
    edge(&mut s, 1, 1, 2, RelationshipType::FinishToStart, 0);
    assert_eq!(drags(&s), BTreeMap::from([(1, Some(2400)), (2, Some(480))]));
}

#[test]
fn drag_is_never_more_than_the_remaining_duration() {
    // TF-046, item 3. A takes an hour on the every-minute calendar, and B,
    // on weekday hours, then runs into Tuesday. Without A, B finishes on
    // Monday at 16:00: 17 hours earlier on A's calendar, capped at A's hour.
    let mut s = network(&[60, 480]);
    s.activities.get_mut(&ActivityId(2)).unwrap().calendar = CalendarId(2);
    edge(&mut s, 1, 1, 2, RelationshipType::FinishToStart, 0);
    assert_eq!(drags(&s)[&1], Some(60));
}

#[test]
fn finished_work_and_spans_have_no_drag() {
    // TF-046, item 5.
    let mut s = network(&[60]);
    let a = s.activities.get_mut(&ActivityId(1)).unwrap();
    assert!(matches!(drag::measured(a, true), drag::Measure::Calculate));
    a.activity_type = ActivityType::LevelOfEffort;
    assert!(matches!(drag::measured(a, true), drag::Measure::None));
    a.activity_type = ActivityType::WbsSummary;
    assert!(matches!(drag::measured(a, true), drag::Measure::None));
    a.activity_type = ActivityType::TaskDependent;
    a.status = ActivityStatus::Completed;
    assert!(matches!(drag::measured(a, true), drag::Measure::None));
    a.status = ActivityStatus::InProgress;
    a.remaining_duration = Minutes::ZERO;
    assert!(matches!(drag::measured(a, true), drag::Measure::Zero));
}

#[test]
fn drag_ignores_leveling() {
    // TF-046, item 6: the same drags with time-limited leveling asked for.
    let mut s = network(&[600, 450, 100]);
    edge(&mut s, 1, 1, 3, RelationshipType::FinishToStart, 0);
    edge(&mut s, 2, 2, 3, RelationshipType::FinishToStart, 0);
    let plain = drags(&s);
    s.project.options.leveling = Leveling::TimeLimited;
    assert_eq!(drags(&s), plain);
}
