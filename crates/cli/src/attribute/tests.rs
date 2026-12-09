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
    let attribution = compare(&before, &after, &["M".to_owned()], Options::default()).unwrap();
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
        let attribution = compare(&before, &after, &["M".to_owned()], Options::default()).unwrap();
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
    let attribution = compare(&before, &after, &[], Options::default()).unwrap();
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
    let refusal = compare(&before, &after, &[], Options::default()).unwrap_err();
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

fn ranking(after: &Schedule, before: &Schedule, options: Options) -> serde_json::Value {
    let report = compare(before, after, &["M".to_owned()], options).unwrap();
    serde_json::to_value(report).unwrap()
}

fn remaining(schedule: &mut Schedule, id: u64, duration: i64) {
    let activity = schedule.activities.get_mut(&ActivityId(id)).unwrap();
    activity.status = ActivityStatus::InProgress;
    activity.actual_start = schedule.project.data_date;
    activity.remaining_duration = Minutes::new(duration);
}

#[test]
fn rank_measures_driving_and_non_driving_progress() {
    // TF-044 items 7–9: the second update leaves the project finish in place.
    let mut before = example();
    remaining(&mut before, 2, 480);
    let mut after = before.clone();
    remaining(&mut after, 1, 2400);
    remaining(&mut after, 2, 960);

    let report = ranking(
        &after,
        &before,
        Options {
            rank: true,
            ..Options::default()
        },
    );
    let step = &report["steps"][0];
    let shown = &step["ranking"]["shown"];
    assert_eq!(step["finish"]["moved_hours"], 16.0);
    assert_eq!(step["ranking"]["measured"], 2);
    assert_eq!(shown[0]["subject"]["activity"], "A");
    assert_eq!(shown[0]["finish_hours"], 16.0);
    assert_eq!(shown[0]["milestones"][0]["moved_hours"], 0.0);
    assert_eq!(shown[1]["subject"]["activity"], "B");
    assert_eq!(shown[1]["finish_hours"], 0.0);
    assert_eq!(shown[1]["milestones"][0]["moved_hours"], 8.0);
}

#[test]
fn rank_reports_each_parallel_driver_with_zero_withheld_effect() {
    // TF-044 item 9: one driver can keep the same finish when the other is withheld.
    let mut before = example();
    remaining(&mut before, 2, 1440);
    let mut after = before.clone();
    remaining(&mut after, 1, 2400);
    remaining(&mut after, 2, 2400);

    let options = Options {
        rank: true,
        ..Options::default()
    };
    let first = ranking(&after, &before, options);
    let second = ranking(&after, &before, options);
    assert_eq!(
        serde_json::to_vec(&first).unwrap(),
        serde_json::to_vec(&second).unwrap()
    );
    let step = &first["steps"][0];
    assert_eq!(step["finish"]["moved_hours"], 16.0);
    assert_eq!(step["ranking"]["measured"], 2);
    assert!(
        step["ranking"]["note"]
            .as_str()
            .unwrap()
            .contains("overlap")
    );
    let shown = &step["ranking"]["shown"];
    assert_eq!(shown[0]["subject"]["activity"], "A");
    assert_eq!(shown[0]["finish_hours"], 0.0);
    assert_eq!(shown[1]["subject"]["activity"], "B");
    assert_eq!(shown[1]["finish_hours"], 0.0);
}

#[test]
fn rank_withholds_relationships_when_the_subject_adds_an_activity() {
    // TF-044 item 8: removing an activity from a trial also removes its new link.
    let before = example();
    let mut after = before.clone();
    let mut activity = Activity::new(
        ActivityId(4),
        after.project.id,
        WbsId(1),
        CalendarId(1),
        "C",
        "C",
    );
    activity.original_duration = Minutes::new(480);
    activity.remaining_duration = activity.original_duration;
    after.activities.insert(activity.id, activity);
    link(&mut after, 2, 1, 4);

    let report = ranking(
        &after,
        &before,
        Options {
            rank: true,
            ..Options::default()
        },
    );
    let step = &report["steps"][2];
    assert_eq!(step["finish"]["moved_hours"], 8.0);
    let shown = step["ranking"]["shown"].as_array().unwrap();
    assert_eq!(shown.len(), 2);
    assert!(shown.iter().all(|item| item.get("refusal").is_none()));
    assert_eq!(shown[0]["subject"]["predecessor"], "A");
    assert_eq!(shown[0]["subject"]["successor"], "C");
    assert_eq!(shown[0]["finish_hours"], 8.0);
    assert_eq!(shown[1]["subject"]["activity"], "C");
    assert_eq!(shown[1]["finish_hours"], 8.0);
}

#[test]
fn rank_caps_measurements_by_float_then_activity_code() {
    // TF-044 item 10: two paths tie for the least float and the third is shorter.
    let mut before = example();
    let mut activity = Activity::new(
        ActivityId(4),
        before.project.id,
        WbsId(1),
        CalendarId(1),
        "0",
        "Shorter",
    );
    activity.original_duration = Minutes::new(480);
    before.activities.insert(activity.id, activity);
    remaining(&mut before, 2, 1440);
    remaining(&mut before, 4, 480);

    let mut after = before.clone();
    remaining(&mut after, 1, 2400);
    remaining(&mut after, 2, 2400);
    remaining(&mut after, 4, 960);

    let mut options = Options {
        rank: true,
        measure: Some(1),
        ..Options::default()
    };
    let report = ranking(&after, &before, options);
    let ranked = &report["steps"][0]["ranking"];
    assert_eq!(ranked["measured"], 1);
    assert_eq!(ranked["unmeasured"], 2);
    assert_eq!(ranked["shown"][0]["subject"]["activity"], "A");

    options.measure = Some(0);
    options.top = Some(2);
    let report = ranking(&after, &before, options);
    let ranked = &report["steps"][0]["ranking"];
    assert_eq!(ranked["measured"], 3);
    assert_eq!(ranked["unmeasured"], 0);
    assert_eq!(ranked["shown"].as_array().unwrap().len(), 2);
}

#[test]
fn rank_shows_a_refused_trial_beside_available_effects() {
    // TF-044 item 9: the editor refuses a link when the trial retains its reverse.
    let before = example();
    let mut after = before.clone();
    after.relationships.clear();
    link(&mut after, 2, 3, 2);
    let report = ranking(
        &after,
        &before,
        Options {
            rank: true,
            ..Options::default()
        },
    );
    let shown = &report["steps"][3]["ranking"]["shown"];
    assert!(shown[0]["refusal"].is_null());
    assert_eq!(shown[1]["subject"]["predecessor"], "B");
    assert!(
        shown[1]["refusal"]
            .as_str()
            .unwrap()
            .contains("(circular-logic)")
    );
    assert!(shown[1]["finish_hours"].is_null());
    assert!(shown[1]["milestones"][0]["moved_hours"].is_null());
}

#[test]
fn ranked_text_lines_values_up_under_their_headings() {
    // #115: values of different widths, a negative one among them.
    let mut before = example();
    remaining(&mut before, 2, 9600);
    let mut after = before.clone();
    remaining(&mut after, 1, 2400);
    remaining(&mut after, 2, 480);
    let project = compare(
        &before,
        &after,
        &["M".to_owned()],
        Options {
            rank: true,
            ..Options::default()
        },
    )
    .unwrap();
    let report = Report {
        schema: SCHEMA,
        projects: vec![project],
        unmatched_from: Vec::new(),
        unmatched_to: Vec::new(),
    };
    insta::assert_snapshot!(text(&report));
}
