//! Tests for TF-043's daily limits, leveling calendar, demand and fit
//! (`docs/rules/TF-043-resource-leveling.md`, items 9 to 12).

use super::*;
use crate::level::fixture::*;
use proptest::prelude::*;
use totalfloat_model::{
    ActivityId, CURVE_POINTS, Minutes, ResourceCurve, ResourceCurveId, SpreadSegment, TypedSpread,
};

/// The pool of `s`'s resources.
fn pool(s: &Schedule) -> Pool<'_> {
    Pool::new(&[s]).unwrap()
}

/// The leveling calendar of activity `id` in `s`, compiled.
fn leveling_of(s: &Schedule, id: u64) -> (Calendar, WorkCalendar) {
    let pool = pool(s);
    let activity = &s.activities[&ActivityId(id)];
    let theirs: Vec<&Calendar> = resource_calendars(s, activity, &pool)
        .into_values()
        .collect();
    let model = leveling_calendar(&s.calendars[&activity.calendar], &theirs);
    let work = WorkCalendar::new(&model).unwrap();
    (model, work)
}

/// Activity `id`'s demand from `start` to `finish` on its leveling calendar.
fn demand_of(s: &Schedule, id: u64, start: &str, finish: &str) -> Demand {
    let (_, work) = leveling_of(s, id);
    let activity = &s.activities[&ActivityId(id)];
    demand(
        &uses(s, activity),
        (at(start), at(finish)),
        &work,
        s.project.data_date,
    )
    .unwrap()
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-9
}

/// The days of a demand on one resource, with their units.
fn days_of(demand: &Demand, resource: u64) -> Vec<(Date, f64)> {
    demand
        .iter()
        .filter(|((_, r), _)| *r == ResourceId(resource))
        .map(|((d, _), u)| (*d, *u))
        .collect()
}

/// TF-043, item 10: a rate taking effect during a day limits the rest of it.
#[test]
fn a_rate_taking_effect_mid_day_limits_the_rest_of_the_day() {
    let mut s = project();
    let r = resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    r.rates
        .push(rate(11, Some(at("2026-01-06 12:00")), Some(2.0)));
    task(&mut s, 1, 8);
    assign(&mut s, 1, 1, Some(1), 8.0);
    let mut pool = pool(&s);
    let r1 = ResourceId(1);
    assert_eq!(pool.limit(r1, day("2026-01-05")), Some(8.0));
    // Four hours at one unit, then four at two.
    assert_eq!(pool.limit(r1, day("2026-01-06")), Some(12.0));
    assert_eq!(pool.limit(r1, day("2026-01-07")), Some(16.0));
}

/// TF-043, item 10: a resource with no maximum in force has no limit and
/// isn't checked.
#[test]
fn a_resource_with_no_maximum_isnt_checked() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), None);
    resource(&mut s, 2, Some(FIVE_DAY), None)
        .rates
        .push(rate(20, None, None));
    task(&mut s, 1, 8);
    assign(&mut s, 1, 1, Some(1), 1000.0);
    assign(&mut s, 2, 1, Some(2), 1000.0);
    let mut pool = pool(&s);
    assert_eq!(pool.limit(ResourceId(1), day("2026-01-05")), None);
    assert_eq!(pool.limit(ResourceId(2), day("2026-01-05")), None);
    let demand = demand_of(&s, 1, "2026-01-05 08:00", "2026-01-05 16:00");
    assert_eq!(Profile::default().fits(&demand, &mut pool), Ok(()));
}

/// TF-043, item 10: a day with no work hours on the resource's calendar has a
/// limit of zero.
#[test]
fn a_day_the_resource_doesnt_work_has_a_limit_of_zero() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 8).calendar = SEVEN_DAY;
    assign(&mut s, 1, 1, Some(1), 1.0);
    let mut pool = pool(&s);
    assert_eq!(pool.limit(ResourceId(1), day("2026-01-10")), Some(0.0));
    let saturday = Demand::from([((day("2026-01-10"), ResourceId(1)), 0.01)]);
    assert_eq!(
        Profile::default().fits(&saturday, &mut pool),
        Err(Misfit {
            day: day("2026-01-10"),
            resource: ResourceId(1)
        })
    );
}

