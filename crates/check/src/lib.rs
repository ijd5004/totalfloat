//! Schedule quality checks for TotalFloat.
//!
//! The DCMA 14-point assessment and further checks, run over a schedule model
//! and its engine results. Values are what the file stores, as a planner sees
//! them, falling back to the engine's. See docs/CHECKS.md.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use totalfloat_engine::{
    Calculated, ScheduleResult, activity_calendar, network_finish_reusing,
    out_of_sequence_with_projects, schedule_with_projects_reusing,
};
use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, Calendar, ConstraintType, Date, DateTime,
    Minutes, RelationshipType, ResourceId, Schedule, WorkInterval,
};

/// Activities or relationships listed per check. `offenders` counts them all.
pub const MAX_LISTED: usize = 50;

/// Days added in the critical path test.
const TEST_DELAY_DAYS: i64 = 600;

/// Thresholds. Percentages are of each check's population.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Thresholds {
    /// Unfinished activities missing a predecessor or successor.
    pub logic_percent: f64,
    /// Relationships with a lead.
    pub leads_percent: f64,
    /// Relationships with a lag.
    pub lags_percent: f64,
    /// Finish-to-start relationships, at least.
    pub finish_to_start_percent: f64,
    /// Unfinished activities with a hard constraint.
    pub hard_constraints_percent: f64,
    /// Working days of total float that count as high.
    pub high_float_days: f64,
    /// Unfinished activities with high float.
    pub high_float_percent: f64,
    /// Unfinished activities with negative float.
    pub negative_float_percent: f64,
    /// Working days of duration that count as high.
    pub high_duration_days: f64,
    /// Unfinished activities with high duration.
    pub high_duration_percent: f64,
    /// Unfinished activities with work and no resource.
    pub resources_percent: f64,
    /// Activities due by the data date that missed their baseline finish.
    pub missed_tasks_percent: f64,
    /// Baseline execution index, at least.
    pub baseline_execution_index: f64,
    /// Current execution index, at least (NDIA PASEG §10.4.5).
    pub current_execution_index: f64,
    /// Total float consumption index, at least (NDIA PASEG §10.4.6).
    pub total_float_consumption_index: f64,
    /// Critical path length index, at least.
    pub critical_path_length_index: f64,
    /// Unfinished activities whose float a calendar gap changes.
    pub calendar_gap_percent: f64,
    /// Working days of lag that count as long.
    pub long_lag_days: f64,
    /// Hours in a working day, where a calendar doesn't say.
    pub hours_per_day: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            logic_percent: 5.0,
            leads_percent: 0.0,
            lags_percent: 5.0,
            finish_to_start_percent: 90.0,
            hard_constraints_percent: 5.0,
            high_float_days: 44.0,
            high_float_percent: 5.0,
            negative_float_percent: 0.0,
            calendar_gap_percent: 5.0,
            high_duration_days: 44.0,
            high_duration_percent: 5.0,
            resources_percent: 0.0,
            missed_tasks_percent: 5.0,
            baseline_execution_index: 0.95,
            current_execution_index: 0.8,
            total_float_consumption_index: 1.0,
            critical_path_length_index: 0.95,
            long_lag_days: 44.0,
            hours_per_day: 8.0,
        }
    }
}

/// How a check came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// Within its threshold.
    Pass,
    /// Outside its threshold.
    Fail,
    /// The file doesn't hold what the check needs.
    NotApplicable,
}

/// One check on one project.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Check {
    /// Stable identifier, such as `dcma-01-logic`.
    pub id: &'static str,
    /// Short name.
    pub name: &'static str,
    /// How it came out.
    pub outcome: Outcome,
    /// What the measure is, in words.
    pub measure: String,
    /// Items outside the rule, counting all of them.
    pub offenders: usize,
    /// Items the check looked at.
    pub population: usize,
    /// The first [`MAX_LISTED`] activity codes or relationships outside the rule.
    pub listed: Vec<String>,
}

/// All checks on one project, DCMA first.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Assessment {
    /// Internal project ID.
    pub project: u64,
    /// `PROJECT.proj_short_name`.
    pub code: String,
    /// In a fixed order.
    pub checks: Vec<Check>,
}

impl Assessment {
    /// Checks that failed.
    #[must_use]
    pub fn failed(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.outcome == Outcome::Fail)
            .count()
    }
}

fn percent(part: usize, whole: usize) -> f64 {
    #[allow(
        clippy::cast_precision_loss,
        reason = "display rates; counts are far below 2^52"
    )]
    let rate = part as f64 / whole as f64 * 100.0;
    rate
}

/// Items outside a rule: how many, and the first [`MAX_LISTED`] written out.
/// Only those are written, so a rule many items break costs no more to list
/// than one few do.
struct Offenders {
    count: usize,
    listed: Vec<String>,
}

impl Offenders {
    fn of<T>(items: impl Iterator<Item = T>, label: impl Fn(T) -> String) -> Self {
        let mut listed = Vec::new();
        let mut count = 0;
        for item in items {
            if count < MAX_LISTED {
                listed.push(label(item));
            }
            count += 1;
        }
        Self { count, listed }
    }

    /// Ones already written out, all counted and the first [`MAX_LISTED`]
    /// kept.
    fn written(mut listed: Vec<String>) -> Self {
        let count = listed.len();
        listed.truncate(MAX_LISTED);
        Self { count, listed }
    }
}

