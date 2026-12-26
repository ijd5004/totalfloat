//! Tests for where a moved activity starts (TF-043, item 8).

use super::*;
use crate::level::capacity::{leveling_calendar, resource_calendars, uses};
use crate::level::fixture::*;
use proptest::prelude::*;
use totalfloat_model::{
    ActivityId, CURVE_POINTS, Calendar, ResourceCurve, ResourceCurveId, Schedule, SpreadSegment,
    TypedSpread,
};

/// Activity `id`'s leveling calendar, compiled.
fn leveling_of(s: &Schedule, pool: &Pool<'_>, id: u64) -> WorkCalendar {
    let activity = &s.activities[&ActivityId(id)];
    let theirs: Vec<&Calendar> = resource_calendars(s, activity, pool)
        .into_values()
        .collect();
    WorkCalendar::new(&leveling_calendar(
        &s.calendars[&activity.calendar],
        &theirs,
    ))
    .unwrap()
}

/// The first working minute at or after `from` and before `end` at which
/// the activity fits, found by trying each one.
fn minute_by_minute(
    mover: &Mover<'_>,
    (from, end): (DateTime, DateTime),
    profile: &Profile,
    pool: &mut Pool<'_>,
) -> Option<DateTime> {
    let mut t = mover.calendar.next_work_instant(from).unwrap();
    while t < end {
        if mover.fits(t, profile, pool).unwrap().is_ok() {
            return Some(t);
        }
        t = mover
            .calendar
            .next_work_instant(t.checked_add(Minutes(1)).unwrap())
            .unwrap();
    }
    None
}

/// TF-043, item 8: an activity whose first day has too few hours left to
/// fit starts inside the day, where no placed work ends.
#[test]
fn a_start_inside_a_day_fits_where_the_day_s_start_doesn_t() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // 16 hours at one unit an hour, over two days of eight.
    task(&mut s, 1, 16);
    assign(&mut s, 1, 1, Some(1), 16.0);
    let mut pool = Pool::new(&[&s]).unwrap();
    let calendar = leveling_of(&s, &pool, 1);
    let used = uses(&s, &s.activities[&ActivityId(1)]);
    let mover = Mover {
        uses: &used,
        calendar: &calendar,
        duration: Minutes(16 * 60),
        zero_task: false,
        data_date: s.project.data_date,
    };
    // Six of Monday's eight units and four of Tuesday's are taken.
    let mut profile = Profile::default();
    profile.add(&Demand::from([
        ((day("2026-01-05"), ResourceId(1)), 6.0),
        ((day("2026-01-06"), ResourceId(1)), 4.0),
    ]));
    // Started any time Monday, it puts 8 units on Tuesday, which has room
    // for 4. Started Tuesday at 12:00, it puts 4 on Tuesday, 8 on Wednesday
    // and 4 on Thursday, which fits; no placed work ends then.
    let found = mover
        .search(
            (at("2026-01-05 08:00"), at("2026-01-20 00:00")),
            &profile,
            &mut pool,
        )
        .unwrap();
    assert_eq!(found, Some(at("2026-01-06 12:00")));
    let brute = minute_by_minute(
        &mover,
        (at("2026-01-05 08:00"), at("2026-01-20 00:00")),
        &profile,
        &mut pool,
    );
    assert_eq!(found, brute);
}

/// TF-043, item 8: a curve whose units come late lets a later minute in a
/// day fit where the day's first doesn't.
#[test]
fn a_curve_makes_a_later_minute_fit() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 8);
    // Every unit in the last half of the work.
    let mut points = [0.0; CURVE_POINTS];
    for point in &mut points[11..=20] {
        *point = 10.0;
    }
    s.resource_curves.insert(
        ResourceCurveId(1),
        ResourceCurve {
            id: ResourceCurveId(1),
            name: "Back".to_owned(),
            default: false,
            points,
            source: None,
        },
    );
    assign(&mut s, 1, 1, Some(1), 8.0).curve = Some(ResourceCurveId(1));
    let mut pool = Pool::new(&[&s]).unwrap();
    let calendar = leveling_of(&s, &pool, 1);
    let used = uses(&s, &s.activities[&ActivityId(1)]);
    let mover = Mover {
        uses: &used,
        calendar: &calendar,
        duration: Minutes(8 * 60),
        zero_task: false,
        data_date: s.project.data_date,
    };
    // Monday is full; Tuesday has room for all of it.
    let mut profile = Profile::default();
    profile.add(&Demand::from([((day("2026-01-05"), ResourceId(1)), 8.0)]));
    // Started at 12:00, its last four hours, and all its units, are on
    // Tuesday; started any earlier, some fall on Monday.
    let window = (at("2026-01-05 08:00"), at("2026-01-20 00:00"));
    let found = mover.search(window, &profile, &mut pool).unwrap();
    assert_eq!(found, Some(at("2026-01-05 12:00")));
    assert_eq!(found, minute_by_minute(&mover, window, &profile, &mut pool));
}