/// TF-043, item 11: an assignment's units spread by its curve, and by its
/// typed spread, over the activity's dates.
#[test]
fn demand_follows_a_curve_and_a_typed_spread() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(2.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(2.0));
    task(&mut s, 1, 16);
    // All of the curve's units in the first half of the work.
    let mut points = [0.0; CURVE_POINTS];
    for point in &mut points[1..=10] {
        *point = 10.0;
    }
    s.resource_curves.insert(
        ResourceCurveId(1),
        ResourceCurve {
            id: ResourceCurveId(1),
            name: "Front".to_owned(),
            default: false,
            points,
            source: None,
        },
    );
    assign(&mut s, 1, 1, Some(1), 16.0).curve = Some(ResourceCurveId(1));
    assign(&mut s, 2, 1, Some(2), 16.0).typed_spread = Some(TypedSpread {
        remaining: vec![
            SpreadSegment {
                units: 12.0,
                work: Minutes(480),
            },
            SpreadSegment {
                units: 4.0,
                work: Minutes(480),
            },
        ],
        ..TypedSpread::default()
    });
    let demand = demand_of(&s, 1, "2026-01-05 08:00", "2026-01-06 16:00");
    // Tuesday gets none of the curve's units, so it isn't listed.
    let curve = days_of(&demand, 1);
    assert_eq!(curve.len(), 1);
    assert!(close(curve[0].1, 16.0), "{curve:?}");
    let typed = days_of(&demand, 2);
    assert_eq!(typed.len(), 2);
    assert!(
        close(typed[0].1, 12.0) && close(typed[1].1, 4.0),
        "{typed:?}"
    );
}

/// TF-043, item 12: every resource on an activity is checked together, and a
/// misfit gives the first day without room and the lowest resource ID on it.
#[test]
fn two_resources_are_checked_together() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(&mut s, 2, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 16);
    assign(&mut s, 1, 1, Some(1), 16.0);
    assign(&mut s, 2, 1, Some(2), 16.0);
    task(&mut s, 2, 8);
    assign(&mut s, 3, 2, Some(2), 8.0);
    let mut pool = pool(&s);
    let demand = demand_of(&s, 1, "2026-01-05 08:00", "2026-01-06 16:00");
    let mut profile = Profile::default();
    assert_eq!(profile.fits(&demand, &mut pool), Ok(()));
    // R2 is full on Tuesday: the misfit is there, though R1 has room.
    profile.add(&demand_of(&s, 2, "2026-01-06 08:00", "2026-01-06 16:00"));
    assert_eq!(
        profile.fits(&demand, &mut pool),
        Err(Misfit {
            day: day("2026-01-06"),
            resource: ResourceId(2)
        })
    );
    // Both full on Monday: the first day, and on it the lowest ID.
    profile.add(&Demand::from([
        ((day("2026-01-05"), ResourceId(1)), 1.0),
        ((day("2026-01-05"), ResourceId(2)), 1.0),
    ]));
    assert_eq!(
        profile.fits(&demand, &mut pool),
        Err(Misfit {
            day: day("2026-01-05"),
            resource: ResourceId(1)
        })
    );
}

/// TF-043, item 12: demand and limit are compared rounded to hundredths.
#[test]
fn demand_and_limit_compare_at_hundredths() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 8);
    assign(&mut s, 1, 1, Some(1), 8.0);
    let mut pool = pool(&s);
    let monday = day("2026-01-05");
    let r1 = ResourceId(1);
    let mut profile = Profile::default();
    profile.add(&Demand::from([((monday, r1), 7.0)]));
    // 8.004 rounds to the limit of 8.00.
    let within = Demand::from([((monday, r1), 1.004)]);
    assert_eq!(profile.fits(&within, &mut pool), Ok(()));
    // 8.006 rounds to 8.01.
    let over = Demand::from([((monday, r1), 1.006)]);
    assert_eq!(
        profile.fits(&over, &mut pool),
        Err(Misfit {
            day: monday,
            resource: r1
        })
    );
}

