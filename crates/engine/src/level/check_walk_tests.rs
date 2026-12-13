//! Tests that the float check's walk (TF-043, item 24, step 1) finds what
//! spreading the demand at each start finds.

use super::*;
use crate::level::capacity::{leveling_calendar, resource_calendars, uses};
use crate::level::fixture::*;
use proptest::prelude::*;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    CURVE_POINTS, Calendar, ResourceCurve, ResourceCurveId, Schedule, SpreadSegment, TypedSpread,
};

/// Activity 1's leveling calendar, compiled.
fn leveling_of(s: &Schedule, pool: &Pool<'_>) -> WorkCalendar {
    let activity = &s.activities[&ActivityId(1)];
    let theirs: Vec<&Calendar> = resource_calendars(s, activity, pool)
        .into_values()
        .collect();
    WorkCalendar::new(&leveling_calendar(
        &s.calendars[&activity.calendar],
        &theirs,
    ))
    .unwrap()
}

/// The demand bit for bit, so a difference in the last bit shows.
fn bits(demand: &Demand) -> Vec<((Date, ResourceId), u64)> {
    demand.iter().map(|(&k, v)| (k, v.to_bits())).collect()
}

/// A curve, a typed spread or none, for each of two uses.
fn any_shape() -> impl Strategy<Value = (u8, Vec<u32>, Vec<(u32, u32)>)> {
    (
        0_u8..3,
        proptest::collection::vec(0_u32..20, CURVE_POINTS),
        proptest::collection::vec((0_u32..20, 60_u32..900), 1..4),
    )
}

/// Units already placed on each of the first 21 days, in tenths.
fn any_load() -> impl Strategy<Value = Vec<u32>> {
    proptest::collection::vec(0_u32..120, 21)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// TF-043, item 24, step 1: at every working minute of a week and a
    /// half, the walk's fit check gives what spreading the demand and
    /// checking each day gives, and its demand is the spread's to the last
    /// bit. The activity has its own demand placed, so it comes off, and
    /// up to three uses, two of them on one resource, each even, on a curve
    /// or typed, over a weekend, a holiday and a data date.
    #[test]
    fn the_walk_finds_what_the_spread_finds(
        hours in 1_i64..60,
        shapes in proptest::collection::vec(any_shape(), 3),
        rates in proptest::collection::vec(1_u32..12, 3),
        loads in (any_load(), any_load()),
        offset in 0_i64..3 * 1440,
        seven in any::<bool>(),
        third in any::<bool>(),
        holiday in proptest::option::of(0_i32..14),
        data_date in proptest::option::of(0_i64..10 * 1440),
    ) {
        let mut s = project();
        resource(&mut s, 1, Some(FIVE_DAY), Some(1.0));
        resource(&mut s, 2, Some(if seven { SEVEN_DAY } else { FIVE_DAY }), Some(1.5));
        if let Some(holiday) = holiday {
            let off = day("2026-01-05").checked_add_days(holiday).unwrap();
            s.calendars.get_mut(&FIVE_DAY).unwrap().exceptions.insert(off, vec![]);
        }
        task(&mut s, 1, hours).calendar = if seven { SEVEN_DAY } else { FIVE_DAY };
        s.project.data_date = data_date.map(|m| at("2026-01-05 00:00").checked_add(Minutes(m)).unwrap());
        let count = if third { 3 } else { 2 };
        for (n, ((kind, points, stretches), rate)) in shapes.iter().zip(&rates).take(count).enumerate() {
            let id = u64::try_from(n).unwrap() + 1;
            let mut curve = [0.0; CURVE_POINTS];
            for (point, value) in curve.iter_mut().zip(points) {
                *point = f64::from(*value);
            }
            curve[20] += 1.0;
            s.resource_curves.insert(ResourceCurveId(id), ResourceCurve {
                id: ResourceCurveId(id),
                name: "Any".to_owned(),
                default: false,
                points: curve,
                source: None,
            });
            #[allow(clippy::cast_precision_loss, reason = "small numbers")]
            let units = hours as f64 * f64::from(*rate) / 10.0;
            // The first and third use share resource 1.
            let on = if n == 1 { 2 } else { 1 };
            let assignment = assign(&mut s, id, 1, Some(on), units);
            match kind {
                0 => {}
                1 => assignment.curve = Some(ResourceCurveId(id)),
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
        }
        let mut pool = Pool::new(&[&s]).unwrap();
        let calendar = leveling_of(&s, &pool);
        let used = uses(&s, &s.activities[&ActivityId(1)]);
        let mover = Mover {
            uses: &used,
            calendar: &calendar,
            duration: Minutes(hours * 60),
            zero_task: false,
            data_date: s.project.data_date,
        };
        let start = calendar
            .next_work_instant(at("2026-01-05 08:00").checked_add(Minutes(offset)).unwrap())
            .unwrap();
        let own = mover.demand(start).unwrap();
        let mut profile = Profile::default();
        profile.add(&own);
        for (resource, load) in [(1, &loads.0), (2, &loads.1)] {
            for (n, tenths) in load.iter().enumerate() {
                let d = day("2026-01-05").checked_add_days(i32::try_from(n).unwrap()).unwrap();
                profile.add(&Demand::from([((d, ResourceId(resource)), f64::from(*tenths) / 10.0)]));
            }
        }
        let without = Without { own: &own, profile: &profile };
        let mut table = Table {
            profile: &profile,
            first: start.date(),
            places: BTreeMap::new(),
            days: Vec::new(),
        };
        let mut look = Look { without: &without, table: &mut table, pool: &mut pool };
        let origin = midnight(start.date()).unwrap();
        let x0 = calendar.work_between(origin, start).get();
        let mut walk = Walk::new(&mover, origin, x0 + 60 * 60).unwrap();
        prop_assert_eq!(walk.at(x0).unwrap(), start);
        prop_assert_eq!(bits(&walk.demand(x0).unwrap()), bits(&own));
        walk.take_off(&own);
        // Every working minute for 60 hours of work, in a shuffled order
        // so a day's answer doesn't lean on the start before it.
        let mut starts: Vec<i64> = (x0..x0 + 60 * 60).collect();
        let len = starts.len();
        for k in 0..len {
            starts.swap(k, (k * 7919 + 13) % len);
        }
        for x in starts {
            let at = walk.at(x).unwrap();
            let spread = mover.demand(at).unwrap();
            prop_assert_eq!(bits(&walk.demand(x).unwrap()), bits(&spread), "demand at {}", at);
            let fits = walk.fits(x, &mut look).unwrap();
            prop_assert_eq!(fits, without.fits(&spread, look.pool).is_ok(), "room at {}", at);
        }
    }
}
