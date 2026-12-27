//! One authored schedule per check.

use std::collections::BTreeMap;

use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, Assignment, AssignmentId, Calendar,
    CalendarId, CalendarType, Constraint, ConstraintType, DateTime, HoursPerPeriod, Minutes,
    Project, ProjectId, Relationship, RelationshipId, RelationshipType, Resource, ResourceId,
    ResourceType, RoleId, Schedule, TimeOfDay, WbsId, WorkInterval, WorkWeek,
};

use super::{Baseline, Outcome, Thresholds, assess, assess_against};

const DAY: i64 = 480;

fn at(text: &str) -> DateTime {
    text.parse().unwrap()
}

/// A chain of `count` one-day tasks, each with a resource and stored float zero.
fn chain(count: u64) -> Schedule {
    let mut project = Project::new(ProjectId(1), "AUTHORED");
    project.planned_start = Some(at("2026-01-05 08:00"));
    project.data_date = project.planned_start;
    project.default_calendar = Some(CalendarId(1));
    let mut s = Schedule::new(project);
    let shift = WorkInterval::new(
        TimeOfDay::from_minutes(480).unwrap(),
        TimeOfDay::from_minutes(960).unwrap(),
    )
    .unwrap();
    s.calendars.insert(
        CalendarId(1),
        Calendar {
            id: CalendarId(1),
            name: "Authored".to_owned(),
            kind: CalendarType::Global,
            project: None,
            base: None,
            is_default: true,
            hours_per_period: HoursPerPeriod::default(),
            work_week: WorkWeek(std::array::from_fn(|day| {
                if (1..=5).contains(&day) {
                    vec![shift]
                } else {
                    vec![]
                }
            })),
            exceptions: BTreeMap::new(),
            source: None,
        },
    );
    for n in 1..=count {
        let mut a = Activity::new(
            ActivityId(n),
            ProjectId(1),
            WbsId(1),
            CalendarId(1),
            format!("A{n}"),
            "Authored",
        );
        a.original_duration = Minutes(DAY);
        a.remaining_duration = Minutes(DAY);
        a.stored.total_float = Some(Minutes::ZERO);
        s.activities.insert(a.id, a);
        s.assignments.insert(AssignmentId(n), assignment(n));
        if n > 1 {
            link(&mut s, n, n - 1, n, RelationshipType::FinishToStart, 0);
        }
    }
    s
}

fn assignment(n: u64) -> Assignment {
    Assignment {
        id: AssignmentId(n),
        activity: ActivityId(n),
        resource: Some(ResourceId(1)),
        role: None,
        cost_account: None,
        project: ProjectId(1),
        curve: None,
        typed_spread: None,
        amounts: totalfloat_model::Amounts::default(),
        udfs: BTreeMap::new(),
        source: None,
    }
}

fn link(s: &mut Schedule, id: u64, from: u64, to: u64, kind: RelationshipType, lag: i64) {
    s.relationships.insert(
        RelationshipId(id),
        Relationship {
            id: RelationshipId(id),
            predecessor: ActivityId(from),
            successor: ActivityId(to),
            predecessor_project: ProjectId(1),
            successor_project: ProjectId(1),
            kind,
            lag: Minutes(lag),
            source: None,
        },
    );
}

fn check(s: &Schedule, id: &str) -> super::Check {
    assess(s, &[], &Thresholds::default())
        .checks
        .into_iter()
        .find(|check| check.id == id)
        .unwrap()
}

fn activity(s: &mut Schedule, n: u64) -> &mut Activity {
    s.activities.get_mut(&ActivityId(n)).unwrap()
}

#[test]
fn a_clean_chain_passes_everything_it_can_measure() {
    let assessment = assess(&chain(60), &[], &Thresholds::default());
    assert_eq!(assessment.failed(), 0, "{:#?}", assessment.checks);
    assert_eq!(assessment.checks.len(), 23);
}

#[test]
fn logic_counts_unfinished_activities_missing_a_link() {
    let mut s = chain(10);
    s.relationships.remove(&RelationshipId(5));
    let result = check(&s, "dcma-01-logic");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.offenders, 4);
    assert_eq!(result.population, 10);
}

#[test]
fn leads_allow_none() {
    let mut s = chain(30);
    s.relationships.get_mut(&RelationshipId(2)).unwrap().lag = Minutes(-60);
    let result = check(&s, "dcma-02-leads");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.listed, ["A1 to A2"]);
}

#[test]
fn lags_allow_a_share() {
    let mut s = chain(30);
    s.relationships.get_mut(&RelationshipId(2)).unwrap().lag = Minutes(60);
    assert_eq!(check(&s, "dcma-03-lags").outcome, Outcome::Pass);
    for id in 2..=6 {
        s.relationships.get_mut(&RelationshipId(id)).unwrap().lag = Minutes(60);
    }
    assert_eq!(check(&s, "dcma-03-lags").outcome, Outcome::Fail);
}

