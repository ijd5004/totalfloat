//! `totalfloat explain`: why a date is what it is, back to its origin.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::Path;

use clap::ValueEnum;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use totalfloat_engine::{
    DateField, DateProvenance, ExplainError, ExplainStep, Explanation, ScheduleResult, drag_of,
    explain_with_results, schedule_with_projects,
};
use totalfloat_model::{
    Activity, ActivityId, CalendarId, FloatType, Leveling, Minutes, RelationshipType, ResourceId,
    Schedule,
};

use crate::error::{CliError, exit};
use crate::loaded::Loaded;
use crate::output::{print_line, rounded};
use crate::query::find;

/// What to explain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize, JsonSchema)]
#[value(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// `TASK.early_start_date`.
    EarlyStart,
    /// `TASK.early_end_date`.
    EarlyFinish,
    /// `TASK.late_start_date`.
    LateStart,
    /// `TASK.late_end_date`.
    LateFinish,
    /// `TASK.total_float_hr_cnt`: the gap between an early and a late date.
    TotalFloat,
    /// The leveled start and finish and the leveled late start and finish,
    /// with `--level` (docs/rules/TF-043-resource-leveling.md). Not stored
    /// in files.
    Leveled,
    /// The leveled start, with `--level`.
    LeveledStart,
    /// The leveled finish, with `--level`.
    LeveledFinish,
    /// The leveled late start, with `--level`: the latest it can start in
    /// the leveled schedule (TF-043, item 23).
    LeveledLateStart,
    /// The leveled late finish, with `--level`.
    LeveledLateFinish,
}

impl Field {
    const fn is_leveled(self) -> bool {
        matches!(
            self,
            Self::Leveled
                | Self::LeveledStart
                | Self::LeveledFinish
                | Self::LeveledLateStart
                | Self::LeveledLateFinish
        )
    }
}

/// `totalfloat.explain/1`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Report {
    #[schemars(extend("const" = "totalfloat.explain/1"))]
    schema: &'static str,
    file: String,
    project: u64,
    activity: ActivityReport,
    field: &'static str,
    /// The leveling the explanation was calculated with (`--level`):
    /// `resource_limited` or `time_limited`
    /// (docs/rules/TF-043-resource-leveling.md). Absent without leveling.
    #[serde(skip_serializing_if = "Option::is_none")]
    leveling: Option<&'static str>,
    /// Calculated total float, for `total_float`.
    total_float_hours: Option<f64>,
    /// True float where a calendar gap makes it differ from `total_float_hours`
    /// (TF-032).
    #[serde(skip_serializing_if = "Option::is_none")]
    true_total_float_hours: Option<f64>,
    /// For `total_float`, an unfinished activity on the longest path: its
    /// critical path drag, in working hours on its calendar
    /// (docs/rules/TF-046-critical-path-drag.md). Absent when a calculation
    /// without its remaining work is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    drag_hours: Option<f64>,
    /// Why drag isn't given for an activity that would have it, for the
    /// text.
    #[serde(skip)]
    drag_refused: Option<String>,
    /// One chain, or for total float one for each date it compares, and for
    /// `leveled` one each for the leveled start, the leveled finish, the
    /// leveled late start and the leveled late finish.
    chains: Vec<Chain>,
    /// For a leveled date: the activity's resource-aware float, in work
    /// hours on its leveling calendar (TF-043, item 23). Absent for
    /// finished work.
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_aware_float_hours: Option<f64>,
    /// For a leveled date: whether the activity is on the resource critical
    /// path (TF-043, item 25).
    #[serde(skip_serializing_if = "Option::is_none")]
    on_resource_critical_path: Option<bool>,
    /// For a leveled date: whether the activity is critical after leveling
    /// (TF-043, item 25).
    #[serde(skip_serializing_if = "Option::is_none")]
    leveled_critical: Option<bool>,
    /// For a leveled date: each resource whose calendar doesn't work a day
    /// the activity's calendar does, between its earliest start and its
    /// leveled finish, so leveling skipped the day (TF-043, items 16 and 18).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    calendar_warnings: Vec<CalendarWarning>,
}

