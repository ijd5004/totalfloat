use super::*;
use crate::schedule;
use std::collections::BTreeMap;
use totalfloat_model::CalendarId;
use totalfloat_model::{
    Activity, ActivityStatus, Calendar, CalendarType, Constraint, HoursPerPeriod,
    OutOfSequenceMode, Project, ProjectId, Relationship, RelationshipId, TimeOfDay, WbsId,
    WorkInterval, WorkWeek,
};

fn at(text: &str) -> DateTime {
    text.parse().unwrap()
}

fn weekday_calendar(id: u64) -> Calendar {
    Calendar {
        id: CalendarId(id),
        name: "Authored".into(),
        kind: CalendarType::Global,
        project: None,
        base: None,
        is_default: false,
        hours_per_period: HoursPerPeriod::default(),
        work_week: WorkWeek(std::array::from_fn(|day| {
            if (1..=5).contains(&day) {
                vec![
                    WorkInterval::new(
                        TimeOfDay::from_minutes(480).unwrap(),
                        TimeOfDay::from_minutes(1020).unwrap(),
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

/// Tasks of the given minutes, in an FS chain, coded `A1`, `A2`, ...
fn chain(durations: &[i64], lag: i64) -> Schedule {
    let mut project = Project::new(ProjectId(1), "AUTHORED");
    project.planned_start = Some(at("2026-01-05 08:00"));
    project.data_date = project.planned_start;
    project.default_calendar = Some(CalendarId(1));
    let mut s = Schedule::new(project);
    s.calendars.insert(CalendarId(1), weekday_calendar(1));
    for (i, duration) in durations.iter().enumerate() {
        let id = u64::try_from(i).unwrap() + 1;
        let mut a = Activity::new(
            ActivityId(id),
            ProjectId(1),
            WbsId(1),
            CalendarId(1),
            format!("A{id}"),
            "Authored",
        );
        a.remaining_duration = Minutes(*duration);
        a.original_duration = Minutes(*duration);
        s.activities.insert(ActivityId(id), a);
        if id > 1 {
            s.relationships.insert(
                RelationshipId(id),
                Relationship {
                    id: RelationshipId(id),
                    predecessor: ActivityId(id - 1),
                    successor: ActivityId(id),
                    predecessor_project: ProjectId(1),
                    successor_project: ProjectId(1),
                    kind: RelationshipType::FinishToStart,
                    lag: Minutes(lag),
                    source: None,
                },
            );
        }
    }
    s
}

fn why(s: &Schedule, id: u64, field: DateField) -> Explanation {
    let result = schedule(s, &s.project.options).unwrap();
    explain(s, &result, ActivityId(id), field).unwrap()
}

#[test]
fn a_relationship_chain_walks_back_to_the_data_date() {
    let s = chain(&[60, 60, 60], 0);
    let e = why(&s, 3, DateField::EarlyFinish);
    assert_eq!(e.origin(), Some(&DateProvenance::DataDate));
    assert_eq!(
        e.render(),
        "A3 early finish 2026-01-05 11:00: its early start and its duration\n\
         A3 early start 2026-01-05 10:00: FS from A2 early finish\n\
         A2 early finish 2026-01-05 10:00: its early start and its duration\n\
         A2 early start 2026-01-05 09:00: FS from A1 early finish\n\
         A1 early finish 2026-01-05 09:00: its early start and its duration\n\
         A1 early start 2026-01-05 08:00: data date\n"
    );
}

#[test]
fn lag_and_a_calendar_move_are_stated() {
    let s = chain(&[480, 60], 90);
    let e = why(&s, 2, DateField::EarlyStart);
    let text = e.render();
    assert!(
        text.contains("FS with 1h30m lag on the predecessor calendar"),
        "{text}"
    );
    assert_eq!(e.origin(), Some(&DateProvenance::DataDate));

    // Saturday's data date moves to Monday's working time.
    let mut s = chain(&[60], 0);
    s.project.data_date = Some(at("2026-01-03 12:00"));
    s.project.planned_start = s.project.data_date;
    let text = why(&s, 1, DateField::EarlyStart).render();
    assert!(
        text.contains("data date, moved from 2026-01-03 12:00 to working time on calendar 1"),
        "{text}"
    );
}

#[test]
fn a_constraint_is_an_origin() {
    let mut s = chain(&[60, 60], 0);
    s.activities
        .get_mut(&ActivityId(1))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::StartOnOrAfter,
        date: Some(at("2026-01-07 08:00")),
    });
    let e = why(&s, 2, DateField::EarlyStart);
    assert!(matches!(
        e.origin(),
        Some(DateProvenance::Constraint { .. })
    ));
    assert!(
        e.render()
            .contains("start on or after constraint at 2026-01-07 08:00")
    );
}

#[test]
fn an_actual_start_is_an_origin() {
    let mut s = chain(&[600, 60], 3 * 1440);
    s.relationships.get_mut(&RelationshipId(2)).unwrap().kind = RelationshipType::StartToStart;
    let a = s.activities.get_mut(&ActivityId(1)).unwrap();
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-04 08:00"));
    s.project.options.ss_lag_from_early_start = false;
    let e = why(&s, 2, DateField::EarlyStart);
    assert_eq!(e.origin(), Some(&DateProvenance::Actual));
    assert!(
        e.render()
            .contains("A1 actual start 2026-01-04 08:00: actual date")
    );
}

#[test]
fn an_open_end_is_an_origin() {
    let mut s = chain(&[60], 0);
    let mut b = s.activities[&ActivityId(1)].clone();
    b.id = ActivityId(2);
    b.code = "B".into();
    b.remaining_duration = Minutes(240);
    s.activities.insert(ActivityId(2), b);
    s.project.options.make_open_ended_critical = true;
    let e = why(&s, 1, DateField::LateFinish);
    assert_eq!(e.origin(), Some(&DateProvenance::OpenEnd));
    assert!(
        e.render()
            .contains("A1 late finish 2026-01-05 09:00: open end")
    );
}

#[test]
fn late_dates_walk_forward_to_the_project_finish() {
    let s = chain(&[60, 60], 0);
    let e = why(&s, 1, DateField::LateStart);
    assert_eq!(e.origin(), Some(&DateProvenance::ProjectFinish));
    assert_eq!(e.steps.last().unwrap().activity, ActivityId(2));
}

#[test]
fn as_late_as_possible_work_keeps_walking_past_the_move() {
    let mut s = chain(&[60, 60], 0);
    s.activities
        .get_mut(&ActivityId(2))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::AsLateAsPossible,
        date: None,
    });
    let mut last = s.activities[&ActivityId(1)].clone();
    last.id = ActivityId(3);
    last.code = "A3".into();
    last.remaining_duration = Minutes(240);
    s.activities.insert(ActivityId(3), last);
    let e = why(&s, 2, DateField::EarlyFinish);
    assert!(
        e.render()
            .contains("as late as possible, up to: project finish"),
        "{}",
        e.render()
    );
    assert_eq!(e.origin(), Some(&DateProvenance::ProjectFinish));
}

#[test]
fn a_long_chain_shows_both_ends_and_counts_the_middle() {
    let s = chain(&[10; 30], 0);
    let e = why(&s, 30, DateField::EarlyStart);
    assert_eq!(e.steps.len(), 59);
    let text = e.render();
    assert_eq!(text.lines().count(), 2 * RENDERED_ENDS + 1);
    assert!(text.starts_with("A30 early start"));
    assert!(text.contains(&format!("... {} more steps ...", 59 - 2 * RENDERED_ENDS)));
    assert!(text.ends_with("A1 early start 2026-01-05 08:00: data date\n"));
}

#[test]
fn a_chain_of_exactly_both_ends_isn_t_summarized() {
    let s = chain(&[10; 4], 0);
    let e = why(&s, 4, DateField::EarlyFinish);
    assert_eq!(e.steps.len(), 2 * RENDERED_ENDS);
    assert!(!e.render().contains("more steps"));
}

#[test]
fn a_link_to_a_project_not_given_is_named_as_in_another_project() {
    let s = chain(&[60], 0);
    let mut result = schedule(&s, &s.project.options).unwrap();
    result
        .activities
        .get_mut(&ActivityId(1))
        .unwrap()
        .provenance
        .insert(
            DateField::EarlyStart,
            DateProvenance::Relationship {
                relationship: RelationshipId(9),
                from: ActivityId(99),
                from_date: DateField::EarlyFinish,
                kind: RelationshipType::FinishToStart,
                lag: Minutes(0),
                lag_calendar: LagCalendar::Predecessor,
            },
        );
    let e = explain(&s, &result, ActivityId(1), DateField::EarlyStart).unwrap();
    assert_eq!(e.origin(), None);
    assert_eq!(
        e.render(),
        "A1 early start 2026-01-05 08:00: FS from activity 99 in another project early finish\n\
         activity 99 in another project early finish: in a project that wasn't opened with \
         this one, which doesn't record this date; the trace ends at the link to another \
         project\n"
    );
    assert_eq!(e.steps[1].code, None);
}

#[test]
fn every_field_answers_or_says_why_not() {
    let mut s = chain(&[60, 60], 0);
    let a = s.activities.get_mut(&ActivityId(1)).unwrap();
    a.status = ActivityStatus::Completed;
    a.actual_start = Some(at("2026-01-02 08:00"));
    a.actual_finish = Some(at("2026-01-02 09:00"));
    a.remaining_duration = Minutes(0);
    s.project.options.out_of_sequence = OutOfSequenceMode::RetainedLogic;
    let result = schedule(&s, &s.project.options).unwrap();
    assert_eq!(
        explain(&s, &result, ActivityId(1), DateField::RemainingEarlyStart),
        Err(ExplainError::NoSuchDate(
            ActivityId(1),
            DateField::RemainingEarlyStart
        ))
    );
    assert_eq!(
        explain(&s, &result, ActivityId(7), DateField::EarlyStart),
        Err(ExplainError::NoSuchActivity(ActivityId(7)))
    );
    assert!(explain(&s, &result, ActivityId(1), DateField::EarlyStart).is_ok());
}

#[test]
fn a_lead_under_an_hour_keeps_its_sign() {
    let text = why(&chain(&[60, 60], -30), 2, DateField::EarlyStart).render();
    assert!(text.contains("-0h30m"), "{text}");
}

/// TF-043, items 18 and 19: an explanation names another project's work on
/// a shared resource, which held a leveled start back, as `PROJECT: CODE`.
#[test]
fn a_leveled_start_names_another_project_s_work() {
    use crate::level::fixture::{assign, project, project_with_id, resource, task};
    let mut p1 = project();
    "OTHER".clone_into(&mut p1.project.short_name);
    resource(&mut p1, 1, Some(crate::level::fixture::FIVE_DAY), Some(1.0));
    task(&mut p1, 1, 8);
    assign(&mut p1, 1, 1, Some(1), 8.0);
    let mut p2 = project_with_id(2);
    resource(&mut p2, 1, Some(crate::level::fixture::FIVE_DAY), Some(1.0));
    task(&mut p2, 101, 8);
    assign(&mut p2, 101, 101, Some(1), 8.0);
    let all = [p1.clone(), p2.clone()];
    let mut options = p2.project.options.clone();
    options.leveling = totalfloat_model::Leveling::ResourceLimited;
    let result = crate::schedule_with_projects(&p2, &options, &all).unwrap();
    let alone = explain(&p2, &result, ActivityId(101), DateField::LeveledStart).unwrap();
    assert!(
        alone
            .render()
            .contains("used by activity 1; handed on by activity 1\n"),
        "{}",
        alone.render()
    );
    let named = explain_with_projects(
        (&p2, &all),
        &result,
        ActivityId(101),
        DateField::LeveledStart,
    )
    .unwrap();
    assert!(
        named.render().contains("used by OTHER: A1"),
        "{}",
        named.render()
    );
}

/// Project 2, `SYN2`, whose one activity 9, `U10`, has the stored dates a
/// link from it or to it reads (TF-030).
fn other_project(early_finish: &str, late_start: &str) -> Schedule {
    let mut other = chain(&[60], 0);
    other.project = Project::new(ProjectId(2), "SYN2");
    let mut a = other.activities.remove(&ActivityId(1)).unwrap();
    a.id = ActivityId(9);
    a.project = ProjectId(2);
    a.code = "U10".into();
    a.stored.early_start = Some(at("2026-01-05 08:00"));
    a.stored.early_finish = Some(at(early_finish));
    a.stored.late_start = Some(at(late_start));
    a.stored.late_finish = Some(at("2026-01-06 17:00"));
    other.activities.insert(a.id, a);
    other
}

/// A link between activity `from` and `to`, with relationship `id`, where
/// activity 9 is in project 2.
fn link_across(s: &mut Schedule, id: u64, from: u64, to: u64) {
    let project = |id| if id == 9 { ProjectId(2) } else { ProjectId(1) };
    s.relationships.insert(
        RelationshipId(id),
        Relationship {
            id: RelationshipId(id),
            predecessor: ActivityId(from),
            successor: ActivityId(to),
            predecessor_project: project(from),
            successor_project: project(to),
            kind: RelationshipType::FinishToStart,
            lag: Minutes(0),
            source: None,
        },
    );
}

fn why_among(s: &Schedule, other: &Schedule, id: u64, field: DateField) -> Explanation {
    let projects = [s.clone(), other.clone()];
    let result = crate::schedule_with_projects(s, &s.project.options, &projects).unwrap();
    explain_with_projects((s, &projects), &result, ActivityId(id), field).unwrap()
}

/// TF-014, item 11, and TF-030, item 10: U10's finish and A1's both let A2
/// start at 09:00, and the link from U10 has the lower ID, so it's the
/// cause. The step after it names U10 by its project and gives its finish.
#[test]
fn a_link_from_another_project_that_wins_a_tie_names_its_activity_and_date() {
    let mut s = chain(&[60, 60], 0);
    link_across(&mut s, 1, 9, 2);
    let other = other_project("2026-01-05 09:00", "2026-01-05 10:00");
    let e = why_among(&s, &other, 2, DateField::EarlyStart);
    assert_eq!(
        e.render(),
        "A2 early start 2026-01-05 09:00: FS from SYN2: U10 early finish\n\
         SYN2: U10 early finish 2026-01-05 09:00: as project SYN2 gives it; the trace ends at \
         the link to another project\n"
    );
    assert_eq!(e.steps[1].code.as_deref(), Some("U10"));
    assert_eq!(e.steps[1].date, Some(at("2026-01-05 09:00")));
    assert!(!e.render().contains("no date"));
}

/// The link from another project is the only cause, for an early date.
#[test]
fn a_link_from_another_project_that_alone_sets_an_early_date_names_its_activity_and_date() {
    let mut s = chain(&[60, 60], 0);
    link_across(&mut s, 7, 9, 2);
    let other = other_project("2026-01-05 13:00", "2026-01-05 14:00");
    let e = why_among(&s, &other, 2, DateField::EarlyStart);
    assert_eq!(e.origin(), None);
    assert_eq!(
        e.lines(),
        [
            "A2 early start 2026-01-05 13:00: FS from SYN2: U10 early finish",
            "SYN2: U10 early finish 2026-01-05 13:00: as project SYN2 gives it; the trace ends \
             at the link to another project",
        ]
    );
}

/// The link to another project is the only cause, for a late date: U10's
/// late start holds A2's late finish back.
#[test]
fn a_link_to_another_project_that_sets_a_late_date_names_its_activity_and_date() {
    let mut s = chain(&[60, 60], 0);
    link_across(&mut s, 7, 2, 9);
    let other = other_project("2026-01-05 13:00", "2026-01-05 09:30");
    let e = why_among(&s, &other, 2, DateField::LateFinish);
    assert_eq!(
        e.lines(),
        [
            "A2 late finish 2026-01-05 09:30: FS from SYN2: U10 late start",
            "SYN2: U10 late start 2026-01-05 09:30: as project SYN2 gives it; the trace ends at \
             the link to another project",
        ]
    );
    assert_eq!(e.steps[1].code.as_deref(), Some("U10"));
}

/// Started work in another project gives what's left of it in its remaining
/// late dates, as the calculation reads them.
#[test]
fn another_project_s_started_work_gives_its_remaining_late_date() {
    let mut s = chain(&[60, 60], 0);
    link_across(&mut s, 7, 2, 9);
    let mut other = other_project("2026-01-05 13:00", "2026-01-05 09:30");
    let u10 = other.activities.get_mut(&ActivityId(9)).unwrap();
    u10.status = ActivityStatus::InProgress;
    u10.actual_start = Some(at("2026-01-05 08:00"));
    u10.stored.remaining_late_start = Some(at("2026-01-05 09:15"));
    let e = why_among(&s, &other, 2, DateField::LateFinish);
    assert_eq!(e.steps[0].date, Some(at("2026-01-05 09:15")));
    assert_eq!(e.steps[1].date, Some(at("2026-01-05 09:15")));
}

/// Project 1, `OTHER`, with A1 and A2 sharing resource R1 under a limit of
/// one, and A3, three days with no resources, after A1; and project 2,
/// `SYN2`, whose A101 follows A2 across a link; with their stored dates
/// settled, and both leveled together (TF-043, item 19). A1 and A2 have the
/// same late start and no float, so A1 goes first by its ID (item 6).
fn leveled_together() -> ([Schedule; 2], Vec<ScheduleResult>) {
    use crate::level::fixture::{FIVE_DAY, assign, link, project, project_with_id, resource, task};
    let mut p1 = project();
    "OTHER".clone_into(&mut p1.project.short_name);
    resource(&mut p1, 1, Some(FIVE_DAY), Some(1.0));
    for id in [1, 2] {
        task(&mut p1, id, 8);
        assign(&mut p1, id, id, Some(1), 8.0);
    }
    task(&mut p1, 3, 24);
    link(&mut p1, 2, 1, 3, RelationshipType::FinishToStart, 0);
    let plain = schedule(&p1, &p1.project.options).unwrap();
    for (id, a) in &mut p1.activities {
        a.stored = plain.activities[id].values.clone();
    }
    let mut p2 = project_with_id(2);
    "SYN2".clone_into(&mut p2.project.short_name);
    task(&mut p2, 101, 8);
    link(&mut p2, 1, 2, 101, RelationshipType::FinishToStart, 0);
    p2.relationships
        .get_mut(&RelationshipId(1))
        .unwrap()
        .predecessor_project = ProjectId(1);
    let plain = crate::schedule_with_projects(&p2, &p2.project.options, &[p1.clone()]).unwrap();
    for (id, a) in &mut p2.activities {
        a.stored = plain.activities[id].values.clone();
    }
    // Project 1 holds the link too, as a file of both projects does.
    let shared = p2.relationships[&RelationshipId(1)].clone();
    p1.relationships.insert(shared.id, shared);
    let plain = crate::schedule_with_projects(&p1, &p1.project.options, &[p2.clone()]).unwrap();
    for (id, a) in &mut p1.activities {
        a.stored = plain.activities[id].values.clone();
    }
    let all = [p1, p2];
    let each: Vec<crate::OpenProject<'_>> = all
        .iter()
        .map(|s| crate::OpenProject {
            options: &s.project.options,
            plain: None,
        })
        .collect();
    let results =
        crate::level_open_together(&all, &each, totalfloat_model::Leveling::ResourceLimited)
            .unwrap();
    (all, results)
}

/// TF-043, item 19, and TF-030, item 10: A2 waits for A1 on R1, and A101's
/// leveled start reads A2's leveled finish across the link. Given project
/// 1's leveled result, the step names A2 and gives that leveled finish;
/// without it, the step says the stored file doesn't record the date.
#[test]
fn a_leveled_date_across_a_link_gives_the_other_project_s_leveled_date() {
    let ([p1, p2], results) = leveled_together();
    let all = [p1, p2.clone()];
    let (r1, r2) = (&results[0], &results[1]);
    assert_eq!(
        r1.activities[&ActivityId(2)].leveled_finish,
        Some(at("2026-01-06 16:00"))
    );
    let explained = explain_with_results(
        (&p2, &all),
        (r2, &[r1, r2]),
        ActivityId(101),
        DateField::LeveledStart,
    )
    .unwrap();
    let last = explained.steps.last().unwrap();
    assert_eq!(
        (last.activity, last.field, last.date),
        (
            ActivityId(2),
            DateField::LeveledFinish,
            Some(at("2026-01-06 16:00"))
        )
    );
    let text = explained.render();
    assert!(
        text.contains(
            "OTHER: A2 leveled finish 2026-01-06 16:00: as project OTHER, leveled with this \
             one, gives it; the trace ends at the link to another project"
        ),
        "{text}"
    );
    let without = explain_with_projects((&p2, &all), r2, ActivityId(101), DateField::LeveledStart)
        .unwrap()
        .render();
    assert!(
        without.contains(
            "OTHER: A2 leveled finish: as project OTHER gives it, which doesn't record this date"
        ),
        "{without}"
    );
}

/// TF-043, items 19 and 23: A3 finishes project 1 after A101, so the backward
/// pass over leveled dates holds A2 to A101's leveled late start across the
/// link, and the step gives it from project 2's result.
#[test]
fn a_leveled_late_date_across_a_link_gives_the_other_project_s_date() {
    let ([p1, p2], results) = leveled_together();
    let all = [p1.clone(), p2];
    let (r1, r2) = (&results[0], &results[1]);
    let explained = explain_with_results(
        (&p1, &all),
        (r1, &[r2]),
        ActivityId(2),
        DateField::LeveledLateFinish,
    )
    .unwrap();
    let last = explained.steps.last().unwrap();
    assert_eq!(last.activity, ActivityId(101), "{}", explained.render());
    assert_eq!(
        (last.field, last.date),
        (
            DateField::LeveledLateStart,
            r2.activities[&ActivityId(101)].leveled_late_start
        )
    );
    assert!(last.date.is_some());
}