#[test]
fn relationship_types_want_finish_to_start() {
    let mut s = chain(30);
    for id in 2..=5 {
        s.relationships.get_mut(&RelationshipId(id)).unwrap().kind = RelationshipType::StartToStart;
    }
    let result = check(&s, "dcma-04-relationship-types");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.offenders, 4);
}

#[test]
fn hard_constraints_leave_out_soft_ones() {
    let mut s = chain(10);
    activity(&mut s, 2).primary_constraint = Some(Constraint {
        kind: ConstraintType::StartOnOrAfter,
        date: Some(at("2026-01-05 08:00")),
    });
    assert_eq!(check(&s, "dcma-05-hard-constraints").outcome, Outcome::Pass);
    activity(&mut s, 3).primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryFinish,
        date: Some(at("2026-01-09 16:00")),
    });
    let result = check(&s, "dcma-05-hard-constraints");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.listed, ["A3"]);
}

#[test]
fn high_float_is_more_than_44_days() {
    let mut s = chain(10);
    activity(&mut s, 2).stored.total_float = Some(Minutes(44 * DAY));
    assert_eq!(check(&s, "dcma-06-high-float").offenders, 0);
    activity(&mut s, 2).stored.total_float = Some(Minutes(45 * DAY));
    let result = check(&s, "dcma-06-high-float");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.listed, ["A2"]);
}

#[test]
fn negative_float_allows_none() {
    let mut s = chain(30);
    activity(&mut s, 2).stored.total_float = Some(Minutes(-1));
    assert_eq!(check(&s, "dcma-07-negative-float").outcome, Outcome::Fail);
}

#[test]
fn high_duration_is_more_than_44_days() {
    let mut s = chain(10);
    activity(&mut s, 4).original_duration = Minutes(45 * DAY);
    assert_eq!(check(&s, "dcma-08-high-duration").outcome, Outcome::Fail);
}

#[test]
fn invalid_dates_catch_actuals_ahead_and_forecasts_behind() {
    let mut s = chain(10);
    activity(&mut s, 2).actual_start = Some(at("2026-02-01 08:00"));
    activity(&mut s, 3).stored.early_start = Some(at("2026-01-01 08:00"));
    let result = check(&s, "dcma-09-invalid-dates");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.listed, ["A2", "A3"]);

    s.project.data_date = None;
    s.project.planned_start = Some(at("2026-01-05 08:00"));
    assert_eq!(
        check(&s, "dcma-09-invalid-dates").outcome,
        Outcome::NotApplicable
    );
}

#[test]
fn invalid_dates_catch_work_under_way_forecast_to_finish_in_the_past() {
    let mut s = chain(3);
    s.project.data_date = Some(at("2026-01-12 08:00"));
    let a = activity(&mut s, 2);
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-05 08:00"));
    a.stored.early_finish = Some(at("2026-01-09 16:00"));
    let check = check(&s, "dcma-09-invalid-dates");
    assert_eq!(check.listed, ["A2"]);
}

#[test]
fn resources_leave_out_milestones() {
    let mut s = chain(10);
    s.assignments.remove(&AssignmentId(2));
    assert_eq!(check(&s, "dcma-10-resources").outcome, Outcome::Fail);
    let a = activity(&mut s, 2);
    a.activity_type = ActivityType::FinishMilestone;
    a.original_duration = Minutes::ZERO;
    a.remaining_duration = Minutes::ZERO;
    assert_eq!(check(&s, "dcma-10-resources").outcome, Outcome::Pass);
}

/// A five-task chain with the data date Monday 2026-01-05 08:00, against a
/// baseline due to finish A1 to A3 by then: A1 finished on time, A2 late, A3
/// not at all, and A4, due on Friday, finished early. A5 isn't in the
/// baseline, and the baseline's X9 isn't in the file.
fn progressed() -> (Schedule, Baseline) {
    let mut s = chain(5);
    for (n, finished) in [
        (1, "2026-01-02 15:00"),
        (2, "2026-01-05 08:00"),
        (4, "2026-01-02 12:00"),
    ] {
        let a = s.activities.get_mut(&ActivityId(n)).unwrap();
        a.status = ActivityStatus::Completed;
        a.actual_start = Some(at("2026-01-02 08:00"));
        a.actual_finish = Some(at(finished));
        a.remaining_duration = Minutes::ZERO;
    }
    let baseline = Baseline {
        finishes: [
            ("A1", Some("2026-01-02 16:00")),
            ("A2", Some("2026-01-02 16:00")),
            ("A3", Some("2026-01-05 08:00")),
            ("A4", Some("2026-01-09 16:00")),
            ("X9", Some("2026-01-02 16:00")),
        ]
        .into_iter()
        .map(|(code, finish)| (code.to_owned(), finish.map(at)))
        .collect(),
        ..Baseline::default()
    };
    (s, baseline)
}

fn checked(s: &Schedule, baseline: &Baseline, thresholds: &Thresholds, id: &str) -> super::Check {
    assess_against(s, &[], thresholds, Some(baseline))
        .checks
        .into_iter()
        .find(|check| check.id == id)
        .unwrap()
}

