//! Tests for leveled late dates and resource-aware total float
//! (`docs/rules/TF-043-resource-leveling.md`, item 23). Monday 2026-01-05
//! 08:00 is the data date; the five-day calendar works 08:00 to 16:00.

use super::fixture::*;
use super::link_tests::{kim, uses_resource};
use super::tests::{
    any_network, build, crewed, cross_link, level, level_with, store, store_with, two_projects,
};
use crate::{DateField, DateProvenance, ScheduleResult};
use proptest::prelude::*;
use totalfloat_model::{
    ActivityId, ActivityType, Constraint, ConstraintType, DateTime, RelationshipType, Schedule,
};

const FS: RelationshipType = RelationshipType::FinishToStart;

/// An activity's resource-aware float in hours.
pub(super) fn float(r: &ScheduleResult, id: u64) -> i64 {
    r.activities[&ActivityId(id)]
        .resource_aware_float
        .unwrap()
        .get()
        / 60
}

fn late(r: &ScheduleResult, id: u64) -> (DateTime, DateTime) {
    let a = &r.activities[&ActivityId(id)];
    (
        a.leveled_late_start.unwrap(),
        a.leveled_late_finish.unwrap(),
    )
}

/// What set an activity's leveled late finish, looking through calendar
/// moves.
pub(super) fn why_late(r: &ScheduleResult, id: u64) -> DateProvenance {
    r.activities[&ActivityId(id)].provenance[&DateField::LeveledLateFinish]
        .driver()
        .clone()
}

/// TF-043, items 23 and 24, on Kim's worked example: A, B, C and G have no
/// float; D has 3 days and F 2. The backward pass gives E 7 days (Kim 2003,
/// §3.2.3, Figure 3.5), and the float check's link from E to F leaves it 4
/// (§3.2.4, Figure 3.8).
#[test]
fn kim_s_example_floats() {
    let r = level(&kim()).unwrap();
    let floats: Vec<i64> = (1..=7).map(|id| float(&r, id) / 8).collect();
    assert_eq!(floats, [0, 0, 0, 3, 4, 2, 0]);
    // B's late finish comes from its resource link to C.
    assert!(matches!(
        why_late(&r, 2),
        DateProvenance::ResourceLink {
            from: ActivityId(3),
            from_date: DateField::LeveledLateStart,
            ..
        }
    ));
}

/// TF-043, item 23, on Kim's phantom-float example (Kim 2003, §1.4, Figure
/// 1.1): with one unit of the resource, B and C share it and C waits for B.
/// Through the logic alone B and A would have two days of float; through
/// the resource link they have none.
#[test]
fn kim_s_phantom_float_example() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 16);
    uses_resource(&mut s, 2, 24, (1, 1.0));
    uses_resource(&mut s, 3, 16, (1, 1.0));
    task(&mut s, 4, 16);
    for (id, (pred, succ)) in [(1, 2), (1, 3), (2, 4), (3, 4)].into_iter().enumerate() {
        link(&mut s, u64::try_from(id).unwrap() + 1, pred, succ, FS, 0);
    }
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(3)].leveled_start,
        Some(at("2026-01-12 08:00"))
    );
    let floats: Vec<i64> = (1..=4).map(|id| float(&r, id)).collect();
    assert_eq!(floats, [0, 0, 0, 0]);
}

/// Two eight-hour activities on resource 1, a unit an hour: A2 waits for
/// A1, with a resource link from A1.
pub(super) fn hand_off() -> Schedule {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    s
}

/// TF-043, item 23: a must-finish-by date before the leveled finish gives
/// negative float, carried back through the resource link.
#[test]
fn a_must_finish_by_date_before_the_leveled_finish() {
    let mut s = hand_off();
    s.project.must_finish_by = Some(at("2026-01-05 16:00"));
    let r = level(&s).unwrap();
    assert_eq!(float(&r, 2), -8);
    assert_eq!(float(&r, 1), -8);
    assert_eq!(why_late(&r, 2), DateProvenance::MustFinishBy);
}

