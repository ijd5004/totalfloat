//! Resources for the generated network (`network.rs`), for leveling
//! (`docs/rules/TF-043-resource-leveling.md`): 50 resources with a limit
//! each, one to three assignments on every activity, and a quarter of them
//! spread by a curve. No real schedule data.

use std::collections::BTreeMap;

use totalfloat_model::{
    Amounts, Assignment, AssignmentId, CURVE_POINTS, CalendarId, ResourceCurve, ResourceCurveId,
    ResourceId, ResourceRate, ResourceRateId, ResourceType, Schedule,
};

/// How many resources the network has.
pub const RESOURCES: usize = 50;

/// Each resource's limit, in units an hour.
const LIMIT: f64 = 2.0;

/// A small deterministic generator, as `network.rs` has.
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from((self.0 >> 33) % below as u64).unwrap_or(0)
    }
}

fn id(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// Adds [`RESOURCES`] resources with a limit of two units an hour, on the
/// five-day calendar or the six-day one, and gives every activity one to
/// three of them, at one or two units an hour for its whole duration. A
/// quarter of the assignments follow a bell curve, at one unit an hour.
pub fn add(schedule: &mut Schedule, seed: u64) {
    let mut random = Random(seed);
    for r in 1..=RESOURCES {
        let resource_id = ResourceId(id(r));
        schedule.resources.insert(
            resource_id,
            totalfloat_model::Resource {
                id: resource_id,
                short_name: format!("R{r}"),
                name: "Generated crew".to_owned(),
                kind: ResourceType::Labor,
                calendar: Some(CalendarId(if r % 5 == 0 { 2 } else { 1 })),
                parent: None,
                default_units_per_hour: None,
                rates: vec![ResourceRate {
                    id: ResourceRateId(id(r)),
                    effective: None,
                    prices: [None; 5],
                    max_units_per_hour: Some(LIMIT),
                    source: None,
                }],
                default_cost_follows_units: false,
                roles: Vec::new(),
                udfs: BTreeMap::new(),
                source: None,
            },
        );
    }
    let bell = ResourceCurveId(1);
    schedule.resource_curves.insert(
        bell,
        ResourceCurve {
            id: bell,
            name: "Generated bell".to_owned(),
            default: false,
            points: std::array::from_fn(|i| {
                let from_middle = i.abs_diff(CURVE_POINTS / 2);
                #[allow(clippy::cast_precision_loss, reason = "small numbers")]
                let weight = (CURVE_POINTS / 2 + 1 - from_middle) as f64;
                weight
            }),
            source: None,
        },
    );
    let activities: Vec<_> = schedule
        .activities
        .values()
        .map(|a| (a.id, a.remaining_duration))
        .collect();
    let project = schedule.project.id;
    for (activity, duration) in activities {
        let count = 1 + random.next(3);
        let first = random.next(RESOURCES);
        for k in 0..count {
            // Distinct resources: consecutive ones from a random first.
            let resource = ResourceId(id((first + k) % RESOURCES + 1));
            // The bell peaks at about 1.9 times its average, so a curved
            // assignment runs at one unit an hour to fit under the limit.
            let curve = (random.next(4) == 0).then_some(bell);
            let per_hour = 1.0 + f64::from(u8::from(curve.is_none() && random.next(2) == 0));
            #[allow(clippy::cast_precision_loss, reason = "durations are small")]
            let hours = duration.get() as f64 / 60.0;
            let assignment_id = AssignmentId(id(schedule.assignments.len() + 1));
            schedule.assignments.insert(
                assignment_id,
                Assignment {
                    id: assignment_id,
                    activity,
                    resource: Some(resource),
                    role: None,
                    cost_account: None,
                    project,
                    curve,
                    typed_spread: None,
                    amounts: Amounts {
                        remaining_units: Some(per_hour * hours),
                        ..Amounts::default()
                    },
                    udfs: BTreeMap::new(),
                    source: None,
                },
            );
        }
    }
}