/// `share_of`, with the offenders written out.
#[cfg(test)]
fn share(
    head: (&'static str, &'static str),
    offenders: Vec<String>,
    population: usize,
    limit: f64,
) -> Check {
    share_of(head, Offenders::written(offenders), population, limit)
}

/// A check that passes when offenders stay at or under a share of its population.
fn share_of(
    head: (&'static str, &'static str),
    offenders: Offenders,
    population: usize,
    limit: f64,
) -> Check {
    let count = offenders.count;
    let (outcome, measure) = if population == 0 {
        (Outcome::NotApplicable, "nothing to check".to_owned())
    } else {
        let rate = percent(count, population);
        // On the counts, so a rounded rate can't push an exact limit either way.
        #[allow(
            clippy::cast_precision_loss,
            reason = "counts of activities are far below 2^52"
        )]
        let within = count as f64 * 100.0 <= limit * population as f64;
        let outcome = if within { Outcome::Pass } else { Outcome::Fail };
        (outcome, format!("{rate:.1}%, limit {limit}%"))
    };
    finish(head, outcome, measure, offenders, population)
}

fn finish(
    (id, name): (&'static str, &'static str),
    outcome: Outcome,
    measure: String,
    offenders: Offenders,
    population: usize,
) -> Check {
    Check {
        id,
        name,
        outcome,
        measure,
        offenders: offenders.count,
        population,
        listed: offenders.listed,
    }
}

fn not_applicable(head: (&'static str, &'static str), why: &str) -> Check {
    let none = Offenders::written(Vec::new());
    finish(head, Outcome::NotApplicable, why.to_owned(), none, 0)
}

/// What checks 11 and 14 measure against: each activity's finish in a
/// baseline, an earlier update or the approved plan, by Activity ID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Baseline {
    /// Each baseline activity's finish: its actual finish, or else its early
    /// finish as the baseline stores it, by Activity ID (`task_code`).
    pub finishes: BTreeMap<String, Option<DateTime>>,
    /// The baseline activities that are milestones, by Activity ID. Checks
    /// 11 and 14 leave them out; the current execution index counts them.
    pub milestones: BTreeSet<String>,
    /// The baseline's data date: where the status period the current
    /// execution index measures begins.
    pub data_date: Option<DateTime>,
    /// No project in the baseline pairs with the one checked, so the checks
    /// against it say so rather than measure.
    pub unpaired: bool,
}

impl Baseline {
    /// The finishes `schedule`, a baseline project, holds, leaving out level
    /// of effort and WBS summaries.
    #[must_use]
    pub fn of(schedule: &Schedule) -> Self {
        let finishes: BTreeMap<String, Option<DateTime>> = schedule
            .activities
            .values()
            .filter(|a| !is_span(a))
            .map(|a| (a.code.clone(), a.actual_finish.or(a.stored.early_finish)))
            .collect();
        let milestones = schedule
            .activities
            .values()
            .filter(|a| !is_span(a) && a.activity_type.is_milestone())
            .map(|a| a.code.clone())
            .collect();
        Self {
            finishes,
            milestones,
            data_date: schedule.project.data_date,
            unpaired: false,
        }
    }

    /// The baseline for a project nothing in the baseline file pairs with.
    #[must_use]
    pub fn unpaired() -> Self {
        Self {
            unpaired: true,
            ..Self::default()
        }
    }
}

/// The measure's note on activities in only one of the file and the
/// baseline, which checks against the baseline leave out.
fn unmatched_note(unmatched: usize) -> String {
    if unmatched == 0 {
        String::new()
    } else {
        format!("; {unmatched} in only one of the file and the baseline, left out")
    }
}

/// Why checks 11 and 14 can't answer without a baseline.
const NO_BASELINE: &str = "the file holds no baseline";
const NONE_DUE: &str = "no activity's baseline finish is on or before the data date";
const UNPAIRED: &str = "no project in the baseline pairs with this one";

/// Activities in both the file and the baseline, each with its baseline
/// finish.
type Matched<'a> = Vec<(&'a Activity, Option<DateTime>)>;

/// Activities due by the data date with their baseline finish, the matched
/// activities that finished, and the note on activities left out.
type Due<'a> = (Vec<(&'a Activity, DateTime)>, Vec<&'a Activity>, String);

/// What the checks read, once.
struct Facts<'a> {
    schedule: &'a Schedule,
    /// The baseline checks 11 and 14 measure against, if one was given.
    baseline: Option<&'a Baseline>,
    result: Option<&'a ScheduleResult>,
    /// The calculation `result` comes from, for the critical path test to
    /// take from.
    calculated: Option<&'a Calculated>,
    thresholds: &'a Thresholds,
    /// Unfinished work, leaving out what only measures other work.
    unfinished: Vec<&'a Activity>,
    /// Activities with a predecessor, sorted.
    has_pred: Vec<ActivityId>,
    /// Activities with a successor, sorted.
    has_succ: Vec<ActivityId>,
    /// Activities with a resource assignment, sorted.
    assigned: Vec<ActivityId>,
    /// The file's other projects, for links to them, or none when the
    /// project ignores relationships to other projects.
    others: &'a [Schedule],
}

/// Whether checks 11 and 14 count `activity`: they leave out level of
/// effort, WBS summaries and milestones, as PASEG §10.4.4 says programs
/// typically do.
const fn counted(activity: &Activity) -> bool {
    !is_span(activity) && !activity.activity_type.is_milestone()
}

/// Whether checks 11 and 14 take `activity` as finished.
fn is_finished(activity: &Activity) -> bool {
    activity.status == ActivityStatus::Completed
}