/// A day leveling skipped because a resource's calendar doesn't work it.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct CalendarWarning {
    /// The resource's ID (`rsrc_short_name`).
    resource: String,
    /// The activity's calendar's name.
    activity_calendar: String,
    /// The resource's calendar's name.
    resource_calendar: String,
    /// The first such day, `YYYY-MM-DD`.
    first_day: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct ActivityReport {
    id: u64,
    code: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct Chain {
    /// The date this chain explains.
    field: &'static str,
    date: Option<String>,
    /// What started the chain, such as `data-date`. Null for a chain that
    /// leaves this project.
    origin: Option<&'static str>,
    /// Steps in the whole chain, which can be more than `steps` holds.
    total_steps: usize,
    steps: Vec<Step>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct Step {
    activity: u64,
    code: Option<String>,
    /// Which of the activity's dates this step is, such as `early_finish`;
    /// `actual_start` or `actual_finish` for a date the activity's progress
    /// records, and `other` for a date with no name here.
    field: &'static str,
    /// The working hours in a day of the activity's calendar, for putting
    /// spans and lags in days. Absent for an activity outside the schedule.
    #[serde(skip_serializing_if = "Option::is_none")]
    hours_per_day: Option<f64>,
    date: Option<String>,
    text: String,
    /// The relationship that drove this date (`TASKPRED.task_pred_id`), when
    /// one did.
    #[serde(skip_serializing_if = "Option::is_none")]
    relationship: Option<u64>,
    /// What set this date, for an app to put in its own words; `text` says
    /// the same for a person reading the report.
    #[serde(skip_serializing_if = "Option::is_none")]
    cause: Option<Cause>,
}

/// What set a date: `kind` names it (`relationship`, `constraint`,
/// `duration`, `data-date`, `actual`, ...), and the fields that apply to that
/// kind are given.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct Cause {
    kind: &'static str,
    /// The time it gave wasn't working time, so the date moved to the next.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    moved_to_working_time: bool,
    /// An as-late-as-possible constraint pushed the date as late as `kind` allowed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    as_late_as_possible: bool,
    /// For a relationship: the activity at its other end (`task_id`) and which of its dates drove this.
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from_field: Option<&'static str>,
    /// For a relationship: whether the activity at its other end is its
    /// `predecessor`, as for early dates, or its `successor`, as for late
    /// dates and dates pushed as late as possible.
    #[serde(skip_serializing_if = "Option::is_none")]
    from_role: Option<&'static str>,
    /// For a relationship: `FS`, `SS`, `FF` or `SF`, and the lag applied, in working hours.
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lag_hours: Option<f64>,
    /// The lag in days of the calendar the project measures lags on, when
    /// that calendar's day is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    lag_days: Option<f64>,
    /// For a constraint: its kind and date.
    #[serde(skip_serializing_if = "Option::is_none")]
    constraint: Option<&'static str>,
    /// For a constraint or an external date: the date it gave.
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    /// For `resource-limit`, `late-start-reached` and `float-check-bound`:
    /// the resource with no room (`rsrc_short_name`); for `resource-link`,
    /// the resource handed on.
    #[serde(skip_serializing_if = "Option::is_none")]
    resource: Option<String>,
    /// For `resource-limit`, `late-start-reached` and `float-check-bound`:
    /// the first day of the activity's work without room on it,
    /// `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    day: Option<String>,
    /// For `resource-limit` and `float-check-bound`: the activities using
    /// the resource that day, in ID order; `PROJECT: CODE` for another
    /// project's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    using: Vec<String>,
    /// For `resource-limit`: the activities that hand the resource on to
    /// it, through resource links (TF-043, items 22 and 27), named the same
    /// way. The chain runs on through the first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    handed_on_by: Vec<String>,
}

/// Names for what a leveled cause refers to by ID, from every project
/// calculated.
struct Names<'a> {
    own: &'a Schedule,
    all: &'a [Schedule],
}

