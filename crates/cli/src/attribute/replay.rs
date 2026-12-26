use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::Serialize;
use totalfloat_edit::{Edit, activities_named, apply, calendar_changed};
use totalfloat_engine::ScheduleResult;
use totalfloat_model::{Activity, ActivityStatus, DateTime, Schedule};

use crate::diff::commands::next_ids;
use crate::error::CliError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Progress,
    Calendars,
    Activities,
    Logic,
    Durations,
    Constraints,
    Other,
    Edits,
    Changeset,
}

impl Kind {
    pub(super) const ALL: [Self; 7] = [
        Self::Progress,
        Self::Calendars,
        Self::Activities,
        Self::Logic,
        Self::Durations,
        Self::Constraints,
        Self::Other,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Progress => "progress",
            Self::Calendars => "calendars",
            Self::Activities => "activities",
            Self::Logic => "logic",
            Self::Durations => "durations",
            Self::Constraints => "constraints",
            Self::Other => "other",
            Self::Edits => "edits",
            Self::Changeset => "changeset",
        }
    }
}

fn stages(edits: &[Edit], pairs: &[(&Activity, &Activity)]) -> Vec<Kind> {
    let added: BTreeSet<_> = edits
        .iter()
        .filter_map(|edit| match edit {
            Edit::AddActivity { code, .. } => Some(code.as_str()),
            _ => None,
        })
        .collect();
    let deleted: BTreeSet<_> = edits
        .iter()
        .filter_map(|edit| match edit {
            Edit::DeleteActivity { activity } => Some(activity.as_str()),
            _ => None,
        })
        .collect();
    let started: BTreeSet<_> = pairs
        .iter()
        .filter(|(_, b)| b.status != ActivityStatus::NotStarted)
        .map(|(a, _)| a.code.as_str())
        .collect();

    let mut wbs_needed = BTreeSet::new();
    let mut code_types_needed = BTreeSet::new();
    let mut codes_needed = BTreeSet::new();
    // Dictionary and WBS entries precede the edits that need them. Classify
    // backwards so each early edit can bring its prerequisites with it.
    let mut kinds: Vec<_> = edits
        .iter()
        .rev()
        .map(|edit| {
            let named = activities_named(edit);
            let touches_added = named.iter().any(|code| added.contains(code));
            match edit {
                Edit::AddActivity { wbs, .. } => {
                    wbs_needed.insert(wbs.as_str());
                    Kind::Activities
                }
                Edit::AddWbs { code, parent, .. } if wbs_needed.contains(code.as_str()) => {
                    wbs_needed.insert(parent.as_str());
                    Kind::Activities
                }
                Edit::SetWbs { wbs, .. } if touches_added => {
                    wbs_needed.insert(wbs.as_str());
                    Kind::Activities
                }
                Edit::SetCode {
                    code_type, value, ..
                } if touches_added => {
                    codes_needed.insert((code_type.as_str(), value.as_str()));
                    code_types_needed.insert(code_type.as_str());
                    Kind::Activities
                }
                Edit::AddCodeValue {
                    code_type, value, ..
                } if codes_needed.contains(&(code_type.as_str(), value.as_str())) => {
                    Kind::Activities
                }
                Edit::AddCodeType { name, .. } if code_types_needed.contains(name.as_str()) => {
                    Kind::Activities
                }
                Edit::AddLink { .. } | Edit::RemoveLink { .. } | Edit::ChangeLink { .. } => {
                    if touches_added || named.iter().any(|code| deleted.contains(code)) {
                        Kind::Activities
                    } else {
                        Kind::Logic
                    }
                }
                _ if touches_added => Kind::Activities,
                Edit::DeleteActivity { .. } | Edit::SetType { .. } => Kind::Activities,
                Edit::SetProgress { .. }
                | Edit::ClearProgress { .. }
                | Edit::SetSuspend { .. }
                | Edit::ClearSuspend { .. } => Kind::Progress,
                // Command export combines original and remaining only when the
                // activity is unstarted in both files.
                Edit::SetDuration {
                    activity,
                    original: None,
                    ..
                } if started.contains(activity.as_str()) => Kind::Progress,
                Edit::SetDuration { activity, .. } if !started.contains(activity.as_str()) => {
                    Kind::Durations
                }
                Edit::SetConstraint { .. }
                | Edit::ClearConstraint { .. }
                | Edit::SetExpectedFinish { .. } => Kind::Constraints,
                Edit::AddCalendar { .. } => Kind::Calendars,
                _ if calendar_changed(edit).is_some() => Kind::Calendars,
                _ => Kind::Other,
            }
        })
        .collect();
    kinds.reverse();
    kinds
}