/// TF-043, item 12: a day the activity puts no units on a resource needs
/// no room on it, even where work already placed is over the limit.
#[test]
fn a_day_with_no_units_needs_no_room() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 8);
    assign(&mut s, 1, 1, Some(1), 8.0);
    let mut pool = pool(&s);
    let monday = day("2026-01-05");
    let mut profile = Profile::default();
    profile.add(&Demand::from([((monday, ResourceId(1)), 9.0)]));
    let nothing = Demand::from([((monday, ResourceId(1)), 0.0)]);
    assert_eq!(profile.fits(&nothing, &mut pool), Ok(()));
}

/// TF-043, item 9: a seven-day activity with a five-day resource works only
/// weekdays, and none of its demand falls on Saturday or Sunday.
#[test]
fn a_seven_day_activity_with_a_five_day_resource_skips_the_weekend() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 24).calendar = SEVEN_DAY;
    assign(&mut s, 1, 1, Some(1), 24.0);
    let (model, work) = leveling_of(&s, 1);
    assert_eq!(
        (model.work_week.0[0].len(), model.work_week.0[6].len()),
        (0, 0)
    );
    assert_eq!(model.work_week.0[1], s.calendars[&SEVEN_DAY].work_week.0[1]);
    // Friday, then Monday and Tuesday.
    let start = at("2026-01-09 08:00");
    let finish = work.add_work(start, Minutes(24 * 60)).unwrap();
    assert_eq!(finish, at("2026-01-13 16:00"));
    let demand = demand_of(&s, 1, "2026-01-09 08:00", "2026-01-13 16:00");
    let days: Vec<_> = days_of(&demand, 1).into_iter().map(|(d, _)| d).collect();
    assert_eq!(
        days,
        [day("2026-01-09"), day("2026-01-12"), day("2026-01-13")]
    );
}

/// TF-043, item 9: on the days left, the activity keeps its own hours.
#[test]
fn the_days_left_keep_the_activity_s_hours() {
    let mut s = project();
    s.calendars.insert(
        CalendarId(3),
        calendar(3, "Long days", &[0, 1, 2, 3, 4, 5, 6], (7, 17)),
    );
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 24).calendar = CalendarId(3);
    assign(&mut s, 1, 1, Some(1), 24.0);
    let (model, _) = leveling_of(&s, 1);
    assert_eq!(
        model.work_week.0[1],
        s.calendars[&CalendarId(3)].work_week.0[1]
    );
    assert_eq!(model.work_week.0[0].len(), 0);
}

/// TF-043, items 9 and 10: a resource with no calendar of its own uses the
/// project's default calendar.
#[test]
fn a_resource_with_no_calendar_uses_the_project_default() {
    let mut s = project();
    resource(&mut s, 1, None, Some(1.0));
    task(&mut s, 1, 24).calendar = SEVEN_DAY;
    assign(&mut s, 1, 1, Some(1), 24.0);
    let (model, _) = leveling_of(&s, 1);
    assert_eq!(
        (model.work_week.0[0].len(), model.work_week.0[6].len()),
        (0, 0)
    );
    assert_eq!(
        pool(&s).calendar(ResourceId(1)).map(|c| c.id),
        Some(FIVE_DAY)
    );
}

/// TF-043, item 9: a holiday on the resource's calendar removes the day.
#[test]
fn a_holiday_on_the_resource_s_calendar_removes_the_day() {
    let mut s = project();
    let mut crew = calendar(3, "Crew", &[1, 2, 3, 4, 5], (8, 16));
    crew.exceptions.insert(day("2026-01-07"), Vec::new());
    s.calendars.insert(CalendarId(3), crew);
    resource(&mut s, 1, Some(CalendarId(3)), Some(1.0));
    task(&mut s, 1, 16);
    assign(&mut s, 1, 1, Some(1), 16.0);
    let (model, work) = leveling_of(&s, 1);
    assert_eq!(model.exceptions.get(&day("2026-01-07")), Some(&Vec::new()));
    let finish = work
        .add_work(at("2026-01-06 08:00"), Minutes(16 * 60))
        .unwrap();
    assert_eq!(finish, at("2026-01-08 16:00"));
    let mut pool = pool(&s);
    assert_eq!(pool.limit(ResourceId(1), day("2026-01-07")), Some(0.0));
}