impl Names<'_> {
    fn activity(&self, id: ActivityId) -> String {
        if let Some(a) = self.own.activities.get(&id) {
            return a.code.clone();
        }
        self.all
            .iter()
            .find_map(|s| {
                let a = s.activities.get(&id)?;
                Some(format!("{}: {}", s.project.short_name, a.code))
            })
            .unwrap_or_else(|| format!("task_id {}", id.0))
    }

    fn resource(&self, id: ResourceId) -> String {
        std::iter::once(self.own)
            .chain(self.all)
            .find_map(|s| s.resources.get(&id))
            .map_or_else(|| format!("rsrc_id {}", id.0), |r| r.short_name.clone())
    }

    fn calendar(&self, id: CalendarId) -> String {
        std::iter::once(self.own)
            .chain(self.all)
            .find_map(|s| s.calendars.get(&id))
            .map_or_else(|| format!("clndr_id {}", id.0), |c| c.name.clone())
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "lags are far below 2^52 minutes"
)]
fn cause_of(provenance: &DateProvenance, names: &Names<'_>, step: &ExplainStep) -> Cause {
    let schedule = names.own;
    let driver = provenance.driver();
    let mut cause = Cause {
        kind: driver.origin_code(),
        moved_to_working_time: matches!(provenance, DateProvenance::CalendarAdjustment { .. }),
        as_late_as_possible: matches!(provenance, DateProvenance::AsLateAsPossible { .. })
            || matches!(provenance, DateProvenance::CalendarAdjustment { cause, .. } if matches!(**cause, DateProvenance::AsLateAsPossible { .. })),
        from: None,
        from_field: None,
        from_role: None,
        link: None,
        lag_hours: None,
        lag_days: None,
        constraint: None,
        date: None,
        resource: None,
        day: None,
        using: Vec::new(),
        handed_on_by: Vec::new(),
    };
    match driver {
        DateProvenance::Relationship {
            from,
            from_date,
            kind,
            lag,
            ..
        } => {
            cause.from = Some(from.0);
            cause.from_field = Some(field_label(*from_date));
            cause.link = Some(link_label(*kind));
            cause.lag_hours = Some(lag.0 as f64 / 60.0);
            // Forward, `from` is the predecessor; backward, and for a date
            // pushed as late as possible, the successor.
            let backward = matches!(
                step.field,
                DateField::LateStart
                    | DateField::LateFinish
                    | DateField::LeveledLateStart
                    | DateField::LeveledLateFinish
            ) || cause.as_late_as_possible;
            cause.from_role = Some(if backward { "successor" } else { "predecessor" });
            let (pred, succ) = if backward {
                (step.activity, *from)
            } else {
                (*from, step.activity)
            };
            if let (Some(pred), Some(succ)) = (
                schedule.activities.get(&pred),
                schedule.activities.get(&succ),
            ) && let Some(day) = totalfloat_edit::lag_day_length(schedule, pred, succ)
                && day.0 > 0
            {
                cause.lag_days = Some(lag.0 as f64 / day.0 as f64);
            }
        }
        DateProvenance::Constraint { kind, date } => {
            cause.constraint = Some(crate::query::constraint_label(*kind));
            cause.date = Some(date.to_string());
        }
        DateProvenance::ExternalDate { date } => cause.date = Some(date.to_string()),
        DateProvenance::Duration { from_date } => cause.from_field = Some(field_label(*from_date)),
        DateProvenance::ResourceLimit {
            resource,
            day,
            using,
            links,
        } => {
            cause.resource = Some(names.resource(*resource));
            cause.day = Some(day.to_string());
            cause.using = using.iter().map(|&id| names.activity(id)).collect();
            cause.handed_on_by = links.iter().map(|&id| names.activity(id)).collect();
        }
        DateProvenance::FloatCheckBound {
            resource,
            day,
            using,
        } => {
            cause.resource = Some(names.resource(*resource));
            cause.day = Some(day.to_string());
            cause.using = using.iter().map(|&id| names.activity(id)).collect();
        }
        DateProvenance::ResourceLink {
            from,
            from_date,
            resource,
            lag,
        } => {
            cause.from = Some(from.0);
            cause.from_field = Some(field_label(*from_date));
            cause.from_role = Some("successor");
            cause.resource = Some(names.resource(*resource));
            cause.lag_hours = Some(lag.0 as f64 / 60.0);
        }
        DateProvenance::LateStartReached { resource, day } => {
            cause.resource = Some(names.resource(*resource));
            cause.day = Some(day.to_string());
        }
        _ => {}
    }
    cause
}

/// An activity's calendar's hours in a day, as a span in days counts them:
/// the calendar's stated hours, or the length of its working days when they're
/// all the same.
#[allow(clippy::cast_precision_loss, reason = "minutes in a day are tiny")]
fn hours_per_day(schedule: &Schedule, activity: ActivityId) -> Option<f64> {
    let calendar = schedule.activities.get(&activity)?.calendar;
    let day = totalfloat_edit::day_length(schedule, calendar)?;
    Some(day.0 as f64 / 60.0)
}

