//! The resource critical path and which activities are critical after
//! leveling (`docs/rules/TF-043-resource-leveling.md`, item 25).
//!
//! TF-026's driving links and longest path run over the leveled dates, with
//! resource links as links. Each project's path starts from its own leveled
//! finish and runs back through every driving relationship, link between
//! projects and resource link.

use std::collections::{BTreeMap, BTreeSet};

use super::super::ends;
use super::links::Found;
use super::spans_impl::is_span;
use super::{Dates, Unit};
use crate::EngineError;
use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{ActivityId, ActivityStatus, CriticalDefinition, Minutes};

/// Each activity, by unit and graph index.
type Node = (usize, usize);

/// Marks, in each unit's result, the activities on its resource critical
/// path and those critical after leveling (item 25). Each unit's
/// calculation must hold its leveling calendars, and its result the
/// resource-aware float.
pub(super) fn mark(
    units: &mut [Unit<'_, '_>],
    leveled: &[Vec<Option<Dates>>],
    links: &mut [Found],
) -> Result<(), EngineError> {
    let driving = driving(units, leveled, links)?;
    let linked_out: Vec<Node> = links.iter().map(|l| l.predecessor).collect();
    for v in 0..units.len() {
        let on_path = walk(units, leveled, &driving, v)?;
        let unit = &mut units[v];
        let ctx = &unit.ctx;
        // An unfinished span is on the path when its float is the path's
        // (TF-027).
        let float = |a: ActivityId| {
            unit.output
                .activities
                .get(&a)
                .and_then(|r| r.resource_aware_float)
        };
        let path_float = ctx
            .graph
            .activities
            .iter()
            .zip(&on_path)
            .filter(|&(a, &on)| on && a.status != ActivityStatus::Completed)
            .filter_map(|(a, _)| float(a.id))
            .min();
        let mut marks = Vec::with_capacity(on_path.len());
        for (i, a) in ctx.graph.activities.iter().enumerate() {
            if leveled[v][i].is_none() {
                marks.push(None);
                continue;
            }
            let finished = a.status == ActivityStatus::Completed;
            let own = float(a.id);
            let on = if is_span(a) {
                !finished && own.is_some() && own == path_float
            } else {
                on_path[i]
            };
            let by_definition = match ctx.options.critical {
                CriticalDefinition::LongestPath => on,
                CriticalDefinition::TotalFloatAtMost(limit) => {
                    !finished && own.is_some_and(|f| f <= limit)
                }
            };
            // An open end is critical too (TF-026, item 8); a resource link
            // out of it holds it back.
            let open = !finished && ctx.open_ended(i) && !linked_out.contains(&(v, i));
            marks.push(Some((on, by_definition || open)));
        }
        for (a, mark) in ctx.graph.activities.iter().zip(marks) {
            if let Some(result) = unit.output.activities.get_mut(&a.id) {
                result.on_resource_critical_path = mark.map(|m| m.0);
                result.leveled_critical = mark.map(|m| m.1);
            }
        }
    }
    Ok(())
}

/// Activity `(u, i)`'s leveling calendar.
fn calendar<'c>(units: &'c [Unit<'_, '_>], (u, i): Node) -> Result<&'c WorkCalendar, EngineError> {
    Ok(units[u]
        .ctx
        .level
        .as_ref()
        .ok_or(EngineError::InvalidInput("leveling calendars missing"))?
        .calendar(i))
}