#[test]
fn missed_tasks_count_late_and_unfinished_work_due_by_the_data_date() {
    let (s, baseline) = progressed();
    let missed = checked(
        &s,
        &baseline,
        &Thresholds::default(),
        "dcma-11-missed-tasks",
    );
    assert_eq!(missed.outcome, Outcome::Fail);
    assert_eq!((missed.offenders, missed.population), (2, 3));
    assert_eq!(missed.listed, ["A2", "A3"]);
    assert_eq!(
        missed.measure,
        "66.7%, limit 5%; 2 in only one of the file and the baseline, left out"
    );
    let loose = Thresholds {
        missed_tasks_percent: 70.0,
        ..Thresholds::default()
    };
    assert_eq!(
        checked(&s, &baseline, &loose, "dcma-11-missed-tasks").outcome,
        Outcome::Pass
    );
}

#[test]
fn the_baseline_execution_index_counts_every_finished_task_over_those_due() {
    let (s, baseline) = progressed();
    let index = checked(&s, &baseline, &Thresholds::default(), "dcma-14-bei");
    assert_eq!(index.outcome, Outcome::Pass);
    assert_eq!((index.offenders, index.population), (1, 3));
    assert_eq!(index.listed, ["A3"]);
    assert_eq!(
        index.measure,
        "1.00 (3 finished of 3 due), limit 0.95; 2 in only one of the file and the baseline, left out"
    );
    let strict = Thresholds {
        baseline_execution_index: 1.01,
        ..Thresholds::default()
    };
    assert_eq!(
        checked(&s, &baseline, &strict, "dcma-14-bei").outcome,
        Outcome::Fail
    );
}

#[test]
fn a_baseline_with_nothing_due_says_so() {
    let (s, mut baseline) = progressed();
    for finish in baseline.finishes.values_mut() {
        *finish = Some(at("2026-02-02 16:00"));
    }
    let missed = checked(
        &s,
        &baseline,
        &Thresholds::default(),
        "dcma-11-missed-tasks",
    );
    assert_eq!(missed.outcome, Outcome::NotApplicable);
    let index = checked(&s, &baseline, &Thresholds::default(), "dcma-14-bei");
    assert_eq!(index.outcome, Outcome::NotApplicable);
    // A5 and X9 are in only one of the two, as in `progressed`.
    for check in [missed, index] {
        assert_eq!(
            check.measure,
            "no activity's baseline finish is on or before the data date; 2 in only one of the \
             file and the baseline, left out"
        );
    }
}

#[test]
fn a_baseline_leaves_out_levels_of_effort_and_wbs_summaries() {
    let (mut s, _) = progressed();
    for (n, kind) in [
        (2, ActivityType::LevelOfEffort),
        (3, ActivityType::WbsSummary),
    ] {
        s.activities.get_mut(&ActivityId(n)).unwrap().activity_type = kind;
    }
    s.activities
        .get_mut(&ActivityId(5))
        .unwrap()
        .stored
        .early_finish = Some(at("2026-01-09 16:00"));
    let baseline = Baseline::of(&s);
    assert_eq!(
        baseline.finishes.keys().collect::<Vec<_>>(),
        ["A1", "A4", "A5"]
    );
    // Matched against itself, nothing is in only one of them.
    let missed = checked(
        &s,
        &baseline,
        &Thresholds::default(),
        "dcma-11-missed-tasks",
    );
    assert_eq!(missed.population, 2);
    assert_eq!(missed.measure, "0.0%, limit 5%");
}

#[test]
fn milestones_are_left_out_of_both_checks() {
    // PASEG §10.4.4: programs typically leave milestones out of the counts.
    // A2, late, becomes a milestone, so only A1 and A3 are due.
    let (mut s, mut baseline) = progressed();
    let a = s.activities.get_mut(&ActivityId(2)).unwrap();
    a.activity_type = ActivityType::FinishMilestone;
    assert!(Baseline::of(&s).milestones.contains("A2"));
    baseline.milestones.insert("A2".to_owned());
    let missed = checked(
        &s,
        &baseline,
        &Thresholds::default(),
        "dcma-11-missed-tasks",
    );
    assert_eq!((missed.offenders, missed.population), (1, 2));
    assert_eq!(missed.listed, ["A3"]);
    let index = checked(&s, &baseline, &Thresholds::default(), "dcma-14-bei");
    assert_eq!((index.offenders, index.population), (1, 2));
    assert!(
        index.measure.starts_with("1.00 (2 finished of 2 due)"),
        "{index:?}"
    );
}