/// TF-043, items 23 and 27: where causes are equal, a relationship comes
/// before a resource link, and resource links come by the other activity's
/// ID.
#[test]
fn equal_causes_in_the_tie_order() {
    // A1 hands resource 1 to A2 and leads A3 by a relationship; both start
    // Tuesday 08:00 at the latest.
    let mut s = hand_off();
    task(&mut s, 3, 8);
    link(&mut s, 1, 1, 3, FS, 0);
    let r = level(&s).unwrap();
    assert_eq!(float(&r, 1), 0);
    assert!(matches!(
        why_late(&r, 1),
        DateProvenance::Relationship {
            from: ActivityId(3),
            ..
        }
    ));
    // A1 hands resource 1 to A3 and resource 2 to A2, each at Tuesday 08:00.
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    uses_resource(&mut s, 1, 8, (1, 1.0));
    assign(&mut s, 9, 1, Some(2), 8.0);
    uses_resource(&mut s, 2, 8, (2, 1.0));
    uses_resource(&mut s, 3, 8, (1, 1.0));
    let r = level(&s).unwrap();
    assert_eq!(r.leveling.as_ref().unwrap().resource_links.len(), 2);
    assert!(matches!(
        why_late(&r, 1),
        DateProvenance::ResourceLink {
            from: ActivityId(2),
            ..
        }
    ));
}

/// TF-043, item 23, with TF-026 item 8: under the open-ends option an
/// activity with no successors counts back from its own leveled finish, and
/// one with a resource link out isn't an open end.
#[test]
fn an_open_end() {
    let mut s = hand_off();
    // A3 runs all week and sets the finish.
    task(&mut s, 3, 40);
    let r = level(&s).unwrap();
    // Without the option, A2 can slip to Friday, and A1 with it.
    assert_eq!((float(&r, 1), float(&r, 2)), (24, 24));
    s.project.options.make_open_ended_critical = true;
    let r = level(&s).unwrap();
    assert_eq!(why_late(&r, 2), DateProvenance::OpenEnd);
    assert_eq!((float(&r, 1), float(&r, 2)), (0, 0));
    assert!(matches!(
        why_late(&r, 1),
        DateProvenance::ResourceLink { .. }
    ));
}

/// TF-043, item 23, with TF-016: a mandatory start holds the leveled late
/// start, and its predecessor counts back from it.
#[test]
fn a_mandatory_date() {
    let mut s = hand_off();
    task(&mut s, 3, 40);
    s.activities
        .get_mut(&ActivityId(2))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-07 08:00")),
    });
    let r = level(&s).unwrap();
    assert_eq!(late(&r, 2).0, at("2026-01-07 08:00"));
    assert_eq!(float(&r, 2), 0);
    // A1 fits Monday. Slipped past Tuesday it meets A2, so the float check
    // links it to A2 (item 24), and it can slip a day.
    assert_eq!(float(&r, 1), 8);
}

/// TF-043, item 23, with TF-027: a level of effort's leveled late dates span
/// the leveled late dates of the work it spans.
#[test]
fn a_span() {
    let mut s = hand_off();
    task(&mut s, 3, 8).activity_type = ActivityType::LevelOfEffort;
    link(&mut s, 1, 1, 3, RelationshipType::StartToStart, 0);
    link(&mut s, 2, 2, 3, RelationshipType::FinishToFinish, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        late(&r, 3),
        (at("2026-01-05 08:00"), at("2026-01-06 16:00"))
    );
    assert_eq!(float(&r, 3), 0);
    assert_eq!(why_late(&r, 3), DateProvenance::LoeSpan);
}

