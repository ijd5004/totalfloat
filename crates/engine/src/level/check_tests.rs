//! Tests for the float check (`docs/rules/TF-043-resource-leveling.md`,
//! item 24). Monday 2026-01-05 08:00 is the data date; the five-day calendar
//! works 08:00 to 16:00.

use super::capacity::{Pool, Profile, demand, uses};
use super::fixture::*;
use super::late_tests::{float, why_late};
use super::link_tests::{kim, uses_resource};
use super::tests::{any_network, build, level, level_by};
use crate::{DateProvenance, ResourceLinkSource, ScheduleResult, activity_leveling_calendar};
use proptest::prelude::*;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{ActivityId, Leveling, Minutes, RelationshipType, ResourceId, Schedule};

const FS: RelationshipType = RelationshipType::FinishToStart;

/// What set an activity's leveled late start, looking through calendar
/// moves.
fn why_late_start(r: &ScheduleResult, id: u64) -> DateProvenance {
    r.activities[&ActivityId(id)].provenance[&crate::DateField::LeveledLateStart]
        .driver()
        .clone()
}

/// The float-check links as (predecessor, successor, resource).
fn checked(r: &ScheduleResult) -> Vec<(u64, u64, u64)> {
    r.leveling
        .as_ref()
        .unwrap()
        .resource_links
        .iter()
        .filter(|l| l.source == ResourceLinkSource::FloatCheck)
        .map(|l| (l.predecessor.0, l.successor.0, l.resource.0))
        .collect()
}

/// TF-043, item 24, on Kim's worked example: E can't slip through its 7
/// days, because F takes resource B; the check links E to F (Kim 2003,
/// §3.2.4, Figure 3.8).
#[test]
fn kim_s_example_links_e_to_f() {
    let r = level(&kim()).unwrap();
    assert_eq!(checked(&r), [(5, 6, 2)]);
    assert!(matches!(
        why_late(&r, 5),
        DateProvenance::ResourceLink {
            from: ActivityId(6),
            ..
        }
    ));
}

/// A schedule whose A9 runs all week, so other work has float to Friday.
fn a_week() -> Schedule {
    let mut s = project();
    task(&mut s, 9, 40);
    s
}

/// TF-043, item 24, step 3: with no one taking its room, a limit that falls
/// bounds the late start.
#[test]
fn a_bound_with_no_candidate() {
    let mut s = a_week();
    // One unit an hour, none from Wednesday.
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0))
        .rates
        .push(rate(11, Some(at("2026-01-07 00:00")), Some(0.0)));
    uses_resource(&mut s, 1, 8, (1, 1.0));
    let r = level(&s).unwrap();
    assert_eq!(float(&r, 1), 8);
    assert_eq!(
        why_late_start(&r, 1),
        DateProvenance::FloatCheckBound {
            resource: ResourceId(1),
            day: day("2026-01-07"),
            using: vec![],
        }
    );
    assert_eq!(checked(&r), []);
    let lines = crate::explain(&s, &r, ActivityId(1), crate::DateField::LeveledLateStart)
        .unwrap()
        .lines();
    assert_eq!(
        lines[0],
        "A1 leveled late start 2026-01-06 08:00: float check: a minute later it needed more of \
         resource R1 on 2026-01-07 than its limit"
    );
}

/// TF-043, item 24, step 2: on Wednesday A3 takes resource 1 and resource
/// 2's limit falls to none. Resource 1 gives a link to A3, resource 2 a
/// bound, and the bound is the earlier.
#[test]
fn two_resources_one_link_and_one_bound() {
    let mut s = a_week();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0))
        .rates
        .push(rate(21, Some(at("2026-01-07 00:00")), Some(0.0)));
    uses_resource(&mut s, 1, 8, (1, 1.0));
    assign(&mut s, 11, 1, Some(2), 8.0);
    task(&mut s, 2, 16);
    uses_resource(&mut s, 3, 8, (1, 1.0));
    link(&mut s, 1, 2, 3, FS, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(3)].leveled_start,
        Some(at("2026-01-07 08:00"))
    );
    assert_eq!(checked(&r), [(1, 3, 1)]);
    assert_eq!(float(&r, 1), 8);
    assert!(matches!(
        why_late_start(&r, 1),
        DateProvenance::FloatCheckBound {
            resource: ResourceId(2),
            ..
        }
    ));
}

/// TF-043, item 24, step 2: a link that would close a loop is left out. A3
/// leads A1 by a negative-lag link, so A1 can't link to it, and resource 1
/// bounds A1 instead.
#[test]
fn a_link_that_would_close_a_loop_is_left_out() {
    let mut s = a_week();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    uses_resource(&mut s, 1, 8, (1, 1.0));
    task(&mut s, 2, 16);
    uses_resource(&mut s, 3, 8, (1, 1.0));
    link(&mut s, 1, 2, 3, FS, 0);
    link(&mut s, 2, 3, 1, FS, -40);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(1)].leveled_start,
        Some(at("2026-01-05 08:00"))
    );
    assert_eq!(checked(&r), []);
    assert_eq!(float(&r, 1), 8);
    assert!(matches!(
        why_late_start(&r, 1),
        DateProvenance::FloatCheckBound {
            resource: ResourceId(1),
            ..
        }
    ));
}

