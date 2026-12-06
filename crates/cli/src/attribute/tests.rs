#![allow(clippy::unwrap_used, reason = "test fixtures and assertions")]

use std::collections::BTreeMap;

use super::*;
use proptest::prelude::*;
use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, Calendar, CalendarId, CalendarType,
    EarnedValue, HoursPerPeriod, Minutes, Project, ProjectId, Relationship, RelationshipId,
    RelationshipType, TimeOfDay, Wbs, WbsId, Weekday, WorkInterval, WorkWeek,
};

fn example() -> Schedule {
    let project_id = ProjectId(1);
    let mut project = Project::new(project_id, "Plant");
    project.data_date = Some("2026-01-05 08:00".parse().unwrap());
    project.default_calendar = Some(CalendarId(1));
    let mut schedule = Schedule::new(project);
    let hours = |start, end| {
        WorkInterval::new(
            TimeOfDay::from_hm(start, 0).unwrap(),
            TimeOfDay::from_hm(end, 0).unwrap(),
        )
        .unwrap()
    };
    let mut calendar = Calendar {
        id: CalendarId(1),
        name: "Weekdays".to_owned(),
        kind: CalendarType::Project,
        project: Some(project_id),
        base: None,
        is_default: true,
        hours_per_period: HoursPerPeriod::default(),
        work_week: WorkWeek::default(),
        exceptions: BTreeMap::new(),
        source: None,
    };
    for day in [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ] {
        calendar
            .work_week
            .day_mut(day)
            .extend([hours(8, 12), hours(13, 17)]);
    }
    schedule.calendars.insert(calendar.id, calendar);
    let wbs = WbsId(1);
    schedule.wbs.insert(
        wbs,
        Wbs {
            id: wbs,
            project: project_id,
            parent: None,
            code: "Plant".to_owned(),
            name: "Plant".to_owned(),
            sequence: 0,
            is_project_node: true,
            earned_value: EarnedValue::default(),
            obs: None,
            notes: BTreeMap::new(),
            udfs: BTreeMap::new(),
            source: None,
        },
    );
    for (id, code) in [(1, "A"), (2, "B"), (3, "M")] {
        let mut activity =
            Activity::new(ActivityId(id), project_id, wbs, CalendarId(1), code, code);
        match code {
            "A" => {
                activity.actual_start = Some("2026-01-02 08:00".parse().unwrap());
                activity.status = ActivityStatus::InProgress;
            }
            "M" => activity.activity_type = ActivityType::FinishMilestone,
            _ => {}
        }
        if code != "M" {
            activity.original_duration = Minutes::new(1440);
            activity.remaining_duration = Minutes::new(1440);
        }
        schedule.activities.insert(activity.id, activity);
    }
    link(&mut schedule, 1, 2, 3);
    schedule
}

fn link(schedule: &mut Schedule, id: u64, from: u64, to: u64) {
    let project = schedule.project.id;
    schedule.relationships.insert(
        RelationshipId(id),
        Relationship {
            id: RelationshipId(id),
            predecessor: ActivityId(from),
            successor: ActivityId(to),
            predecessor_project: project,
            successor_project: project,
            kind: RelationshipType::FinishToStart,
            lag: Minutes::ZERO,
            source: None,
        },
    );
}

fn changed(before: &Schedule, added_progress: i64, b_duration: i64) -> Schedule {
    let mut after = before.clone();
    let a = after.activities.get_mut(&ActivityId(1)).unwrap();
    a.remaining_duration = Minutes::new(1440 + added_progress);
    a.physical_percent_complete = Some(25.0);
    let b = after.activities.get_mut(&ActivityId(2)).unwrap();
    b.original_duration = Minutes::new(b_duration);
    b.remaining_duration = Minutes::new(b_duration);
    link(&mut after, 2, 1, 2);
    after
}

#[test]
fn progress_and_new_logic_move_finish_in_separate_steps() {
    // TF-044 items 2 and 4.
    let before = example();
    let after = changed(&before, 960, 1440);
    let attribution = compare(&before, &after, &["M".to_owned()]).unwrap();
    let effects: Vec<_> = attribution
        .steps
        .iter()
        .map(|step| step.finish.moved_hours)
        .collect();
    assert_eq!(
        effects,
        [
            Some(16.0),
            Some(0.0),
            Some(0.0),
            Some(24.0),
            Some(0.0),
            Some(0.0),
            Some(0.0)
        ]
    );
    assert_eq!(attribution.finish.total_hours, Some(40.0));
    assert_eq!(attribution.finish.residual_hours, Some(0.0));
}

proptest! {
    #[test]
    fn step_effects_add_to_the_replayed_movement(
        added_progress in 1i64..3600,
        b_duration in 60i64..3600,
    ) {
        // TF-044 item 4: the fixed basis telescopes for both kinds of date.
        let before = example();
        let after = changed(&before, added_progress, b_duration);
        let attribution = compare(&before, &after, &["M".to_owned()]).unwrap();
        let finish: f64 = attribution.steps.iter().map(|s| s.finish.moved_hours.unwrap()).sum();
        let milestone: f64 = attribution.steps.iter().map(|s| s.milestones[0].date.moved_hours.unwrap()).sum();
        prop_assert!((finish - attribution.finish.total_hours.unwrap()).abs() < 1e-10);
        prop_assert!((milestone - attribution.milestones[0].date.total_hours.unwrap()).abs() < 1e-10);
    }
}

#[test]
fn unavailable_calendar_has_a_residual() {
    // TF-044 item 6: a later-only global calendar is outside command export.
    let before = example();
    let mut after = before.clone();
    let mut calendar = before.calendars[&CalendarId(1)].clone();
    calendar.id = CalendarId(2);
    calendar.name = "Mornings".to_owned();
    calendar.kind = CalendarType::Global;
    calendar.project = None;
    for shifts in &mut calendar.work_week.0 {
        shifts.truncate(1);
    }
    after.calendars.insert(calendar.id, calendar);
    after.activities.get_mut(&ActivityId(1)).unwrap().calendar = CalendarId(2);
    let attribution = compare(&before, &after, &[]).unwrap();
    assert!(
        attribution
            .finish
            .residual_hours
            .is_some_and(|hours| hours > 0.0)
    );
    let omissions = serde_json::to_value(&attribution.not_carried).unwrap();
    assert!(
        omissions
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == "Mornings")
    );
}

#[test]
fn refuses_the_step_that_introduces_a_loop() {
    // TF-044 item 3: adding a route can create a loop until the logic step.
    let before = example();
    let mut after = before.clone();
    let activity = Activity::new(
        ActivityId(4),
        after.project.id,
        WbsId(1),
        CalendarId(1),
        "C",
        "C",
    );
    after.activities.insert(activity.id, activity);
    after.relationships.clear();
    link(&mut after, 2, 3, 4);
    link(&mut after, 3, 4, 2);
    let refusal = compare(&before, &after, &[]).unwrap_err();
    assert_eq!(refusal.code, "attribution-refused");
    assert!(
        refusal.message.contains("activities:"),
        "{}",
        refusal.message
    );
}

#[test]
fn the_published_schema_matches_the_report() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/schemas");
    let path = root.join("attribution-1.schema.json");
    let mut schema = serde_json::to_value(schemars::schema_for!(Report)).unwrap();
    schema["$id"] = serde_json::json!(SCHEMA);
    schema["title"] = serde_json::json!(SCHEMA);
    let contents = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    if std::env::var_os("TOTALFLOAT_WRITE_SCHEMAS").is_some() {
        std::fs::write(&path, &contents).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), contents);
}
