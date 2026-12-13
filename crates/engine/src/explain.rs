//! Why a date is what it is: provenance walked back to its origin.
use std::fmt::Write as _;

use std::collections::BTreeMap;

use totalfloat_model::{
    ActivityId, CalendarId, ConstraintType, DateTime, LagCalendar, Minutes, RelationshipType,
    ResourceId, Schedule,
};

use crate::{CalendarWarning, DateField, DateProvenance, ScheduleResult};

/// Steps shown at each end of a rendered chain before the middle is summarized.
pub const RENDERED_ENDS: usize = 4;

/// One date in an explanation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplainStep {
    /// The activity.
    pub activity: ActivityId,
    /// Its code, if it's in this project.
    pub code: Option<String>,
    /// Which of its dates.
    pub field: DateField,
    /// The date's value.
    pub date: Option<DateTime>,
    /// What controlled it. `None` for a date outside this project.
    pub provenance: Option<DateProvenance>,
}

/// A date and the chain of causes behind it, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explanation {
    /// Every step, from the date asked about back to its origin.
    pub steps: Vec<ExplainStep>,
    /// For a leveled start or finish, the activity's calendar warnings
    /// (`docs/rules/TF-043-resource-leveling.md`, items 16 and 18).
    pub warnings: Vec<CalendarWarning>,
    /// Names for the activities, resources and calendars the steps and
    /// warnings refer to by ID.
    names: Names,
}

/// What an explanation's IDs are called in the schedule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Names {
    activities: BTreeMap<ActivityId, String>,
    resources: BTreeMap<ResourceId, String>,
    calendars: BTreeMap<CalendarId, String>,
}

impl Names {
    fn activity(&self, id: ActivityId) -> String {
        self.activities
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("activity {}", id.0))
    }

    fn resource(&self, id: ResourceId) -> String {
        self.resources
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("resource {}", id.0))
    }

    fn calendar(&self, id: CalendarId) -> String {
        self.calendars
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("calendar {}", id.0))
    }

    /// The names `schedule`, or else one of the other `projects`, gives what
    /// `steps` and `warnings` refer to. Another project's activity is named
    /// `PROJECT: CODE`.
    fn of(
        (schedule, projects): (&Schedule, &[Schedule]),
        steps: &[ExplainStep],
        warnings: &[CalendarWarning],
    ) -> Self {
        let mut names = Self::default();
        let all = || std::iter::once(schedule).chain(projects);
        let activity = |names: &mut Self, id: ActivityId| {
            if let Some(a) = schedule.activities.get(&id) {
                names.activities.insert(id, a.code.clone());
            } else if let Some((p, a)) = projects
                .iter()
                .find_map(|p| Some((p, p.activities.get(&id)?)))
            {
                names
                    .activities
                    .insert(id, format!("{}: {}", p.project.short_name, a.code));
            }
        };
        let resource = |names: &mut Self, id: ResourceId| {
            if let Some(r) = all().find_map(|s| s.resources.get(&id)) {
                names.resources.insert(id, r.short_name.clone());
            }
        };
        for step in steps {
            match step.provenance.as_ref().map(DateProvenance::driver) {
                Some(
                    DateProvenance::ResourceLimit {
                        resource: r, using, ..
                    }
                    | DateProvenance::FloatCheckBound {
                        resource: r, using, ..
                    },
                ) => {
                    resource(&mut names, *r);
                    for &id in using {
                        activity(&mut names, id);
                    }
                    if let Some(DateProvenance::ResourceLimit { links, .. }) =
                        step.provenance.as_ref().map(DateProvenance::driver)
                    {
                        for &id in links {
                            activity(&mut names, id);
                        }
                    }
                }
                Some(DateProvenance::LateStartReached { resource: r, .. }) => {
                    resource(&mut names, *r);
                }
                Some(DateProvenance::ResourceLink {
                    resource: r, from, ..
                }) => {
                    resource(&mut names, *r);
                    activity(&mut names, *from);
                }
                _ => {}
            }
        }
        for warning in warnings {
            activity(&mut names, warning.activity);
            resource(&mut names, warning.resource);
            for id in [warning.activity_calendar, warning.resource_calendar] {
                if let Some(c) = all().find_map(|s| s.calendars.get(&id)) {
                    names.calendars.insert(id, c.name.clone());
                }
            }
        }
        names
    }
}

