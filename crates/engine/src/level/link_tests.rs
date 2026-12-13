//! Tests for resource links (`docs/rules/TF-043-resource-leveling.md`, item
//! 22). Monday 2026-01-05 08:00 is the data date; the five-day calendar works
//! 08:00 to 16:00.

use super::capacity::{demand, uses};
use super::fixture::*;
use super::tests::{any_network, build, crewed, level, level_by, level_with, store, two_projects};
use crate::{
    DateField, DateProvenance, ResourceLink, ResourceLinkSource, ScheduleResult,
    activity_leveling_calendar,
};
use proptest::prelude::*;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    ActivityId, CalendarId, Constraint, ConstraintType, Date, Leveling, Minutes, RelationshipType,
    ResourceId, Schedule,
};

/// The placement links as (predecessor, successor, resource, day, lag
/// hours).
fn links(r: &ScheduleResult) -> Vec<(u64, u64, u64, Date, i64)> {
    r.leveling
        .as_ref()
        .unwrap()
        .resource_links
        .iter()
        .filter(|l| l.source == ResourceLinkSource::Placement)
        .map(|l| {
            assert_eq!(l.lag.get() % 60, 0, "{l:?}");
            (
                l.predecessor.0,
                l.successor.0,
                l.resource.0,
                l.day,
                l.lag.get() / 60,
            )
        })
        .collect()
}

/// A task of `hours` on `resource` at `per_hour` units an hour.
pub(super) fn uses_resource(
    s: &mut Schedule,
    id: u64,
    hours: i64,
    (resource, per_hour): (u64, f64),
) {
    task(s, id, hours);
    #[allow(clippy::cast_precision_loss, reason = "small numbers")]
    assign(s, id, id, Some(resource), hours as f64 * per_hour);
}

/// Kim's worked example (Kim 2003, §3.2, Table 3.2), in hours on an
/// eight-hour day: resource 1 (Kim's type A) has a limit of two, resource 2
/// (type B) one, and each activity uses one unit an hour of the resource it
/// names. Activities 1 to 7 are Kim's A to G.
pub(super) fn kim() -> Schedule {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(2.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 16);
    uses_resource(&mut s, 2, 32, (1, 1.0));
    uses_resource(&mut s, 3, 40, (1, 1.0));
    uses_resource(&mut s, 4, 48, (1, 1.0));
    uses_resource(&mut s, 5, 16, (2, 1.0));
    uses_resource(&mut s, 6, 24, (2, 1.0));
    task(&mut s, 7, 16);
    let fs = RelationshipType::FinishToStart;
    for (id, (pred, succ)) in [
        (1, 2),
        (1, 3),
        (1, 4),
        (1, 5),
        (2, 6),
        (3, 7),
        (4, 7),
        (5, 7),
        (6, 7),
    ]
    .into_iter()
    .enumerate()
    {
        link(&mut s, u64::try_from(id).unwrap() + 1, pred, succ, fs, 0);
    }
    s
}

/// TF-043, item 22, on Kim's worked example: C waits for B to hand on
/// resource A, the one placement link, with no lag.
#[test]
fn kim_s_example_links_b_to_c() {
    let r = level(&kim()).unwrap();
    let start = |id| r.activities[&ActivityId(id)].leveled_start.unwrap();
    assert_eq!(start(3), at("2026-01-13 08:00"));
    assert_eq!(links(&r), [(2, 3, 1, day("2026-01-12"), 0)]);
}

/// TF-043, item 22: one activity hands the resource on to the next.
#[test]
fn a_single_hand_off() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level(&s).unwrap();
    assert_eq!(
        r.leveling.unwrap().resource_links,
        [ResourceLink {
            predecessor: ActivityId(1),
            successor: ActivityId(2),
            resource: ResourceId(1),
            day: day("2026-01-05"),
            lag: Minutes::ZERO,
            source: ResourceLinkSource::Placement,
            driving: true,
        }]
    );
}

/// Calendar 3: Monday to Friday, all day.
const WEEKDAYS_ALL_DAY: CalendarId = CalendarId(3);

fn with_weekdays_all_day(s: &mut Schedule) {
    s.calendars.insert(
        WEEKDAYS_ALL_DAY,
        calendar(3, "Weekdays all day", &[1, 2, 3, 4, 5], (0, 24)),
    );
}

