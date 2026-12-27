//! On every corpus file: each activity's critical path drag is between zero
//! and its remaining duration, zero off the longest path, and absent for
//! finished work and spans (docs/rules/TF-046-critical-path-drag.md).
//! Counts only, never content. Skips when `TOTALFLOAT_CORPUS` is unset.

#![allow(clippy::unwrap_used, reason = "test")]

use std::path::Path;

use totalfloat_engine::{drag, schedule_with_projects};
use totalfloat_model::{ActivityStatus, ActivityType, Minutes, Schedule};

#[derive(Default, Debug)]
struct Counts {
    projects: usize,
    refused: usize,
    activities: usize,
    on_path: usize,
    with_drag: usize,
    whole_duration: usize,
}

fn try_project(index: usize, all: &[Schedule], at: usize, counts: &mut Counts) {
    let schedule = &all[at];
    let options = &schedule.project.options;
    let plain = totalfloat_model::ScheduleOptions {
        leveling: totalfloat_model::Leveling::Off,
        ..options.clone()
    };
    let Ok(result) = schedule_with_projects(schedule, &plain, all) else {
        counts.refused += 1;
        return;
    };
    let drags = drag(schedule, options, all).unwrap_or_else(|e| {
        panic!("file {index}, project {at}: the project calculates but drag fails: {e}")
    });
    counts.projects += 1;
    for (id, activity) in &schedule.activities {
        counts.activities += 1;
        let value = drags[id];
        let span = matches!(
            activity.activity_type,
            ActivityType::LevelOfEffort | ActivityType::WbsSummary
        );
        if activity.status == ActivityStatus::Completed || span {
            assert_eq!(value, None, "file {index}, project {at}");
            continue;
        }
        let value = value.unwrap();
        assert!(
            value >= Minutes::ZERO && value <= activity.remaining_duration.max(Minutes::ZERO),
            "file {index}, project {at}"
        );
        if result.activities[id].values.on_longest_path == Some(true) {
            counts.on_path += 1;
        } else {
            assert_eq!(value, Minutes::ZERO, "file {index}, project {at}");
        }
        if value > Minutes::ZERO {
            counts.with_drag += 1;
            if value == activity.remaining_duration {
                counts.whole_duration += 1;
            }
        }
    }
}

#[test]
fn drag_stays_within_the_remaining_duration_on_every_corpus_file() {
    let Some(root) = std::env::var_os("TOTALFLOAT_CORPUS") else {
        eprintln!("TOTALFLOAT_CORPUS unset; skipping the drag corpus test");
        return;
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(Path::new(&root).join("files")).unwrap() {
        for file in std::fs::read_dir(entry.unwrap().path()).unwrap() {
            files.push(file.unwrap().path());
        }
    }
    files.sort();
    let mut counts = Counts::default();
    for (index, file) in files.iter().enumerate() {
        let Ok(raw) = totalfloat_xer::raw::read(std::fs::read(file).unwrap()) else {
            continue;
        };
        let schedules = totalfloat_xer::to_model(&raw).0;
        for at in 0..schedules.len() {
            try_project(index, &schedules, at, &mut counts);
        }
    }
    eprintln!("drag: {counts:?}");
    assert!(
        counts.projects > 0,
        "the corpus has projects that calculate"
    );
    assert!(counts.with_drag > 0, "some activities hold the finish back");
}