/// Why a date can't be explained.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ExplainError {
    /// The activity isn't in the result.
    #[error("no such activity: {0:?}")]
    NoSuchActivity(ActivityId),
    /// The activity has no value for that date, as with the remaining dates of
    /// completed work.
    #[error("{0:?} has no {1:?}")]
    NoSuchDate(ActivityId, DateField),
    /// The date has a value but no recorded cause.
    #[error("no provenance for {1:?} on {0:?}")]
    NoProvenance(ActivityId, DateField),
}

/// Walks a date back to its origin.
///
/// # Errors
///
/// Fails if the activity isn't in the result, or the date is absent or has no
/// provenance. Engine results always carry provenance for every date they set.
pub fn explain(
    schedule: &Schedule,
    result: &ScheduleResult,
    activity: ActivityId,
    field: DateField,
) -> Result<Explanation, ExplainError> {
    explain_with_projects((schedule, &[]), result, activity, field)
}

/// [`explain`], naming what the explanation refers to in the other
/// `projects` calculated with `schedule`, such as another project's work on
/// a shared resource that held a leveled start back
/// (`docs/rules/TF-043-resource-leveling.md`, items 18 and 19).
///
/// # Errors
///
/// As [`explain`].
pub fn explain_with_projects(
    (schedule, projects): (&Schedule, &[Schedule]),
    result: &ScheduleResult,
    activity: ActivityId,
    field: DateField,
) -> Result<Explanation, ExplainError> {
    let entry = result
        .activities
        .get(&activity)
        .ok_or(ExplainError::NoSuchActivity(activity))?;
    if entry.date(field).is_none() {
        return Err(ExplainError::NoSuchDate(activity, field));
    }
    if !entry.provenance.contains_key(&field) {
        return Err(ExplainError::NoProvenance(activity, field));
    }
    let steps = result
        .driving_chain(activity, field)
        .into_iter()
        .map(|link| ExplainStep {
            activity: link.activity,
            code: schedule
                .activities
                .get(&link.activity)
                .map(|a| a.code.clone()),
            field: link.field,
            date: link.date,
            provenance: link.provenance.cloned(),
        })
        .collect::<Vec<_>>();
    let warnings: Vec<CalendarWarning> =
        if matches!(field, DateField::LeveledStart | DateField::LeveledFinish) {
            result
                .leveling
                .iter()
                .flat_map(|l| &l.warnings)
                .filter(|w| w.activity == activity)
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
    let names = Names::of((schedule, projects), &steps, &warnings);
    Ok(Explanation {
        steps,
        warnings,
        names,
    })
}

impl Explanation {
    /// What started the chain, looking through calendar moves.
    #[must_use]
    pub fn origin(&self) -> Option<&DateProvenance> {
        self.steps
            .last()?
            .provenance
            .as_ref()
            .map(DateProvenance::driver)
    }

    /// One line for every step, however long the chain is.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.steps
            .iter()
            .enumerate()
            .map(|(index, step)| line(step, self.steps.get(index + 1), &self.names))
            .chain(self.warnings.iter().map(|w| warning(w, &self.names)))
            .collect()
    }

    /// A concise account, one line per step. Long chains show both ends and say
    /// how many steps were left out of the middle.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        let count = self.steps.len();
        for (index, step) in self.steps.iter().enumerate() {
            if count > 2 * RENDERED_ENDS && index == RENDERED_ENDS {
                let _ = writeln!(out, "  ... {} more steps ...", count - 2 * RENDERED_ENDS);
            }
            if count <= 2 * RENDERED_ENDS || index < RENDERED_ENDS || index >= count - RENDERED_ENDS
            {
                let _ = writeln!(
                    out,
                    "{}",
                    line(step, self.steps.get(index + 1), &self.names)
                );
            }
        }
        for w in &self.warnings {
            let _ = writeln!(out, "{}", warning(w, &self.names));
        }
        out
    }
}