/// TF-043, item 10: an assigned resource with no calendar to measure its
/// limit on is refused, rather than left unchecked.
#[test]
fn a_resource_with_a_missing_calendar_is_refused() {
    let mut s = project();
    resource(&mut s, 1, Some(CalendarId(99)), Some(1.0));
    task(&mut s, 1, 8);
    assign(&mut s, 1, 1, Some(1), 8.0);
    assert!(matches!(
        Pool::new(&[&s]),
        Err(EngineError::InvalidInput(_))
    ));
}

/// TF-043, item 9: an assignment by role alone adds no calendar.
#[test]
fn a_role_only_assignment_adds_no_calendar() {
    let mut s = project();
    task(&mut s, 1, 24).calendar = SEVEN_DAY;
    assign(&mut s, 1, 1, None, 24.0);
    let pool = pool(&s);
    let activity = &s.activities[&ActivityId(1)];
    assert_eq!(resource_calendars(&s, activity, &pool).len(), 0);
    assert_eq!(uses(&s, activity).len(), 0);
    let (model, _) = leveling_of(&s, 1);
    assert_eq!(model, s.calendars[&SEVEN_DAY]);
}

/// TF-043, item 11: days before the data date are left out.
#[test]
fn days_before_the_data_date_are_left_out() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 16);
    assign(&mut s, 1, 1, Some(1), 16.0);
    s.project.data_date = Some(at("2026-01-06 08:00"));
    let demand = demand_of(&s, 1, "2026-01-05 08:00", "2026-01-06 16:00");
    assert_eq!(days_of(&demand, 1), [(day("2026-01-06"), 8.0)]);
}

fn any_distribution() -> impl Strategy<Value = (u8, Vec<u32>, Vec<(u32, u32)>)> {
    (
        0_u8..3,
        proptest::collection::vec(0_u32..40, CURVE_POINTS),
        proptest::collection::vec((0_u32..50, 1_u32..2000), 1..5),
    )
}

/// TF-043, item 12: a half hundredth rounds up, also when floating point
/// sums it a few units in the last place short: 2.2 + 5.805 comes to
/// 8.004999999999999, and is 8.01, over a limit of 8 (#257). Values that
/// aren't a half hundredth keep their rounding, however large.
#[test]
fn a_half_hundredth_rounds_up_however_it_was_summed() {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(close(rounded(2.2 + 5.805), 8.01));
    assert!(close(rounded(-(2.2 + 5.805)), -8.01));
    assert!(!within(2.2, 5.805, Some(8.0)));
    assert!(within(2.2, 5.804, Some(8.0)));
    assert!(close(rounded(8.0), 8.0));
    assert!(close(rounded(8.004), 8.0));
    assert!(close(rounded(0.0), 0.0));
    assert!(close(rounded(5e9), 5e9));
}