const fn is_span(activity: &Activity) -> bool {
    matches!(
        activity.activity_type,
        ActivityType::LevelOfEffort | ActivityType::WbsSummary
    )
}

fn codes<'a>(activities: impl Iterator<Item = &'a Activity>) -> Offenders {
    Offenders::of(activities, |a| a.code.clone())
}

/// `ids`, sorted, once each, to search.
fn sorted(ids: impl Iterator<Item = ActivityId>) -> Vec<ActivityId> {
    let mut ids: Vec<ActivityId> = ids.collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

impl Facts<'_> {
    fn links(&self, activity: ActivityId) -> (bool, bool) {
        (
            self.has_pred.binary_search(&activity).is_ok(),
            self.has_succ.binary_search(&activity).is_ok(),
        )
    }

    fn day(&self, activity: &Activity) -> f64 {
        day_minutes(self.schedule, activity, self.thresholds)
    }

    fn days(&self, activity: &Activity, span: Minutes) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "minutes are far below 2^52")]
        let minutes = span.get() as f64;
        minutes / self.day(activity)
    }

    fn total_float(&self, activity: &Activity) -> Option<Minutes> {
        activity.stored.total_float.or_else(|| {
            self.result?
                .activities
                .get(&activity.id)?
                .values
                .total_float
        })
    }

    fn logic(&self) -> Check {
        let missing = self.unfinished.iter().copied().filter(|a| {
            let (has_pred, has_succ) = self.links(a.id);
            !has_pred || !has_succ
        });
        share_of(
            ("dcma-01-logic", "Logic"),
            codes(missing),
            self.unfinished.len(),
            self.thresholds.logic_percent,
        )
    }

    fn link_label(&self, predecessor: ActivityId, successor: ActivityId) -> String {
        let code = |id: ActivityId| {
            self.schedule
                .activities
                .get(&id)
                .map_or_else(|| id.0.to_string(), |a| a.code.clone())
        };
        format!("{} to {}", code(predecessor), code(successor))
    }

    /// [`Self::link_label`], with an end in another project named by its code
    /// there.
    fn link_label_across(&self, predecessor: ActivityId, successor: ActivityId) -> String {
        let code = |id: ActivityId| {
            std::iter::once(self.schedule)
                .chain(self.others)
                .find_map(|s| s.activities.get(&id))
                .map_or_else(|| id.0.to_string(), |a| a.code.clone())
        };
        format!("{} to {}", code(predecessor), code(successor))
    }

    fn relationships_where(
        &self,
        rule: impl Fn(&totalfloat_model::Relationship) -> bool,
    ) -> Offenders {
        let links = self
            .schedule
            .relationships
            .values()
            .filter(|link| rule(link));
        Offenders::of(links, |link| {
            self.link_label(link.predecessor, link.successor)
        })
    }

    fn leads(&self) -> Check {
        share_of(
            ("dcma-02-leads", "Leads"),
            self.relationships_where(|link| link.lag.get() < 0),
            self.schedule.relationships.len(),
            self.thresholds.leads_percent,
        )
    }

    fn lags(&self) -> Check {
        share_of(
            ("dcma-03-lags", "Lags"),
            self.relationships_where(|link| link.lag.get() > 0),
            self.schedule.relationships.len(),
            self.thresholds.lags_percent,
        )
    }

    fn relationship_types(&self) -> Check {
        share_of(
            ("dcma-04-relationship-types", "Relationship types"),
            self.relationships_where(|link| link.kind != RelationshipType::FinishToStart),
            self.schedule.relationships.len(),
            100.0 - self.thresholds.finish_to_start_percent,
        )
    }

    fn hard_constraints(&self) -> Check {
        let hard = |a: &&Activity| {
            [a.primary_constraint, a.secondary_constraint]
                .into_iter()
                .flatten()
                .any(|c| {
                    matches!(
                        c.kind,
                        ConstraintType::StartOn
                            | ConstraintType::StartOnOrBefore
                            | ConstraintType::FinishOn
                            | ConstraintType::FinishOnOrBefore
                            | ConstraintType::MandatoryStart
                            | ConstraintType::MandatoryFinish
                    )
                })
        };
        share_of(
            ("dcma-05-hard-constraints", "Hard constraints"),
            codes(self.unfinished.iter().copied().filter(hard)),
            self.unfinished.len(),
            self.thresholds.hard_constraints_percent,
        )
    }

    fn with_float(&self) -> Vec<(&Activity, Minutes)> {
        self.unfinished
            .iter()
            .copied()
            .filter_map(|a| Some((a, self.total_float(a)?)))
            .collect()
    }

    fn high_float(&self) -> Check {
        let floats = self.with_float();
        let limit = self.thresholds.high_float_days;
        let high = floats
            .iter()
            .filter(|(a, float)| self.days(a, *float) > limit)
            .map(|(a, _)| *a);
        share_of(
            ("dcma-06-high-float", "High float"),
            codes(high),
            floats.len(),
            self.thresholds.high_float_percent,
        )
    }

    fn negative_float(&self) -> Check {
        let floats = self.with_float();
        let negative = floats
            .iter()
            .filter(|(_, float)| float.get() < 0)
            .map(|(a, _)| *a);
        share_of(
            ("dcma-07-negative-float", "Negative float"),
            codes(negative),
            floats.len(),
            self.thresholds.negative_float_percent,
        )
    }

    fn high_duration(&self) -> Check {
        let limit = self.thresholds.high_duration_days;
        let high = self
            .unfinished
            .iter()
            .copied()
            .filter(|a| self.days(a, a.original_duration) > limit);
        share_of(
            ("dcma-08-high-duration", "High duration"),
            codes(high),
            self.unfinished.len(),
            self.thresholds.high_duration_percent,
        )
    }

    fn invalid_dates(&self) -> Check {
        let head = ("dcma-09-invalid-dates", "Invalid dates");
        let Some(data_date) = self.schedule.project.data_date else {
            return not_applicable(head, "the project has no data date");
        };
        let activities = self.schedule.activities.values();
        let invalid = activities.clone().filter(|a| {
            let actual_ahead = [a.actual_start, a.actual_finish]
                .into_iter()
                .flatten()
                .any(|date| date > data_date);
            // Work under way started in the past, but can't still finish there.
            let start_behind = a.status == ActivityStatus::NotStarted
                && a.stored.early_start.is_some_and(|date| date < data_date);
            let finish_behind = a.status != ActivityStatus::Completed
                && a.stored.early_finish.is_some_and(|date| date < data_date);
            let forecast_behind = start_behind || finish_behind;
            actual_ahead || forecast_behind
        });
        share_of(head, codes(invalid), activities.count(), 0.0)
    }

    fn resources(&self) -> Check {
        let worked =
            |a: &&&Activity| !a.activity_type.is_milestone() && a.remaining_duration.get() > 0;
        let population: Vec<&Activity> = self
            .unfinished
            .iter()
            .filter(worked)
            .map(|a| &**a)
            .collect();
        share_of(
            ("dcma-10-resources", "Resources"),
            codes(
                population
                    .iter()
                    .copied()
                    .filter(|a| self.assigned.binary_search(&a.id).is_err()),
            ),
            population.len(),
            self.thresholds.resources_percent,
        )
    }

    fn critical_path_test(&self, projects: &[Schedule]) -> Check {
        let head = ("dcma-12-critical-path-test", "Critical path test");
        let Some(result) = self.result else {
            return not_applicable(head, "the schedule can't be calculated");
        };
        let target = self.schedule.activities.values().find(|a| {
            a.status != ActivityStatus::Completed
                && !a.activity_type.is_milestone()
                && !is_span(a)
                && result
                    .activities
                    .get(&a.id)
                    .is_some_and(|r| r.values.on_longest_path == Some(true))
        });
        // The project's own finish: with float from the opened projects'
        // finish, the scheduled finish can be another project's.
        let (Some(target), Some(finish)) = (target, result.project.network_finish) else {
            return not_applicable(head, "no unfinished work on the longest path");
        };
        let delay = critical_path_test_delay(self.schedule, target, self.thresholds).get();
        let mut delayed = self.schedule.clone();
        if let Some(a) = delayed.activities.get_mut(&target.id) {
            a.remaining_duration = Minutes(a.remaining_duration.get() + delay);
        }
        let options = &delayed.project.options;
        // The network finish comes from the forward pass, so only that pass
        // runs. Only the target and what follows it move forward, so it takes
        // the rest from the project's own calculation.
        let moved = network_finish_reusing(&delayed, options, projects, self.calculated)
            .ok()
            .flatten();
        let Some(moved) = moved else {
            return not_applicable(head, "the delayed schedule can't be calculated");
        };
        let outcome = if moved > finish {
            Outcome::Pass
        } else {
            Outcome::Fail
        };
        let measure = format!(
            "{} delayed {TEST_DELAY_DAYS} days: finish {finish} to {moved}",
            target.code
        );
        let offenders = if outcome == Outcome::Fail {
            vec![target.code.clone()]
        } else {
            Vec::new()
        };
        finish_test(head, outcome, measure, Offenders::written(offenders))
    }

    /// The activities checks 11 and 14 count, leaving out level of effort,
    /// WBS summaries and milestones: those in both files, each with its
    /// baseline finish, and how many activities are in only one of them.
    /// `None` without a baseline.
    fn matched(&self, milestones: bool) -> Option<(Matched<'_>, usize)> {
        let baseline = self.baseline?;
        let kept = |a: &&Activity| {
            if milestones { !is_span(a) } else { counted(a) }
        };
        let mut matched = Vec::new();
        let mut here = BTreeSet::new();
        let mut new_since = 0;
        for a in self.schedule.activities.values().filter(kept) {
            here.insert(a.code.as_str());
            // A baseline milestone that is a task now isn't matched by
            // checks 11 and 14, which leave milestones out.
            let finish = baseline
                .finishes
                .get(&a.code)
                .filter(|_| milestones || !baseline.milestones.contains(&a.code));
            if let Some(&finish) = finish {
                matched.push((a, finish));
            } else {
                new_since += 1;
            }
        }
        let gone_since = baseline
            .finishes
            .keys()
            .filter(|code| milestones || !baseline.milestones.contains(*code))
            .filter(|code| !here.contains(code.as_str()))
            .count();
        Some((matched, new_since + gone_since))
    }

    /// The matched activities whose baseline finish is on or before the data
    /// date, and the measure's note on activities left out.
    fn due(&self) -> Result<Due<'_>, String> {
        if self.baseline.is_some_and(|b| b.unpaired) {
            return Err(UNPAIRED.to_owned());
        }
        let Some((matched, unmatched)) = self.matched(false) else {
            return Err(NO_BASELINE.to_owned());
        };
        let Some(data_date) = self.schedule.project.data_date else {
            return Err("the file has no data date".to_owned());
        };
        let note = if unmatched == 0 {
            String::new()
        } else {
            format!("; {unmatched} in only one of the file and the baseline, left out")
        };
        let due = matched
            .iter()
            .filter_map(|&(a, finish)| Some((a, finish.filter(|f| *f <= data_date)?)))
            .collect::<Vec<_>>();
        if due.is_empty() {
            return Err(format!("{NONE_DUE}{note}"));
        }
        let finished = matched
            .iter()
            .map(|&(a, _)| a)
            .filter(|a| is_finished(a))
            .collect();
        Ok((due, finished, note))
    }

    /// NDIA PASEG §10.4.5: of the activities the baseline, the previous
    /// update, forecast to finish in the status period from its data date to
    /// this file's, the share that finished by this file's data date. It
    /// lists those that didn't.
    fn current_execution_index(&self) -> Check {
        let head = ("current-execution-index", "Current execution index");
        if self.baseline.is_some_and(|b| b.unpaired) {
            return not_applicable(head, UNPAIRED);
        }
        let (Some((matched, unmatched)), Some(baseline)) = (self.matched(true), self.baseline)
        else {
            return not_applicable(head, NO_BASELINE);
        };
        let (Some(from), Some(to)) = (baseline.data_date, self.schedule.project.data_date) else {
            return not_applicable(head, "the file or the baseline has no data date");
        };
        if to <= from {
            return not_applicable(head, "the baseline's data date isn't before the file's");
        }
        let forecast: Vec<&Activity> = matched
            .iter()
            .filter(|&&(_, finish)| finish.is_some_and(|f| f > from && f <= to))
            .map(|&(a, _)| a)
            .collect();
        if forecast.is_empty() {
            return not_applicable(
                head,
                "the baseline forecast no activity to finish between its data date and the file's",
            );
        }
        let finished = |a: &Activity| is_finished(a) && a.actual_finish.is_none_or(|f| f <= to);
        let met = forecast.iter().filter(|a| finished(a)).count();
        #[allow(
            clippy::cast_precision_loss,
            reason = "counts of activities are far below 2^52"
        )]
        let index = met as f64 / forecast.len() as f64;
        let limit = self.thresholds.current_execution_index;
        let outcome = if index >= limit {
            Outcome::Pass
        } else {
            Outcome::Fail
        };
        finish(
            head,
            outcome,
            format!(
                "{index:.2} ({met} finished of {} forecast from {from} to {to}), limit {limit}{}",
                forecast.len(),
                unmatched_note(unmatched)
            ),
            codes(forecast.iter().copied().filter(|a| !finished(a))),
            forecast.len(),
        )
    }

    /// NDIA PASEG §10.4.6: (time since the project's start + float to the
    /// required finish) / time since the start, in elapsed time, and n/a
    /// without a required finish. The measure carries the index over the
    /// whole project: the float it predicts at the finish, and the finish
    /// date that gives. Without a baseline it is n/a with that measure, so
    /// it never fails a plain check.
    fn total_float_consumption_index(&self) -> Check {
        let head = (
            "total-float-consumption-index",
            "Total float consumption index",
        );
        let project = &self.schedule.project;
        let Some(target) = project.must_finish_by else {
            return not_applicable(head, "the project has no required finish date");
        };
        let forecast = project
            .stored
            .scheduled_finish
            .or_else(|| self.result?.project.scheduled_finish);
        let start = self
            .schedule
            .activities
            .values()
            .filter_map(|a| a.actual_start)
            .min()
            .or(project.planned_start);
        let (Some(forecast), Some(start), Some(data_date)) = (forecast, start, project.data_date)
        else {
            return not_applicable(head, "the project has no start, finish or data date");
        };
        let actual = data_date.minutes_since(start).get();
        if actual <= 0 {
            return not_applicable(head, "no time has passed since the project's start");
        }
        let float = target.minutes_since(forecast).get();
        let duration = target.minutes_since(start).get();
        if duration <= 0 {
            return not_applicable(head, "the required finish isn't after the project's start");
        }
        #[allow(clippy::cast_precision_loss, reason = "minutes are far below 2^52")]
        let (index, predicted) = {
            let index = (actual + float) as f64 / actual as f64;
            (index, duration as f64 * (index - 1.0))
        };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "predicted float in minutes, far inside i64"
        )]
        let finish_date = target.checked_add(Minutes::new(-(predicted.round() as i64)));
        let limit = self.thresholds.total_float_consumption_index;
        // A predicted finish before the data date can't happen, so the
        // measure leaves it out and keeps only the predicted float.
        let finishes = finish_date
            .filter(|date| *date >= data_date)
            .map_or_else(String::new, |date| format!(", finishing {date}"));
        let measure = format!(
            "{index:.2}, limit {limit}, in elapsed time; at this rate {:.1} days of float to the required finish{finishes}",
            predicted / 1440.0
        );
        // It passes or fails only with a baseline, so a plain check exits as
        // it did before this check was added.
        if self.baseline.is_none() {
            return not_applicable(head, &format!("{measure}; it counts with a baseline"));
        }
        let outcome = if index >= limit {
            Outcome::Pass
        } else {
            Outcome::Fail
        };
        finish_test(head, outcome, measure, Offenders::written(Vec::new()))
    }

    /// DCMA check 11: of the activities due by the data date in the
    /// baseline, those that finished after their baseline finish or haven't
    /// finished.
    fn missed_tasks(&self) -> Check {
        let head = ("dcma-11-missed-tasks", "Missed tasks");
        let (due, _, note) = match self.due() {
            Ok(due) => due,
            Err(why) => return not_applicable(head, &why),
        };
        let missed = due.iter().filter(|&&(a, finish)| {
            !is_finished(a) || a.actual_finish.is_some_and(|actual| actual > finish)
        });
        let mut check = share_of(
            head,
            codes(missed.map(|&(a, _)| a)),
            due.len(),
            self.thresholds.missed_tasks_percent,
        );
        check.measure.push_str(&note);
        check
    }

    /// DCMA check 14: the activities finished over the activities due by the
    /// data date in the baseline. It lists the due activities that haven't
    /// finished.
    fn baseline_execution_index(&self) -> Check {
        let head = ("dcma-14-bei", "Baseline execution index");
        let (due, finished, note) = match self.due() {
            Ok(due) => due,
            Err(why) => return not_applicable(head, &why),
        };
        #[allow(
            clippy::cast_precision_loss,
            reason = "counts of activities are far below 2^52"
        )]
        let index = finished.len() as f64 / due.len() as f64;
        let limit = self.thresholds.baseline_execution_index;
        let outcome = if index >= limit {
            Outcome::Pass
        } else {
            Outcome::Fail
        };
        let unfinished = due.iter().map(|&(a, _)| a).filter(|a| !is_finished(a));
        finish(
            head,
            outcome,
            format!(
                "{index:.2} ({} finished of {} due), limit {limit}{note}",
                finished.len(),
                due.len()
            ),
            codes(unfinished),
            due.len(),
        )
    }

    /// (critical path length + float to the required finish) / length.
    fn critical_path_length_index(&self) -> Check {
        let head = ("dcma-13-cpli", "Critical path length index");
        let project = &self.schedule.project;
        let Some(required) = project.must_finish_by else {
            return not_applicable(head, "the project has no required finish date");
        };
        let finish = project
            .stored
            .scheduled_finish
            .or_else(|| self.result?.project.scheduled_finish);
        let (Some(finish), Some(data_date)) = (finish, project.data_date) else {
            return not_applicable(head, "the project has no finish or data date");
        };
        let length = finish.minutes_since(data_date).get();
        if length <= 0 {
            return not_applicable(head, "no critical path remains");
        }
        let float = required.minutes_since(finish).get();
        #[allow(clippy::cast_precision_loss, reason = "minutes are far below 2^52")]
        let index = (length + float) as f64 / length as f64;
        let limit = self.thresholds.critical_path_length_index;
        let outcome = if index >= limit {
            Outcome::Pass
        } else {
            Outcome::Fail
        };
        finish_test(
            head,
            outcome,
            format!("{index:.2}, limit {limit}, in elapsed time"),
            Offenders::written(Vec::new()),
        )
    }

    fn open_ends(&self) -> Check {
        let without = |side: fn((bool, bool)) -> bool| {
            self.unfinished
                .iter()
                .copied()
                .filter(move |a| !side(self.links(a.id)))
        };
        // One activity normally starts the project and one ends it, so the
        // first to start and the last to finish are no finding. Once work has
        // finished the start is behind us, and nothing open can be it.
        let begun = self
            .schedule
            .activities
            .values()
            .any(|a| a.status == ActivityStatus::Completed);
        let first = without(|links| links.0)
            .min_by_key(|a| (a.stored.early_start.is_none(), a.stored.early_start))
            .filter(|_| !begun);
        let last = without(|links| links.1).max_by_key(|a| a.stored.early_finish);
        let open = self.unfinished.iter().copied().filter(|a| {
            let (has_pred, has_succ) = self.links(a.id);
            let is = |excused: Option<&Activity>| excused.is_some_and(|e| e.id == a.id);
            (!has_pred && !is(first)) || (!has_succ && !is(last))
        });
        share_of(
            ("open-ends", "Open ends"),
            codes(open),
            self.unfinished.len(),
            0.0,
        )
    }

    fn out_of_sequence(&self) -> Check {
        let broken = out_of_sequence_with_projects(self.schedule, self.others);
        let links = broken
            .iter()
            .filter_map(|id| self.schedule.relationships.get(id));
        let labels = Offenders::of(links, |link| {
            self.link_label_across(link.predecessor, link.successor)
        });
        share_of(
            ("out-of-sequence", "Out-of-sequence progress"),
            labels,
            self.schedule.relationships.len(),
            0.0,
        )
    }

    /// Mandatory dates win over logic, so one on an activity with a predecessor
    /// can override it.
    fn constraints_overriding_logic(&self) -> Check {
        let overriding = self.unfinished.iter().copied().filter(|a| {
            let mandatory = [a.primary_constraint, a.secondary_constraint]
                .into_iter()
                .flatten()
                .any(|c| {
                    matches!(
                        c.kind,
                        ConstraintType::MandatoryStart | ConstraintType::MandatoryFinish
                    )
                });
            mandatory && self.links(a.id).0
        });
        share_of(
            (
                "constraints-overriding-logic",
                "Constraints overriding logic",
            ),
            codes(overriding),
            self.unfinished.len(),
            0.0,
        )
    }

    fn long_lags(&self) -> Check {
        let limit = self.thresholds.long_lag_days;
        let long = |link: &totalfloat_model::Relationship| {
            let lag = Minutes(link.lag.get().abs());
            let activities = &self.schedule.activities;
            activities
                .get(&link.predecessor)
                .or_else(|| activities.get(&link.successor))
                .is_some_and(|a| self.days(a, lag) > limit)
        };
        share_of(
            ("long-lags", "Long lags"),
            self.relationships_where(long),
            self.schedule.relationships.len(),
            0.0,
        )
    }

    /// Activities where float differs from the truth because of a calendar gap.
    fn calendar_gap_float(&self) -> Check {
        let head = ("calendar-gap-float", "Float lost to a calendar gap");
        let Some(result) = self.result else {
            return not_applicable(head, "the schedule can't be calculated");
        };
        #[allow(clippy::cast_precision_loss, reason = "minutes are far below 2^52")]
        let hours = |float: Minutes| float.get() as f64 / 60.0;
        let gaps = self.unfinished.iter().filter_map(|a| {
            let found = result.activities.get(&a.id)?;
            Some((a, found.values.total_float?, found.true_total_float?))
        });
        let listed = Offenders::of(gaps, |(a, shown, truth)| {
            format!(
                "{}: {:.1}h total float, {:.1}h true",
                a.code,
                hours(shown),
                hours(truth)
            )
        });
        let limit = self.thresholds.calendar_gap_percent;
        share_of(head, listed, self.unfinished.len(), limit)
    }

    /// Unfinished work whose dates cross a day one of its resources' calendars
    /// doesn't work. Leveling skips such days (TF-043, item 9); plain dates
    /// keep the activity's own calendar (TF-028), so this lists them.
    fn resource_calendar_days(&self, projects: &[Schedule]) -> Check {
        let head = (
            "resource-calendar-days",
            "Work on days its resources don't work",
        );
        let mut resources: BTreeMap<ActivityId, BTreeSet<ResourceId>> = BTreeMap::new();
        for assignment in self.schedule.assignments.values() {
            if let Some(resource) = assignment.resource {
                resources
                    .entry(assignment.activity)
                    .or_default()
                    .insert(resource);
            }
        }
        let mut population = 0;
        let mut listed = Vec::new();
        for activity in &self.unfinished {
            let Some(assigned) = resources.get(&activity.id) else {
                continue;
            };
            let own = activity_calendar(self.schedule, activity)
                .ok()
                .and_then(|id| self.schedule.calendars.get(&id));
            let (Some(own), Some((start, finish))) = (own, self.remaining_dates(activity)) else {
                continue;
            };
            population += 1;
            let start = self
                .schedule
                .project
                .data_date
                .map_or(start, |data_date| start.max(data_date));
            let off: Vec<String> = assigned
                .iter()
                .filter_map(|&id| {
                    let theirs = self.resource_calendar(id, projects)?;
                    let day = first_day_off(own, theirs, start, finish)?;
                    let code = self
                        .schedule
                        .resources
                        .get(&id)
                        .map_or_else(|| id.0.to_string(), |r| r.short_name.clone());
                    Some(format!("{code} on {} from {day}", theirs.name))
                })
                .collect();
            if !off.is_empty() {
                listed.push(format!(
                    "{} on {}: {}",
                    activity.code,
                    own.name,
                    off.join("; ")
                ));
            }
        }
        share_of(head, Offenders::written(listed), population, 0.0)
    }

    /// The remaining early start and finish, as stored, or the engine's.
    fn remaining_dates(&self, activity: &Activity) -> Option<(DateTime, DateTime)> {
        let found = self.result.and_then(|r| r.activities.get(&activity.id));
        let stored = &activity.stored;
        let start = stored
            .remaining_early_start
            .or_else(|| found?.values.remaining_early_start)?;
        let finish = stored
            .remaining_early_finish
            .or_else(|| found?.values.remaining_early_finish)?;
        Some((start, finish))
    }

    /// The calendar a resource's limit is set by (TF-043, item 10): its own,
    /// or the default calendar of the lowest-ID project that holds it.
    fn resource_calendar<'b>(
        &'b self,
        id: ResourceId,
        projects: &'b [Schedule],
    ) -> Option<&'b Calendar> {
        let holders = || std::iter::once(self.schedule).chain(projects);
        let calendar = match self.schedule.resources.get(&id)?.calendar {
            Some(calendar) => calendar,
            None => {
                holders()
                    .filter(|s| s.resources.contains_key(&id))
                    .min_by_key(|s| s.project.id)?
                    .project
                    .default_calendar?
            }
        };
        holders().find_map(|s| s.calendars.get(&calendar))
    }

    fn start_to_finish(&self) -> Check {
        share_of(
            ("start-to-finish", "Start-to-finish relationships"),
            self.relationships_where(|link| link.kind == RelationshipType::StartToFinish),
            self.schedule.relationships.len(),
            0.0,
        )
    }
}

