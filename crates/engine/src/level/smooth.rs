//! Resource smoothing (`docs/rules/TF-045-resource-smoothing.md`): with work
//! placed as time-limited leveling places it, sweeps move work inside its
//! float to lower the sum of squared daily demand, each resource scaled by
//! its limit, and give the starts placement then holds work at.

use std::collections::{BTreeMap, BTreeSet};

use totalfloat_model::{ActivityStatus, Date, DateTime, ResourceId};

use super::{
    Dates, Floors, Kind, Placed, Setup, Unit, midnight, mover, network, on_leveling_calendar,
};
use crate::level::Smoothing;
use crate::level::capacity::{Demand, NONE, Pool, Profile, demand, rounded, within};
use crate::{DateProvenance, EngineError};

/// The most sweeps (item 7).
const MOST_SWEEPS: u32 = 100;

/// The share of the starting score a move must lower it by (item 6).
const THRESHOLD: f64 = 1e-4;

/// Scores closer than this share of the starting score are equal (item 6).
const TIE: f64 = 1e-12;

/// Where smoothing moved an activity: placement holds it at or after
/// `start` (item 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Floor {
    /// Its smoothed start.
    pub start: DateTime,
    /// The resource whose part of the score its last move lowered most.
    pub resource: ResourceId,
    /// The start time-limited placement gave it.
    pub from: DateTime,
}

/// What the sweeps work on: every activity's current dates and the demand
/// they place.
struct Model {
    /// Current dates by unit and graph index; spans hold their plain dates,
    /// which nothing here reads.
    dates: Vec<Vec<Option<Dates>>>,
    /// The demand placed at the current dates.
    profile: Profile,
    /// Each scored resource's weight: one over its scale squared (item 3).
    weights: BTreeMap<ResourceId, f64>,
    /// The starting score.
    start_score: f64,
    /// Each unit's project anchor, for the forward-pass rules.
    anchors: Vec<(DateTime, DateProvenance)>,
    /// The successors of each activity smoothing may move, through the
    /// relationships the passes use and links between projects.
    successors: BTreeMap<(usize, usize), Vec<(usize, usize)>>,
    /// Each unit's latest leveled finish of work other than spans, as
    /// time-limited placement left it (item 5.2).
    bounds: Vec<Option<DateTime>>,
}

/// Smooths `placed`, the time-limited placement of `units`, and gives the
/// smoothed start of each activity that moved, with what the sweeps did.
pub(super) fn smooth<'a>(
    units: &mut [Unit<'_, 'a>],
    setups: &[Vec<Setup<'a>>],
    placed: &Placed,
    pool: &mut Pool<'_>,
) -> Result<(Floors, Smoothing), EngineError> {
    let mut model = model(units, setups, placed, pool)?;
    let mut report = Smoothing::default();
    let mut floors = Floors::new();
    if model.start_score <= 0.0 {
        return Ok((floors, report));
    }
    // Work smoothing may move (item 2).
    let mut movable = Vec::new();
    for (u, unit_setups) in setups.iter().enumerate() {
        for (i, setup) in unit_setups.iter().enumerate() {
            if setup.kind == Kind::Movable
                && !placed.over[u][i]
                && placed.leveled[u][i].is_some()
                && setup
                    .uses
                    .iter()
                    .any(|one| model.weights.contains_key(&one.resource))
            {
                movable.push((u, i));
            }
        }
    }
    for sweep in 1..=MOST_SWEEPS {
        report.sweeps = sweep;
        let mut order = movable.clone();
        order.sort_by_key(|&(u, i)| {
            (
                model.dates[u][i].as_ref().map(|d| d.start),
                units[u].ctx.graph.activities[i].id,
            )
        });
        let mut moved = false;
        for &(u, i) in order.iter().rev() {
            if let Some((start, resource)) = visit(units, setups, &mut model, (u, i), pool)? {
                moved = true;
                let from = placed.leveled[u][i].as_ref().map_or(start, |d| d.start);
                floors.insert(
                    (u, i),
                    Floor {
                        start,
                        resource,
                        from,
                    },
                );
            }
        }
        if !moved {
            break;
        }
        report.capped = sweep == MOST_SWEEPS;
    }
    floors.retain(|_, floor| floor.start != floor.from);
    report.moved = floors.len();
    Ok((floors, report))
}

