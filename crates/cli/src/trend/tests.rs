use super::*;
use totalfloat_model::ProjectId;

fn point(id: u64, label: &str, date: &str, finish: &str) -> Sample {
    let mut project = Project::new(ProjectId(id), label);
    project.data_date = Some(date.parse().unwrap());
    project.stored.scheduled_finish = Some(finish.parse().unwrap());
    let schedule = Schedule::new(project.clone());
    Sample {
        project,
        reading: Some(Reading::new(
            date,
            None,
            &schedule,
            Options {
                milestones: &[],
                near_critical: None,
            },
        )),
    }
}

#[test]
fn each_project_has_its_own_dates_and_keeps_its_name_match() {
    let snapshot = |samples| Snapshot {
        samples,
        ..Snapshot::default()
    };
    let report = read_files(vec![
        snapshot(vec![
            point(3, "Plant", "2026-02-01 08:00", "2026-02-15 17:00"),
            point(1, "Road", "2026-02-01 08:00", "2026-02-21 17:00"),
        ]),
        snapshot(vec![point(
            1,
            "Plant",
            "2026-01-01 08:00",
            "2026-02-10 17:00",
        )]),
    ]);
    assert_eq!(report.projects.len(), 2);
    let plant = &report.projects[0];
    assert_eq!(plant.code, "Plant");
    assert_eq!(plant.points.len(), 2);
    assert_eq!(plant.points[1].finish_moved_days, Some(5.0));
    let road = &report.projects[1];
    assert_eq!(road.code, "Road");
    assert_eq!(road.points.len(), 1);
    assert_eq!(road.points[0].finish_moved_days, None);
}

#[test]
fn equal_project_dates_keep_argument_order_when_other_projects_differ() {
    let first = Snapshot {
        samples: vec![
            point(1, "Plant", "2026-02-01 08:00", "2026-02-20 17:00"),
            point(2, "Road", "2026-01-22 08:00", "2026-02-21 17:00"),
        ],
        ..Snapshot::default()
    };
    let second = Snapshot {
        samples: vec![
            point(1, "Plant", "2026-02-01 08:00", "2026-02-25 17:00"),
            point(2, "Road", "2026-01-20 08:00", "2026-02-22 17:00"),
        ],
        ..Snapshot::default()
    };
    let report = read_files(vec![first, second]);
    assert_eq!(report.projects[0].points[1].finish_moved_days, Some(5.0));
    assert_eq!(report.projects[1].points[1].finish_moved_days, Some(-1.0));
}

#[test]
fn a_single_project_rename_uses_only_the_preceding_point() {
    let snapshot = |samples| Snapshot {
        samples,
        ..Snapshot::default()
    };
    let a = point(1, "Plant", "2026-01-01 08:00", "2026-04-01 17:00");
    let b = point(2, "Road", "2026-01-01 08:00", "2026-04-01 17:00");
    let b_again = point(2, "Road", "2026-02-01 08:00", "2026-04-02 17:00");
    let renamed = point(3, "Highway", "2026-03-01 08:00", "2026-04-03 17:00");
    let reappeared = point(1, "Plant", "2026-04-01 08:00", "2026-04-05 17:00");
    let report = read_files(vec![
        snapshot(vec![a, b]),
        snapshot(vec![b_again]),
        snapshot(vec![renamed]),
        snapshot(vec![reappeared]),
    ]);
    assert_eq!(report.projects.len(), 2);
    assert_eq!(report.projects[0].points.len(), 2);
    assert_eq!(report.projects[1].code, "Highway");
    assert_eq!(report.projects[1].points.len(), 3);
}

#[test]
fn a_reused_internal_id_pairs_with_its_latest_project() {
    let snapshot = |samples| Snapshot {
        samples,
        ..Snapshot::default()
    };
    let plant = point(1, "Plant", "2026-01-01 08:00", "2026-04-01 17:00");
    let road = point(2, "Road", "2026-01-01 08:00", "2026-04-01 17:00");
    let new_id = point(1, "Road", "2026-02-01 08:00", "2026-04-02 17:00");
    let renamed = point(1, "Highway", "2026-03-01 08:00", "2026-04-03 17:00");
    let report = read_files(vec![
        snapshot(vec![plant, road]),
        snapshot(vec![new_id]),
        snapshot(vec![renamed]),
    ]);
    assert_eq!(report.projects[0].code, "Plant");
    assert_eq!(report.projects[0].points.len(), 1);
    assert_eq!(report.projects[1].code, "Highway");
    assert_eq!(report.projects[1].points.len(), 3);
}

