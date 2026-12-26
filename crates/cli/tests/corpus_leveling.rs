//! On every corpus project with resource limits: leveling, under both
//! values, either levels it or refuses it with a named reason, and
//! time-limited leveling never refuses for room (TF-043). Skips when
//! `TOTALFLOAT_CORPUS` is unset.

#![allow(clippy::unwrap_used, reason = "test")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use totalfloat_engine::{
    DateField, DateProvenance, EngineError, ResourceLinkSource, ScheduleResult, schedule,
    schedule_with_projects,
};
use totalfloat_model::{ActivityStatus, ActivityType, ConstraintType, Leveling, Schedule};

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

/// What holds for every leveled project: every activity has leveled dates,
/// no plain CPM date changes (TF-043, item 1), work leveling may move starts
/// no earlier than its early start, and the project finishes no earlier than
/// its plain CPM finish.
fn check(index: usize, project: &Schedule, plain: &ScheduleResult, result: &ScheduleResult) {
    for (id, activity) in &result.activities {
        // Work leveling may move (TF-043, item 2) only waits. Work that may
        // not move can start earlier than its plain start, where a finish
        // date or link counts its start back on a leveling calendar with
        // fewer working days (item 9).
        let a = &project.activities[id];
        let movable = a.status == ActivityStatus::NotStarted
            && matches!(
                a.activity_type,
                ActivityType::TaskDependent | ActivityType::ResourceDependent
            )
            && !a.primary_constraint.is_some_and(|c| {
                matches!(
                    c.kind,
                    ConstraintType::MandatoryStart | ConstraintType::MandatoryFinish
                )
            });
        assert!(
            activity.leveled_start.is_some(),
            "file {index}: a leveled start for every activity"
        );
        assert_eq!(activity.values, plain.activities[id].values);
        // Every leveled late date has a cause, and unfinished work has
        // resource-aware float (TF-043, item 23).
        for field in [DateField::LeveledLateStart, DateField::LeveledLateFinish] {
            assert!(
                activity.date(field).is_some() && activity.provenance.contains_key(&field),
                "file {index}: a leveled late date missing, or with no cause"
            );
        }
        assert_eq!(
            activity.resource_aware_float.is_some(),
            a.status != ActivityStatus::Completed,
            "file {index}: resource-aware float on unfinished work only"
        );
        assert!(
            activity.on_resource_critical_path.is_some() && activity.leveled_critical.is_some(),
            "file {index}: an activity not marked on or off the resource critical path"
        );
        if movable {
            assert!(
                activity.leveled_start >= activity.values.early_start,
                "file {index}: a leveled start before its early start"
            );
        }
    }
    assert!(
        result.project.leveled_finish >= plain.project.network_finish,
        "file {index}: leveling finished the project before its CPM finish"
    );
    // With work left, something sets the leveled finish (TF-043, item 25).
    let unfinished = project
        .activities
        .values()
        .any(|a| a.status != ActivityStatus::Completed);
    assert!(
        !unfinished
            || result
                .activities
                .values()
                .any(|a| a.on_resource_critical_path == Some(true)),
        "file {index}: no resource critical path"
    );
    // Each resource link runs from work that finished by the successor's
    // leveled start, a placement link into a start a resource delayed
    // (TF-043, items 22 and 24).
    for link in &result.leveling.as_ref().unwrap().resource_links {
        // With projects opened together, one end can be in another project.
        let (Some(pred), Some(succ)) = (
            result.activities.get(&link.predecessor),
            result.activities.get(&link.successor),
        ) else {
            continue;
        };
        assert!(
            pred.leveled_finish <= succ.leveled_start && link.lag.get() >= 0,
            "file {index}: a resource link that runs backward"
        );
        // A float-check link can run into any placed work (item 24).
        assert!(
            link.source == ResourceLinkSource::FloatCheck
                || matches!(
                    succ.provenance[&DateField::LeveledStart],
                    DateProvenance::ResourceLimit { .. }
                ),
            "file {index}: a placement link into a start no resource delayed"
        );
    }
    // Every leveled date records what set it (TF-043, item 18); a sample
    // is explained, since a long project's chains are long.
    for &id in result.activities.keys().take(EXPLAINED) {
        for field in [
            DateField::LeveledStart,
            DateField::LeveledFinish,
            DateField::LeveledLateStart,
            DateField::LeveledLateFinish,
        ] {
            let explained = totalfloat_engine::explain(project, result, id, field);
            // A chain ends at what started it, never inside an activity.
            assert!(
                explained.is_ok_and(|e| !e.steps.is_empty()
                    && !matches!(e.origin(), Some(DateProvenance::Duration { .. }))),
                "file {index}: a leveled date with no explanation, or one that loops"
            );
        }
    }
}