/// Each resource's weight in the score: one over the square of its scale,
/// its highest limit on a day it has demand, or, with no limit on any of
/// them, its highest daily demand (item 3). A zero scale isn't scored.
pub(super) fn weights(profile: &Profile, pool: &mut Pool<'_>) -> BTreeMap<ResourceId, f64> {
    let mut scales: BTreeMap<ResourceId, (Option<f64>, f64)> = BTreeMap::new();
    for (resource, day, units) in profile.days() {
        if units.abs() <= NONE {
            continue;
        }
        let scale = scales.entry(resource).or_insert((None, 0.0));
        if let Some(limit) = pool.limit(resource, day) {
            scale.0 = Some(scale.0.map_or(limit, |most: f64| most.max(limit)));
        }
        scale.1 = scale.1.max(rounded(units));
    }
    scales
        .into_iter()
        .filter_map(|(resource, (limit, most))| {
            let scale = rounded(limit.unwrap_or(most));
            (scale > 0.0).then_some((resource, 1.0 / (scale * scale)))
        })
        .collect()
}

/// The score of `profile` with `weights`: each resource's daily demand,
/// rounded, squared and weighted, summed (item 3).
pub(super) fn score(profile: &Profile, weights: &BTreeMap<ResourceId, f64>) -> f64 {
    profile
        .days()
        .filter_map(|(resource, _, units)| {
            weights.get(&resource).map(|w| w * rounded(units).powi(2))
        })
        .sum()
}

/// Whether placing again left demand less even than `before`, by `before`'s
/// weights (item 9).
pub(super) fn less_even(before: &Profile, after: &Profile, pool: &mut Pool<'_>) -> bool {
    let weights = weights(before, pool);
    let start = score(before, &weights);
    score(after, &weights) > start + TIE * start
}