/// TF-043, item 13: the search tries no minute at or after its end.
#[test]
fn the_search_stops_at_its_end() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    task(&mut s, 1, 8);
    assign(&mut s, 1, 1, Some(1), 16.0);
    let mut pool = Pool::new(&[&s]).unwrap();
    let calendar = leveling_of(&s, &pool, 1);
    let used = uses(&s, &s.activities[&ActivityId(1)]);
    let mover = Mover {
        uses: &used,
        calendar: &calendar,
        duration: Minutes(8 * 60),
        zero_task: false,
        data_date: s.project.data_date,
    };
    let window = (at("2026-01-05 08:00"), at("2026-01-10 00:00"));
    let found = mover
        .search(window, &Profile::default(), &mut pool)
        .unwrap();
    // Two units an hour on a resource with one doesn't fit at a day's
    // start; started at noon, it puts eight units on each of two days.
    assert_eq!(found, Some(at("2026-01-05 12:00")));
    assert_eq!(
        found,
        minute_by_minute(&mover, window, &Profile::default(), &mut pool)
    );
    let early = (at("2026-01-05 08:00"), at("2026-01-05 12:00"));
    assert_eq!(
        mover.search(early, &Profile::default(), &mut pool).unwrap(),
        None
    );
}

/// TF-043, items 8 and 12: the day's last working minute is tried where a
/// full day ahead gets no units from it there.
#[test]
fn the_last_minute_of_a_day_can_fit() {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    // 9,620 minutes: a twentieth is 481, so started at Monday 15:59 the
    // first twentieth, which has no units, covers Monday's last minute and
    // all of Tuesday.
    task(&mut s, 1, 0).remaining_duration = Minutes(9620);
    let mut points = [1.0; CURVE_POINTS];
    points[0] = 0.0;
    points[1] = 0.0;
    s.resource_curves.insert(
        ResourceCurveId(1),
        ResourceCurve {
            id: ResourceCurveId(1),
            name: "Late start".to_owned(),
            default: false,
            points,
            source: None,
        },
    );
    assign(&mut s, 1, 1, Some(1), 10.0).curve = Some(ResourceCurveId(1));
    let mut pool = Pool::new(&[&s]).unwrap();
    let calendar = leveling_of(&s, &pool, 1);
    let used = uses(&s, &s.activities[&ActivityId(1)]);
    let mover = Mover {
        uses: &used,
        calendar: &calendar,
        duration: Minutes(9620),
        zero_task: false,
        data_date: s.project.data_date,
    };
    // Tuesday is already over its limit.
    let mut profile = Profile::default();
    profile.add(&Demand::from([((day("2026-01-06"), ResourceId(1)), 9.0)]));
    let window = (at("2026-01-05 08:00"), at("2026-01-06 00:00"));
    let found = mover.search(window, &profile, &mut pool).unwrap();
    assert_eq!(found, Some(at("2026-01-05 15:59")));
    assert_eq!(found, minute_by_minute(&mover, window, &profile, &mut pool));
}

/// A curve, a typed spread or none.
fn any_shape() -> impl Strategy<Value = (u8, Vec<u32>, Vec<(u32, u32)>)> {
    (
        0_u8..3,
        proptest::collection::vec(0_u32..20, CURVE_POINTS),
        proptest::collection::vec((0_u32..20, 60_u32..900), 1..4),
    )
}

/// Units already placed on each of the first fourteen days, in tenths.
fn any_load() -> impl Strategy<Value = Vec<u32>> {
    proptest::collection::vec(0_u32..90, 14)
}