/// A baseline milestone that is a task in the update isn't matched by
/// checks 11 and 14: the baseline's milestones stay out of both, so the task
/// counts as in only one of the two.
#[test]
fn a_baseline_milestone_that_became_a_task_is_left_out() {
    let (s, mut baseline) = progressed();
    baseline.milestones.insert("A2".to_owned());
    let plain = progressed().1;
    for id in ["dcma-11-missed-tasks", "dcma-14-bei"] {
        let with = checked(&s, &baseline, &Thresholds::default(), id);
        let without = checked(&s, &plain, &Thresholds::default(), id);
        assert_eq!(with.population, without.population - 1, "{id}: {with:?}");
        assert!(!with.listed.contains(&"A2".to_owned()), "{id}: {with:?}");
        assert!(
            with.measure
                .ends_with("3 in only one of the file and the baseline, left out"),
            "{id}: {with:?}"
        );
    }
}

#[test]
fn a_project_with_no_partner_in_the_baseline_says_so() {
    let (s, _) = progressed();
    for id in ["dcma-11-missed-tasks", "dcma-14-bei"] {
        let check = checked(&s, &Baseline::unpaired(), &Thresholds::default(), id);
        assert_eq!(check.outcome, Outcome::NotApplicable);
        assert_eq!(
            check.measure,
            "no project in the baseline pairs with this one"
        );
    }
}

#[test]
fn baseline_checks_are_not_applicable() {
    let s = chain(5);
    assert_eq!(
        check(&s, "dcma-11-missed-tasks").outcome,
        Outcome::NotApplicable
    );
    assert_eq!(check(&s, "dcma-14-bei").outcome, Outcome::NotApplicable);
    assert_eq!(
        check(&s, "dcma-14-bei").measure,
        "the file holds no baseline"
    );
}

#[test]
fn the_critical_path_test_moves_the_finish() {
    let s = chain(5);
    let result = check(&s, "dcma-12-critical-path-test");
    assert_eq!(result.outcome, Outcome::Pass);
    assert!(
        result.measure.starts_with("A1 delayed 600 days"),
        "{result:?}"
    );
}

#[test]
fn the_critical_path_test_moves_the_project_s_own_finish() {
    // Float from the opened projects' finish, and another project finishing
    // years later: the scheduled finish is that project's, but a delay still
    // moves this project's own finish.
    let mut s = chain(5);
    s.project.options.float_from_project_finish = false;
    let mut other = Schedule::new(Project::new(ProjectId(2), "OTHER"));
    let mut late = Activity::new(
        ActivityId(99),
        ProjectId(2),
        WbsId(1),
        CalendarId(1),
        "Z1",
        "Authored",
    );
    late.stored.early_finish = Some(at("2029-01-01 16:00"));
    other.activities.insert(late.id, late);
    let result = assess(&s, &[s.clone(), other], &Thresholds::default())
        .checks
        .into_iter()
        .find(|check| check.id == "dcma-12-critical-path-test")
        .unwrap();
    assert_eq!(result.outcome, Outcome::Pass, "{result:?}");
}

/// The case where check 12 answers differently since it runs the forward
/// pass alone. A1 is the first activity on the longest path; its successor
/// A2 must finish on or before a date in year 1. As the file is, every pass
/// succeeds. Delayed 600 days, A1's late start falls before year 1, the
/// earliest date the engine works with, so the backward pass fails, while
/// the forward pass, which gives the network finish, still succeeds. The
/// check used to calculate the delayed schedule whole and said `n/a` ("the
/// delayed schedule can't be calculated"). Now it passes: the finish moves.
#[test]
fn the_critical_path_test_needs_only_the_delayed_forward_pass() {
    use totalfloat_engine::{network_finish_reusing, schedule};

    let mut s = chain(5);
    activity(&mut s, 2).primary_constraint = Some(Constraint {
        kind: ConstraintType::FinishOnOrBefore,
        date: Some(at("0001-03-30 16:00")),
    });
    let options = s.project.options.clone();
    assert!(schedule(&s, &options).is_ok(), "as the file is");
    let mut delayed = s.clone();
    let a1 = activity(&mut delayed, 1);
    a1.remaining_duration = Minutes(a1.remaining_duration.get() + 600 * DAY);
    assert!(
        schedule(&delayed, &options).is_err(),
        "delayed, calculated whole"
    );
    let finish = network_finish_reusing(&delayed, &options, &[], None).unwrap();
    assert!(finish.is_some(), "delayed, the forward pass alone");
    let result = check(&s, "dcma-12-critical-path-test");
    assert_eq!(result.outcome, Outcome::Pass, "{result:?}");
    assert!(
        result.measure.starts_with("A1 delayed 600 days"),
        "{result:?}"
    );
}