/// TF-043, items 19 and 23: the projects opened together are one network,
/// a resource link between them carries float back, and the result is the
/// same whichever project is listed first.
#[test]
fn two_projects_opened_together() {
    let (mut p1, mut p2) = two_projects();
    // Project 1 runs to Wednesday. Project 2 counts float from the latest
    // finish of the projects opened together (TF-031, item 5).
    task(&mut p1, 2, 24);
    p2.project.options.float_from_project_finish = false;
    store(&mut p1);
    store(&mut p2);
    let forward = [p1.clone(), p2.clone()];
    let backward = [p2.clone(), p1.clone()];
    let r1 = level_with(&p1, &forward);
    let r2 = level_with(&p2, &forward);
    assert_eq!(r1, level_with(&p1, &backward));
    assert_eq!(r2, level_with(&p2, &backward));
    // A1 goes Monday and hands the resource to A101, Tuesday. A101 counts
    // back from Wednesday, project 1's finish, so has a day of float.
    assert_eq!(float(&r2, 101), 8);
    assert_eq!(why_late(&r2, 101), DateProvenance::OpenedProjectsFinish);
    // From its own project's finish A1 would have two days; the link to
    // A101 leaves it one.
    assert_eq!(float(&r1, 1), 8);
    assert!(matches!(
        why_late(&r1, 1),
        DateProvenance::ResourceLink {
            from: ActivityId(101),
            ..
        }
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// TF-043, item 23: with no resource delays and leveling calendars equal
    /// to the activities' own, the leveled late dates and resource-aware
    /// float are the plain late dates and total float.
    #[test]
    fn without_delays_the_plain_late_dates_return(
        network in any_network(),
        tenths in 3_u32..11,
    ) {
        let mut s = build(&network, tenths, false);
        for resource in s.resources.values_mut() {
            for rate in &mut resource.rates {
                rate.max_units_per_hour = None;
            }
        }
        let r = level(&s).unwrap();
        for (id, a) in &r.activities {
            prop_assert_eq!(a.leveled_start, a.values.early_start, "{:?}", id);
            prop_assert_eq!(a.leveled_late_start, a.values.remaining_late_start, "{:?}", id);
            prop_assert_eq!(a.leveled_late_finish, a.values.remaining_late_finish, "{:?}", id);
            prop_assert_eq!(a.resource_aware_float, a.values.total_float, "{:?}", id);
        }
        prop_assert!(r.leveling.unwrap().resource_links.is_empty());
    }
}

/// TF-043, item 27: `explain` names the resource link behind a leveled late
/// finish.
#[test]
fn a_late_finish_from_a_resource_link_is_explained() {
    let s = hand_off();
    let r = level(&s).unwrap();
    let lines = crate::explain(&s, &r, ActivityId(1), DateField::LeveledLateFinish)
        .unwrap()
        .lines();
    assert_eq!(
        lines,
        [
            "A1 leveled late finish 2026-01-05 16:00: resource link: it hands resource R1 on to A2, \
             by its leveled late start, moved from 2026-01-06 08:00 to working time \
             on calendar 1",
            "A2 leveled late start 2026-01-06 08:00: its leveled late finish and its duration",
            "A2 leveled late finish 2026-01-06 16:00: project finish",
        ]
    );
}

/// TF-043, item 23: a level of effort's leveled late dates run on its
/// leveling calendar. On the seven-day calendar with a five-day crew, it
/// can't finish on the Saturday its neighbor finishes.
#[test]
fn a_level_of_effort_s_late_dates_skip_its_resource_s_days_off() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), None);
    task(&mut s, 1, 48).calendar = SEVEN_DAY;
    let loe = task(&mut s, 2, 8);
    loe.activity_type = ActivityType::LevelOfEffort;
    loe.calendar = SEVEN_DAY;
    assign(&mut s, 2, 2, Some(1), 8.0);
    link(&mut s, 1, 1, 2, RelationshipType::StartToStart, 0);
    link(&mut s, 2, 1, 2, RelationshipType::FinishToFinish, 0);
    let r = level(&s).unwrap();
    assert_eq!(late(&r, 1).1, at("2026-01-10 16:00"));
    assert_eq!(late(&r, 2).1, at("2026-01-09 16:00"));
}