/// A date's working time on `calendar`: its exception, or its weekday's
/// shifts (TF-013, item 2).
fn shifts_on(calendar: &Calendar, day: Date) -> &[WorkInterval] {
    calendar
        .exceptions
        .get(&day)
        .map_or_else(|| calendar.work_week.day(day.weekday()), Vec::as_slice)
}

/// The first day from `start` to `finish` with working time on `own` within
/// those dates and none at all on `theirs`.
fn first_day_off(
    own: &Calendar,
    theirs: &Calendar,
    start: DateTime,
    finish: DateTime,
) -> Option<Date> {
    if own.id == theirs.id || start >= finish {
        return None;
    }
    let mut day = start.date();
    while day <= finish.date() {
        let from = if day == start.date() {
            start.time().minutes()
        } else {
            0
        };
        let to = if day == finish.date() {
            finish.time().minutes()
        } else {
            24 * 60
        };
        let works = shifts_on(own, day)
            .iter()
            .any(|shift| shift.start.minutes() < to && shift.finish.minutes() > from);
        if works && shifts_on(theirs, day).is_empty() {
            return Some(day);
        }
        day = day.checked_add_days(1)?;
    }
    None
}

fn finish_test(
    head: (&'static str, &'static str),
    outcome: Outcome,
    measure: String,
    offenders: Offenders,
) -> Check {
    finish(head, outcome, measure, offenders, 1)
}