/// A schedule near the latest date the engine works with: delaying A1 600
/// days takes the forward pass past it, so neither the forward pass alone nor
/// the whole calculation gives a finish, and the check says `n/a`.
#[test]
fn the_critical_path_test_is_n_a_when_the_delayed_forward_pass_fails() {
    use totalfloat_engine::{network_finish_reusing, schedule};

    let mut s = chain(5);
    s.project.planned_start = Some(at("9999-01-04 08:00"));
    s.project.data_date = s.project.planned_start;
    let options = s.project.options.clone();
    assert!(schedule(&s, &options).is_ok(), "as the file is");
    let mut delayed = s.clone();
    let a1 = activity(&mut delayed, 1);
    a1.remaining_duration = Minutes(a1.remaining_duration.get() + 600 * DAY);
    assert!(
        network_finish_reusing(&delayed, &options, &[], None).is_err(),
        "delayed, the forward pass alone"
    );
    assert!(
        schedule(&delayed, &options).is_err(),
        "delayed, calculated whole"
    );
    let result = check(&s, "dcma-12-critical-path-test");
    assert_eq!(result.outcome, Outcome::NotApplicable, "{result:?}");
    assert_eq!(
        result.measure, "the delayed schedule can't be calculated",
        "{result:?}"
    );
}

#[test]
fn the_critical_path_test_needs_a_calculable_schedule() {
    let mut s = chain(5);
    activity(&mut s, 1).status = ActivityStatus::InProgress;
    assert_eq!(
        check(&s, "dcma-12-critical-path-test").outcome,
        Outcome::NotApplicable
    );
}

#[test]
fn the_critical_path_length_index_needs_a_required_finish() {
    let mut s = chain(10);
    assert_eq!(check(&s, "dcma-13-cpli").outcome, Outcome::NotApplicable);
    s.project.must_finish_by = Some(at("2026-01-06 16:00"));
    let result = check(&s, "dcma-13-cpli");
    assert_eq!(result.outcome, Outcome::Fail, "{result:?}");
    s.project.must_finish_by = Some(at("2026-03-01 16:00"));
    assert_eq!(check(&s, "dcma-13-cpli").outcome, Outcome::Pass);
}

#[test]
fn open_ends_excuse_one_finish() {
    let mut s = chain(10);
    assert_eq!(check(&s, "open-ends").outcome, Outcome::Pass);
    s.relationships.remove(&RelationshipId(5));
    assert_eq!(check(&s, "open-ends").listed, ["A4", "A5"]);
}

#[test]
fn an_open_start_is_listed_once_work_has_finished() {
    let mut s = chain(10);
    s.relationships.remove(&RelationshipId(5));
    assert_eq!(check(&s, "open-ends").listed, ["A4", "A5"]);
    activity(&mut s, 1).status = ActivityStatus::Completed;
    assert_eq!(check(&s, "open-ends").listed, ["A4", "A5"]);
    s.relationships.remove(&RelationshipId(2));
    activity(&mut s, 2).status = ActivityStatus::InProgress;
    assert_eq!(check(&s, "open-ends").listed, ["A2", "A4", "A5"]);
}

#[test]
fn open_ends_excuse_the_activity_that_finishes_last() {
    let mut s = chain(10);
    s.relationships.remove(&RelationshipId(5));
    activity(&mut s, 4).stored.early_finish = Some(at("2026-01-08 16:00"));
    activity(&mut s, 10).stored.early_finish = Some(at("2026-01-16 16:00"));
    assert_eq!(check(&s, "open-ends").listed, ["A4", "A5"]);
    activity(&mut s, 4).stored.early_finish = Some(at("2026-02-16 16:00"));
    assert_eq!(check(&s, "open-ends").listed, ["A5", "A10"]);
}

#[test]
fn an_open_start_with_no_dates_is_not_taken_for_the_project_start() {
    let mut s = chain(10);
    s.relationships.remove(&RelationshipId(5));
    activity(&mut s, 5).stored.early_start = Some(at("2026-01-05 08:00"));
    assert_eq!(check(&s, "open-ends").listed, ["A1", "A4"]);
}

#[test]
fn out_of_sequence_progress_is_listed() {
    let mut s = chain(10);
    let a = activity(&mut s, 3);
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-05 08:00"));
    let result = check(&s, "out-of-sequence");
    assert_eq!(result.outcome, Outcome::Fail);
    assert_eq!(result.listed, ["A2 to A3"]);
}

#[test]
fn out_of_sequence_progress_across_projects_is_listed_unless_ignored() {
    // Project 1's unfinished A2 leads to project 2's B1, which has started.
    let one = chain(2);
    let mut two = chain(0);
    two.project.id = ProjectId(2);
    let mut b1 = Activity::new(
        ActivityId(11),
        ProjectId(2),
        WbsId(1),
        CalendarId(1),
        "B1",
        "Authored",
    );
    b1.status = ActivityStatus::InProgress;
    b1.actual_start = Some(at("2026-01-05 08:00"));
    b1.remaining_duration = Minutes(DAY);
    two.activities.insert(b1.id, b1);
    two.relationships.insert(
        RelationshipId(20),
        Relationship {
            id: RelationshipId(20),
            predecessor: ActivityId(2),
            successor: ActivityId(11),
            predecessor_project: ProjectId(1),
            successor_project: ProjectId(2),
            kind: RelationshipType::FinishToStart,
            lag: Minutes(0),
            source: None,
        },
    );
    let listed = |two: &Schedule| {
        assess(two, &[one.clone(), two.clone()], &Thresholds::default())
            .checks
            .into_iter()
            .find(|check| check.id == "out-of-sequence")
            .unwrap()
            .listed
    };
    assert_eq!(listed(&two), ["A2 to B1"]);
    two.project.options.ignore_external_relationships = true;
    assert_eq!(listed(&two), Vec::<String>::new());
}

