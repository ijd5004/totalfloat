//! On every corpus project with resource limits: resource-limited leveling
//! either levels it or refuses it with a named reason (TF-043). Skips when
//! `TOTALFLOAT_CORPUS` is unset.

#![allow(clippy::unwrap_used, reason = "test")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use totalfloat_engine::{EngineError, schedule};
use totalfloat_model::{ActivityType, ConstraintType, Leveling, Schedule};

/// Whether some assigned resource has a maximum units per hour.
fn has_limits(schedule: &Schedule) -> bool {
    schedule.assignments.values().any(|a| {
        a.resource
            .and_then(|r| schedule.resources.get(&r))
            .is_some_and(|r| r.rates.iter().any(|rate| rate.max_units_per_hour.is_some()))
    })
}

/// A short name for why leveling refused a project.
fn reason(error: &EngineError) -> String {
    match error {
        EngineError::NoRoom { .. } => "an activity fits at no working minute".to_owned(),
        EngineError::LevelingCalendar { .. } => {
            "a leveling calendar with no working week".to_owned()
        }
        other => other.to_string(),
    }
}

#[test]
fn leveling_levels_or_refuses_every_corpus_project_with_limits() {
    let Some(root) = std::env::var_os("TOTALFLOAT_CORPUS") else {
        eprintln!("TOTALFLOAT_CORPUS unset; skipping leveling corpus test");
        return;
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(Path::new(&root).join("files")).unwrap() {
        for file in std::fs::read_dir(entry.unwrap().path()).unwrap() {
            files.push(file.unwrap().path());
        }
    }
    files.sort();
    let (mut leveled, mut refused) = (0, BTreeMap::<String, usize>::new());
    for (index, file) in files.iter().enumerate() {
        let Ok(raw) = totalfloat_xer::raw::read(std::fs::read(file).unwrap()) else {
            continue;
        };
        for project in totalfloat_xer::to_model(&raw).0 {
            if !has_limits(&project) {
                continue;
            }
            let options = project.project.options.clone();
            let Ok(plain) = schedule(&project, &options) else {
                continue;
            };
            let mut options = options;
            options.leveling = Leveling::ResourceLimited;
            let began = Instant::now();
            let result = schedule(&project, &options);
            let took = began.elapsed();
            match result {
                Ok(result) => {
                    leveled += 1;
                    for (id, activity) in &result.activities {
                        let spans = matches!(
                            project.activities[id].activity_type,
                            ActivityType::LevelOfEffort | ActivityType::WbsSummary
                        );
                        assert_eq!(
                            activity.leveled_start.is_some(),
                            !spans,
                            "file {index}: a leveled start for every activity but spans"
                        );
                        // Leveling changes no plain CPM date (TF-043, item 1).
                        assert_eq!(activity.values, plain.activities[id].values);
                        // An as-late-as-possible activity's lower bound
                        // is its plain CPM start, from #70 on.
                        let alap = project.activities[id]
                            .primary_constraint
                            .is_some_and(|c| c.kind == ConstraintType::AsLateAsPossible);
                        if !spans && !alap {
                            assert!(
                                activity.leveled_start >= activity.values.early_start,
                                "file {index}: a leveled start before its early start"
                            );
                        }
                    }
                    eprintln!(
                        "file {index}: leveled {} activities in {took:.1?}, {} calendar warnings",
                        result.activities.len(),
                        result.leveling.map_or(0, |l| l.warnings.len())
                    );
                }
                Err(error) => {
                    eprintln!("file {index}: refused in {took:.1?}: {}", reason(&error));
                    assert!(
                        !matches!(error, EngineError::InvalidInput(_)),
                        "file {index}: leveling failed without a named reason: {error}"
                    );
                    *refused.entry(reason(&error)).or_default() += 1;
                }
            }
        }
    }
    eprintln!("leveled {leveled} projects; refused {refused:?}");
    assert!(
        leveled + refused.values().sum::<usize>() > 0,
        "the corpus has projects with resource limits"
    );
}