/// The minutes in a day of `activity`'s calendar, or `thresholds.hours_per_day`
/// for a calendar that gives none.
fn day_minutes(schedule: &Schedule, activity: &Activity, thresholds: &Thresholds) -> f64 {
    let calendar = schedule.calendars.get(&activity.calendar);
    let day = calendar.and_then(|c| c.hours_per_period.day);
    #[allow(
        clippy::cast_precision_loss,
        reason = "minutes in a day are far below 2^52"
    )]
    day.filter(|day| day.get() > 0)
        .map_or(thresholds.hours_per_day * 60.0, |day| day.get() as f64)
}

/// How long the critical path test (check 12) delays `activity`: 600 days of
/// its calendar, in minutes. A calendar that gives no hours per day counts
/// `thresholds.hours_per_day`.
#[must_use]
pub fn critical_path_test_delay(
    schedule: &Schedule,
    activity: &Activity,
    thresholds: &Thresholds,
) -> Minutes {
    Minutes(minutes_of_days(
        TEST_DELAY_DAYS,
        day_minutes(schedule, activity, thresholds),
    ))
}

fn minutes_of_days(days: i64, day_minutes: f64) -> i64 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "a test delay of hundreds of days, in whole minutes"
    )]
    let minutes = (days as f64 * day_minutes).round() as i64;
    minutes
}