/// For each activity, the activities whose links into it drive at the
/// leveled dates: no slack, counted on the predecessor's leveling calendar
/// (TF-026, item 1).
fn driving(
    units: &[Unit<'_, '_>],
    leveled: &[Vec<Option<Dates>>],
    links: &mut [Found],
) -> Result<BTreeMap<Node, Vec<Node>>, EngineError> {
    let mut places = BTreeMap::new();
    for (u, unit) in units.iter().enumerate() {
        for (i, a) in unit.ctx.graph.activities.iter().enumerate() {
            places.insert(a.id, (u, i));
        }
    }
    let mut into: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    let mut add = |to: Node, from: Node| {
        let list = into.entry(to).or_default();
        if !list.contains(&from) {
            list.push(from);
        }
    };
    for (v, unit) in units.iter().enumerate() {
        let ctx = &unit.ctx;
        for (j, b) in ctx.graph.activities.iter().enumerate() {
            let Some(succ) = &leveled[v][j] else {
                continue;
            };
            let reached = |succ_finish: bool| if succ_finish { succ.finish } else { succ.start };
            for &e in &ctx.graph.incoming[j] {
                let a = ctx.graph.ends[e].0;
                let Some(pred) = &leveled[v][a] else {
                    continue;
                };
                if !ctx.link_applies(e) {
                    continue;
                }
                let edge = ctx.graph.edges[e];
                let (pred_finish, succ_finish) = ends(edge.kind);
                let (bound, ..) = ctx.link_bound(a, j, edge, pred, pred_finish)?;
                let slack = calendar(units, (v, a))?.work_between(bound, reached(succ_finish));
                if slack == Minutes::ZERO {
                    add((v, j), (v, a));
                }
            }
            for edge in ctx.graph.external_to.get(&b.id).into_iter().flatten() {
                let Some(&(u, i)) = places.get(&edge.predecessor) else {
                    continue;
                };
                let pred_activity = units[u].ctx.graph.activities[i];
                let Some(pred) = &leveled[u][i] else {
                    continue;
                };
                if u == v || ctx.link_broken(edge, pred_activity, b) {
                    continue;
                }
                let (pred_finish, succ_finish) = ends(edge.kind);
                // A side that has happened counts from its actual date, as
                // the forward pass reads it.
                let date = if pred_finish {
                    pred_activity.actual_finish.unwrap_or(pred.finish)
                } else {
                    pred_activity.actual_start.unwrap_or(pred.start)
                };
                let bound = ctx.lag_calendar(edge)?.add_work(date, edge.lag)?;
                let slack = calendar(units, (u, i))?.work_between(bound, reached(succ_finish));
                if slack == Minutes::ZERO {
                    add((v, j), (u, i));
                }
            }
        }
    }
    for link in links {
        let (Some(pred), Some(succ)) = (
            &leveled[link.predecessor.0][link.predecessor.1],
            &leveled[link.successor.0][link.successor.1],
        ) else {
            continue;
        };
        let calendar = calendar(units, link.predecessor)?;
        let bound = calendar.add_work(pred.finish, link.lag)?;
        link.driving = calendar.work_between(bound, succ.start) == Minutes::ZERO;
        if link.driving {
            add(link.successor, link.predecessor);
        }
    }
    Ok(into)
}

/// Which activities of unit `v` are on its resource critical path: from
/// every activity other than a span whose leveled finish is the project's
/// leveled finish, back through every driving link (TF-026, items 2 to 6).
/// Finished work starts it only when logic pushed it past the data date.
fn walk(
    units: &[Unit<'_, '_>],
    leveled: &[Vec<Option<Dates>>],
    driving: &BTreeMap<Node, Vec<Node>>,
    v: usize,
) -> Result<Vec<bool>, EngineError> {
    let ctx = &units[v].ctx;
    let activities = &ctx.graph.activities;
    let finish = leveled[v]
        .iter()
        .zip(activities)
        .filter(|(_, a)| !is_span(a))
        .filter_map(|(d, _)| d.as_ref().map(|d| d.finish))
        .max();
    let mut pending = Vec::new();
    for (i, a) in activities.iter().enumerate() {
        let Some(dates) = &leveled[v][i] else {
            continue;
        };
        if is_span(a) || Some(dates.finish) != finish {
            continue;
        }
        let pushed = match (a.status, ctx.input.project.data_date) {
            (ActivityStatus::Completed, Some(date)) => {
                dates.start > calendar(units, (v, i))?.next_work_instant(date)?
            }
            (ActivityStatus::Completed, None) => false,
            _ => true,
        };
        if pushed {
            pending.push((v, i));
        }
    }
    let mut seen: BTreeSet<Node> = pending.iter().copied().collect();
    while let Some(node) = pending.pop() {
        for &from in driving.get(&node).into_iter().flatten() {
            if seen.insert(from) {
                pending.push(from);
            }
        }
    }
    Ok((0..activities.len())
        .map(|i| seen.contains(&(v, i)))
        .collect())
}