const fn link_label(kind: RelationshipType) -> &'static str {
    match kind {
        RelationshipType::FinishToStart => "FS",
        RelationshipType::StartToStart => "SS",
        RelationshipType::FinishToFinish => "FF",
        RelationshipType::StartToFinish => "SF",
    }
}

impl Report {
    /// Keeps this many steps from each end of every chain, so a long chain
    /// can't flood a model's context. `total_steps` still says how long it was.
    pub fn keep_ends(&mut self, ends: usize) {
        for chain in &mut self.chains {
            let excess = chain.steps.len().saturating_sub(2 * ends);
            if excess > 0 {
                chain.steps.drain(ends..ends + excess);
            }
        }
    }
}

const fn field_label(field: DateField) -> &'static str {
    match field {
        DateField::EarlyStart => "early_start",
        DateField::EarlyFinish => "early_finish",
        DateField::LateStart => "late_start",
        DateField::LateFinish => "late_finish",
        DateField::LeveledStart => "leveled_start",
        DateField::LeveledFinish => "leveled_finish",
        DateField::LeveledLateStart => "leveled_late_start",
        DateField::LeveledLateFinish => "leveled_late_finish",
        DateField::ActualStart => "actual_start",
        DateField::ActualFinish => "actual_finish",
        _ => "other",
    }
}

/// The dates a request covers. Total float compares whichever pair the project's
/// float type names, and smallest float can be either.
fn dates(field: Field, schedule: &Schedule) -> Vec<DateField> {
    let starts = [DateField::EarlyStart, DateField::LateStart];
    let finishes = [DateField::EarlyFinish, DateField::LateFinish];
    match field {
        Field::EarlyStart => vec![DateField::EarlyStart],
        Field::EarlyFinish => vec![DateField::EarlyFinish],
        Field::LateStart => vec![DateField::LateStart],
        Field::LateFinish => vec![DateField::LateFinish],
        Field::TotalFloat => match schedule.project.options.float_type {
            FloatType::StartFloat => starts.to_vec(),
            FloatType::FinishFloat => finishes.to_vec(),
            FloatType::SmallestFloat => starts.into_iter().chain(finishes).collect(),
        },
        Field::Leveled => vec![
            DateField::LeveledStart,
            DateField::LeveledFinish,
            DateField::LeveledLateStart,
            DateField::LeveledLateFinish,
        ],
        Field::LeveledStart => vec![DateField::LeveledStart],
        Field::LeveledFinish => vec![DateField::LeveledFinish],
        Field::LeveledLateStart => vec![DateField::LeveledLateStart],
        Field::LeveledLateFinish => vec![DateField::LeveledLateFinish],
    }
}

fn chain(explanation: &Explanation, field: DateField, names: &Names<'_>) -> Chain {
    let schedule = names.own;
    let steps = explanation
        .steps
        .iter()
        .zip(explanation.lines())
        .map(|(step, text)| Step {
            activity: step.activity.0,
            code: step.code.clone(),
            field: field_label(step.field),
            hours_per_day: hours_per_day(schedule, step.activity),
            date: step.date.map(|date| date.to_string()),
            text,
            relationship: match step.provenance.as_ref().map(DateProvenance::driver) {
                Some(DateProvenance::Relationship { relationship, .. }) => Some(relationship.0),
                _ => None,
            },
            cause: step
                .provenance
                .as_ref()
                .map(|provenance| cause_of(provenance, names, step)),
        })
        .collect();
    Chain {
        field: field_label(field),
        date: explanation
            .steps
            .first()
            .and_then(|step| step.date)
            .map(|date| date.to_string()),
        origin: explanation.origin().map(DateProvenance::origin_code),
        total_steps: explanation.steps.len(),
        steps,
    }
}

fn refused(activity: &Activity, error: &ExplainError) -> CliError {
    match error {
        ExplainError::NoSuchDate(..) => CliError::new(
            "no-such-date",
            format!("activity {} has no value for that date", activity.code),
            "finished work has no remaining dates or total float",
        ),
        other => CliError::new(
            "not-explained",
            format!("activity {}: {other}", activity.code),
            "a driving-path query lists what drives the activity",
        ),
    }
}

