//! Measure the first-parent history by calculating each recorded snapshot.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;
use totalfloat_model::{Activity, ActivityId, DateTime, ProjectId, Schedule};
use totalfloat_store::{Changeset, Kind as ChangeKind, State, Store};

use super::replay::{self, Kind};
use super::{
    Basis, Change, Measurement, Milestone, MilestoneBasis, Options, ProjectAttribution, Report,
    SCHEMA, Step, activity_finish, calendar, compare_with_basis, stored_finish,
};
use crate::error::{CliError, read_xer_bytes};
use crate::history::{between, open, resolve_point, store_error};
use crate::loaded::Loaded;
use crate::location::{Located, locate};

#[derive(Debug, Clone, Serialize, JsonSchema)]
struct Metadata {
    short_id: String,
    kind: &'static str,
    author: String,
    author_kind: &'static str,
    reason: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(super) struct Recorded {
    #[serde(flatten)]
    metadata: Metadata,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) import: Option<Box<ProjectAttribution>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) import_refusal: Option<String>,
}

impl Recorded {
    pub(super) fn label(&self) -> String {
        format!("{} {}", self.metadata.kind, self.metadata.short_id)
    }

    pub(super) fn description(&self) -> String {
        format!(
            "{} by {} ({}). {}",
            self.label(),
            self.metadata.author,
            self.metadata.author_kind,
            self.metadata.reason
        )
    }
}

struct Point {
    metadata: Metadata,
    edits: usize,
}

impl Point {
    fn new(changeset: &Changeset) -> Self {
        let edits = serde_json::from_str::<serde_json::Value>(&changeset.commands)
            .ok()
            .and_then(|doc| {
                doc.as_array()
                    .or_else(|| doc["edits"].as_array())
                    .map(Vec::len)
            })
            .unwrap_or(0);
        Self {
            metadata: Metadata {
                short_id: changeset.id.short(),
                kind: changeset.kind.as_str(),
                author: changeset.author.clone(),
                author_kind: changeset.author_kind.as_str(),
                reason: changeset.message.clone(),
            },
            edits,
        }
    }

    fn step(&self, finish: Change, milestones: Vec<Milestone<Change>>) -> Step {
        Step {
            kind: Kind::Changeset,
            edits: self.edits,
            finish,
            milestones,
            ranking: None,
            changeset: Some(Recorded {
                metadata: self.metadata.clone(),
                import: None,
                import_refusal: None,
            }),
        }
    }

    fn absent(&self, milestones: &[String]) -> Step {
        let missing = || Change {
            date: None,
            moved_hours: None,
        };
        self.step(
            missing(),
            milestones
                .iter()
                .map(|code| Milestone {
                    code: code.clone(),
                    date: missing(),
                })
                .collect(),
        )
    }
}

fn bad_points(message: impl Into<String>) -> CliError {
    CliError::new(
        "attribute-history-points",
        message,
        "give STORE@FROM and optionally STORE@TO, or run attribute without --by-change; over MCP, give `store`, `from` and optionally `to`, or leave out `by_change`",
    )
}

pub(super) fn from_paths(
    from: &Path,
    to: Option<&Path>,
    project: Option<u64>,
    milestones: &[String],
) -> Result<Report, CliError> {
    let Located::Store {
        path,
        at: Some(from),
    } = locate(from)
    else {
        return Err(bad_points(
            "--by-change, or `by_change` over MCP, needs a starting point in a history store",
        ));
    };
    let to = if let Some(to) = to {
        let Located::Store { path: other, at } = locate(to) else {
            return Err(bad_points(
                "the ending point must be in the same history store",
            ));
        };
        if other != path && std::fs::canonicalize(&other).ok() != std::fs::canonicalize(&path).ok()
        {
            return Err(bad_points(
                "the ending point must be in the same history store",
            ));
        }
        at
    } else {
        None
    };
    report(&path, (&from, to.as_deref()), project, milestones)
}

