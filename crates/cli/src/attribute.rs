//! Explain calculated finish movement by replaying the edits between two updates.

mod rank;
mod replay;
mod set;

pub(crate) use rank::Options;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;
use totalfloat_calendar::WorkCalendar;
use totalfloat_engine::ScheduleResult;
use totalfloat_model::{Activity, CalendarId, DateTime, Schedule};

use crate::diff::commands::{NotCarried, between};
use crate::error::{CliError, exit};
use crate::loaded::Loaded;
use crate::output::{hours_of, print_line};
use crate::page::{Format, Page, Row};
use crate::query::variance_minutes;
use replay::{Kind, Replay};

pub(crate) use set::report as edit_set;

const SCHEMA: &str = "totalfloat.attribution/1";

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// Earlier XER file or history point (STORE@POINT).
    from: PathBuf,
    /// Later XER file or history point (STORE@POINT).
    #[arg(required_unless_present = "edits")]
    to: Option<PathBuf>,
    /// Measure one batch of edits against the schedule, without recording it.
    #[arg(long, conflicts_with = "to")]
    edits: Option<PathBuf>,

    /// Only this project, by its internal ID in the earlier update.
    #[arg(long)]
    project: Option<u64>,
    /// Activity ID to follow. Repeat to include more.
    #[arg(long = "milestone")]
    milestones: Vec<String>,
    #[command(flatten)]
    ranking: Options,
    /// Print a Markdown report.
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// Print JSON (schema `totalfloat.attribution/1`).
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Report {
    #[schemars(extend("const" = "totalfloat.attribution/1"))]
    schema: &'static str,
    projects: Vec<ProjectAttribution>,
    unmatched_from: Vec<String>,
    unmatched_to: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct ProjectAttribution {
    code: String,
    finish: Endpoint,
    milestones: Vec<Milestone<Endpoint>>,
    steps: Vec<Step>,
    not_carried: BTreeSet<NotCarried>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Endpoint {
    stored_from: Option<String>,
    stored_to: Option<String>,
    calculated_from: Option<String>,
    calculated_to: Option<String>,
    replayed: Option<String>,
    /// Movement from the earlier calculation to the last step.
    total_hours: Option<f64>,
    /// Movement from the last step to the later calculation.
    residual_hours: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Step {
    kind: Kind,
    edits: usize,
    finish: Change,
    milestones: Vec<Milestone<Change>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ranking: Option<rank::Ranking>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Milestone<T> {
    code: String,
    date: T,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Change {
    date: Option<String>,
    /// Working hours since the previous step. Positive is later.
    moved_hours: Option<f64>,
}

/// A fixed working-time basis and the dates reported for it.
struct Measurement {
    calendar: Option<WorkCalendar>,
    stored: (Option<DateTime>, Option<DateTime>),
    calculated: (Option<DateTime>, Option<DateTime>),
    previous: Option<DateTime>,
}

impl Measurement {
    fn new(
        calendar: Option<WorkCalendar>,
        stored: (Option<DateTime>, Option<DateTime>),
        calculated: (Option<DateTime>, Option<DateTime>),
    ) -> Self {
        Self {
            calendar,
            stored,
            calculated,
            previous: calculated.0,
        }
    }

    fn movement(&self, from: Option<DateTime>, to: Option<DateTime>) -> Option<f64> {
        Some(hours_of(variance_minutes(
            self.calendar.as_ref()?,
            to?,
            from?,
        )))
    }

    fn step(&mut self, date: Option<DateTime>, edits: usize) -> Change {
        let moved_hours = if edits == 0 {
            Some(0.0)
        } else {
            self.movement(self.previous, date)
        };
        self.previous = date;
        Change {
            date: date.map(|date| date.to_string()),
            moved_hours,
        }
    }

    fn finish(self) -> Endpoint {
        let text = |date: Option<DateTime>| date.map(|date| date.to_string());
        Endpoint {
            stored_from: text(self.stored.0),
            stored_to: text(self.stored.1),
            calculated_from: text(self.calculated.0),
            calculated_to: text(self.calculated.1),
            replayed: text(self.previous),
            total_hours: self.movement(self.calculated.0, self.previous),
            residual_hours: self.movement(self.previous, self.calculated.1),
        }
    }
}

fn calendar(schedule: &Schedule, id: Option<CalendarId>) -> Option<WorkCalendar> {
    WorkCalendar::new(schedule.calendars.get(&id?)?).ok()
}

fn activity_finish(activity: &Activity, result: &ScheduleResult) -> Option<DateTime> {
    activity
        .actual_finish
        .or_else(|| {
            activity
                .actual_start
                .filter(|_| activity.activity_type.is_milestone())
        })
        .or_else(|| result.activities.get(&activity.id)?.values.early_finish)
}

fn stored_finish(activity: &Activity) -> Option<DateTime> {
    if activity.activity_type.is_milestone() {
        totalfloat_diff::milestone_date(activity)
    } else {
        activity.actual_finish.or(activity.stored.early_finish)
    }
}

struct Tracked<'a> {
    code: &'a String,
    replay_code: &'a str,
    measure: Measurement,
}

fn track<'a>(
    milestones: &'a [String],
    (from, to): (&'a Schedule, &'a Schedule),
    (initial, later): (&ScheduleResult, &ScheduleResult),
    pairs: &[(&'a Activity, &'a Activity)],
) -> Vec<Tracked<'a>> {
    milestones
        .iter()
        .map(|code| {
            let pair = pairs
                .iter()
                .find(|(a, _)| a.code == *code)
                .or_else(|| pairs.iter().find(|(_, b)| b.code == *code));
            let (a, b) = pair.map_or_else(
                || (from.activity_by_code(code), to.activity_by_code(code)),
                |(a, b)| (Some(*a), Some(*b)),
            );
            let basis = a.map_or_else(
                || calendar(to, b.map(|activity| activity.calendar)),
                |activity| calendar(from, Some(activity.calendar)),
            );
            let measure = Measurement::new(
                basis,
                (a.and_then(stored_finish), b.and_then(stored_finish)),
                (
                    a.and_then(|a| activity_finish(a, initial)),
                    b.and_then(|b| activity_finish(b, later)),
                ),
            );
            Tracked {
                code,
                replay_code: a.map_or(code.as_str(), |activity| activity.code.as_str()),
                measure,
            }
        })
        .collect()
}

fn compare(
    from: &Schedule,
    to: &Schedule,
    milestones: &[String],
    options: Options,
) -> Result<ProjectAttribution, CliError> {
    let initial = replay::calculate(from, "earlier input")?;
    let later = replay::calculate(to, "later input")?;
    let changes = between(from, to);
    let pairs = totalfloat_diff::pairs(from, to);
    let mut finish = Measurement::new(
        calendar(from, from.project.default_calendar),
        (
            from.project.stored.scheduled_finish,
            to.project.stored.scheduled_finish,
        ),
        (
            initial.project.scheduled_finish,
            later.project.scheduled_finish,
        ),
    );
    let mut tracked = track(milestones, (from, to), (&initial, &later), &pairs);
    let data_date = changes
        .commands
        .options
        .data_date
        .as_ref()
        .and(to.project.data_date);
    let mut replay = Replay::new(from, &changes.commands.edits, &pairs, data_date, initial);
    let mut steps = Vec::new();
    for kind in Kind::ALL {
        let edits = replay.step(kind)?;
        let (schedule, result) = replay.current();
        let ranking = options
            .rank
            .then(|| rank::measure(&replay, kind, options, &finish, &tracked))
            .transpose()?;
        let milestones = tracked
            .iter_mut()
            .map(|tracked| {
                let date = schedule
                    .activity_by_code(tracked.replay_code)
                    .and_then(|activity| activity_finish(activity, result));
                Milestone {
                    code: tracked.code.clone(),
                    date: tracked.measure.step(date, edits),
                }
            })
            .collect();
        steps.push(Step {
            kind,
            edits,
            finish: finish.step(result.project.scheduled_finish, edits),
            milestones,
            ranking,
        });
    }
    Ok(ProjectAttribution {
        code: to.project.short_name.clone(),
        finish: finish.finish(),
        milestones: tracked
            .into_iter()
            .map(|tracked| Milestone {
                code: tracked.code.clone(),
                date: tracked.measure.finish(),
            })
            .collect(),
        steps,
        not_carried: changes.not_carried,
    })
}

pub(crate) fn report(
    from: &Loaded,
    to: &Loaded,
    project: Option<u64>,
    milestones: &[String],
    options: Options,
) -> Result<Report, CliError> {
    let (pairs, unmatched_from, unmatched_to) = crate::diff::pairs(&from.schedules, &to.schedules);
    let projects = pairs
        .into_iter()
        .filter(|(a, _)| project.is_none_or(|id| a.project.id.0 == id))
        .map(|(a, b)| {
            from.refuse_incomplete(a)?;
            to.refuse_incomplete(b)?;
            compare(a, b, milestones, options)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if projects.is_empty() {
        return Err(CliError::new(
            "no-project-pair",
            "no matching project pair",
            "inspect both updates for their project names and IDs",
        ));
    }
    Ok(Report {
        schema: SCHEMA,
        projects,
        unmatched_from: if project.is_none() {
            unmatched_from
        } else {
            Vec::new()
        },
        unmatched_to: if project.is_none() {
            unmatched_to
        } else {
            Vec::new()
        },
    })
}

const HEADINGS: [&str; 4] = ["Step", "Date", "Movement", "Edits"];

fn rows<'a>(
    date: &Endpoint,
    changes: impl Iterator<Item = (Kind, usize, &'a Change)>,
) -> Vec<[String; 4]> {
    let show = |date: &Option<String>| date.as_deref().unwrap_or("—").to_owned();
    let hours =
        |value: Option<f64>| value.map_or("—".to_owned(), |value| format!("{value:+.2} h"));
    let row = |label: &str, date: &Option<String>, moved, edits: Option<usize>| {
        [
            label.to_owned(),
            show(date),
            hours(moved),
            edits.map_or("—".to_owned(), |n| n.to_string()),
        ]
    };
    let mut rows = vec![
        row("Earlier stored", &date.stored_from, None, None),
        row("Earlier calculated", &date.calculated_from, None, None),
    ];
    rows.extend(changes.map(|(kind, edits, change)| {
        row(kind.name(), &change.date, change.moved_hours, Some(edits))
    }));
    rows.extend([
        row("Total replayed", &date.replayed, date.total_hours, None),
        row(
            "Later calculated (residual)",
            &date.calculated_to,
            date.residual_hours,
            None,
        ),
        row("Later stored", &date.stored_to, None, None),
    ]);
    rows
}

fn tables(project: &ProjectAttribution) -> impl Iterator<Item = (String, Vec<[String; 4]>)> {
    let finish = std::iter::once((
        "Project finish".to_owned(),
        rows(
            &project.finish,
            project
                .steps
                .iter()
                .map(|step| (step.kind, step.edits, &step.finish)),
        ),
    ));
    finish.chain(
        project
            .milestones
            .iter()
            .enumerate()
            .map(|(index, milestone)| {
                let changes = project
                    .steps
                    .iter()
                    .map(move |step| (step.kind, step.edits, &step.milestones[index].date));
                (
                    format!("Milestone {}", milestone.code),
                    rows(&milestone.date, changes),
                )
            }),
    )
}

fn omissions(project: &ProjectAttribution) -> impl Iterator<Item = String> {
    project.not_carried.iter().map(|omission| {
        format!(
            "Omitted {} {}: {}",
            omission.kind, omission.name, omission.reason
        )
    })
}

fn warnings(report: &Report) -> impl Iterator<Item = String> {
    report
        .unmatched_from
        .iter()
        .map(|name| format!("Earlier update only: {name}"))
        .chain(
            report
                .unmatched_to
                .iter()
                .map(|name| format!("Later update only: {name}")),
        )
}

pub(crate) fn render(report: &Report, format: Format) -> String {
    let mut page = Page::new("Finish attribution");
    for warning in warnings(report) {
        page.paragraph(warning);
    }
    for project in &report.projects {
        page.heading(2, &project.code);
        for (heading, rows) in tables(project) {
            page.heading(3, heading);
            page.table(
                HEADINGS.map(str::to_owned).to_vec(),
                rows.into_iter()
                    .map(|row| Row::from(Vec::from(row)))
                    .collect(),
                None,
            );
        }
        for step in &project.steps {
            if let Some(ranking) = &step.ranking {
                page.paragraph(ranking.summary(step.kind, step.finish.moved_hours));
                let (headers, rows) = ranking.table(&step.milestones);
                if !rows.is_empty() {
                    page.table(headers, rows.into_iter().map(Row::from).collect(), None);
                }
            }
        }
        for omission in omissions(project) {
            page.paragraph(omission);
        }
    }
    match format {
        Format::Markdown => page.markdown(),
        Format::Html => page.html(),
    }
}

fn text(report: &Report) -> String {
    let mut out = String::new();
    for warning in warnings(report) {
        let _ = writeln!(out, "{warning}");
    }
    for project in &report.projects {
        let _ = writeln!(out, "Project {}", project.code);
        for (heading, rows) in tables(project) {
            let _ = writeln!(out, "  {heading}");
            let header = std::iter::once(HEADINGS);
            let cells = rows.iter().map(|row| row.each_ref().map(String::as_str));
            for [step, date, movement, edits] in header.chain(cells) {
                let _ = writeln!(out, "    {step:28}  {date:16}  {movement:>10}  {edits:>5}");
            }
        }
        for step in &project.steps {
            if let Some(ranking) = &step.ranking {
                let _ = writeln!(
                    out,
                    "  {}",
                    ranking.summary(step.kind, step.finish.moved_hours)
                );
                let (headers, rows) = ranking.table(&step.milestones);
                if !rows.is_empty() {
                    for row in std::iter::once(headers).chain(rows) {
                        let _ = writeln!(out, "    {}", row.join("  "));
                    }
                }
            }
        }
        for omission in omissions(project) {
            let _ = writeln!(out, "  {omission}");
        }
    }
    out
}

pub(crate) fn run(args: &Args) -> Result<u8, CliError> {
    let from = Loaded::new(crate::location::read(&args.from)?);
    let report = if let Some(path) = &args.edits {
        let batch = crate::edit::read_batch(path)?;
        let options = crate::edit::with_document(
            crate::edit::Options {
                project: args.project,
                ..crate::edit::Options::default()
            },
            &batch.options,
        )?;
        set::report(
            &args.from.display().to_string(),
            &from,
            (&batch.edits, &batch.sources),
            options,
            &args.milestones,
            args.ranking,
        )?
    } else if let Some(to) = &args.to {
        let to = Loaded::new(crate::location::read(to)?);
        report(&from, &to, args.project, &args.milestones, args.ranking)?
    } else {
        return Err(CliError::new(
            "attribute-inputs",
            "no later update or edits",
            "give TO or --edits EDITS",
        ));
    };
    let output = if args.json {
        serde_json::to_string_pretty(&report).map_err(|error| {
            CliError::new(
                "attribution-json",
                error.to_string(),
                "check the compared schedules",
            )
        })?
    } else if args.markdown {
        render(&report, Format::Markdown)
    } else {
        text(&report)
    };
    print_line(output.trim_end());
    Ok(exit::OK)
}

#[cfg(test)]
mod tests;
