//! Tests for resource smoothing (`docs/rules/TF-045-resource-smoothing.md`).
//! Monday 2026-01-05 08:00 is the data date; the five-day calendar works
//! 08:00 to 16:00, so a day holds eight work hours.

use std::collections::BTreeSet;

use super::fixture::*;
use super::tests::{any_network, build, dates, level_by, leveled};
use crate::{DateField, DateProvenance, Held, ScheduleResult, Smoothing};
use proptest::prelude::*;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    ActivityId, ActivityStatus, Constraint, ConstraintType, Leveling, Minutes, RelationshipType,
    ResourceId, Schedule,
};

fn smoothed(s: &Schedule) -> ScheduleResult {
    level_by(s, Leveling::Smoothed).unwrap()
}

fn report(r: &ScheduleResult) -> Smoothing {
    r.leveling.as_ref().unwrap().smoothing.unwrap()
}

fn start_cause(r: &ScheduleResult, id: u64) -> DateProvenance {
    r.activities[&ActivityId(id)].provenance[&DateField::LeveledStart].clone()
}

/// A task of `hours` using `units` of `resource` in all.
fn uses(s: &mut Schedule, id: u64, hours: i64, resource: u64, units: f64) {
    task(s, id, hours);
    assign(s, id, id, Some(resource), units);
}

/// TF-045, items 3, 4, 6 and 8: two one-day activities on a resource with
/// room for both on Monday. Time-limited leveling puts both there; smoothing
/// moves the second to Wednesday, the latest of two equal days, and the
/// first stays, since moving it ties with where it is. The finish holds.
#[test]
fn a_peak_is_evened_out_with_the_finish_held() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(2.0));
    uses(&mut s, 1, 8, 1, 8.0);
    uses(&mut s, 2, 8, 1, 8.0);
    task(&mut s, 3, 24);
    let time_limited = level_by(&s, Leveling::TimeLimited).unwrap();
    assert_eq!(
        leveled(&time_limited, 2),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(time_limited.leveling.as_ref().unwrap().smoothing, None);
    let r = smoothed(&s);
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-07 08:00", "2026-01-07 16:00")
    );
    assert_eq!(
        r.project.leveled_finish,
        time_limited.project.leveled_finish
    );
    assert_eq!(
        start_cause(&r, 2),
        DateProvenance::Smoothed {
            resource: ResourceId(1),
            from: at("2026-01-05 08:00"),
        }
    );
    assert_ne!(start_cause(&r, 1), start_cause(&r, 2));
    assert_eq!(
        report(&r),
        Smoothing {
            sweeps: 2,
            moved: 1,
            capped: false,
            dropped: false,
        }
    );
    // A smoothed start isn't a resource delay, so no resource link leads
    // into it.
    assert!(
        r.leveling
            .as_ref()
            .unwrap()
            .resource_links
            .iter()
            .all(|l| l.successor != ActivityId(2))
    );
}

/// TF-045, item 9: placing again must leave demand at least as even. The
/// crew does 8 hours a day. Work in progress takes 4 on Monday, and Y,
/// with no float, takes 2 on Wednesday. Time-limited placement gives the
/// two movable tasks Monday and Tuesday: demand 8, 4, 2. The sweeps move
/// one to Wednesday (4, 4, 6), but placing again then puts the other on
/// Monday (8, 0, 6), which is less even, so smoothing is dropped.
#[test]
fn smoothing_is_dropped_when_placing_again_is_less_even() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    uses(&mut s, 1, 8, 1, 4.0);
    let a = s.activities.get_mut(&ActivityId(1)).unwrap();
    a.status = ActivityStatus::InProgress;
    a.actual_start = Some(at("2026-01-02 08:00"));
    uses(&mut s, 2, 8, 1, 4.0);
    uses(&mut s, 3, 8, 1, 4.0);
    task(&mut s, 4, 16);
    uses(&mut s, 5, 8, 1, 2.0);
    link(&mut s, 1, 4, 5, RelationshipType::FinishToStart, 0);
    let time_limited = level_by(&s, Leveling::TimeLimited).unwrap();
    let r = smoothed(&s);
    for id in 1..=5 {
        assert_eq!(leveled(&r, id), leveled(&time_limited, id), "activity {id}");
    }
    assert!(report(&r).dropped);
}