#[test]
fn an_incomplete_project_keeps_its_identity_without_metrics() {
    let snapshot = |samples| Snapshot {
        samples,
        ..Snapshot::default()
    };
    let a = point(1, "Plant", "2026-01-01 08:00", "2026-04-01 17:00");
    let mut b = point(2, "Road", "2026-01-01 08:00", "2026-04-01 17:00");
    b.reading = None;
    let later = point(2, "Road", "2026-02-01 08:00", "2026-04-02 17:00");
    let report = read_files(vec![snapshot(vec![a, b]), snapshot(vec![later])]);
    assert_eq!(report.projects.len(), 2);
    assert_eq!(report.projects[0].code, "Plant");
    assert_eq!(report.projects[1].code, "Road");
    assert_eq!(report.projects[1].points.len(), 1);
    assert_eq!(report.projects[1].points[0].finish_moved_days, None);
}

#[test]
fn the_latest_incomplete_observation_supersedes_an_older_reading() {
    let mut series = Series::default();
    let early = point(1, "Plant", "2026-01-01 08:00", "2026-04-01 17:00");
    let old = point(1, "Plant", "2026-02-01 08:00", "2026-04-02 17:00");
    let mut later = point(1, "Plant", "2026-02-01 08:00", "2026-04-03 17:00");
    later.reading = None;
    for sample in [early, old, later] {
        series.push(Snapshot {
            samples: vec![sample],
            ..Snapshot::default()
        });
    }
    let report = series.finish(true);
    assert_eq!(report.projects[0].points.len(), 1);
    assert_eq!(
        report.projects[0].points[0].data_date.as_deref(),
        Some("2026-01-01 08:00")
    );
}

#[test]
fn a_superseded_snapshot_has_no_say_in_the_milestone_warning() {
    // History: a commit holds M1 as a milestone, then a newer commit at the
    // same data date deletes it. The report keeps only the newer one.
    let codes = ["M1".to_owned()];
    let sample = |with_m1: bool| {
        let mut project = Project::new(ProjectId(1), "Plant");
        project.data_date = Some("2026-02-01 08:00".parse().unwrap());
        project.stored.scheduled_finish = Some("2026-04-01 17:00".parse().unwrap());
        let mut schedule = Schedule::new(project.clone());
        if with_m1 {
            let mut m1 = totalfloat_model::Activity::new(
                totalfloat_model::ActivityId(1),
                ProjectId(1),
                totalfloat_model::WbsId(1),
                totalfloat_model::CalendarId(1),
                "M1",
                "Handover",
            );
            m1.activity_type = ActivityType::FinishMilestone;
            schedule.activities.insert(m1.id, m1);
        }
        Sample {
            project,
            reading: Some(Reading::new(
                "commit",
                None,
                &schedule,
                Options {
                    milestones: &codes,
                    near_critical: None,
                },
            )),
        }
    };
    let mut series = Series::default();
    for with_m1 in [true, false] {
        series.push(Snapshot {
            samples: vec![sample(with_m1)],
            ..Snapshot::default()
        });
    }
    let report = series.finish(true);
    assert_eq!(report.projects[0].points.len(), 1);
    assert_eq!(
        report.warnings,
        ["Milestone M1: no point has an activity M1"]
    );
}

#[test]
fn the_published_schema_matches_the_report() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/schemas");
    let path = root.join("trend-1.schema.json");
    let mut schema = serde_json::to_value(schemars::schema_for!(Report)).unwrap();
    schema["$id"] = json!(SCHEMA);
    schema["title"] = json!(SCHEMA);
    let contents = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    if std::env::var_os("TOTALFLOAT_WRITE_SCHEMAS").is_some() {
        std::fs::write(&path, &contents).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), contents);
}
