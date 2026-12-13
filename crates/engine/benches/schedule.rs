//! How long a schedule takes (docs/ARCHITECTURE.md#cross-cutting-concerns).
#![forbid(unsafe_code)]
#![allow(missing_docs, reason = "criterion's macros generate public items")]

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use totalfloat_engine::{
    DateField, DateProvenance, ResourceLinkSource, schedule, schedule_reusing,
};
use totalfloat_model::{ActivityId, Leveling, Minutes, Schedule, ScheduleOptions};

#[path = "support/chains.rs"]
mod chains;
#[path = "support/leveling.rs"]
mod leveling;
#[path = "support/network.rs"]
mod network;

fn scheduling(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule");
    group.sample_size(10);
    for activities in [1_000, 10_000, 100_000] {
        let input = network::generate(activities, 42);
        group.throughput(Throughput::Elements(activities as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(activities),
            &input,
            |b, input| {
                b.iter(|| schedule(black_box(input), &input.project.options));
            },
        );
    }
    group.finish();
}

/// One pass over the app's 50,000-activity benchmark schedule, the
/// pass every edit preview needs.
fn one_pass(c: &mut Criterion) {
    let mut group = c.benchmark_group("pass");
    group.sample_size(10);
    let input = chains::generate(50_000);
    group.throughput(Throughput::Elements(50_000));
    group.bench_function("chains-50000", |b| {
        b.iter(|| schedule(black_box(&input), &input.project.options));
    });
    group.finish();
}

/// The same schedule calculated again after one edit, taking what it can
/// from the calculation before it: a local edit, shortening an
/// activity near the end of one path by half a day, which moves the dates or
/// float of that path's thousand activities, and the app bench's edit,
/// lengthening A1, the first activity of a path, which moves the project
/// finish and so every activity's late dates and float. Every path is equally
/// long, so lengthening anything moves the finish.
fn after_an_edit(c: &mut Criterion) {
    let mut group = c.benchmark_group("reuse");
    group.sample_size(10);
    let input = chains::generate(50_000);
    let options = &input.project.options;
    // A first calculation keeps what it worked out, which a plain pass doesn't.
    group.bench_function("chains-50000-kept", |b| {
        b.iter(|| schedule_reusing(black_box(&input), options, (&[], None), None));
    });
    let Ok(before) = schedule_reusing(&input, options, (&[], None), None) else {
        return;
    };
    for (name, id, minutes) in [("local", 49_990, -240), ("a1", 1, 60 * 24)] {
        let mut edited = input.clone();
        if let Some(a) = edited.activities.get_mut(&ActivityId(id)) {
            a.remaining_duration = Minutes(a.remaining_duration.get() + minutes);
        }
        group.bench_function(format!("chains-50000-{name}"), |b| {
            b.iter(|| schedule_reusing(black_box(&edited), options, (&[], None), Some(&before)));
        });
        group.bench_function(format!("chains-50000-{name}-full"), |b| {
            b.iter(|| schedule(black_box(&edited), options));
        });
    }
    group.finish();
}

/// How many activities the leveling benchmark's network has.
const LEVELED: usize = 100_000;

fn shown(date: Option<totalfloat_model::DateTime>) -> String {
    date.map_or_else(|| "none".to_owned(), |d| d.to_string())
}

/// Prints how much leveling `input` under `options` moved, what
/// resource-aware float found (TF-043, items 22 to 25), and how long one run
/// took, so the numbers show the limits bind.
fn report(name: &str, input: &Schedule, options: &ScheduleOptions) {
    let started = std::time::Instant::now();
    let result = match schedule(input, options) {
        Ok(result) => result,
        Err(e) => {
            eprintln!("leveling/{name}: refused: {e}");
            return;
        }
    };
    let elapsed = started.elapsed();
    let delayed = result
        .activities
        .values()
        .filter(|a| a.leveled_start > a.values.early_start)
        .count();
    // Starts a resource set, where the rest follow a delayed predecessor.
    let waited = result
        .activities
        .values()
        .filter(|a| {
            a.provenance
                .get(&DateField::LeveledStart)
                .is_some_and(|p| matches!(p.driver(), DateProvenance::ResourceLimit { .. }))
        })
        .count();
    let over = result.leveling.as_ref().map_or(0, |l| l.overloads.len());
    let links = result
        .leveling
        .as_ref()
        .map_or(&[][..], |l| l.resource_links.as_slice());
    let found_by = |source| links.iter().filter(|l| l.source == source).count();
    let bounded = result
        .activities
        .values()
        .filter(|a| {
            a.provenance
                .get(&DateField::LeveledLateStart)
                .is_some_and(|p| matches!(p.driver(), DateProvenance::FloatCheckBound { .. }))
        })
        .count();
    let on_path = result
        .activities
        .values()
        .filter(|a| a.on_resource_critical_path == Some(true))
        .count();
    eprintln!(
        "leveling/{name}: {LEVELED} activities, {} relationships, {} assignments on {} \
         resources; {delayed} delayed, {waited} by a resource; finish {}, leveled {}; \
         {over} resource days over; {} placement links, {} float-check links, {bounded} \
         float-check bounds, {on_path} on the resource critical path; one run {elapsed:?}",
        input.relationships.len(),
        input.assignments.len(),
        leveling::RESOURCES,
        shown(result.project.network_finish),
        shown(result.project.leveled_finish),
        found_by(ResourceLinkSource::Placement),
        found_by(ResourceLinkSource::FloatCheck),
    );
}

/// Leveling (`docs/rules/TF-043-resource-leveling.md`) the generated network
/// with its resources: the plain CPM pass and leveling, under each value,
/// resource-aware float included (items 22 to 25), which every leveled run
/// works out.
/// Before measuring, [`report`] prints what one run did.
fn leveling(c: &mut Criterion) {
    let mut group = c.benchmark_group("leveling");
    group.sample_size(10);
    let mut input = network::generate(LEVELED, 42);
    leveling::add(&mut input, 7);
    group.throughput(Throughput::Elements(LEVELED as u64));
    for (name, value) in [
        ("resource_limited", Leveling::ResourceLimited),
        ("time_limited", Leveling::TimeLimited),
    ] {
        let options = ScheduleOptions {
            leveling: value,
            ..input.project.options.clone()
        };
        // Criterion calls this only for a benchmark the filter selects.
        let mut reported = false;
        group.bench_with_input(BenchmarkId::from_parameter(name), &input, |b, input| {
            if !reported {
                reported = true;
                report(name, input, &options);
            }
            b.iter(|| schedule(black_box(input), &options));
        });
    }
    group.finish();
}

criterion_group!(benches, scheduling, one_pass, after_an_edit, leveling);
criterion_main!(benches);