proptest! {
    /// TF-043, item 11: the days of an activity's demand sum to its remaining
    /// units, to rounding, by any distribution and on the leveling calendar.
    #[test]
    fn demand_sums_to_the_remaining_units(
        units in 0.01_f64..1.0e5,
        offset in 0_i64..30 * 1440,
        hours in 0_i64..400,
        seven in any::<bool>(),
        (kind, halves, stretches) in any_distribution(),
    ) {
        let mut s = project();
        resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
        task(&mut s, 1, hours).calendar = if seven { SEVEN_DAY } else { FIVE_DAY };
        let mut points = [0.0; CURVE_POINTS];
        for (point, half) in points.iter_mut().zip(&halves) {
            *point = f64::from(*half) / 2.0;
        }
        points[1] += 1.0;
        s.resource_curves.insert(ResourceCurveId(1), ResourceCurve {
            id: ResourceCurveId(1),
            name: "Any".to_owned(),
            default: false,
            points,
            source: None,
        });
        let assignment = assign(&mut s, 1, 1, Some(1), units);
        match kind {
            0 => {}
            1 => assignment.curve = Some(ResourceCurveId(1)),
            _ => {
                assignment.typed_spread = Some(TypedSpread {
                    remaining: stretches
                        .iter()
                        .map(|&(u, w)| SpreadSegment {
                            units: f64::from(u),
                            work: Minutes(i64::from(w)),
                        })
                        .collect(),
                    ..TypedSpread::default()
                });
            }
        }
        let (_, work) = leveling_of(&s, 1);
        let start = work
            .next_work_instant(at("2026-01-05 08:00").checked_add(Minutes(offset)).unwrap())
            .unwrap();
        let finish = work.add_work(start, Minutes(hours * 60)).unwrap();
        let activity = &s.activities[&ActivityId(1)];
        let demand = demand(&uses(&s, activity), (start, finish), &work, s.project.data_date)
            .unwrap();
        let sum: f64 = demand.values().sum();
        prop_assert!((sum - units).abs() <= units * 1e-9, "{sum} of {units}");
        for (d, _) in demand.keys() {
            // No units on a weekend.
            prop_assert!(!matches!(d.weekday().index(), 0 | 6), "{d}");
        }
    }
}

/// TF-043, item 12: the room check rounds to hundredths, skips a resource
/// with no limit, and refuses a limit that isn't a number.
#[test]
fn room_is_within_the_rounded_limit() {
    assert!(within(7.0, 1.004, Some(8.0)));
    assert!(!within(7.0, 1.006, Some(8.0)));
    assert!(within(100.0, 100.0, None));
    assert!(!within(0.0, 1.0, Some(f64::NAN)));
}

/// Values kept by day read back as put, in day order, whether a day comes
/// after the first, before it, or far from both, down to the civil range's
/// first day.
#[test]
fn values_by_day_read_back_as_put() {
    let mut by_day = ByDay::default();
    let first = day("2026-01-05");
    let on = |days: i32| first.checked_add_days(days).unwrap();
    let start = day("0001-01-01").days_since(first);
    let days = [0, 3, -2, -40, 1, 20_000, -30_000, 3, start + 5, start];
    for (n, &d) in days.iter().enumerate() {
        by_day.put(on(d), f64::from(i32::try_from(n).unwrap()));
    }
    assert_eq!(by_day.get(on(0)), Some(0.0));
    assert_eq!(by_day.get(on(3)), Some(7.0));
    assert_eq!(by_day.get(on(-2)), Some(2.0));
    assert_eq!(by_day.get(on(-40)), Some(3.0));
    assert_eq!(by_day.get(on(20_000)), Some(5.0));
    assert_eq!(by_day.get(on(-30_000)), Some(6.0));
    assert_eq!(by_day.get(on(start)), Some(9.0));
    assert_eq!(by_day.get(on(-1)), None);
    assert_eq!(by_day.get(on(9)), None);
    let held: Vec<i32> = by_day.days().map(|(d, _)| d.days_since(first)).collect();
    assert_eq!(held, [start, start + 5, -30_000, -40, -2, 0, 1, 3, 20_000]);
    // Days far apart take a block each, and only empty places between.
    assert!(by_day.blocks.iter().flatten().count() <= 6);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// The demand placed and the limits, kept by day, read back what a map
    /// by day gives, put in any order, apart or in runs.
    #[test]
    fn values_by_day_match_a_map(
        puts in proptest::collection::vec((-4000_i32..4000, 0_i32..200, 0_u32..100), 1..40),
    ) {
        let mut by_day = ByDay::default();
        let mut map = BTreeMap::new();
        let first = day("2026-01-05");
        for &(d, run, v) in &puts {
            for k in 0..run {
                let on = first.checked_add_days(d + k).unwrap();
                by_day.put(on, f64::from(v));
                map.insert(on, f64::from(v));
            }
        }
        for d in -4001..4201 {
            let on = first.checked_add_days(d).unwrap();
            prop_assert_eq!(by_day.get(on), map.get(&on).copied());
        }
        prop_assert_eq!(by_day.days().collect::<Vec<_>>(), map.into_iter().collect::<Vec<_>>());
    }
}