/// An activity's code, or a plain statement that it isn't in this project.
fn name(step: &ExplainStep) -> String {
    step.code.as_deref().map_or_else(
        || format!("activity {} (outside this project)", step.activity.0),
        str::to_owned,
    )
}

/// A calendar warning in plain words (TF-043, item 16).
fn warning(w: &CalendarWarning, names: &Names) -> String {
    format!(
        "calendar warning: {} skips {}, a day its calendar {} works and resource {}'s calendar {} \
         doesn't",
        names.activity(w.activity),
        w.first_day,
        names.calendar(w.activity_calendar),
        names.resource(w.resource),
        names.calendar(w.resource_calendar)
    )
}

/// Names in a list: `A`, `A and B`, `A, B and C`.
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn line(step: &ExplainStep, next: Option<&ExplainStep>, names: &Names) -> String {
    let who = name(step);
    let when = step
        .date
        .map_or_else(|| "no date".to_owned(), |date| date.to_string());
    let why = step.provenance.as_ref().map_or_else(
        || "not recorded here".to_owned(),
        |why| reason(why, next, names),
    );
    format!("{who} {} {when}: {why}", field_name(step.field))
}

fn reason(provenance: &DateProvenance, next: Option<&ExplainStep>, names: &Names) -> String {
    match provenance {
        DateProvenance::Relationship {
            kind,
            lag,
            lag_calendar,
            from,
            from_date,
            ..
        } => {
            let lag = if lag.get() == 0 {
                String::new()
            } else {
                format!(
                    " with {} lag on the {}",
                    hours(*lag),
                    calendar_name(*lag_calendar)
                )
            };
            let from = next.map_or_else(|| format!("activity {}", from.0), name);
            format!(
                "{}{lag} from {from} {}",
                kind_name(*kind),
                field_name(*from_date)
            )
        }
        DateProvenance::Constraint { kind, date } => {
            format!("{} constraint at {date}", constraint_name(*kind))
        }
        DateProvenance::ExternalDate { date } => format!("external date {date}"),
        DateProvenance::ExpectedFinish => "expected finish".to_owned(),
        DateProvenance::AsLateAsPossible { cause } => {
            format!("as late as possible, up to: {}", reason(cause, next, names))
        }
        DateProvenance::DataDate => "data date".to_owned(),
        DateProvenance::Resume => "resume date".to_owned(),
        DateProvenance::Actual => "actual date".to_owned(),
        DateProvenance::ProjectStart => "project start".to_owned(),
        DateProvenance::MustFinishBy => "project must-finish-by date".to_owned(),
        DateProvenance::ProjectFinish => "project finish".to_owned(),
        DateProvenance::OpenedProjectsFinish => {
            "the latest finish of the projects open together".to_owned()
        }
        DateProvenance::OpenEnd => "open end".to_owned(),
        DateProvenance::Duration { from_date } => {
            format!("its {} and its duration", field_name(*from_date))
        }
        DateProvenance::LoeSpan => "level-of-effort span".to_owned(),
        DateProvenance::WbsSummarySpan => "WBS summary span".to_owned(),
        DateProvenance::LateStartReached { resource, day } => format!(
            "fit at no working minute up to its late start: resource {} is over its limit on \
             {day}",
            names.resource(*resource)
        ),
        DateProvenance::ResourceLimit { .. }
        | DateProvenance::ResourceLink { .. }
        | DateProvenance::FloatCheckBound { .. } => link_reason(provenance, next, names),
        DateProvenance::CalendarAdjustment {
            unadjusted,
            calendar,
            cause,
        } => format!(
            "{}, moved from {unadjusted} to working time on calendar {}",
            reason(cause, next, names),
            calendar.0
        ),
    }
}