/// TF-043, item 23, with TF-027: a WBS summary with nothing to span keeps
/// the leveled late dates the pass gives it.
#[test]
fn a_wbs_summary_with_nothing_to_span() {
    let mut s = hand_off();
    let summary = task(&mut s, 3, 8);
    summary.activity_type = ActivityType::WbsSummary;
    summary.wbs = totalfloat_model::WbsId(2);
    let r = level(&s).unwrap();
    assert_eq!(late(&r, 3).1, at("2026-01-06 16:00"));
    assert_eq!(float(&r, 3), 8);
}

/// TF-043, item 27, with TF-014 item 11: among relationships that give the
/// same leveled late date, the lowest ID is the cause, whether it runs to
/// another project or not.
#[test]
fn equal_relationships_record_the_lowest_id_across_projects() {
    let mut p1 = project();
    task(&mut p1, 1, 8);
    task(&mut p1, 2, 8);
    link(&mut p1, 5, 1, 2, FS, 0);
    store(&mut p1);
    let mut p2 = project_with_id(2);
    task(&mut p2, 101, 8);
    cross_link(&mut p2, 1, (1, 1), 101);
    store_with(&mut p2, &[p1.clone()]);
    // Project 1 holds the link too, as a file of both projects does.
    let mut shared = p2.relationships[&totalfloat_model::RelationshipId(1)].clone();
    shared.successor_project = p2.project.id;
    p1.relationships.insert(shared.id, shared);
    store_with(&mut p1, &[p2.clone()]);
    let r1 = level_with(&p1, &[p1.clone(), p2.clone()]);
    assert!(matches!(
        why_late(&r1, 1),
        DateProvenance::Relationship {
            from: ActivityId(101),
            ..
        }
    ));
}

/// TF-043, items 5 and 23: a loop of links between projects through work
/// with a mandatory start, which placement levels, gets leveled late dates
/// too: the mandatory date holds whatever follows it.
#[test]
fn a_loop_between_projects_through_a_mandatory_date() {
    let (mut p1, mut p2) = two_projects();
    p2.activities
        .get_mut(&ActivityId(101))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-05 08:00")),
    });
    cross_link(&mut p2, 1, (1, 1), 101);
    cross_link(&mut p1, 2, (2, 101), 1);
    for s in [&mut p1, &mut p2] {
        for a in s.activities.values_mut() {
            a.stored.early_start = Some(at("2026-01-05 08:00"));
            a.stored.early_finish = Some(at("2026-01-05 16:00"));
            a.stored.late_start = a.stored.early_start;
            a.stored.late_finish = a.stored.early_finish;
        }
    }
    let all = [p1.clone(), p2.clone()];
    let r1 = level_with(&p1, &all);
    let r2 = level_with(&p2, &all);
    assert_eq!(late(&r2, 101).0, at("2026-01-05 08:00"));
    assert!(r1.activities[&ActivityId(1)].leveled_late_start.is_some());
}

/// TF-043, item 23, with TF-027: a span doesn't set the finish the pass
/// counts back from, as in the plain pass.
#[test]
fn a_span_doesn_t_set_the_finish() {
    let mut s = hand_off();
    // A level of effort with a link into its start only runs its own 40
    // hours, past the end of the work.
    task(&mut s, 3, 40).activity_type = ActivityType::LevelOfEffort;
    link(&mut s, 1, 1, 3, RelationshipType::StartToStart, 0);
    let r = level(&s).unwrap();
    assert!(r.activities[&ActivityId(3)].leveled_finish > Some(at("2026-01-06 16:00")));
    assert_eq!(float(&r, 2), 0);
    assert_eq!(float(&r, 1), 0);
}
