use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;
use totalfloat_edit::{Edit, LinkType, activities_named};
use totalfloat_engine::{Calculated, ScheduleResult, schedule_reusing};
use totalfloat_model::{DateTime, Minutes, Schedule};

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
struct Withheld {
    subject: Subject,
    finish_hours: Option<f64>,
    milestones: Vec<MilestoneEffect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refusal: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct MilestoneEffect {
    code: String,
    moved_hours: Option<f64>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Subject {
    Activity {
        activity: String,
    },
    Relationship {
        predecessor: String,
        successor: String,
        link_type: &'static str,
    },
}

impl Subject {
    fn for_edit(edit: &Edit) -> Option<Self> {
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
            link_type: match link_type {
                Some(LinkType::FS) => "FS",
                Some(LinkType::SS) => "SS",
                Some(LinkType::FF) => "FF",
                Some(LinkType::SF) => "SF",
                None => "",
            },
        })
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

/// One subject can appear in two withholding sets. For example, a link to a
/// new activity is withheld both for the link itself and for the activity.
fn subjects(replay: &Replay<'_>, kind: Kind) -> Vec<(Subject, BTreeSet<usize>)> {
    let changed_activities: BTreeSet<_> = replay
        .stage_edits(kind)
        .filter_map(|(_, edit)| match edit {
            Edit::AddActivity { code, .. } | Edit::DeleteActivity { activity: code } => {
                Some(code.as_str())
            }
            _ => None,
        })
        .collect();
    let mut grouped: BTreeMap<Subject, BTreeSet<usize>> = BTreeMap::new();
    for (index, edit) in replay.stage_edits(kind) {
        if let Some(subject) = Subject::for_edit(edit) {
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
    let mut subjects = subjects(replay, kind);
    let mut ranking = Ranking {
        note: NOTE,
        measured: 0,
        unmeasured: 0,
        shown: Vec::new(),
    };
    if subjects.is_empty() {
        return Ok(ranking);
    }
    let (schedule, result) = replay.current();
    let limit = options.measure.unwrap_or(500);
    let measure = if limit == 0 {
        subjects.len()
    } else {
        limit.min(subjects.len())
    };
    if measure < subjects.len() {
        order_by_float(&mut subjects, schedule, result);
    }
    ranking.measured = measure;
    ranking.unmeasured = subjects.len() - measure;
    let full = schedule_reusing(schedule, &schedule.project.options, (&[], None), None).map_err(
        |err| {
            CliError::new(
                "attribution-refused",
                format!("{}: {}: {err}", schedule.project.short_name, kind.name()),
                "review the inputs in this step",
            )
        },
    )?;
    let original_milestones: Vec<_> = tracked
        .iter()
        .map(|m| date(schedule, result, m.replay_code))
        .collect();
    for (subject, withheld) in subjects.into_iter().take(measure) {
        let trial = calculate_without(replay, kind, &withheld, &full);
        let mut row = Withheld {
            subject,
            finish_hours: None,
            milestones: Vec::new(),
            refusal: None,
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
        ranking.shown.push(row);
    }
    ranking.shown.sort_by(|a, b| {
        match (a.finish_hours, b.finish_hours) {
            (Some(a), Some(b)) => b.abs().total_cmp(&a.abs()),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.subject.order().cmp(&b.subject.order()))
    });
    ranking.shown.truncate(options.top.unwrap_or(10));
    Ok(ranking)
}

fn order_by_float(
    subjects: &mut [(Subject, BTreeSet<usize>)],
    schedule: &Schedule,
    result: &ScheduleResult,
) {
    let floats: BTreeMap<_, _> = schedule
        .activities
        .values()
        .filter_map(|activity| {
            Some((
                activity.code.as_str(),
                result.activities.get(&activity.id)?.values.total_float?,
            ))
        })
        .collect();
    subjects.sort_by(|(a, _), (b, _)| {
        let (a_float, b_float) = (a.float(&floats), b.float(&floats));
        (a_float.is_none(), a_float, a.order()).cmp(&(b_float.is_none(), b_float, b.order()))
    });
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

fn date(schedule: &Schedule, result: &ScheduleResult, code: &str) -> Option<DateTime> {
    schedule
        .activity_by_code(code)
        .and_then(|activity| activity_finish(activity, result))
}

impl Ranking {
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

    pub(super) fn table(
        &self,
        milestones: &[Milestone<super::Change>],
    ) -> (Vec<String>, Vec<Vec<String>>) {
        let mut headers = vec!["Subject".to_owned(), "Finish".to_owned()];
        headers.extend(milestones.iter().map(|m| m.code.clone()));
        headers.push("Refusal".to_owned());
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
                cells
            })
            .collect();
        (headers, rows)
    }
}