pub(super) struct Replay<'a> {
    from: &'a Schedule,
    edits: Vec<(Kind, &'a Edit)>,
    data_date: Option<DateTime>,
    current: Option<Schedule>,
    result: ScheduleResult,
}

impl<'a> Replay<'a> {
    pub(super) fn new(
        from: &'a Schedule,
        edits: &'a [Edit],
        pairs: &[(&Activity, &Activity)],
        data_date: Option<DateTime>,
        result: ScheduleResult,
    ) -> Self {
        Self {
            from,
            edits: stages(edits, pairs).into_iter().zip(edits).collect(),
            data_date,
            current: None,
            result,
        }
    }

    pub(super) fn step(&mut self, kind: Kind) -> Result<usize, CliError> {
        let edits = self.stage_edits(kind).count()
            + usize::from(kind == Kind::Progress && self.data_date.is_some());
        if edits > 0 {
            let next = self.rebuild(kind, &BTreeSet::new())?;
            self.result = calculate(&next, kind.name())?;
            self.current = Some(next);
        }
        Ok(edits)
    }

    pub(super) fn current(&self) -> (&Schedule, &ScheduleResult) {
        (self.current.as_ref().unwrap_or(self.from), &self.result)
    }

    pub(super) fn stage_edits(&self, kind: Kind) -> impl Iterator<Item = (usize, &Edit)> {
        self.edits
            .iter()
            .enumerate()
            .filter_map(move |(index, (stage, edit))| (*stage == kind).then_some((index, *edit)))
    }

    pub(super) fn rebuild(
        &self,
        kind: Kind,
        withheld: &BTreeSet<usize>,
    ) -> Result<Schedule, CliError> {
        let mut next = self.from.clone();
        if let Some(data_date) = self.data_date {
            next.project.data_date = Some(data_date);
        }
        let mut ids = next_ids(self.from);
        for (index, (stage, edit)) in self.edits.iter().enumerate() {
            if *stage > kind {
                continue;
            }
            if withheld.contains(&index) {
                // Keep later activities and links at the same IDs as the full
                // replay so the engine can reuse their inputs and results.
                match edit {
                    Edit::AddActivity { .. } => ids.activity = ids.activity.saturating_add(1),
                    Edit::AddLink { .. } => ids.relationship = ids.relationship.saturating_add(1),
                    _ => {}
                }
                continue;
            }
            apply(&mut next, edit, &mut ids).map_err(|error| {
                refused(
                    &next,
                    kind.name(),
                    &format_args!("{} ({})", error.message, error.code),
                    &error.hint,
                )
            })?;
        }
        Ok(next)
    }
}

fn refused(schedule: &Schedule, step: &str, why: &dyn std::fmt::Display, hint: &str) -> CliError {
    CliError::new(
        "attribution-refused",
        format!("{}: {step}: {why}", schedule.project.short_name),
        hint,
    )
}

pub(super) fn calculate(schedule: &Schedule, step: &str) -> Result<ScheduleResult, CliError> {
    totalfloat_engine::schedule(schedule, &schedule.project.options).map_err(|error| {
        refused(
            schedule,
            step,
            &crate::schedule::engine_words(schedule, &[], &error),
            crate::schedule::engine_hint(
                &error,
                "review the project inputs and the edits in this step",
            ),
        )
    })
}