/// Two activities fill Monday on resource 1, which has a limit of eight a
/// day, at `first` and `second` units an hour; the second runs on
/// `calendar`. A3 then needs 7.993 units on its first day: either one moved
/// a minute later leaves it room, and both together don't.
fn two_candidates(first: f64, second: (f64, CalendarId)) -> Schedule {
    let mut s = project();
    with_weekdays_all_day(&mut s);
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, first);
    let (per_hour, calendar) = second;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "whole hours from small numbers"
    )]
    let hours = ((8.0 - 8.0 * first) / per_hour).round() as i64;
    crewed(&mut s, 2, hours, per_hour);
    s.activities.get_mut(&ActivityId(2)).unwrap().calendar = calendar;
    task(&mut s, 3, 8);
    assign(&mut s, 3, 3, Some(1), 7.993);
    s
}

/// TF-043, item 22, step 3: when neither candidate takes A3's room alone
/// and both together do, the one with the most units that day gets the
/// link, then the latest leveled finish, then the lowest ID.
#[test]
fn the_joint_trial_picks_one_candidate() {
    // A1 has 4.8 units Monday and A2 3.2.
    let r = level(&two_candidates(0.6, (0.4, FIVE_DAY))).unwrap();
    assert_eq!(links(&r), [(1, 3, 1, day("2026-01-05"), 0)]);
    // Equal units and finishes: the lowest ID.
    let r = level(&two_candidates(0.5, (0.5, FIVE_DAY))).unwrap();
    assert_eq!(links(&r), [(1, 3, 1, day("2026-01-05"), 0)]);
    // A2 works through the evening to Tuesday 00:00, the later finish, and
    // its link's lag is the eight hours its calendar works before A3 starts.
    let r = level(&two_candidates(0.5, (0.25, WEEKDAYS_ALL_DAY))).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].leveled_finish,
        Some(at("2026-01-06 00:00"))
    );
    assert_eq!(links(&r), [(2, 3, 1, day("2026-01-05"), 8)]);
}

/// TF-043, item 22: a gap that only the predecessor's calendar works counts
/// in the lag, measured on its leveling calendar.
#[test]
fn a_lag_counts_the_predecessor_s_working_time() {
    let mut s = project();
    with_weekdays_all_day(&mut s);
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // A1 works Monday 08:00 to Tuesday 00:00 at half a unit an hour.
    crewed(&mut s, 1, 16, 0.5);
    s.activities.get_mut(&ActivityId(1)).unwrap().calendar = WEEKDAYS_ALL_DAY;
    crewed(&mut s, 2, 8, 1.0);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].leveled_start,
        Some(at("2026-01-06 08:00"))
    );
    assert_eq!(links(&r), [(1, 2, 1, day("2026-01-05"), 8)]);
}

/// TF-043, item 22, step 4: a start held by a limit that rises has no
/// hand-off to link.
#[test]
fn a_start_held_by_a_limit_rise_gets_no_link() {
    let mut s = project();
    // One unit an hour, two from Wednesday.
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0))
        .rates
        .push(rate(11, Some(at("2026-01-07 00:00")), Some(2.0)));
    crewed(&mut s, 1, 8, 1.0);
    // Three units an hour for eight hours: from 13:20 Tuesday.
    crewed(&mut s, 2, 8, 3.0);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].leveled_start,
        Some(at("2026-01-06 13:20"))
    );
    assert!(matches!(
        r.activities[&ActivityId(2)].provenance[&DateField::LeveledStart],
        DateProvenance::ResourceLimit { .. }
    ));
    assert_eq!(links(&r), []);
}

/// TF-043, item 22: each resource without room gives its own links, in
/// resource ID order.
#[test]
fn two_resources_on_one_activity() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    uses_resource(&mut s, 1, 8, (2, 1.0));
    uses_resource(&mut s, 2, 8, (1, 1.0));
    uses_resource(&mut s, 3, 8, (1, 1.0));
    assign(&mut s, 4, 3, Some(2), 8.0);
    let r = level(&s).unwrap();
    assert_eq!(
        links(&r),
        [
            (1, 3, 2, day("2026-01-05"), 0),
            (2, 3, 1, day("2026-01-05"), 0)
        ]
    );
}

/// TF-043, item 22: a start inside a day, after a candidate that finished
/// earlier that day, gets a link whose lag is the gap.
#[test]
fn a_start_inside_a_day_gets_a_lag() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    let fs = RelationshipType::FinishToStart;
    let ss = RelationshipType::StartToStart;
    // A1 starts A2 at 09:00 Monday; A2 runs to 09:00 Tuesday: 7 units
    // Monday and 1 Tuesday.
    task(&mut s, 1, 1);
    crewed(&mut s, 2, 8, 1.0);
    link(&mut s, 1, 1, 2, fs, 0);
    // A4 waits for A3 and uses 1 unit all Tuesday.
    task(&mut s, 3, 8);
    crewed(&mut s, 4, 8, 0.125);
    link(&mut s, 2, 3, 4, fs, 0);
    // A5 follows A2 and A4 by start-to-start links, so it is placed after
    // them, and needs a unit an hour for 16 hours: Tuesday has room for 6.
    crewed(&mut s, 5, 16, 1.0);
    link(&mut s, 3, 2, 5, ss, 0);
    link(&mut s, 4, 4, 5, ss, 0);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(5)].leveled_start,
        Some(at("2026-01-06 10:00"))
    );
    // A2, finished at 09:00, moved a minute later puts a minute's work on
    // Tuesday. A4 still uses the resource then, so isn't a candidate.
    assert_eq!(links(&r), [(2, 5, 1, day("2026-01-06"), 1)]);
}