#[test]
fn a_mandatory_date_with_a_predecessor_can_override_logic() {
    let mut s = chain(10);
    activity(&mut s, 1).primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-05 08:00")),
    });
    assert_eq!(
        check(&s, "constraints-overriding-logic").outcome,
        Outcome::Pass
    );
    activity(&mut s, 5).primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-05 08:00")),
    });
    assert_eq!(
        check(&s, "constraints-overriding-logic").outcome,
        Outcome::Fail
    );
}

#[test]
fn long_lags_are_more_than_44_days() {
    let mut s = chain(10);
    s.relationships.get_mut(&RelationshipId(2)).unwrap().lag = Minutes(45 * DAY);
    assert_eq!(check(&s, "long-lags").outcome, Outcome::Fail);
}

#[test]
fn long_lags_count_days_on_the_activity_calendar() {
    let mut s = chain(10);
    s.calendars
        .get_mut(&CalendarId(1))
        .unwrap()
        .hours_per_period
        .day = Some(Minutes(600));
    s.relationships.get_mut(&RelationshipId(2)).unwrap().lag = Minutes(45 * DAY);
    assert_eq!(check(&s, "long-lags").offenders, 0);
}

#[test]
fn start_to_finish_relationships_are_listed() {
    let mut s = chain(10);
    s.relationships.get_mut(&RelationshipId(2)).unwrap().kind = RelationshipType::StartToFinish;
    assert_eq!(check(&s, "start-to-finish").listed, ["A1 to A2"]);
}

#[test]
fn thresholds_change_outcomes_and_listing_is_bounded() {
    let mut s = chain(200);
    for id in 2..=200 {
        s.relationships.get_mut(&RelationshipId(id)).unwrap().lag = Minutes(60);
    }
    let strict = assess(&s, &[], &Thresholds::default());
    let lags = |a: &super::Assessment| {
        a.checks
            .iter()
            .find(|c| c.id == "dcma-03-lags")
            .unwrap()
            .clone()
    };
    assert_eq!(lags(&strict).outcome, Outcome::Fail);
    assert_eq!(lags(&strict).offenders, 199);
    assert_eq!(lags(&strict).listed.len(), super::MAX_LISTED);
    let relaxed = assess(
        &s,
        &[],
        &Thresholds {
            lags_percent: 100.0,
            ..Thresholds::default()
        },
    );
    assert_eq!(lags(&relaxed).outcome, Outcome::Pass);
}

#[test]
fn float_lost_to_a_calendar_gap_shows_both_numbers() {
    // A1 finishes Friday. Eight hours of finish-to-finish lag on a seven-day
    // calendar reach Saturday, which A2's five-day calendar moves to Monday.
    let mut s = chain(3);
    s.project.data_date = Some(at("2026-01-09 08:00"));
    let mut seven = s.calendars[&CalendarId(1)].clone();
    seven.id = CalendarId(2);
    let shift = seven.work_week.0[1].clone();
    seven.work_week = WorkWeek(std::array::from_fn(|_| shift.clone()));
    s.calendars.insert(CalendarId(2), seven);
    for n in [1, 3] {
        activity(&mut s, n).calendar = CalendarId(2);
    }
    s.relationships.clear();
    link(&mut s, 1, 1, 2, RelationshipType::FinishToFinish, 480);
    link(&mut s, 2, 2, 3, RelationshipType::FinishToStart, 0);
    let check = check(&s, "calendar-gap-float");
    assert_eq!(check.offenders, 1);
    assert_eq!(check.listed, ["A1: -8.0h total float, 8.0h true"]);
}

/// 7 of 100 is 7.000000000000001 as a rate, which isn't over a 7% limit.
#[test]
fn a_count_exactly_at_its_limit_passes() {
    let offenders: Vec<String> = (0..7).map(|n| format!("A{n}")).collect();
    let check = super::share(("id", "name"), offenders.clone(), 100, 7.0);
    assert_eq!(check.outcome, Outcome::Pass, "{check:?}");
    let mut over = offenders;
    over.push("A7".to_owned());
    let check = super::share(("id", "name"), over, 100, 7.0);
    assert_eq!(check.outcome, Outcome::Fail);
}