fn human(report: &Report, explanations: &[Explanation]) -> String {
    let mut out = String::new();
    let leveled = report.field.starts_with("leveled");
    if let Some(leveling) = report.leveling.filter(|_| leveled) {
        let _ = writeln!(out, "Leveled ({leveling}):");
    }
    if let Some(hours) = report.total_float_hours {
        let _ = writeln!(out, "Total float {} hours, between:", rounded(hours));
    }
    let mut late_heading = report.field == "leveled";
    // A chain another one runs through would only repeat it: a leveled
    // finish usually runs back through the leveled start, and a late start
    // through the late finish.
    let repeated = |index: usize| -> Option<usize> {
        let first = explanations[index].steps.first()?;
        let length = explanations[index].steps.len();
        explanations.iter().enumerate().position(|(other, e)| {
            other != index && e.steps.contains(first) && (e.steps.len(), other) > (length, index)
        })
    };
    let skipped: Vec<Option<usize>> = (0..explanations.len())
        .map(|index| repeated(index).filter(|_| leveled))
        .collect();
    for (index, explanation) in explanations.iter().enumerate() {
        if skipped[index].is_some() {
            continue;
        }
        let late = explanation.steps.first().is_some_and(|s| {
            matches!(
                s.field,
                DateField::LeveledLateStart | DateField::LeveledLateFinish
            )
        });
        if late && late_heading {
            let _ = writeln!(out, "Leveled late dates:");
            late_heading = false;
        }
        out.push_str(&explanation.render());
        // The calendar warnings of a chain left out come after the one that
        // runs through it.
        for (other, into) in skipped.iter().enumerate() {
            if *into == Some(index) && !explanations[other].warnings.is_empty() {
                let mut warnings = explanations[other].clone();
                warnings.steps.clear();
                out.push_str(&warnings.render());
            }
        }
    }
    if let Some(on_path) = report.on_resource_critical_path {
        let float = report.resource_aware_float_hours.map_or_else(
            || "No resource-aware float (finished)".to_owned(),
            |hours| format!("Resource-aware float {} hours", rounded(hours)),
        );
        let path = if on_path {
            "on the resource critical path"
        } else {
            "not on the resource critical path"
        };
        let critical = if report.leveled_critical == Some(true) {
            "critical after leveling"
        } else {
            "not critical after leveling"
        };
        let _ = writeln!(out, "{float}; {path}; {critical}");
    }
    if let Some(hours) = report.drag_hours {
        let _ = writeln!(
            out,
            "Drag {} working hours on this activity's calendar (TF-046).",
            rounded(hours)
        );
    } else if let Some(why) = &report.drag_refused {
        let _ = writeln!(out, "Drag isn't given: {why} (TF-046).");
    }
    if let Some(hours) = report.true_total_float_hours {
        let _ = writeln!(
            out,
            "\nTrue float is {} hours. Total float above leaves out the time a calendar gap leaves between a link and the activity it leads to (TF-032).",
            rounded(hours)
        );
    }
    out.trim_end().to_owned()
}

/// The field asked for, or the default: the early start, or with leveling
/// the leveled start and finish. A leveled field needs leveling.
fn field_for(field: Option<Field>, leveling: Leveling) -> Result<Field, CliError> {
    let leveled = leveling != Leveling::Off;
    let field = field.unwrap_or(if leveled {
        Field::Leveled
    } else {
        Field::EarlyStart
    });
    if field.is_leveled() && !leveled {
        return Err(CliError::new(
            "needs-leveling",
            "leveled dates come from a leveled calculation",
            "ask for leveling: `--level` on the command line, `level` over MCP, or `level` in the \
             app's API",
        ));
    }
    Ok(field)
}

/// `schedule` calculated with the other projects loaded, without leveling.
/// For total float, on the longest path: the activity's critical path drag
/// (docs/rules/TF-046-critical-path-drag.md).
/// The activity's drag for `total_float` on the longest path, or else why
/// the calculation without its remaining work was refused; the rest of the
/// explanation stands either way.
fn drag_for(
    field: Field,
    calculated: Option<&totalfloat_engine::ActivityResult>,
    (schedule, schedules): (&Schedule, &[Schedule]),
    activity: ActivityId,
) -> (Option<Minutes>, Option<String>) {
    let on_path = calculated.is_some_and(|a| a.values.on_longest_path == Some(true));
    if field != Field::TotalFloat || !on_path {
        return (None, None);
    }
    match drag_of(schedule, &schedule.project.options, schedules, activity) {
        Ok(drag) => (drag, None),
        Err(e) => (
            None,
            Some(format!(
                "the project without its remaining work was refused: {e}"
            )),
        ),
    }
}