/// TF-043, items 14 and 24: under `time_limited`, A2 and A3 both take
/// resource 1 all Tuesday, over its limit. A1, on Monday, has no room a
/// minute later, and either one moved a minute earlier takes its room, so
/// it links to both.
#[test]
fn time_limited_work_over_a_full_day() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    uses_resource(&mut s, 1, 8, (1, 1.0));
    task(&mut s, 9, 8);
    for (id, after) in [(2, 4), (3, 5)] {
        uses_resource(&mut s, id, 8, (1, 1.0));
        task(&mut s, after, 32);
        link(&mut s, id, 9, id, FS, 0);
        link(&mut s, after, id, after, FS, 0);
    }
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    let start = |id| r.activities[&ActivityId(id)].leveled_start.unwrap();
    assert_eq!(
        (start(1), start(2), start(3)),
        (
            at("2026-01-05 08:00"),
            at("2026-01-06 08:00"),
            at("2026-01-06 08:00")
        )
    );
    assert_eq!(checked(&r), [(1, 2, 1), (1, 3, 1)]);
    assert_eq!(float(&r, 1), 0);
}

/// TF-043, item 24: activities are checked by latest leveled finish first.
/// A1 on Monday, A3 on Wednesday and A5 on Friday share resource 1, and A5
/// leads A1 by a negative-lag link. A3 is checked first and links to A5;
/// A1's link to A3 would then close a loop, so resource 1 bounds A1.
#[test]
fn the_latest_leveled_finish_is_checked_first() {
    let mut s = project();
    task(&mut s, 9, 80);
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    uses_resource(&mut s, 1, 8, (1, 1.0));
    task(&mut s, 2, 16);
    uses_resource(&mut s, 3, 8, (1, 1.0));
    link(&mut s, 1, 2, 3, FS, 0);
    task(&mut s, 4, 32);
    uses_resource(&mut s, 5, 8, (1, 1.0));
    link(&mut s, 2, 4, 5, FS, 0);
    link(&mut s, 3, 5, 1, FS, -40);
    let r = level(&s).unwrap();
    let start = |id| r.activities[&ActivityId(id)].leveled_start.unwrap();
    assert_eq!(
        (start(1), start(3), start(5)),
        (
            at("2026-01-05 08:00"),
            at("2026-01-07 08:00"),
            at("2026-01-09 08:00")
        )
    );
    assert_eq!(checked(&r), [(3, 5, 1)]);
    assert!(matches!(
        why_late_start(&r, 1),
        DateProvenance::FloatCheckBound { .. }
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// TF-043, item 24, on random networks: with every other activity at
    /// its leveled dates, each activity fits at every working minute from
    /// its leveled start up to the earliest of its leveled late start and
    /// the start at which a successor through a relationship or a resource
    /// link would move.
    #[test]
    fn every_minute_inside_the_float_has_room(
        network in any_network(),
        tenths in 3_u32..11,
    ) {
        let s = build(&network, tenths, true);
        let r = level(&s).unwrap();
        let five = WorkCalendar::new(&s.calendars[&FIVE_DAY]).unwrap();
        let mut pool = Pool::new(&[&s]).unwrap();
        let spread = |id: ActivityId, start, finish| {
            let a = &s.activities[&id];
            demand(&uses(&s, a), (start, finish), &five, s.project.data_date).unwrap()
        };
        let mut profile = Profile::default();
        for (&id, a) in &r.activities {
            let start = a.leveled_start.unwrap();
            profile.add(&spread(id, start, a.leveled_finish.unwrap().max(start)));
        }
        let links = &r.leveling.as_ref().unwrap().resource_links;
        for (&id, a) in &r.activities {
            let own_uses = uses(&s, &s.activities[&id]);
            if own_uses.is_empty() || a.resource_aware_float.unwrap() <= Minutes::ZERO {
                continue;
            }
            let calendar =
                WorkCalendar::new(&activity_leveling_calendar(&s, &s.activities[&id], &[]).unwrap())
                    .unwrap();
            let (start, finish) = (a.leveled_start.unwrap(), a.leveled_finish.unwrap());
            let own = spread(id, start, finish.max(start));
            let duration = calendar.work_between(start, finish);
            // Units summed in another order than placement's can differ in
            // the last bits, which decides a total of exactly half a
            // hundredth over the limit.
            let room = |demand: &super::capacity::Demand, pool: &mut Pool<'_>| {
                demand.iter().all(|(&(day, resource), &units)| {
                    let placed = profile.on(resource, day)
                        - own.get(&(day, resource)).copied().unwrap_or(0.0)
                        - 1e-9;
                    super::capacity::within(placed, units, pool.limit(resource, day))
                })
            };
            if !room(&own, &mut pool) {
                continue;
            }
            // Successors this activity would move: by relationships, on its
            // own calendar, and by resource links.
            let moves = |finish: totalfloat_model::DateTime| {
                s.relationships.values().filter(|e| e.predecessor == id).any(|e| {
                    let bound = five.add_work(finish, e.lag).unwrap();
                    let succ = r.activities[&e.successor].leveled_start.unwrap();
                    five.work_between(bound, succ) < Minutes::ZERO
                }) || links.iter().filter(|l| l.predecessor == id).any(|l| {
                    let bound = calendar.add_work(finish, l.lag).unwrap();
                    let succ = r.activities[&l.successor].leveled_start.unwrap();
                    calendar.work_between(bound, succ) < Minutes::ZERO
                })
            };
            let late = a.leveled_late_start.unwrap();
            let mut x = 1;
            loop {
                let at = calendar.spot(start).plus(Minutes(x)).unwrap().start().unwrap();
                if at > late {
                    break;
                }
                let end = calendar.add_work(at, duration).unwrap();
                if moves(end) {
                    break;
                }
                let demand = demand(&own_uses, (at, end), &calendar, s.project.data_date).unwrap();
                prop_assert!(room(&demand, &mut pool), "{id:?} at {at:?}");
                x += 1;
            }
        }
    }
}