/// TF-045, item 9: placing again may not put work over a limit that fit
/// before, even on a day already over. R1 has 10 a day; fixed work takes 2
/// on Monday, 1.5 on Wednesday and 12 on Thursday, which is over already.
/// Moving A3 to Wednesday evens out R2 and R3, but placing again could then
/// leave A6 no room before its late start on Thursday.
#[test]
fn placing_again_puts_no_new_work_over_a_limit() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.25));
    resource(&mut s, 2, Some(FIVE_DAY), None);
    resource(&mut s, 3, Some(FIVE_DAY), None);
    let fixed = |s: &mut Schedule, id: u64, units: f64, on: &str| {
        uses(s, id, 8, 1, units);
        s.activities
            .get_mut(&ActivityId(id))
            .unwrap()
            .primary_constraint = Some(Constraint {
            kind: ConstraintType::MandatoryStart,
            date: Some(at(on)),
        });
    };
    fixed(&mut s, 1, 2.0, "2026-01-05 08:00");
    assign(&mut s, 12, 1, Some(2), 20.0);
    assign(&mut s, 13, 1, Some(3), 20.0);
    fixed(&mut s, 2, 1.5, "2026-01-07 08:00");
    fixed(&mut s, 3, 12.0, "2026-01-08 08:00");
    uses(&mut s, 4, 8, 1, 4.0);
    assign(&mut s, 42, 4, Some(2), 20.0);
    assign(&mut s, 43, 4, Some(3), 20.0);
    s.activities
        .get_mut(&ActivityId(4))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::FinishOnOrBefore,
        date: Some(at("2026-01-07 16:00")),
    });
    uses(&mut s, 5, 16, 1, 9.0);
    uses(&mut s, 6, 8, 1, 4.0);
    uses(&mut s, 7, 8, 1, 5.5);
    let time_limited = level_by(&s, Leveling::TimeLimited).unwrap();
    let r = smoothed(&s);
    assert!(put_over(&r).is_subset(&put_over(&time_limited)));
    assert!(r.project.leveled_finish <= time_limited.project.leveled_finish);
}

/// TF-045, item 9: a finish counts span activities. In the peak case, a
/// level of effort started by activity 2 runs to the end of the work it
/// spans, so moving activity 2 later would move that finish too, and
/// smoothing is dropped.
#[test]
fn a_span_finish_counts_for_the_finish_held() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(2.0));
    uses(&mut s, 1, 8, 1, 8.0);
    uses(&mut s, 2, 8, 1, 8.0);
    task(&mut s, 3, 24);
    task(&mut s, 4, 16).activity_type = totalfloat_model::ActivityType::LevelOfEffort;
    link(&mut s, 1, 2, 4, RelationshipType::StartToStart, 0);
    let time_limited = level_by(&s, Leveling::TimeLimited).unwrap();
    let r = smoothed(&s);
    let finish = |r: &ScheduleResult| r.project.leveled_finish;
    assert!(finish(&r) <= finish(&time_limited));
    assert!(report(&r).dropped);
    assert_eq!(leveled(&r, 2), leveled(&time_limited, 2));
}

/// TF-045, item 5.1: work in progress holds resource 2 on Monday, and the
/// other activity on Monday would even resource 2 out on Tuesday, but
/// resource 1's limit drops on Tuesday below what it needs, so it stays.
/// Without the drop it moves.
#[test]
fn a_move_over_a_limit_is_skipped() {
    let schedule = |drop: bool| {
        let mut s = project();
        let crew = resource(&mut s, 1, Some(FIVE_DAY), Some(10.0));
        if drop {
            crew.rates
                .push(rate(11, Some(at("2026-01-06 00:00")), Some(0.5)));
        }
        resource(&mut s, 2, Some(FIVE_DAY), None);
        uses(&mut s, 1, 8, 2, 8.0);
        let a = s.activities.get_mut(&ActivityId(1)).unwrap();
        a.status = ActivityStatus::InProgress;
        a.actual_start = Some(at("2026-01-02 08:00"));
        uses(&mut s, 2, 8, 1, 8.0);
        assign(&mut s, 3, 2, Some(2), 8.0);
        task(&mut s, 3, 16);
        s
    };
    let r = smoothed(&schedule(true));
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(report(&r).moved, 0);
    let r = smoothed(&schedule(false));
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
    assert_eq!(report(&r).moved, 1);
}