/// The model of `placed`: the current dates, the demand, the weights and the
/// starting score (item 3), and what bounds each move (item 5).
fn model(
    units: &mut [Unit<'_, '_>],
    setups: &[Vec<Setup<'_>>],
    placed: &Placed,
    pool: &mut Pool<'_>,
) -> Result<Model, EngineError> {
    let dates: Vec<Vec<Option<Dates>>> = placed
        .leveled
        .iter()
        .zip(units.iter())
        .map(|(leveled, unit)| {
            leveled
                .iter()
                .zip(unit.plain)
                .map(|(d, plain)| Some(d.clone().unwrap_or_else(|| plain.clone())))
                .collect()
        })
        .collect();
    let weights = weights(&placed.profile, pool);
    let start_score = score(&placed.profile, &weights);
    let mut anchors = Vec::with_capacity(units.len());
    for unit in units.iter() {
        anchors.push(unit.ctx.project_anchor()?);
    }
    let (_, _, between) = network(units)?;
    let mut successors: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for (u, unit) in units.iter().enumerate() {
        let ctx = &unit.ctx;
        for i in 0..ctx.graph.activities.len() {
            let mut next: Vec<(usize, usize)> = ctx.graph.outgoing[i]
                .iter()
                .filter(|&&e| ctx.link_applies(e))
                .map(|&e| (u, ctx.graph.ends[e].1))
                .collect();
            next.extend(between.get(&(u, i)).into_iter().flatten().copied());
            next.retain(|&(v, j)| setups[v][j].kind != Kind::Span);
            if !next.is_empty() {
                successors.insert((u, i), next);
            }
        }
    }
    let bounds = placed
        .leveled
        .iter()
        .zip(setups)
        .map(|(leveled, setups)| {
            leveled
                .iter()
                .zip(setups)
                .filter(|(_, setup)| setup.kind != Kind::Span)
                .filter_map(|(d, _)| d.as_ref().map(|d| d.finish))
                .max()
        })
        .collect();
    Ok(Model {
        dates,
        profile: placed.profile.clone(),
        weights,
        start_score,
        anchors,
        successors,
        bounds,
    })
}

/// A candidate start, its finish, and its demand there.
type Candidate = (DateTime, DateTime, Demand);

/// Visits activity `(u, i)`: scores its candidates (items 4 to 6) and moves
/// it to the winner when that lowers the score enough. Gives the new start
/// and the resource whose part of the score the move lowered most.
fn visit(
    units: &mut [Unit<'_, '_>],
    setups: &[Vec<Setup<'_>>],
    model: &mut Model,
    (u, i): (usize, usize),
    pool: &mut Pool<'_>,
) -> Result<Option<(DateTime, ResourceId)>, EngineError> {
    let setup = &setups[u][i];
    let current = model.dates[u][i]
        .clone()
        .ok_or(EngineError::InvalidInput("activity missing from leveling"))?;
    let anchor = model.anchors[u].clone();
    let found = placed_from(&mut units[u], setup, i, &model.dates[u], &anchor)?;
    let (old, candidates) = candidates(
        &units[u],
        setup,
        i,
        (&current, found.start),
        model.bounds[u],
    )?;
    let tie = TIE * model.start_score;
    let mut best: Option<(f64, Candidate, BTreeMap<ResourceId, f64>)> = None;
    let mut least = f64::INFINITY;
    for candidate in candidates {
        let (start, finish, new) = &candidate;
        if !fits(&model.profile, &old, new, pool) {
            continue;
        }
        if !successors_hold(units, setups, model, (u, i), (*start, *finish), &current)? {
            // A successor's earliest start only grows as this one starts
            // later, so no later candidate holds either.
            if *start > current.start {
                break;
            }
            continue;
        }
        let (change, parts) = change(model, &old, new);
        // The current start wins a tie; among others, the latest, and the
        // candidates come earliest first.
        // Ties are measured from the lowest change seen, so a run of
        // slightly worse candidates can't drift from it.
        let better = match &best {
            None => change < -tie,
            Some(_) => change <= least + tie,
        };
        if better {
            best = Some((change, candidate, parts));
        }
        least = least.min(change);
    }
    let Some((change, (start, finish, new), parts)) = best else {
        return Ok(None);
    };
    if -change < THRESHOLD * model.start_score {
        return Ok(None);
    }
    model.profile.take(&old);
    model.profile.add(&new);
    let id = units[u].ctx.graph.activities[i].id;
    model.dates[u][i] = Some(Dates {
        start,
        finish,
        ..current
    });
    share(units, u, id, (start, finish));
    // The resource whose part dropped most, the lowest ID on a tie.
    let mut resource = None;
    for (&r, &part) in &parts {
        if resource.is_none_or(|(_, most): (ResourceId, f64)| part < most - tie) {
            resource = Some((r, part));
        }
    }
    Ok(resource.map(|(resource, _)| (start, resource)))
}

/// Activity `i`'s dates as placement works them out before searching (TF-043,
/// items 3 and 7): its earliest start, read on its own calendar, from an
/// as-late-as-possible floor where that is later; for work leveling may not
/// move, the dates it goes at.
fn placed_from(
    unit: &mut Unit<'_, '_>,
    setup: &Setup<'_>,
    i: usize,
    dates: &[Option<Dates>],
    (anchor, cause): &(DateTime, DateProvenance),
) -> Result<Dates, EngineError> {
    let plain = unit.plain;
    let ctx = &mut *unit.ctx;
    let early = ctx.early_at(i, dates, (*anchor, cause))?;
    let floor = (setup.as_late_as_possible && plain[i].start > early.start).then(|| &plain[i]);
    let a = ctx.graph.activities[i];
    if setup.kind == Kind::Fixed && a.status != ActivityStatus::Completed {
        return on_leveling_calendar(ctx, i, floor, (dates, *anchor, cause));
    }
    Ok(floor.map_or(early, Clone::clone))
}

/// Activity `i`'s demand at its current dates, and its candidates other
/// than its current start (item 4), earliest first: the first working
/// minute of each day of its leveling calendar from `earliest` to its stop,
/// each finishing no later than `bound` (item 5.2).
fn candidates(
    unit: &Unit<'_, '_>,
    setup: &Setup<'_>,
    i: usize,
    (current, earliest): (&Dates, DateTime),
    bound: Option<DateTime>,
) -> Result<(Demand, Vec<Candidate>), EngineError> {
    let ctx = &*unit.ctx;
    let mover = mover(ctx, setup, i)?;
    let data_date = ctx.input.project.data_date;
    // Spread as placement adds demand to the profile.
    let spread = |start: DateTime, finish: DateTime| {
        demand(
            &setup.uses,
            (start, finish.max(start)),
            mover.calendar,
            data_date,
        )
        .map_err(|_| EngineError::InvalidInput("assignment units that can't be spread"))
    };
    let old = spread(current.start, current.finish)?;
    let stop = setup.rank.1;
    let mut found = Vec::new();
    let mut day = earliest.date();
    loop {
        let start = mover.calendar.next_work_instant(midnight(day)?)?;
        if stop.is_some_and(|stop| start > stop) {
            break;
        }
        if start >= earliest && start != current.start {
            let finish = mover.finish(start)?;
            if bound.is_some_and(|bound| finish > bound) {
                break;
            }
            found.push((start, finish, spread(start, finish)?));
        }
        day = next_day(start.date())?;
    }
    Ok((old, found))
}

fn next_day(day: Date) -> Result<Date, EngineError> {
    day.checked_add_days(1).ok_or(EngineError::Calendar(
        totalfloat_calendar::CalendarError::OutOfRange,
    ))
}

/// Whether `new` fits with `old` taken off the demand placed (TF-045, item
/// 5.1; TF-043, item 12).
fn fits(profile: &Profile, old: &Demand, new: &Demand, pool: &mut Pool<'_>) -> bool {
    new.iter().all(|(&(day, resource), &units)| {
        units.abs() <= NONE || {
            let others =
                profile.on(resource, day) - old.get(&(day, resource)).copied().unwrap_or(0.0);
            within(others, units, pool.limit(resource, day))
        }
    })
}

/// How much the score changes when `old` is replaced by `new`, in all and by
/// resource (item 3).
fn change(model: &Model, old: &Demand, new: &Demand) -> (f64, BTreeMap<ResourceId, f64>) {
    let days: BTreeSet<(Date, ResourceId)> = old.keys().chain(new.keys()).copied().collect();
    let mut parts: BTreeMap<ResourceId, f64> = BTreeMap::new();
    for (day, resource) in days {
        let Some(weight) = model.weights.get(&resource) else {
            continue;
        };
        let on = model.profile.on(resource, day);
        let was = old.get(&(day, resource)).copied().unwrap_or(0.0);
        let now = new.get(&(day, resource)).copied().unwrap_or(0.0);
        let (before, after) = (rounded(on), rounded(on - was + now));
        *parts.entry(resource).or_default() += weight * (after * after - before * before);
    }
    (parts.values().sum(), parts)
}

/// Whether every successor of `(u, i)` keeps its dates with `(u, i)` at
/// `start` to `finish` (item 5): one leveling may move gets no later an
/// earliest start or finish, and one it may not move gets the same dates.
fn successors_hold(
    units: &mut [Unit<'_, '_>],
    setups: &[Vec<Setup<'_>>],
    model: &mut Model,
    (u, i): (usize, usize),
    (start, finish): (DateTime, DateTime),
    current: &Dates,
) -> Result<bool, EngineError> {
    let Some(next) = model.successors.get(&(u, i)).cloned() else {
        return Ok(true);
    };
    let id = units[u].ctx.graph.activities[i].id;
    model.dates[u][i] = Some(Dates {
        start,
        finish,
        ..current.clone()
    });
    share(units, u, id, (start, finish));
    let mut held = Ok(true);
    for (v, j) in next {
        let setup = &setups[v][j];
        let Some(now) = model.dates[v][j].clone() else {
            continue;
        };
        let anchor = model.anchors[v].clone();
        let then = match placed_from(&mut units[v], setup, j, &model.dates[v], &anchor) {
            Ok(then) => then,
            Err(error) => {
                held = Err(error);
                break;
            }
        };
        let keeps = if setup.kind == Kind::Fixed {
            then.start == now.start && then.finish == now.finish
        } else {
            then.start <= now.start && then.finish <= now.finish
        };
        if !keeps {
            held = Ok(false);
            break;
        }
    }
    model.dates[u][i] = Some(current.clone());
    share(units, u, id, (current.start, current.finish));
    held
}

/// Gives the other projects opened together activity `id`'s dates, where a
/// link from it reads them (TF-043, item 19).
fn share(
    units: &mut [Unit<'_, '_>],
    u: usize,
    id: totalfloat_model::ActivityId,
    dates: (DateTime, DateTime),
) {
    for (v, unit) in units.iter_mut().enumerate() {
        if v != u
            && let Some(level) = &mut unit.ctx.level
            && let Some(held) = level.others.get_mut(&id)
        {
            *held = dates;
        }
    }
}