/// Runs every check on one project. `projects` holds any others in the file,
/// for links between them.
#[must_use]
pub fn assess(schedule: &Schedule, projects: &[Schedule], thresholds: &Thresholds) -> Assessment {
    assess_against(schedule, projects, thresholds, None)
}

/// [`assess`], with checks 11 and 14 measured against `baseline` where one
/// is given.
#[must_use]
pub fn assess_against(
    schedule: &Schedule,
    projects: &[Schedule],
    thresholds: &Thresholds,
    baseline: Option<&Baseline>,
) -> Assessment {
    let options = &schedule.project.options;
    let calculated = schedule_with_projects_reusing(schedule, options, projects, None).ok();
    assessed(
        schedule,
        projects,
        (thresholds, baseline),
        calculated.as_ref(),
    )
}

/// [`assess`], with `calculated` standing for the calculation it makes:
/// `schedule` calculated among `projects` by
/// [`totalfloat_engine::schedule_with_projects`] with its own options. An
/// edit preview has just made it. Given any other calculation, the
/// checks that read results are wrong.
#[must_use]
pub fn assess_calculated(
    schedule: &Schedule,
    projects: &[Schedule],
    thresholds: &Thresholds,
    calculated: &Calculated,
) -> Assessment {
    assessed(schedule, projects, (thresholds, None), Some(calculated))
}