pub(crate) fn report(
    path: &Path,
    (from, to): (&str, Option<&str>),
    project: Option<u64>,
    milestones: &[String],
) -> Result<Report, CliError> {
    let store = open(path)?;
    let from = resolve_point(&store, path, Some(from))?;
    let to = resolve_point(&store, path, to)?;
    let mut line = between(&store, &from, &to)?.ok_or_else(|| {
        bad_points(format!(
            "{} is outside the first-parent history of {}",
            from.short(),
            to.short()
        ))
    })?;
    line.reverse();
    let start = store.changeset(&from).map_err(store_error)?;
    if start.state != State::Accepted || line.iter().any(|change| change.state != State::Accepted) {
        return Err(bad_points(
            "--by-change, or `by_change` over MCP, needs changesets accepted into history",
        ));
    }
    let mut previous = loaded(&store, path, &start)?;
    let mut tracks = previous
        .schedules
        .iter()
        .filter(|schedule| project.is_none_or(|id| schedule.project.id.0 == id))
        .map(|schedule| Track::start(&previous, schedule, &start.id.short(), milestones))
        .collect::<Result<Vec<_>, _>>()?;
    if tracks.is_empty() {
        return Err(bad_points("the starting snapshot has no requested project"));
    }
    let points: Vec<_> = line.iter().map(Point::new).collect();
    for (index, change) in line.iter().enumerate() {
        let current = loaded(&store, path, change)?;
        let point = &points[index];
        let (connections, added) = connections(&tracks, &previous.schedules, &current.schedules);
        for (track, connection) in tracks.iter_mut().zip(connections) {
            if let Some((before, after)) = connection {
                current.refuse_incomplete(after)?;
                track.advance(before, after, point, change.kind == ChangeKind::Import)?;
            } else {
                track.absent(point, milestones);
            }
        }
        if project.is_none() {
            for schedule in added {
                let mut track =
                    Track::start(&current, schedule, &point.metadata.short_id, milestones)?;
                track.introduced(&points[..index], point, milestones);
                tracks.push(track);
            }
        }
        previous = current;
    }
    let unmatched_from = tracks
        .iter()
        .filter(|track| !track.added && !track.present)
        .map(|track| track.code.clone())
        .collect();
    let unmatched_to = tracks
        .iter()
        .filter(|track| track.added && track.present)
        .map(|track| track.code.clone())
        .collect();
    Ok(Report {
        schema: SCHEMA,
        projects: tracks.into_iter().map(Track::report).collect(),
        unmatched_from,
        unmatched_to,
    })
}

type Connection<'a> = Option<(Option<&'a Schedule>, &'a Schedule)>;

/// Pair adjacent snapshots first. A project returning after a gap can
/// reconnect to an unused track by its last code, then its last ID.
fn connections<'a>(
    tracks: &[Track],
    before: &'a [Schedule],
    after: &'a [Schedule],
) -> (Vec<Connection<'a>>, Vec<&'a Schedule>) {
    let (pairs, ..) = crate::diff::pairs(before, after);
    let paired: BTreeSet<_> = pairs
        .iter()
        .map(|(_, schedule)| schedule.project.id)
        .collect();
    let by_id: BTreeMap<_, _> = pairs
        .into_iter()
        .map(|(before, after)| (before.project.id, (Some(before), after)))
        .collect();
    let mut connections: Vec<_> = tracks
        .iter()
        .map(|track| by_id.get(&track.id).copied().filter(|_| track.present))
        .collect();
    let mut available: BTreeMap<_, _> = after
        .iter()
        .filter(|schedule| !paired.contains(&schedule.project.id))
        .map(|schedule| (schedule.project.id, schedule))
        .collect();
    for (track, connection) in tracks.iter().zip(&mut connections) {
        if connection.is_none()
            && let Some(id) = available
                .values()
                .find(|schedule| schedule.project.short_name == track.code)
                .map(|schedule| schedule.project.id)
        {
            *connection = available.remove(&id).map(|schedule| (None, schedule));
        }
    }
    for (track, connection) in tracks.iter().zip(&mut connections) {
        if connection.is_none() {
            *connection = available.remove(&track.id).map(|schedule| (None, schedule));
        }
    }
    (connections, available.into_values().collect())
}

fn loaded(store: &Store, path: &Path, change: &Changeset) -> Result<Loaded, CliError> {
    let bytes = store.blob(&change.snapshot).map_err(store_error)?;
    Ok(Loaded::new(read_xer_bytes(bytes, path)?))
}

struct MilestoneTrack {
    code: String,
    current: String,
    id: Option<ActivityId>,
    present: bool,
    measure: Measurement,
}

struct Track {
    id: ProjectId,
    present: bool,
    code: String,
    added: bool,
    finish: Measurement,
    milestones: Vec<MilestoneTrack>,
    steps: Vec<Step>,
}

impl Track {
    fn start(
        input: &Loaded,
        schedule: &Schedule,
        at: &str,
        milestones: &[String],
    ) -> Result<Self, CliError> {
        input.refuse_incomplete(schedule)?;
        let result = replay::calculate(schedule, at)?;
        let finish = initial(
            calendar(schedule, schedule.project.default_calendar),
            schedule.project.stored.scheduled_finish,
            result.project.scheduled_finish,
        );
        let milestones = milestones
            .iter()
            .map(|code| {
                let activity = schedule.activity_by_code(code);
                MilestoneTrack {
                    code: code.clone(),
                    current: code.clone(),
                    id: activity.map(|activity| activity.id),
                    present: activity.is_some(),
                    measure: initial(
                        calendar(schedule, activity.map(|activity| activity.calendar)),
                        activity.and_then(stored_finish),
                        activity.and_then(|activity| activity_finish(activity, &result)),
                    ),
                }
            })
            .collect();
        Ok(Self {
            id: schedule.project.id,
            present: true,
            code: schedule.project.short_name.clone(),
            added: false,
            finish,
            milestones,
            steps: Vec::new(),
        })
    }

