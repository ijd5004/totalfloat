use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;
use totalfloat_edit::{Edit, LinkType, activities_named};
use totalfloat_engine::{Calculated, ScheduleResult, schedule_reusing};
use totalfloat_model::{
    DateTime, Minutes, Relationship, RelationshipId, RelationshipType, Schedule,
};

use super::replay::{Kind, Replay};
use super::{Measurement, Milestone, Tracked, activity_finish};
use crate::error::CliError;

const NOTE: &str = "Withheld effects can overlap and need not add up to the step's movement.";

#[derive(Debug, Clone, Copy, Default, clap::Args)]
pub(crate) struct Options {
    /// Rank subjects by their effect when withheld from each step.
    #[arg(long)]
    pub(crate) rank: bool,
    /// Show up to this many subjects per step (default 10).
    #[arg(long, requires = "rank")]
    pub(crate) top: Option<usize>,
    /// Measure up to this many subjects per step (default 500, 0 for all).
    #[arg(long, requires = "rank")]
    pub(crate) measure: Option<usize>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Ranking {
    note: &'static str,
    measured: usize,
    unmeasured: usize,
    shown: Vec<Withheld>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Withheld {
    pub(super) subject: Subject,
    pub(super) finish_hours: Option<f64>,
    pub(super) milestones: Vec<MilestoneEffect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) refusal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) alone: Option<Alone>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct MilestoneEffect {
    pub(super) code: String,
    pub(super) moved_hours: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Alone {
    pub(super) finish_hours: Option<f64>,
    pub(super) milestones: Vec<MilestoneEffect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) refusal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Subject {
    Activity {
        activity: String,
    },
    Relationship {
        predecessor: String,
        successor: String,
        link_type: &'static str,
        #[serde(skip)]
        id: Option<RelationshipId>,
    },
}

impl Subject {
    pub(super) fn for_edit(edit: &Edit) -> Option<Self> {
        let (predecessor, successor, link_type) = match edit {
            Edit::AddLink {
                predecessor,
                successor,
                link_type,
                ..
            } => (
                predecessor,
                successor,
                Some(link_type.unwrap_or(LinkType::FS)),
            ),
            Edit::ChangeLink {
                predecessor,
                successor,
                link_type,
                ..
            }
            | Edit::RemoveLink {
                predecessor,
                successor,
                link_type,
                ..
            } => (predecessor, successor, *link_type),
            Edit::AddActivity { code, .. } => return Some(Self::activity(code)),
            _ => {
                let names = activities_named(edit);
                return names.first().map(|code| Self::activity(code));
            }
        };
        Some(Self::Relationship {
            predecessor: predecessor.clone(),
            successor: successor.clone(),
            link_type: link_type.map_or("", |link_type| type_label(link_type.into())),
            id: None,
        })
    }

    /// Use the link resolved by the editor, including an inferred type.
    pub(super) fn for_link(edit: &Edit, link: &Relationship) -> Option<Self> {
        let mut subject = Self::for_edit(edit)?;
        if let Self::Relationship { link_type, id, .. } = &mut subject {
            *id = Some(link.id);
            *link_type = type_label(link.kind);
        }
        Some(subject)
    }

    fn activity(code: &str) -> Self {
        Self::Activity {
            activity: code.to_owned(),
        }
    }

    fn order(&self) -> (&str, Option<(&str, &str)>) {
        match self {
            Self::Activity { activity } => (activity, None),
            Self::Relationship {
                predecessor,
                successor,
                link_type,
                ..
            } => (predecessor, Some((successor, link_type))),
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Activity { activity } => activity.clone(),
            Self::Relationship {
                predecessor,
                successor,
                link_type,
                ..
            } => {
                format!("{predecessor} → {successor} ({link_type})")
            }
        }
    }

    fn float(&self, floats: &BTreeMap<&str, Minutes>) -> Option<Minutes> {
        let (code, link) = self.order();
        [
            floats.get(code),
            link.and_then(|(successor, _)| floats.get(successor)),
        ]
        .into_iter()
        .flatten()
        .min()
        .copied()
    }
}

const fn type_label(kind: RelationshipType) -> &'static str {
    match kind {
        RelationshipType::FinishToStart => "FS",
        RelationshipType::StartToStart => "SS",
        RelationshipType::FinishToFinish => "FF",
        RelationshipType::StartToFinish => "SF",
    }
}

/// One subject can appear in two withholding sets. For example, a link to a
/// new activity is withheld both for the link itself and for the activity.
pub(super) type Subjects = Vec<(Subject, BTreeSet<usize>)>;

pub(super) fn subjects(
    edits: &[(usize, &Edit)],
    include_links: bool,
    subject_of: impl Fn(usize, &Edit) -> Option<Subject>,
) -> Subjects {
    let changed_activities: BTreeSet<_> = edits
        .iter()
        .filter_map(|(_, edit)| match edit {
            Edit::AddActivity { code, .. } | Edit::DeleteActivity { activity: code }
                if include_links =>
            {
                Some(code.as_str())
            }
            _ => None,
        })
        .collect();
    let mut grouped: BTreeMap<Subject, BTreeSet<usize>> = BTreeMap::new();
    for &(index, edit) in edits {
        if let Some(subject) = subject_of(index, edit) {
            if let Subject::Relationship {
                predecessor,
                successor,
                ..
            } = &subject
            {
                for code in [predecessor, successor] {
                    if changed_activities.contains(code.as_str()) {
                        grouped
                            .entry(Subject::activity(code))
                            .or_default()
                            .insert(index);
                    }
                }
            }
            grouped.entry(subject).or_default().insert(index);
        }
    }
    grouped.into_iter().collect()
}

pub(super) fn measure(
    replay: &Replay<'_>,
    kind: Kind,
    options: Options,
    finish: &Measurement,
    tracked: &[Tracked<'_>],
) -> Result<Ranking, CliError> {
    let edits: Vec<_> = replay.stage_edits(kind).collect();
    let all = subjects(&edits, true, |_, edit| Subject::for_edit(edit));
    if all.is_empty() {
        return Ok(Ranking::new(Vec::new(), 0, options));
    }
    let (schedule, result) = replay.current();
    let floats = schedule.activities.values().filter_map(|activity| {
        Some((
            activity.code.as_str(),
            result.activities.get(&activity.id)?.values.total_float?,
        ))
    });
    let (selected, unmeasured) = select(all, options, floats);
    let full = schedule_reusing(schedule, &schedule.project.options, (&[], None), None).map_err(
        |err| {
            CliError::new(
                "attribution-refused",
                format!(
                    "{}: {}: {}",
                    schedule.project.short_name,
                    kind.name(),
                    crate::schedule::engine_words(schedule, &[], &err)
                ),
                crate::schedule::engine_hint(&err, "review the inputs in this step"),
            )
        },
    )?;
    let original_milestones: Vec<_> = tracked
        .iter()
        .map(|m| date(schedule, result, m.replay_code))
        .collect();
    let mut rows = Vec::with_capacity(selected.len());
    for (subject, withheld) in selected {
        let trial = calculate_without(replay, kind, &withheld, &full);
        let mut row = Withheld {
            subject,
            finish_hours: None,
            milestones: Vec::new(),
            refusal: None,
            alone: None,
        };
        match trial {
            Ok((without, calculated)) => {
                let without_result = calculated.result();
                row.finish_hours = finish.movement(
                    without_result.project.scheduled_finish,
                    result.project.scheduled_finish,
                );
                row.milestones = tracked
                    .iter()
                    .zip(&original_milestones)
                    .map(|(milestone, &full_date)| MilestoneEffect {
                        code: milestone.code.clone(),
                        moved_hours: milestone.measure.movement(
                            date(&without, without_result, milestone.replay_code),
                            full_date,
                        ),
                    })
                    .collect();
            }
            Err(error) => {
                row.refusal = Some(error);
                row.milestones = tracked
                    .iter()
                    .map(|milestone| MilestoneEffect {
                        code: milestone.code.clone(),
                        moved_hours: None,
                    })
                    .collect();
            }
        }
        rows.push(row);
    }
    Ok(Ranking::new(rows, unmeasured, options))
}

/// Apply the cap using the full step's total float and stable subject order.
pub(super) fn select<'a>(
    mut subjects: Subjects,
    options: Options,
    floats: impl Iterator<Item = (&'a str, Minutes)>,
) -> (Subjects, usize) {
    let limit = options.measure.unwrap_or(500);
    if limit == 0 || limit >= subjects.len() {
        return (subjects, 0);
    }
    let floats: BTreeMap<_, _> = floats.collect();
    subjects.sort_by(|(a, _), (b, _)| {
        let (a_float, b_float) = (a.float(&floats), b.float(&floats));
        (a_float.is_none(), a_float, a.order()).cmp(&(b_float.is_none(), b_float, b.order()))
    });
    let unmeasured = subjects.len() - limit;
    subjects.truncate(limit);
    (subjects, unmeasured)
}

fn calculate_without(
    replay: &Replay<'_>,
    kind: Kind,
    withheld: &BTreeSet<usize>,
    full: &Calculated,
) -> Result<(Schedule, Calculated), String> {
    let schedule = replay
        .rebuild(kind, withheld)
        .map_err(|error| error.message)?;
    let result = schedule_reusing(
        &schedule,
        &schedule.project.options,
        (&[], None),
        Some(full),
    )
    .map_err(|error| error.to_string())?;
    Ok((schedule, result))
}

fn date(schedule: &Schedule, result: &ScheduleResult, code: Option<&str>) -> Option<DateTime> {
    schedule
        .activity_by_code(code?)
        .and_then(|activity| activity_finish(activity, result))
}

impl Ranking {
    pub(super) fn new(mut rows: Vec<Withheld>, unmeasured: usize, options: Options) -> Self {
        let measured = rows.len();
        rows.sort_by(|a, b| {
            match (a.finish_hours, b.finish_hours) {
                (Some(a), Some(b)) => b.abs().total_cmp(&a.abs()),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.subject.order().cmp(&b.subject.order()))
        });
        rows.truncate(options.top.unwrap_or(10));
        Self {
            note: NOTE,
            measured,
            unmeasured,
            shown: rows,
        }
    }

    pub(super) fn summary(&self, kind: Kind, step_hours: Option<f64>) -> String {
        let step = step_hours.map_or_else(
            || "unavailable".to_owned(),
            |hours| format!("{hours:+.2} h"),
        );
        format!(
            "{} ranked subjects. Step movement {step}. Measured {}. Unmeasured {}. {}",
            kind.name(),
            self.measured,
            self.unmeasured,
            self.note
        )
    }

    /// The ranked table's headings, which of its columns hold hours (and so
    /// line up on the right), and its rows.
    pub(super) fn table(
        &self,
        milestones: &[Milestone<super::Change>],
    ) -> (Vec<String>, Vec<bool>, Vec<Vec<String>>) {
        let mut columns = vec![("Subject".to_owned(), false), ("Finish".to_owned(), true)];
        columns.extend(milestones.iter().map(|m| (m.code.clone(), true)));
        columns.push(("Refusal".to_owned(), false));
        if self.shown.iter().any(|row| row.alone.is_some()) {
            columns.push(("Finish alone".to_owned(), true));
            columns.extend(
                milestones
                    .iter()
                    .map(|m| (format!("{} alone", m.code), true)),
            );
            columns.push(("Alone refusal".to_owned(), false));
        }
        let (headers, right) = columns.into_iter().unzip();

        let rows = self
            .shown
            .iter()
            .map(|subject| {
                let hours = |value: Option<f64>| {
                    value.map_or_else(|| "—".to_owned(), |value| format!("{value:+.2} h"))
                };
                let mut cells = vec![subject.subject.label(), hours(subject.finish_hours)];
                cells.extend(
                    subject
                        .milestones
                        .iter()
                        .map(|milestone| hours(milestone.moved_hours)),
                );
                cells.push(subject.refusal.clone().unwrap_or_default());
                if let Some(alone) = &subject.alone {
                    cells.push(hours(alone.finish_hours));
                    cells.extend(
                        alone
                            .milestones
                            .iter()
                            .map(|milestone| hours(milestone.moved_hours)),
                    );
                    cells.push(alone.refusal.clone().unwrap_or_default());
                }
                cells
            })
            .collect();
        (headers, right, rows)
    }
}