fn plain(
    loaded: &Loaded,
    schedule: &Schedule,
    schedules: &[Schedule],
) -> Result<totalfloat_engine::ScheduleResult, CliError> {
    loaded.refuse_incomplete(schedule)?;
    schedule_with_projects(schedule, &schedule.project.options, schedules).map_err(|e| {
        CliError::new(
            "schedule-refused",
            format!(
                "project {}: {}",
                schedule.project.id.0,
                crate::schedule::engine_words(schedule, schedules, &e)
            ),
            crate::schedule::engine_hint(&e, "an explanation needs a calculated schedule"),
        )
    })
}

/// Explains a date in a file that's already been read. Without a `field`,
/// it explains the early start, or with leveling the leveled start and
/// finish. With leveling on, the projects are calculated and leveled as
/// `schedule --level` does, `project` naming the one opened.
///
/// # Errors
///
/// As [`report_on`], and a leveling refusal.
pub fn report(
    file: &str,
    loaded: &Loaded,
    activity: &str,
    (field, project): (Option<Field>, Option<u64>),
    leveling: Leveling,
) -> Result<(Report, Vec<Explanation>), CliError> {
    if leveling == Leveling::Off {
        return report_on(file, loaded, activity, (field, project), None);
    }
    field_for(field, leveling)?;
    let run = crate::schedule::leveled(loaded, project, leveling)?;
    report_on(
        file,
        loaded,
        activity,
        (field, project),
        Some((leveling, &run)),
    )
}

/// [`report`] on a leveled calculation already made, if there is one:
/// `project` then only says where to look, and the dates explained are the
/// run's, whichever projects it leveled together. The app levels every
/// project in the file once, and explains each activity from that.
///
/// # Errors
///
/// An activity that isn't there, a leveled field without leveling, and a
/// date the engine can't explain.
pub fn report_on(
    file: &str,
    loaded: &Loaded,
    activity: &str,
    (field, project): (Option<Field>, Option<u64>),
    leveled: Option<(Leveling, &crate::schedule::LeveledRun)>,
) -> Result<(Report, Vec<Explanation>), CliError> {
    let leveling = leveled.map_or(Leveling::Off, |(leveling, _)| leveling);
    let field = field_for(field, leveling)?;
    let schedules: &[Schedule] = leveled.map_or(&loaded.schedules, |(_, run)| &run.0);
    let selected: Vec<&Schedule> = schedules
        .iter()
        .filter(|s| project.is_none_or(|id| s.project.id.0 == id))
        .collect();
    let (schedule, target) = find(&selected, activity)?;
    let result = match leveled.and_then(|(_, run)| run.1.get(&schedule.project.id.0)) {
        Some(result) => Cow::Borrowed(result),
        None => Cow::Owned(plain(loaded, schedule, schedules)?),
    };
    // The other projects leveled with this one give the leveled dates its
    // links read (TF-043, item 19).
    let others: Vec<&ScheduleResult> = leveled
        .map(|(_, run)| run.1.values().collect())
        .unwrap_or_default();
    let fields = dates(field, schedule);
    let explanations = fields
        .iter()
        .map(|&date| {
            explain_with_results((schedule, schedules), (&result, &others), target.id, date)
                .map_err(|e| refused(target, &e))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let calculated = result.activities.get(&target.id);
    let total_float = calculated.and_then(|a| a.values.total_float);
    if field == Field::TotalFloat && total_float.is_none() {
        return Err(refused(
            target,
            &ExplainError::NoSuchDate(target.id, DateField::EarlyStart),
        ));
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "display hours; minutes are far below 2^52"
    )]
    let hours = |float: Option<Minutes>| {
        float
            .filter(|_| field == Field::TotalFloat)
            .map(|float| float.get() as f64 / 60.0)
    };
    let names = Names {
        own: schedule,
        all: schedules,
    };
    // Each leveled date gives the activity's warnings; they're reported once.
    let warnings = explanations
        .first()
        .map(|e| e.warnings.clone())
        .unwrap_or_default();
    let (resource_aware_float_hours, on_resource_critical_path, leveled_critical) =
        leveled_facts(calculated.filter(|_| field.is_leveled()));
    let (drag, drag_refused) = drag_for(field, calculated, (schedule, schedules), target.id);
    let report = Report {
        resource_aware_float_hours,
        on_resource_critical_path,
        leveled_critical,
        schema: "totalfloat.explain/1",
        file: file.to_owned(),
        project: schedule.project.id.0,
        activity: ActivityReport {
            id: target.id.0,
            code: target.code.clone(),
        },
        field: match field {
            Field::TotalFloat => "total_float",
            Field::Leveled => "leveled",
            _ => field_label(fields[0]),
        },
        leveling: crate::schedule::leveling_name(leveling),
        total_float_hours: hours(total_float),
        true_total_float_hours: hours(calculated.and_then(|a| a.true_total_float)),
        drag_hours: hours(drag),
        drag_refused,
        chains: explanations
            .iter()
            .zip(&fields)
            .map(|(explanation, &date)| chain(explanation, date, &names))
            .collect(),
        calendar_warnings: warnings
            .iter()
            .map(|w| CalendarWarning {
                resource: names.resource(w.resource),
                activity_calendar: names.calendar(w.activity_calendar),
                resource_calendar: names.calendar(w.resource_calendar),
                first_day: w.first_day.to_string(),
            })
            .collect(),
    };
    // The human report gives the warnings once, after the last chain that
    // has them: the leveled finish's.
    let mut explanations = explanations;
    let last = explanations
        .iter()
        .rposition(|e| !e.warnings.is_empty())
        .unwrap_or(0);
    for (index, explanation) in explanations.iter_mut().enumerate() {
        if index != last {
            explanation.warnings.clear();
        }
    }
    Ok((report, explanations))
}

/// For a leveled date: the activity's resource-aware float in hours,
/// whether it's on the resource critical path, and whether it's critical
/// after leveling (TF-043, items 23 and 25).
fn leveled_facts(
    calculated: Option<&totalfloat_engine::ActivityResult>,
) -> (Option<f64>, Option<bool>, Option<bool>) {
    let Some(a) = calculated else {
        return (None, None, None);
    };
    #[allow(
        clippy::cast_precision_loss,
        reason = "display hours; minutes are far below 2^52"
    )]
    let hours = a
        .resource_aware_float
        .map(|float| rounded(float.get() as f64 / 60.0));
    (hours, a.on_resource_critical_path, a.leveled_critical)
}