/// TF-043, items 9 and 22: a seven-day activity on a five-day resource
/// waits over the weekend for the hand-off.
#[test]
fn a_seven_day_activity_with_a_five_day_resource() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 40, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    s.activities.get_mut(&ActivityId(2)).unwrap().calendar = SEVEN_DAY;
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].leveled_start,
        Some(at("2026-01-12 08:00"))
    );
    assert_eq!(links(&r), [(1, 2, 1, day("2026-01-09"), 0)]);
}

/// TF-043, items 19 and 22: a link between two projects opened together,
/// which both projects report.
#[test]
fn a_link_between_projects_opened_together() {
    let (mut p1, mut p2) = two_projects();
    store(&mut p1);
    store(&mut p2);
    let all = [p1.clone(), p2.clone()];
    for s in [&p1, &p2] {
        let r = level_with(s, &all);
        assert_eq!(links(&r), [(1, 101, 1, day("2026-01-05"), 0)]);
    }
}

/// TF-043, items 14 and 22: under `time_limited`, work placed at its late
/// start over a limit gets no link.
#[test]
fn time_limited_work_at_its_late_start_gets_no_link() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    crewed(&mut s, 2, 8, 1.0);
    let r = level_by(&s, Leveling::TimeLimited).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].leveled_start,
        Some(at("2026-01-05 08:00"))
    );
    assert_eq!(links(&r), []);
}

/// TF-043, item 22: a candidate whose link would close a loop is passed
/// over. A1 has a mandatory start, so is placed first, though A2 leads it
/// by a negative-lag link.
#[test]
fn a_link_that_would_close_a_loop_is_left_out() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    crewed(&mut s, 1, 8, 1.0);
    s.activities
        .get_mut(&ActivityId(1))
        .unwrap()
        .primary_constraint = Some(Constraint {
        kind: ConstraintType::MandatoryStart,
        date: Some(at("2026-01-05 08:00")),
    });
    crewed(&mut s, 2, 8, 1.0);
    link(&mut s, 1, 2, 1, RelationshipType::FinishToStart, -16);
    let r = level(&s).unwrap();
    assert_eq!(
        r.activities[&ActivityId(2)].leveled_start,
        Some(at("2026-01-06 08:00"))
    );
    assert_eq!(links(&r), []);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// TF-043, item 22, on random networks: every placement link has no
    /// slack at the leveled dates, its predecessor used the resource on the
    /// day recorded, its successor's start waited for room, and a second run
    /// finds the same links.
    #[test]
    fn placement_links_hold_at_the_leveled_dates(
        network in any_network(),
        tenths in 3_u32..11,
    ) {
        let s = build(&network, tenths, false);
        let r = level(&s).unwrap();
        let found = &r.leveling.as_ref().unwrap().resource_links;
        prop_assert_eq!(found, &level(&s).unwrap().leveling.unwrap().resource_links);
        for l in found.iter().filter(|l| l.source == ResourceLinkSource::Placement) {
            let pred = &r.activities[&l.predecessor];
            let succ = &r.activities[&l.successor];
            let activity = &s.activities[&l.predecessor];
            let calendar =
                WorkCalendar::new(&activity_leveling_calendar(&s, activity, &[]).unwrap()).unwrap();
            let (start, finish) = (pred.leveled_start.unwrap(), pred.leveled_finish.unwrap());
            prop_assert!(finish <= succ.leveled_start.unwrap(), "{l:?}");
            prop_assert_eq!(calendar.work_between(finish, succ.leveled_start.unwrap()), l.lag);
            let units = demand(&uses(&s, activity), (start, finish.max(start)), &calendar,
                s.project.data_date).unwrap();
            prop_assert!(units.get(&(l.day, l.resource)).is_some_and(|u| *u > 1e-9), "{l:?}");
            prop_assert!(matches!(
                succ.provenance[&DateField::LeveledStart],
                DateProvenance::ResourceLimit { .. }
            ), "{l:?}");
        }
    }
}