/// One activity, A1, on a seven-day calendar from Friday 2026-01-09 to
/// Monday 2026-01-12, with resource R1 on `calendar`.
fn crew(calendar: Option<CalendarId>) -> Schedule {
    let mut s = chain(1);
    let mut seven = s.calendars[&CalendarId(1)].clone();
    seven.id = CalendarId(2);
    seven.name = "Seven-day".to_owned();
    let shift = seven.work_week.0[1].clone();
    seven.work_week = WorkWeek(std::array::from_fn(|_| shift.clone()));
    s.calendars.insert(CalendarId(2), seven);
    s.resources.insert(
        ResourceId(1),
        Resource {
            id: ResourceId(1),
            short_name: "R1".to_owned(),
            name: "Crew".to_owned(),
            kind: ResourceType::Labor,
            calendar,
            parent: None,
            default_units_per_hour: None,
            rates: Vec::new(),
            default_cost_follows_units: false,
            roles: Vec::new(),
            udfs: BTreeMap::new(),
            source: None,
        },
    );
    let a = activity(&mut s, 1);
    a.calendar = CalendarId(2);
    a.stored.remaining_early_start = Some(at("2026-01-09 08:00"));
    a.stored.remaining_early_finish = Some(at("2026-01-12 16:00"));
    s
}

/// TF-043, item 9 (#93): with leveling off, `check` lists work on days its
/// resources don't work.
#[test]
fn work_on_a_resource_s_weekend_is_listed_with_both_calendars() {
    let s = crew(Some(CalendarId(1)));
    let check = check(&s, "resource-calendar-days");
    assert_eq!(check.outcome, Outcome::Fail);
    assert_eq!((check.offenders, check.population), (1, 1));
    assert_eq!(
        check.listed,
        ["A1 on Seven-day: R1 on Authored from 2026-01-10"]
    );
}

#[test]
fn work_within_the_resource_s_weekdays_passes() {
    let mut s = crew(Some(CalendarId(1)));
    let a = activity(&mut s, 1);
    a.stored.remaining_early_start = Some(at("2026-01-05 08:00"));
    a.stored.remaining_early_finish = Some(at("2026-01-07 16:00"));
    let check = check(&s, "resource-calendar-days");
    assert_eq!(check.outcome, Outcome::Pass);
    assert_eq!((check.offenders, check.population), (0, 1));
}

#[test]
fn a_resource_with_no_calendar_uses_the_project_default() {
    let s = crew(None);
    let check = check(&s, "resource-calendar-days");
    assert_eq!(
        check.listed,
        ["A1 on Seven-day: R1 on Authored from 2026-01-10"]
    );
}

#[test]
fn an_assignment_to_a_role_alone_isn_t_counted() {
    let mut s = crew(Some(CalendarId(1)));
    let assignment = s.assignments.get_mut(&AssignmentId(1)).unwrap();
    assignment.resource = None;
    assignment.role = Some(RoleId(1));
    let check = check(&s, "resource-calendar-days");
    assert_eq!(check.outcome, Outcome::NotApplicable);
    assert_eq!((check.offenders, check.population), (0, 0));
}

#[test]
fn a_holiday_on_the_resource_s_calendar_is_listed() {
    let mut s = crew(Some(CalendarId(3)));
    let mut holiday = s.calendars[&CalendarId(1)].clone();
    holiday.id = CalendarId(3);
    holiday.name = "Crew".to_owned();
    holiday
        .exceptions
        .insert("2026-01-07".parse().unwrap(), Vec::new());
    s.calendars.insert(CalendarId(3), holiday);
    let a = activity(&mut s, 1);
    a.calendar = CalendarId(1);
    a.stored.remaining_early_start = Some(at("2026-01-05 08:00"));
    a.stored.remaining_early_finish = Some(at("2026-01-09 16:00"));
    let check = check(&s, "resource-calendar-days");
    assert_eq!(check.listed, ["A1 on Authored: R1 on Crew from 2026-01-07"]);
}

/// No work falls between equal or reversed dates: a milestone, or work that
/// finishes before the data date.
#[test]
fn no_work_between_the_dates_is_never_listed() {
    let mut s = crew(Some(CalendarId(1)));
    let a = activity(&mut s, 1);
    a.stored.remaining_early_start = Some(at("2026-01-10 09:00"));
    a.stored.remaining_early_finish = Some(at("2026-01-10 09:00"));
    assert_eq!(check(&s, "resource-calendar-days").offenders, 0);
    s.project.data_date = Some(at("2026-01-10 10:00"));
    let a = activity(&mut s, 1);
    a.stored.remaining_early_start = Some(at("2026-01-10 08:00"));
    assert_eq!(check(&s, "resource-calendar-days").offenders, 0);
}