/// The reason a resource delay, a resource link or a float-check bound
/// gives (TF-043, items 18 and 27).
fn link_reason(provenance: &DateProvenance, next: Option<&ExplainStep>, names: &Names) -> String {
    if let DateProvenance::ResourceLimit {
        resource,
        day,
        using,
        links,
    } = provenance
    {
        let resource = names.resource(*resource);
        let held = if using.is_empty() {
            format!(
                "waited for resource {resource}: a minute earlier it needed more of it on {day} \
                 than its limit"
            )
        } else {
            let using: Vec<String> = using.iter().map(|&id| names.activity(id)).collect();
            format!(
                "waited for resource {resource}: a minute earlier it had no room on {day}, used \
                 by {}",
                listed(&using)
            )
        };
        if links.is_empty() {
            return held;
        }
        let links: Vec<String> = links.iter().map(|&id| names.activity(id)).collect();
        return format!("{held}; handed on by {}", listed(&links));
    }
    if let DateProvenance::FloatCheckBound {
        resource,
        day,
        using,
    } = provenance
    {
        let resource = names.resource(*resource);
        if using.is_empty() {
            return format!(
                "float check: a minute later it needed more of resource {resource} on {day} \
                 than its limit"
            );
        }
        let using: Vec<String> = using.iter().map(|&id| names.activity(id)).collect();
        return format!(
            "float check: a minute later it had no room on resource {resource} on {day}, used \
             by {}",
            listed(&using)
        );
    }
    let DateProvenance::ResourceLink {
        from,
        from_date,
        resource,
        lag,
    } = provenance
    else {
        return String::new();
    };
    let lag = if lag.get() == 0 {
        String::new()
    } else {
        format!(" with {} lag", hours(*lag))
    };
    let from = next.map_or_else(|| names.activity(*from), name);
    format!(
        "resource link{lag}: it hands resource {} on to {from}, by its {}",
        names.resource(*resource),
        field_name(*from_date)
    )
}

fn hours(lag: Minutes) -> String {
    let sign = if lag.get() < 0 { "-" } else { "" };
    let total = lag.get().unsigned_abs();
    match total % 60 {
        0 => format!("{sign}{}h", total / 60),
        minutes => format!("{sign}{}h{minutes:02}m", total / 60),
    }
}

fn field_name(field: DateField) -> &'static str {
    match field {
        DateField::EarlyStart => "early start",
        DateField::EarlyFinish => "early finish",
        DateField::LateStart => "late start",
        DateField::LateFinish => "late finish",
        DateField::RemainingEarlyStart => "remaining early start",
        DateField::RemainingEarlyFinish => "remaining early finish",
        DateField::RemainingLateStart => "remaining late start",
        DateField::RemainingLateFinish => "remaining late finish",
        DateField::ActualStart => "actual start",
        DateField::ActualFinish => "actual finish",
        DateField::LeveledStart => "leveled start",
        DateField::LeveledFinish => "leveled finish",
        DateField::LeveledLateStart => "leveled late start",
        DateField::LeveledLateFinish => "leveled late finish",
    }
}

fn kind_name(kind: RelationshipType) -> &'static str {
    match kind {
        RelationshipType::FinishToStart => "FS",
        RelationshipType::StartToStart => "SS",
        RelationshipType::FinishToFinish => "FF",
        RelationshipType::StartToFinish => "SF",
    }
}

fn calendar_name(calendar: LagCalendar) -> &'static str {
    match calendar {
        LagCalendar::Predecessor => "predecessor calendar",
        LagCalendar::Successor => "successor calendar",
        LagCalendar::TwentyFourHour => "24-hour calendar",
        LagCalendar::ProjectDefault => "project default calendar",
    }
}

fn constraint_name(kind: ConstraintType) -> &'static str {
    match kind {
        ConstraintType::StartOn => "start on",
        ConstraintType::StartOnOrAfter => "start on or after",
        ConstraintType::StartOnOrBefore => "start on or before",
        ConstraintType::FinishOn => "finish on",
        ConstraintType::FinishOnOrAfter => "finish on or after",
        ConstraintType::FinishOnOrBefore => "finish on or before",
        ConstraintType::MandatoryStart => "mandatory start",
        ConstraintType::MandatoryFinish => "mandatory finish",
        ConstraintType::AsLateAsPossible => "as late as possible",
    }
}

#[cfg(test)]
mod tests;