fn assessed(
    schedule: &Schedule,
    projects: &[Schedule],
    (thresholds, baseline): (&Thresholds, Option<&Baseline>),
    calculated: Option<&Calculated>,
) -> Assessment {
    let options = &schedule.project.options;
    let result = calculated.map(Calculated::result);
    let unfinished = schedule
        .activities
        .values()
        .filter(|a| a.status != ActivityStatus::Completed && !is_span(a))
        .collect();
    let links = schedule.relationships.values();
    let facts = Facts {
        schedule,
        baseline,
        result,
        calculated,
        thresholds,
        unfinished,
        has_pred: sorted(links.clone().map(|link| link.successor)),
        has_succ: sorted(links.map(|link| link.predecessor)),
        assigned: sorted(schedule.assignments.values().map(|a| a.activity)),
        others: if options.ignore_external_relationships {
            &[]
        } else {
            projects
        },
    };
    let checks = std::thread::scope(|scope| {
        // The critical path test calculates the schedule again, which takes
        // longer than the other checks together, so they run beside it. Each
        // check reads only the facts, so the order they run in changes nothing.
        let delayed = || facts.critical_path_test(projects);
        let test = std::thread::Builder::new().spawn_scoped(scope, delayed);
        let mut checks = vec![
            facts.logic(),
            facts.leads(),
            facts.lags(),
            facts.relationship_types(),
            facts.hard_constraints(),
            facts.high_float(),
            facts.negative_float(),
            facts.high_duration(),
            facts.invalid_dates(),
            facts.resources(),
            facts.missed_tasks(),
        ];
        let rest = [
            facts.critical_path_length_index(),
            facts.baseline_execution_index(),
            facts.open_ends(),
            facts.out_of_sequence(),
            facts.constraints_overriding_logic(),
            facts.long_lags(),
            facts.start_to_finish(),
            facts.calendar_gap_float(),
            facts.resource_calendar_days(projects),
            facts.current_execution_index(),
            facts.total_float_consumption_index(),
        ];
        checks.push(match test {
            Ok(test) => test
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            // No thread to be had: the test runs here instead.
            Err(_) => delayed(),
        });
        checks.extend(rest);
        checks
    });
    Assessment {
        project: schedule.project.id.0,
        code: schedule.project.short_name.clone(),
        checks,
    }
}

#[cfg(test)]
mod tests;