/// Runs the command.
pub fn run(
    file: &Path,
    activity: &str,
    (field, project): (Option<Field>, Option<u64>),
    leveling: Leveling,
    json: bool,
) -> Result<u8, CliError> {
    let raw = crate::location::read(file)?;
    let label = file.display().to_string();
    let (report, explanations) = report(
        &label,
        &Loaded::new(raw),
        activity,
        (field, project),
        leveling,
    )?;
    if json {
        print_line(&serde_json::to_string_pretty(&report).unwrap_or_default());
    } else {
        print_line(&human(&report, &explanations));
    }
    Ok(exit::OK)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_chain_keeps_its_ends_and_its_length() {
        let step = |activity| Step {
            activity,
            code: None,
            field: "early_start",
            hours_per_day: None,
            date: None,
            text: String::new(),
            relationship: None,
            cause: None,
        };
        let chain = |length: u64| Chain {
            field: "early_start",
            date: None,
            origin: None,
            total_steps: usize::try_from(length).unwrap(),
            steps: (0..length).map(step).collect(),
        };
        let mut report = Report {
            schema: "totalfloat.explain/1",
            file: String::new(),
            project: 1,
            activity: ActivityReport {
                id: 1,
                code: String::new(),
            },
            field: "early_start",
            leveling: None,
            total_float_hours: None,
            true_total_float_hours: None,
            drag_hours: None,
            drag_refused: None,
            chains: vec![chain(100), chain(5), chain(2)],
            calendar_warnings: Vec::new(),
            resource_aware_float_hours: None,
            on_resource_critical_path: None,
            leveled_critical: None,
        };
        report.total_float_hours = Some(-8.0);
        report.true_total_float_hours = Some(8.0);
        let text = human(&report, &[]);
        assert!(text.contains("Total float -8 hours"));
        assert!(text.contains("True float is 8 hours."));
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["true_total_float_hours"], 8.0);
        report.keep_ends(3);
        let kept: Vec<u64> = report.chains[0].steps.iter().map(|s| s.activity).collect();
        assert_eq!(kept, [0, 1, 2, 97, 98, 99]);
        assert_eq!(report.chains[0].total_steps, 100);
        assert_eq!(report.chains[1].steps.len(), 5);
        assert_eq!(report.chains[2].steps.len(), 2);
    }
}