    fn advance(
        &mut self,
        before: Option<&Schedule>,
        after: &Schedule,
        point: &Point,
        imported: bool,
    ) -> Result<(), CliError> {
        let result = replay::calculate(after, &point.metadata.short_id)?;
        let earlier_ids: Vec<_> = self
            .milestones
            .iter()
            .filter(|_| imported)
            .map(|milestone| milestone.id.filter(|_| milestone.present))
            .collect();
        let mut step = point.step(
            observe(
                &mut self.finish,
                after.project.stored.scheduled_finish,
                result.project.scheduled_finish,
            ),
            Vec::new(),
        );
        let pairs = before
            .filter(|_| !self.milestones.is_empty())
            .map_or_else(Vec::new, |before| totalfloat_diff::pairs(before, after));
        for milestone in &mut self.milestones {
            let activity = match milestone.id {
                None => after.activity_by_code(&milestone.code),
                Some(id) if milestone.present => paired_activity(&pairs, id),
                Some(id) => after
                    .activity(id)
                    .filter(|activity| activity.code == milestone.current),
            };
            if let Some(activity) = activity {
                milestone.current.clone_from(&activity.code);
                if milestone.id.is_none() {
                    milestone.measure.calendar = calendar(after, Some(activity.calendar));
                }
                milestone.id = Some(activity.id);
            }
            milestone.present = activity.is_some();
            step.milestones.push(Milestone {
                code: milestone.code.clone(),
                date: observe(
                    &mut milestone.measure,
                    activity.and_then(stored_finish),
                    activity.and_then(|activity| activity_finish(activity, &result)),
                ),
            });
        }
        if imported && let (Some(before), Some(recorded)) = (before, &mut step.changeset) {
            match self.import(before, after, &earlier_ids) {
                Ok(report) => recorded.import = Some(Box::new(report)),
                Err(error) => recorded.import_refusal = Some(error.message),
            }
        }
        self.id = after.project.id;
        self.present = true;
        self.code.clone_from(&after.project.short_name);
        self.steps.push(step);
        Ok(())
    }

    fn import(
        &self,
        before: &Schedule,
        after: &Schedule,
        earlier: &[Option<ActivityId>],
    ) -> Result<ProjectAttribution, CliError> {
        let codes: Vec<_> = self
            .milestones
            .iter()
            .map(|milestone| milestone.code.clone())
            .collect();
        let milestones: Vec<_> = self
            .milestones
            .iter()
            .zip(earlier)
            .map(|(milestone, &from)| MilestoneBasis {
                calendar: milestone.measure.calendar.clone(),
                from,
                to: milestone.id.filter(|_| milestone.present),
            })
            .collect();
        let basis = Basis {
            finish: &self.finish.calendar,
            milestones: &milestones,
        };
        compare_with_basis(before, after, &codes, Options::default(), Some(&basis))
    }

    fn introduced(&mut self, earlier: &[Point], point: &Point, milestones: &[String]) {
        self.added = true;
        self.steps
            .extend(earlier.iter().map(|point| point.absent(milestones)));
        let finish = introduced(&mut self.finish);
        let milestones = self
            .milestones
            .iter_mut()
            .map(|milestone| Milestone {
                code: milestone.code.clone(),
                date: introduced(&mut milestone.measure),
            })
            .collect();
        self.steps.push(point.step(finish, milestones));
    }

    fn absent(&mut self, point: &Point, milestones: &[String]) {
        self.present = false;
        observe(&mut self.finish, None, None);
        for milestone in &mut self.milestones {
            milestone.present = false;
            observe(&mut milestone.measure, None, None);
        }
        self.steps.push(point.absent(milestones));
    }

    fn report(self) -> ProjectAttribution {
        ProjectAttribution {
            code: self.code,
            finish: self.finish.finish(),
            milestones: self
                .milestones
                .into_iter()
                .map(|milestone| Milestone {
                    code: milestone.code,
                    date: milestone.measure.finish(),
                })
                .collect(),
            steps: self.steps,
            not_carried: BTreeSet::new(),
        }
    }
}

fn paired_activity<'a>(
    pairs: &[(&Activity, &'a Activity)],
    id: ActivityId,
) -> Option<&'a Activity> {
    pairs
        .iter()
        .find(|(earlier, _)| earlier.id == id)
        .map(|(_, later)| *later)
}

fn initial(
    basis: Option<std::sync::Arc<totalfloat_calendar::WorkCalendar>>,
    stored: Option<DateTime>,
    calculated: Option<DateTime>,
) -> Measurement {
    Measurement::new(basis, (stored, stored), (calculated, calculated))
}

fn introduced(measure: &mut Measurement) -> Change {
    measure.stored.0 = None;
    measure.calculated.0 = None;
    Change {
        date: measure.previous.map(|date| date.to_string()),
        moved_hours: None,
    }
}

fn observe(
    measure: &mut Measurement,
    stored: Option<DateTime>,
    calculated: Option<DateTime>,
) -> Change {
    measure.stored.1 = stored;
    measure.calculated.1 = calculated;
    // A recorded change can move dates even when it has no replayable commands.
    measure.step(calculated, 1)
}
