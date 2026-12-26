//! On every corpus file: where a project links to no other and measures float
//! from its own finish, the calculation an edit makes of it (each project on
//! its own, as `schedule::settle` calculates it) gives the same quality checks
//! as `assess` calculating it among the file's projects. Counts only,
//! never content. Skips when `TOTALFLOAT_CORPUS` is unset.

#![allow(clippy::unwrap_used, reason = "test")]

use std::path::Path;

use totalfloat_check::{Thresholds, assess, assess_calculated, critical_path_test_delay};
use totalfloat_engine::schedule_reusing;

#[test]
fn an_edit_s_calculation_gives_the_checks_assess_finds_on_every_corpus_file() {
    let Some(root) = std::env::var_os("TOTALFLOAT_CORPUS") else {
        eprintln!("TOTALFLOAT_CORPUS unset; skipping the assess corpus test");
        return;
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(Path::new(&root).join("files")).unwrap() {
        for file in std::fs::read_dir(entry.unwrap().path()).unwrap() {
            files.push(file.unwrap().path());
        }
    }
    files.sort();
    let thresholds = Thresholds::default();
    let (mut same, mut linked, mut refused) = (0, 0, 0);
    for (index, file) in files.iter().enumerate() {
        let Ok(raw) = totalfloat_xer::raw::read(std::fs::read(file).unwrap()) else {
            continue;
        };
        let schedules = totalfloat_xer::to_model(&raw).0;
        for (at, schedule) in schedules.iter().enumerate() {
            let options = &schedule.project.options;
            let links_out = schedule
                .relationships
                .values()
                .any(|link| schedule.is_external(link));
            if links_out || !options.float_from_project_finish {
                linked += 1;
                continue;
            }
            let Ok(calculated) = schedule_reusing(schedule, options, (&schedules, None), None)
            else {
                refused += 1;
                continue;
            };
            let given = assess_calculated(schedule, &schedules, &thresholds, &calculated);
            assert!(
                given == assess(schedule, &schedules, &thresholds),
                "file {index}, project {at}"
            );
            same += 1;
        }
    }
    eprintln!(
        "assess: {same} projects the same, {linked} left to assess (linked or float from the opened projects' finish), {refused} refused"
    );
    assert!(same > 0);
}

/// On every corpus project, as calculated and with an unfinished activity on
/// its longest path delayed as the critical path test delays it: the network
/// finish from the forward pass alone is the full calculation's, wherever the
/// full one succeeds, and the forward pass fails only where it does too.
/// Counts only, never content. Skips when `TOTALFLOAT_CORPUS` is unset.
#[test]
fn the_forward_pass_alone_gives_the_network_finish_on_every_corpus_file() {
    use totalfloat_engine::{network_finish_reusing, schedule_with_projects_reusing};
    use totalfloat_model::{ActivityStatus, Minutes};

    let Some(root) = std::env::var_os("TOTALFLOAT_CORPUS") else {
        eprintln!("TOTALFLOAT_CORPUS unset; skipping the network finish corpus test");
        return;
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(Path::new(&root).join("files")).unwrap() {
        for file in std::fs::read_dir(entry.unwrap().path()).unwrap() {
            files.push(file.unwrap().path());
        }
    }
    files.sort();
    let (mut same, mut later_failed, mut refused) = (0, 0, 0);
    for (index, file) in files.iter().enumerate() {
        let Ok(raw) = totalfloat_xer::raw::read(std::fs::read(file).unwrap()) else {
            continue;
        };
        let schedules = totalfloat_xer::to_model(&raw).0;
        for (at, schedule) in schedules.iter().enumerate() {
            let options = &schedule.project.options;
            let Ok(calculated) =
                schedule_with_projects_reusing(schedule, options, &schedules, None)
            else {
                refused += 1;
                continue;
            };
            let mut delayed = schedule.clone();
            let target = schedule.activities.values().find(|a| {
                a.status != ActivityStatus::Completed
                    && !a.activity_type.is_milestone()
                    && !a.activity_type.is_span()
                    && calculated
                        .result()
                        .activities
                        .get(&a.id)
                        .is_some_and(|r| r.values.on_longest_path == Some(true))
            });
            if let Some(t) = target {
                // The delay check 12 gives, in the target calendar's days.
                let delay = critical_path_test_delay(schedule, t, &Thresholds::default());
                let a = delayed.activities.get_mut(&t.id).unwrap();
                a.remaining_duration = Minutes(a.remaining_duration.get() + delay.get());
            }
            for (case, s, previous) in [
                ("as calculated", schedule, None),
                ("delayed", &delayed, Some(&calculated)),
                ("delayed afresh", &delayed, None),
            ] {
                let alone = network_finish_reusing(s, options, &schedules, previous);
                let full = schedule_with_projects_reusing(s, options, &schedules, previous);
                match (alone, full) {
                    (Ok(finish), Ok(full)) => {
                        assert!(
                            finish == full.result().project.network_finish,
                            "file {index}, project {at}, {case}"
                        );
                        same += 1;
                    }
                    (Ok(_), Err(_)) => later_failed += 1,
                    (Err(_), Err(_)) => {}
                    (Err(_), Ok(_)) => {
                        panic!("file {index}, project {at}, {case}: only the forward pass failed")
                    }
                }
            }
        }
    }
    eprintln!(
        "network finish: {same} the same, {later_failed} where a later pass failed, {refused} projects refused"
    );
    assert!(same > 0);
}