/// NDIA PASEG §10.4.5. The baseline, the previous update, has its data date
/// on Thursday 2026-01-01 08:00, so A1 to A3 were forecast to finish by this
/// file's data date, Monday 08:00. A1 and A2 finished; A3 didn't. A4 was
/// forecast for Friday. A5 and the baseline's X9 are in only one file.
#[test]
fn the_current_execution_index_counts_what_finished_of_what_was_forecast() {
    let (s, mut baseline) = progressed();
    baseline.data_date = Some(at("2026-01-01 08:00"));
    let id = "current-execution-index";
    let index = checked(&s, &baseline, &Thresholds::default(), id);
    assert_eq!(index.outcome, Outcome::Fail);
    assert_eq!((index.offenders, index.population), (1, 3));
    assert_eq!(index.listed, ["A3"]);
    assert_eq!(
        index.measure,
        "0.67 (2 finished of 3 forecast from 2026-01-01 08:00 to 2026-01-05 08:00), limit 0.8; \
         2 in only one of the file and the baseline, left out"
    );
    let lenient = Thresholds {
        current_execution_index: 0.6,
        ..Thresholds::default()
    };
    assert_eq!(checked(&s, &baseline, &lenient, id).outcome, Outcome::Pass);

    // Milestones count, unlike in checks 11 and 14.
    let mut milestone = s.clone();
    let a = milestone.activities.get_mut(&ActivityId(3)).unwrap();
    a.activity_type = ActivityType::FinishMilestone;
    baseline.milestones.insert("A3".to_owned());
    let index = checked(&milestone, &baseline, &Thresholds::default(), id);
    assert_eq!((index.offenders, index.population), (1, 3));
}

#[test]
fn the_current_execution_index_says_why_it_cant_answer() {
    let (s, mut baseline) = progressed();
    let id = "current-execution-index";
    let why = |s: &Schedule, baseline: Option<&Baseline>| {
        let report = assess_against(s, &[], &Thresholds::default(), baseline);
        let check = report.checks.into_iter().find(|c| c.id == id).unwrap();
        assert_eq!(check.outcome, Outcome::NotApplicable);
        check.measure
    };
    assert_eq!(why(&s, None), "the file holds no baseline");
    assert_eq!(
        why(&s, Some(&baseline)),
        "the file or the baseline has no data date"
    );
    baseline.data_date = s.project.data_date;
    assert_eq!(
        why(&s, Some(&baseline)),
        "the baseline's data date isn't before the file's"
    );
    // From Friday 16:00, when A1 and A2 were due, only A3 fell in the
    // period; without it, nothing did.
    baseline.finishes.remove("A3");
    baseline.data_date = Some(at("2026-01-02 16:00"));
    assert_eq!(
        why(&s, Some(&baseline)),
        "the baseline forecast no activity to finish between its data date and the file's"
    );
    assert_eq!(
        why(&s, Some(&Baseline::unpaired())),
        "no project in the baseline pairs with this one"
    );
}

/// A project started Monday 2026-01-05 08:00, with its data date ten days
/// on and its forecast finish two days past its required finish thirty days
/// from the start: (10 - 2) / 10 = 0.80. Over the thirty days that's 6.0
/// days of float lost, so the finish comes six days late.
fn under_way() -> Schedule {
    let mut s = chain(5);
    let a = activity(&mut s, 1);
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-05 08:00"));
    s.project.data_date = Some(at("2026-01-15 08:00"));
    s.project.must_finish_by = Some(at("2026-02-04 08:00"));
    s.project.stored.scheduled_finish = Some(at("2026-02-06 08:00"));
    s
}

#[test]
fn the_total_float_consumption_index_predicts_float_and_finish() {
    let id = "total-float-consumption-index";
    let measure = "0.80, limit 1, in elapsed time; at this rate -6.0 days of float to the \
                   required finish, finishing 2026-02-10 08:00";
    // It passes or fails only with a baseline; the baseline doesn't change
    // what it measures.
    let baseline = Baseline::default();
    let index = checked(&under_way(), &baseline, &Thresholds::default(), id);
    assert_eq!(index.outcome, Outcome::Fail);
    assert_eq!(index.measure, measure);
    let lenient = Thresholds {
        total_float_consumption_index: 0.75,
        ..Thresholds::default()
    };
    assert_eq!(
        checked(&under_way(), &baseline, &lenient, id).outcome,
        Outcome::Pass
    );

    // Without a baseline it gives the same measure as n/a, so a plain check
    // doesn't fail on it.
    let alone = check(&under_way(), id);
    assert_eq!(alone.outcome, Outcome::NotApplicable);
    assert_eq!(
        alone.measure,
        format!("{measure}; it counts with a baseline")
    );
}

#[test]
fn the_total_float_consumption_index_says_why_it_cant_answer() {
    let id = "total-float-consumption-index";
    let reason = |s: &Schedule| checked(s, &Baseline::default(), &Thresholds::default(), id);
    // No required finish: n/a, with a baseline or without.
    let mut s = under_way();
    s.project.must_finish_by = None;
    for check in [check(&s, id), reason(&s)] {
        assert_eq!(check.outcome, Outcome::NotApplicable);
        assert_eq!(check.measure, "the project has no required finish date");
    }
    let mut s = under_way();
    s.project.data_date = Some(at("2026-01-05 08:00"));
    assert_eq!(
        reason(&s).measure,
        "no time has passed since the project's start"
    );
    let mut s = under_way();
    s.project.must_finish_by = Some(at("2026-01-01 08:00"));
    assert_eq!(
        reason(&s).measure,
        "the required finish isn't after the project's start"
    );
}