/// TF-045, item 5.3: the activity visited first can't move to Tuesday, its
/// last candidate, because its successor would then start after Tuesday
/// 08:00, where it is. The other moves to Wednesday instead.
#[test]
fn a_successor_bounds_a_move() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(2.0));
    uses(&mut s, 1, 8, 1, 8.0);
    uses(&mut s, 2, 8, 1, 8.0);
    task(&mut s, 3, 24);
    task(&mut s, 4, 8);
    link(&mut s, 1, 2, 4, RelationshipType::FinishToStart, 0);
    let r = smoothed(&s);
    assert_eq!(
        leveled(&r, 2),
        dates("2026-01-05 08:00", "2026-01-05 16:00")
    );
    assert_eq!(
        leveled(&r, 4),
        dates("2026-01-06 08:00", "2026-01-06 16:00")
    );
    assert_eq!(
        leveled(&r, 1),
        dates("2026-01-07 08:00", "2026-01-07 16:00")
    );
}

/// TF-045, item 2: work time-limited leveling had to put over a limit at
/// its late start stays there, and smoothing moves nothing onto a day
/// already full.
#[test]
fn work_over_a_limit_stays() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    uses(&mut s, 1, 8, 1, 8.0);
    uses(&mut s, 2, 8, 1, 8.0);
    task(&mut s, 3, 8);
    let time_limited = level_by(&s, Leveling::TimeLimited).unwrap();
    let r = smoothed(&s);
    for id in [1, 2, 3] {
        assert_eq!(leveled(&r, id), leveled(&time_limited, id), "activity {id}");
    }
    assert_eq!(report(&r).moved, 0);
    assert_eq!(
        r.leveling.as_ref().unwrap().overloads,
        time_limited.leveling.as_ref().unwrap().overloads
    );
}

/// The activities placed at their late start over a limit.
fn put_over(r: &ScheduleResult) -> BTreeSet<ActivityId> {
    r.leveling
        .as_ref()
        .unwrap()
        .overloads
        .iter()
        .flat_map(|o| &o.activities)
        .filter(|u| u.held == Some(Held::LateStart))
        .map(|u| u.activity)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// TF-045, items 5 and 9: on random networks every relationship holds on
    /// smoothed dates, every smoothed start is at or after its early start,
    /// no finish is later than under time-limited leveling, no activity is
    /// put over a limit that wasn't under it, and every day over a limit has
    /// work leveling held or put over on it.
    #[test]
    fn smoothing_keeps_logic_the_finish_and_limits(
        network in any_network(),
        tenths in 3_u32..11,
    ) {
        let s = build(&network, tenths, false);
        let time_limited = level_by(&s, Leveling::TimeLimited).unwrap();
        let r = smoothed(&s);
        prop_assert!(r.project.leveled_finish <= time_limited.project.leveled_finish);
        prop_assert!(put_over(&r).is_subset(&put_over(&time_limited)));
        for o in &r.leveling.as_ref().unwrap().overloads {
            prop_assert!(o.activities.iter().any(|u| u.held.is_some()), "{o:?}");
        }
        let five = WorkCalendar::new(&s.calendars[&FIVE_DAY]).unwrap();
        for (id, a) in &r.activities {
            prop_assert!(a.leveled_start.unwrap() >= a.values.early_start.unwrap(), "{id:?}");
        }
        for edge in s.relationships.values() {
            let pred = &r.activities[&edge.predecessor];
            let succ = &r.activities[&edge.successor];
            let (from, to) = match edge.kind {
                RelationshipType::FinishToStart => (pred.leveled_finish, succ.leveled_start),
                RelationshipType::StartToStart => (pred.leveled_start, succ.leveled_start),
                RelationshipType::FinishToFinish => (pred.leveled_finish, succ.leveled_finish),
                RelationshipType::StartToFinish => (pred.leveled_start, succ.leveled_finish),
            };
            let bound = five.add_work(from.unwrap(), edge.lag).unwrap();
            prop_assert!(
                five.work_between(bound, to.unwrap()) >= Minutes::ZERO,
                "{:?} broken: {:?} to {:?}", edge.id, bound, to
            );
        }
    }
}