/// Activities explained per leveled project.
const EXPLAINED: usize = 200;

/// Projects leveled and refused, by leveling value and reason.
type Tally<'t> = (
    &'t mut BTreeMap<String, usize>,
    &'t mut BTreeMap<String, usize>,
);

/// A file's lowest-ID project with resource limits, leveled with every
/// project in the file opened together (TF-043, item 19): leveled, or
/// refused with a named reason.
fn together(index: usize, projects: &[Schedule], (leveled, refused): Tally<'_>) {
    let Some(project) = projects
        .iter()
        .filter(|p| has_limits(p))
        .min_by_key(|p| p.project.id)
    else {
        return;
    };
    let options = project.project.options.clone();
    let Ok(plain) = schedule_with_projects(project, &options, projects) else {
        return;
    };
    for leveling in [Leveling::ResourceLimited, Leveling::TimeLimited] {
        let mut options = options.clone();
        options.leveling = leveling;
        let began = Instant::now();
        match schedule_with_projects(project, &options, projects) {
            Ok(result) => {
                check(index, project, &plain, &result);
                *leveled.entry(format!("together {leveling:?}")).or_default() += 1;
                eprintln!(
                    "file {index}: {leveling:?} leveled {} projects together in {:.1?}",
                    projects.len(),
                    began.elapsed()
                );
            }
            Err(error) => {
                assert!(
                    !(leveling == Leveling::TimeLimited
                        && matches!(error, EngineError::NoRoom { .. })),
                    "file {index}: time-limited leveling together refused for room"
                );
                assert!(
                    !matches!(error, EngineError::InvalidInput(_)),
                    "file {index}: leveling together failed without a named reason: {error}"
                );
                eprintln!(
                    "file {index}: {leveling:?} refused together: {}",
                    reason(&error)
                );
                *refused
                    .entry(format!("together {leveling:?}: {}", reason(&error)))
                    .or_default() += 1;
            }
        }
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
    let (mut leveled, mut refused) = (
        BTreeMap::<String, usize>::new(),
        BTreeMap::<String, usize>::new(),
    );
    for (index, file) in files.iter().enumerate() {
        let Ok(raw) = totalfloat_xer::raw::read(std::fs::read(file).unwrap()) else {
            continue;
        };
        let projects = totalfloat_xer::to_model(&raw).0;
        if projects.len() > 1 {
            together(index, &projects, (&mut leveled, &mut refused));
        }
        for project in projects {
            if !has_limits(&project) {
                continue;
            }
            let options = project.project.options.clone();
            let Ok(plain) = schedule(&project, &options) else {
                continue;
            };
            for leveling in [Leveling::ResourceLimited, Leveling::TimeLimited] {
                let mut options = options.clone();
                options.leveling = leveling;
                let began = Instant::now();
                let result = schedule(&project, &options);
                let took = began.elapsed();
                match result {
                    Ok(result) => {
                        *leveled.entry(format!("{leveling:?}")).or_default() += 1;
                        check(index, &project, &plain, &result);
                        let by_links = result
                            .activities
                            .values()
                            .filter(|a| {
                                a.provenance
                                    .get(&DateField::LeveledLateFinish)
                                    .is_some_and(|p| {
                                        matches!(p.driver(), DateProvenance::ResourceLink { .. })
                                    })
                            })
                            .count();
                        let bounded = result
                            .activities
                            .values()
                            .filter(|a| {
                                a.provenance
                                    .get(&DateField::LeveledLateStart)
                                    .is_some_and(|p| {
                                        matches!(p.driver(), DateProvenance::FloatCheckBound { .. })
                                    })
                            })
                            .count();
                        let report = result.leveling.unwrap_or_default();
                        eprintln!(
                            "file {index}: {leveling:?} leveled {} activities in {took:.1?}, \
                             {} resource days over, {} calendar warnings, {} resource links setting {by_links} late finishes, {bounded} float-check bounds",
                            result.activities.len(),
                            report.overloads.len(),
                            report.warnings.len(),
                            report.resource_links.len()
                        );
                    }
                    Err(error) => {
                        eprintln!(
                            "file {index}: {leveling:?} refused in {took:.1?}: {}",
                            reason(&error)
                        );
                        // Time-limited leveling never refuses for room: work
                        // that fits nowhere goes at its late start (TF-043,
                        // item 14).
                        assert!(
                            !(leveling == Leveling::TimeLimited
                                && matches!(error, EngineError::NoRoom { .. })),
                            "file {index}: time-limited leveling refused for room"
                        );
                        assert!(
                            !matches!(error, EngineError::InvalidInput(_)),
                            "file {index}: leveling failed without a named reason: {error}"
                        );
                        *refused
                            .entry(format!("{leveling:?}: {}", reason(&error)))
                            .or_default() += 1;
                    }
                }
            }
        }
    }
    eprintln!("leveled {leveled:?}; refused {refused:?}");
    assert!(
        leveled.values().sum::<usize>() + refused.values().sum::<usize>() > 0,
        "the corpus has projects with resource limits"
    );
}

/// TF-045, items 1, 7 and 9: every corpus project with resource limits that
/// time-limited leveling levels also smooths, in bounded sweeps, with no
/// project's leveled finish later than under time-limited leveling.
#[test]
fn smoothing_holds_every_corpus_finish() {
    let Some(root) = std::env::var_os("TOTALFLOAT_CORPUS") else {
        eprintln!("TOTALFLOAT_CORPUS unset; skipping smoothing corpus test");
        return;
    };
    let mut files = Vec::new();
    for entry in std::fs::read_dir(Path::new(&root).join("files")).unwrap() {
        for file in std::fs::read_dir(entry.unwrap().path()).unwrap() {
            files.push(file.unwrap().path());
        }
    }
    files.sort();
    let (mut smoothed, mut moved, mut capped, mut dropped) = (0_usize, 0_usize, 0_usize, 0_usize);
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
            let level = |leveling| {
                let mut options = options.clone();
                options.leveling = leveling;
                schedule(&project, &options)
            };
            let Ok(time_limited) = level(Leveling::TimeLimited) else {
                continue;
            };
            let began = Instant::now();
            let result = level(Leveling::Smoothed);
            let took = began.elapsed();
            let result = result.unwrap_or_else(|error| {
                panic!("file {index}: smoothing refused what time-limited leveling levels: {error}")
            });
            check(index, &project, &plain, &result);
            assert!(
                result.project.leveled_finish <= time_limited.project.leveled_finish,
                "file {index}: smoothing moved the leveled finish"
            );
            let report = result
                .leveling
                .as_ref()
                .and_then(|l| l.smoothing)
                .unwrap_or_else(|| panic!("file {index}: no smoothing report"));
            smoothed += 1;
            moved += report.moved;
            capped += usize::from(report.capped);
            dropped += usize::from(report.dropped);
            eprintln!(
                "file {index}: smoothed {} activities in {took:.1?}: {} moved in {} sweeps{}{}",
                result.activities.len(),
                report.moved,
                report.sweeps,
                if report.capped { ", capped" } else { "" },
                if report.dropped { ", dropped" } else { "" },
            );
        }
    }
    eprintln!(
        "smoothed {smoothed} projects; {moved} activities moved; {capped} capped; {dropped} dropped"
    );
}