/// The starts the search and a minute-by-minute search find for one
/// activity on two resources: its hours, its curve, typed spread or even
/// spread, its rate in tenths of a unit an hour, the tenths already placed
/// on each resource on each of the first fourteen days, how many minutes
/// after Monday 08:00 the search starts, whether it and resource 2 work
/// seven days, and whether it uses resource 2.
#[allow(clippy::too_many_arguments, reason = "the randomized test's inputs")]
fn searches(
    hours: i64,
    (kind, points, stretches): (u8, &[u32], &[(u32, u32)]),
    rate: u32,
    loads: (&[u32], &[u32]),
    offset: i64,
    seven: bool,
    two: bool,
) -> (Option<DateTime>, Option<DateTime>) {
    let mut s = project();
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
    resource(
        &mut s,
        2,
        Some(if seven { SEVEN_DAY } else { FIVE_DAY }),
        Some(1.5),
    );
    task(&mut s, 1, hours).calendar = if seven { SEVEN_DAY } else { FIVE_DAY };
    let mut curve = [0.0; CURVE_POINTS];
    for (point, value) in curve.iter_mut().zip(points) {
        *point = f64::from(*value);
    }
    curve[20] += 1.0;
    s.resource_curves.insert(
        ResourceCurveId(1),
        ResourceCurve {
            id: ResourceCurveId(1),
            name: "Any".to_owned(),
            default: false,
            points: curve,
            source: None,
        },
    );
    #[allow(clippy::cast_precision_loss, reason = "small numbers")]
    let units = hours as f64 * f64::from(rate) / 10.0;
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
    if two {
        assign(&mut s, 2, 1, Some(2), units / 2.0);
    }
    let mut pool = Pool::new(&[&s]).unwrap();
    let calendar = leveling_of(&s, &pool, 1);
    let used = uses(&s, &s.activities[&ActivityId(1)]);
    let mover = Mover {
        uses: &used,
        calendar: &calendar,
        duration: Minutes(hours * 60),
        zero_task: false,
        data_date: s.project.data_date,
    };
    let mut profile = Profile::default();
    for (resource, load) in [(1, loads.0), (2, loads.1)] {
        for (n, tenths) in load.iter().enumerate() {
            let d = day("2026-01-05")
                .checked_add_days(i32::try_from(n).unwrap())
                .unwrap();
            profile.add(&Demand::from([(
                (d, ResourceId(resource)),
                f64::from(*tenths) / 10.0,
            )]));
        }
    }
    let from = at("2026-01-05 08:00").checked_add(Minutes(offset)).unwrap();
    let window = (from, at("2026-01-26 00:00"));
    let found = mover.search(window, &profile, &mut pool).unwrap();
    let brute = minute_by_minute(&mover, window, &profile, &mut pool);
    (found, brute)
}

/// TF-043, items 8 and 12: started at Friday 09:33, the activity puts
/// 10.8 × 387/720 = 5.805 units on resource 1 beside the 2.2 placed there,
/// 8.005 in all, which rounds to 8.01 and is over the limit of 8. Summed in
/// floating point it comes to 8.004999999999999, which once rounded to 8.00
/// and fit, so the minute-by-minute search found 09:33 where the search
/// found 09:34 (#257).
#[test]
fn a_total_half_a_hundredth_over_the_limit_is_over() {
    let (found, brute) = searches(
        12,
        (2, &[0; CURVE_POINTS], &[(1, 71)]),
        9,
        (
            &[0, 0, 0, 0, 0, 0, 0, 0, 45, 9, 44, 22, 0, 0],
            &[0, 0, 5, 46, 50, 22, 79, 65, 72, 65, 75, 69, 68, 60],
        ),
        7036,
        true,
        true,
    );
    assert_eq!(brute, Some(at("2026-01-16 09:34")));
    assert_eq!(found, brute);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// TF-043, item 8: the start found is the one a minute-by-minute search
    /// finds, for curves, typed spreads and even spreads, on two resources.
    #[test]
    fn the_start_found_matches_a_minute_by_minute_search(
        hours in 1_i64..30,
        (kind, points, stretches) in any_shape(),
        rate in 1_u32..12,
        loads in (any_load(), any_load()),
        offset in 0_i64..5 * 1440,
        seven in any::<bool>(),
        two in any::<bool>(),
    ) {
        let (found, brute) = searches(
            hours,
            (kind, &points, &stretches),
            rate,
            (&loads.0, &loads.1),
            offset,
            seven,
            two,
        );
        prop_assert_eq!(found, brute);
    }
}
