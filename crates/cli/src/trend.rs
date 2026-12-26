//! Trend across stored schedule updates.

mod chart;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use totalfloat_edit::{Span, day_length};
use totalfloat_model::{
    ActivityStatus, ActivityType, CriticalDefinition, DateTime, Project, Schedule,
};

use crate::error::{CliError, exit, read_xer_bytes};
use crate::history::{branch_head, open, resolve_point, store_error};
use crate::loaded::Loaded;
use crate::location::{Located, locate};
use crate::output::{create_new_text, hours_of, print_line, refuse_existing, rounded};
use crate::page::{Format, Page, Row};
use crate::report::{csv_cell, csv_field};

const SCHEMA: &str = "totalfloat.trend/1";

#[derive(Debug, clap::Args)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Clap enforces that the output flags are mutually exclusive"
)]
pub(crate) struct Args {
    /// A history store, optionally with @BRANCH, or two or more XER files.
    #[arg(required = true, value_name = "STORE or FILES")]
    paths: Vec<PathBuf>,
    /// Earliest changeset or ref to include, on the selected branch.
    #[arg(long)]
    from: Option<String>,
    /// Latest changeset or ref to include, on the selected branch.
    #[arg(long)]
    to: Option<String>,
    /// Activity ID of a milestone. Repeat to include more.
    #[arg(long = "milestone")]
    milestones: Vec<String>,
    /// Count unfinished activities with at most this much total float.
    #[arg(long, allow_hyphen_values = true)]
    near_critical: Option<Span>,
    /// Print Markdown tables.
    #[arg(long, conflicts_with_all = ["csv", "json"])]
    markdown: bool,
    /// Print CSV, one row for each project at each point.
    #[arg(long, conflicts_with = "json")]
    csv: bool,
    /// Render a self-contained HTML page with a chart and table.
    #[arg(long, conflicts_with_all = ["markdown", "csv", "json"])]
    html: bool,
    /// Write HTML to a new file. Existing files are refused.
    #[arg(short, long, requires = "html")]
    output: Option<PathBuf>,
    /// Print JSON (schema `totalfloat.trend/1`).
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DocumentFormat {
    /// A self-contained HTML page with charts.
    Html,
}

#[derive(Clone, Copy)]
pub(crate) struct Options<'a> {
    pub(crate) milestones: &'a [String],
    pub(crate) near_critical: Option<Span>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Report {
    #[schemars(extend("const" = "totalfloat.trend/1"))]
    schema: &'static str,
    /// One chronological series per project.
    pub(crate) projects: Vec<ProjectTrend>,
    /// Missing project data or stored results.
    pub(crate) warnings: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ProjectTrend {
    /// The project code at its latest point.
    pub(crate) code: String,
    pub(crate) points: Vec<Point>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Point {
    /// File path or history snapshot label.
    pub(crate) source: String,
    /// Full changeset ID when reading from a history.
    pub(crate) changeset: Option<String>,
    pub(crate) data_date: Option<String>,
    pub(crate) finish: Option<String>,
    /// Civil minutes since the preceding finish, divided by 1,440.
    pub(crate) finish_moved_days: Option<f64>,
    /// Civil minutes since the first finish, divided by 1,440.
    pub(crate) finish_moved_from_first_days: Option<f64>,
    not_started: usize,
    in_progress: usize,
    finished: usize,
    critical: Option<usize>,
    critical_joined: Option<usize>,
    critical_left: Option<usize>,
    lowest_float_hours: Option<f64>,
    negative_float: Option<usize>,
    /// Threshold in working hours on the project calendar.
    near_critical_hours: Option<f64>,
    near_critical: Option<usize>,
    pub(crate) milestones: Vec<Milestone>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Milestone {
    pub(crate) code: String,
    pub(crate) date: Option<String>,
    pub(crate) total_float_hours: Option<f64>,
    #[serde(skip)]
    name: Option<String>,
    /// The type of an activity with this Activity ID that isn't a
    /// milestone, for the warning when no point holds the milestone.
    #[serde(skip)]
    other: Option<ActivityType>,
    /// The milestone is completed or has an actual finish, or it is a start
    /// milestone with an actual start. False when the point has no
    /// milestone with this Activity ID.
    achieved: bool,
}

struct Reading {
    input_order: usize,
    project_code: String,
    finish: Option<DateTime>,
    critical: Option<BTreeSet<String>>,
    row: Point,
    warnings: Vec<String>,
}

struct Sample {
    project: Project,
    reading: Option<Reading>,
}

#[derive(Default)]
struct Snapshot {
    samples: Vec<Sample>,
    warnings: Vec<String>,
}

fn measure(
    source: &str,
    changeset: Option<&str>,
    loaded: &Loaded,
    options: Options<'_>,
) -> Snapshot {
    let mut snapshot = Snapshot::default();
    if loaded.schedules.is_empty() {
        snapshot.warnings.push(format!("{source} has no project"));
    }
    for schedule in &loaded.schedules {
        let reading = match loaded.refuse_incomplete(schedule) {
            Ok(()) => Some(Reading::new(source, changeset, schedule, options)),
            Err(error) => {
                snapshot.warnings.push(format!(
                    "{source}, {}: {}",
                    schedule.project.short_name, error.message
                ));
                None
            }
        };
        snapshot.samples.push(Sample {
            project: schedule.project.clone(),
            reading,
        });
    }
    snapshot
}

impl Reading {
    fn new(
        source: &str,
        changeset: Option<&str>,
        schedule: &Schedule,
        options: Options<'_>,
    ) -> Self {
        let (date, finish) = (
            schedule.project.data_date,
            schedule.project.stored.scheduled_finish,
        );
        let (mut not_started, mut in_progress, mut finished) = (0, 0, 0);
        let mut floats = Vec::new();
        let mut saved = finish.is_some();
        let mut critical = BTreeSet::new();
        let mut path_flags = false;
        for activity in schedule.activities.values() {
            match activity.status {
                ActivityStatus::NotStarted => not_started += 1,
                ActivityStatus::InProgress => in_progress += 1,
                ActivityStatus::Completed => finished += 1,
            }
            saved |= activity.stored.early_start.is_some()
                || activity.stored.early_finish.is_some()
                || activity.stored.total_float.is_some()
                || activity.stored.on_longest_path == Some(true);
            path_flags |= activity.stored.on_longest_path.is_some();
            if activity.status != ActivityStatus::Completed
                && let Some(float) = activity.stored.total_float
            {
                floats.push(float);
            }
            if crate::query::critical(schedule, activity) {
                critical.insert(activity.code.clone());
            }
        }
        let available_float = saved && (!floats.is_empty() || not_started + in_progress == 0);
        let available_critical = match schedule.project.options.critical {
            CriticalDefinition::TotalFloatAtMost(_) => available_float,
            CriticalDefinition::LongestPath => {
                saved && (path_flags || schedule.activities.is_empty())
            }
        };
        let lengths = schedule.project.default_calendar.and_then(|id| {
            let mut lengths = schedule.calendars.get(&id)?.hours_per_period;
            lengths.day = day_length(schedule, id);
            Some(lengths)
        });
        let limit = options
            .near_critical
            .and_then(|span| span.minutes_in(lengths.as_ref()));
        let mut warnings = Vec::new();
        let project = &schedule.project.short_name;
        if !saved {
            warnings.push(format!(
                "{source}, {project} has no stored results. Run `schedule` for this point first."
            ));
        }
        if let Some(span) = options.near_critical
            && limit.is_none()
            && saved
        {
            warnings.push(format!("{source}, {project} has no project calendar length for {span}. Use hours for --near-critical, or `near_critical` over MCP."));
        }
        let row = Point {
            source: source.to_owned(),
            changeset: changeset.map(str::to_owned),
            data_date: date.map(|date| date.to_string()),
            finish: finish.map(|date| date.to_string()),
            finish_moved_days: None,
            finish_moved_from_first_days: None,
            not_started,
            in_progress,
            finished,
            critical: available_critical.then_some(critical.len()),
            critical_joined: None,
            critical_left: None,
            lowest_float_hours: floats.iter().min().copied().map(hours_of),
            negative_float: available_float
                .then(|| floats.iter().filter(|n| n.is_negative()).count()),
            near_critical_hours: limit.map(hours_of),
            near_critical: limit
                .filter(|_| available_float)
                .map(|limit| floats.iter().filter(|float| **float <= limit).count()),
            milestones: milestones(schedule, options.milestones),
        };
        Self {
            input_order: 0,
            project_code: project.clone(),
            finish,
            critical: available_critical.then_some(critical),
            row,
            warnings,
        }
    }
}

/// The lowest total float among unfinished work and how many unfinished
/// activities have negative float, as a `trend` point reports them.
pub(crate) fn float(schedule: &Schedule) -> (Option<f64>, Option<usize>) {
    let options = Options {
        milestones: &[],
        near_critical: None,
    };
    let point = Reading::new("", None, schedule, options).row;
    (point.lowest_float_hours, point.negative_float)
}

fn milestones(schedule: &Schedule, codes: &[String]) -> Vec<Milestone> {
    codes
        .iter()
        .map(|code| {
            let found = schedule.activity_by_code(code);
            let milestone = found.filter(|a| a.activity_type.is_milestone());
            Milestone {
                code: code.clone(),
                date: milestone
                    .and_then(totalfloat_diff::milestone_date)
                    .map(|date| date.to_string()),
                total_float_hours: milestone.and_then(|a| a.stored.total_float).map(hours_of),
                name: milestone.map(|a| a.name.clone()),
                other: found
                    .map(|a| a.activity_type)
                    .filter(|kind| !kind.is_milestone()),
                achieved: milestone.is_some_and(|a| {
                    a.status == ActivityStatus::Completed
                        || a.actual_finish.is_some()
                        || a.activity_type == ActivityType::StartMilestone
                            && a.actual_start.is_some()
                }),
            }
        })
        .collect()
}

struct Observation {
    date: Option<DateTime>,
    reading: Option<Reading>,
}

struct Track {
    observations: Vec<Observation>,
    project: Project,
}

#[derive(Default)]
struct Series {
    tracks: Vec<Track>,
    match_order: Vec<usize>,
    previous_single: Option<usize>,
    warnings: Vec<String>,
}

impl Series {
    fn push(&mut self, point: Snapshot) {
        self.warnings.extend(point.warnings);
        // Keep identities from incomplete and previously seen projects. A
        // one-project point can also be a rename of the immediately prior one.
        let earlier: Vec<_> = self
            .match_order
            .iter()
            .map(|&index| Schedule::new(self.tracks[index].project.clone()))
            .collect();
        let later: Vec<_> = point
            .samples
            .iter()
            .map(|sample| Schedule::new(sample.project.clone()))
            .collect();
        let (matched, ..) = crate::diff::pairs(&earlier, &later);
        let mut track_for: BTreeMap<_, _> = matched
            .into_iter()
            .filter(|(a, b)| {
                self.previous_single.is_some()
                    || a.project.short_name == b.project.short_name
                    || a.project.id == b.project.id
            })
            .filter_map(|(a, b)| {
                earlier
                    .iter()
                    .position(|candidate| std::ptr::eq(candidate, a))
                    .map(|i| (b.project.id, self.match_order[i]))
            })
            .collect();
        let single = later.len() == 1;
        if let (Some(index), [project]) = (self.previous_single, later.as_slice()) {
            track_for.entry(project.project.id).or_insert(index);
        }
        self.previous_single = None;
        let mut recently_seen = Vec::new();
        for sample in point.samples {
            let index = track_for
                .remove(&sample.project.id)
                .unwrap_or(self.tracks.len());
            let observation = Observation {
                date: sample.project.data_date,
                reading: sample.reading,
            };
            if let Some(track) = self.tracks.get_mut(index) {
                track.project = sample.project;
                track.observations.push(observation);
            } else {
                self.tracks.push(Track {
                    project: sample.project,
                    observations: vec![observation],
                });
            }
            self.previous_single = single.then_some(index);
            recently_seen.push(index);
        }
        // A reused internal ID belongs to the most recently seen project.
        self.match_order
            .retain(|index| !recently_seen.contains(index));
        recently_seen.append(&mut self.match_order);
        self.match_order = recently_seen;
    }

    fn finish(self, history: bool) -> Report {
        let mut warnings = self.warnings;
        let mut projects = Vec::new();
        for mut track in self.tracks {
            if history {
                // A newer incomplete snapshot supersedes an earlier reading
                // at the same date. Its warning stays with the report.
                let mut dates = BTreeSet::new();
                track.observations.reverse();
                track.observations.retain(|point| dates.insert(point.date));
                track.observations.reverse();
            } else {
                track.observations.sort_by_key(|point| {
                    (
                        point.date.is_none(),
                        point.date,
                        point.reading.as_ref().map(|r| r.input_order),
                    )
                });
            }
            let readings: Vec<_> = track
                .observations
                .into_iter()
                .filter_map(|point| point.reading)
                .collect();
            let Some(last) = readings.last() else {
                continue;
            };
            let first = readings.first().and_then(|reading| reading.finish);
            let code = last.project_code.clone();
            let (mut prior_finish, mut prior_critical) = (None, None::<BTreeSet<String>>);
            let mut points = Vec::new();
            let days = |from: Option<DateTime>, to: Option<DateTime>| {
                Some(hours_of(to?.minutes_since(from?)) / 24.0)
            };
            for mut reading in readings {
                reading.row.finish_moved_days = days(prior_finish, reading.finish);
                reading.row.finish_moved_from_first_days = days(first, reading.finish);
                if let Some((before, now)) = prior_critical.as_ref().zip(reading.critical.as_ref())
                {
                    reading.row.critical_joined = Some(now.difference(before).count());
                    reading.row.critical_left = Some(before.difference(now).count());
                }
                prior_finish = reading.finish;
                prior_critical = reading.critical;
                warnings.append(&mut reading.warnings);
                points.push(reading.row);
            }
            projects.push(ProjectTrend { code, points });
        }
        // Only the points the report keeps count, so a snapshot a newer one
        // at its date supersedes has no say.
        warnings.extend(missing_milestones(&projects));
        Report {
            schema: SCHEMA,
            projects,
            warnings,
        }
    }
}

/// A warning for each `--milestone` Activity ID that no point holds as a
/// milestone: no activity has it, or the activities that do aren't
/// milestones. A milestone some points hold and others don't is normal.
fn missing_milestones(projects: &[ProjectTrend]) -> Vec<String> {
    // By Activity ID, in the order asked: whether a point holds it as a
    // milestone, and the type of one that holds it as something else.
    let mut seen: Vec<(&str, bool, Option<ActivityType>)> = Vec::new();
    for point in projects.iter().flat_map(|p| &p.points) {
        for m in &point.milestones {
            let at = seen.iter().position(|(code, ..)| *code == m.code);
            let at = at.unwrap_or_else(|| {
                seen.push((m.code.as_str(), false, None));
                seen.len() - 1
            });
            let entry = &mut seen[at];
            entry.1 |= m.name.is_some();
            entry.2 = entry.2.or(m.other);
        }
    }
    seen.into_iter()
        .filter(|(_, held, _)| !held)
        .map(|(code, _, other)| match other {
            Some(kind) => format!(
                "Milestone {code}: {code} isn't a milestone at any point; it is a {} activity",
                crate::query::type_label(kind)
            ),
            None => format!("Milestone {code}: no point has an activity {code}"),
        })
        .collect()
}

fn read_files(mut points: Vec<Snapshot>) -> Report {
    for (input_order, point) in points.iter_mut().enumerate() {
        for sample in &mut point.samples {
            if let Some(reading) = &mut sample.reading {
                reading.input_order = input_order;
            }
        }
    }
    // Use the earliest dated project to order files for pairing. Each
    // project's own rows are then ordered by its data dates.
    points.sort_by_key(|point| {
        let date = point
            .samples
            .iter()
            .filter_map(|s| s.project.data_date)
            .min();
        (date.is_none(), date)
    });
    let mut series = Series::default();
    for point in points {
        series.push(point);
    }
    series.finish(false)
}

pub(crate) fn handles<'a>(
    inputs: impl IntoIterator<Item = (&'a str, &'a Loaded)>,
    options: Options<'_>,
) -> Report {
    read_files(
        inputs
            .into_iter()
            .map(|(label, loaded)| measure(label, None, loaded, options))
            .collect(),
    )
}

pub(crate) fn history(
    path: &Path,
    (from, to): (Option<&str>, Option<&str>),
    options: Options<'_>,
) -> Result<Report, CliError> {
    let Located::Store { path, at } = locate(path) else {
        return Err(CliError::new(
            "needs-store",
            "trend needs a history store",
            "give a .tfdb path",
        ));
    };
    let store = open(&path)?;
    let (branch, head) = branch_head(&store, at.as_deref())?;
    let resolve = |name| resolve_point(&store, &path, Some(name));
    let from = from.map(resolve).transpose()?;
    let to = to.map(resolve).transpose()?;
    let mut wanted = to.is_none();
    let mut next = Some(head);
    let mut line = Vec::new();
    while let Some(id) = next.take() {
        let point = store.changeset(&id).map_err(store_error)?;
        next = point.parent;
        wanted |= to.as_ref() == Some(&id);
        if wanted {
            let stop = from.as_ref() == Some(&id);
            line.push((id, point.snapshot));
            if stop {
                break;
            }
        }
    }
    if line.is_empty()
        || from
            .as_ref()
            .is_some_and(|from| line.last().is_none_or(|(id, _)| id != from))
    {
        return Err(CliError::new(
            "not-on-branch",
            format!("the requested range is outside one line of history on {branch}"),
            "choose --from and --to, or `from` and `to` over MCP, on that branch, in first-parent order",
        ));
    }
    let mut series = Series::default();
    for (id, snapshot) in line.iter().rev() {
        let bytes = store.blob(snapshot).map_err(store_error)?;
        let loaded = Loaded::new(read_xer_bytes(bytes, &path)?);
        series.push(measure(
            &format!("{}@{}", path.display(), id.short()),
            Some(id.as_str()),
            &loaded,
            options,
        ));
    }
    Ok(series.finish(true))
}

const HEADERS: &[&str] = &[
    "Source",
    "Data date",
    "Finish",
    "Days since prior",
    "Days since first",
    "Not started",
    "In progress",
    "Finished",
    "Critical",
    "Joined critical",
    "Left critical",
    "Lowest float (h)",
    "Negative float",
    "Near-critical limit (h)",
    "Near critical",
];

fn header(milestones: &[String]) -> Vec<String> {
    HEADERS
        .iter()
        .copied()
        .map(str::to_owned)
        .chain(
            milestones
                .iter()
                .flat_map(|code| [format!("{code} date"), format!("{code} float (h)")]),
        )
        .collect()
}

fn cells(row: &Point) -> Vec<Value> {
    let mut cells = vec![
        json!(row.source),
        json!(row.data_date),
        json!(row.finish),
        json!(row.finish_moved_days),
        json!(row.finish_moved_from_first_days),
        json!(row.not_started),
        json!(row.in_progress),
        json!(row.finished),
        json!(row.critical),
        json!(row.critical_joined),
        json!(row.critical_left),
        json!(row.lowest_float_hours),
        json!(row.negative_float),
        json!(row.near_critical_hours),
        json!(row.near_critical),
    ];
    for milestone in &row.milestones {
        cells.extend([json!(milestone.date), json!(milestone.total_float_hours)]);
    }
    cells
}

fn display(value: Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text,
        Value::Number(ref number) if number.is_f64() => number
            .as_f64()
            .map(rounded)
            .map_or_else(String::new, |n| n.to_string()),
        _ => value.to_string(),
    }
}

fn rows(project: &ProjectTrend) -> impl Iterator<Item = Vec<String>> {
    project
        .points
        .iter()
        .map(|point| cells(point).into_iter().map(display).collect())
}

pub(crate) fn document(report: &Report, milestones: &[String], format: Format) -> String {
    let mut page = Page::new("Schedule trend");
    let headings = header(milestones);
    for project in &report.projects {
        page.heading(2, &project.code);
        if format == Format::Html {
            if let Some(chart) = chart::render(project) {
                page.svg(chart);
            } else {
                page.paragraph("A chart needs at least two points with data dates and forecasts.");
            }
        }
        page.table(
            headings.clone(),
            rows(project).map(Row::from).collect(),
            None,
        );
    }
    for warning in &report.warnings {
        page.paragraph(warning);
    }
    page.render(format)
}

fn table(report: &Report, milestones: &[String]) -> String {
    let mut text = String::new();
    let headings = header(milestones);
    for project in &report.projects {
        let rows: Vec<_> = rows(project).collect();
        let _ = writeln!(text, "Project {}", project.code);
        let mut widths: Vec<_> = headings
            .iter()
            .map(|heading| heading.chars().count())
            .collect();
        for row in &rows {
            for (width, field) in widths.iter_mut().zip(row) {
                *width = (*width).max(field.chars().count());
            }
        }
        for row in std::iter::once(&headings).chain(&rows) {
            let row = row
                .iter()
                .zip(&widths)
                .map(|(field, width)| format!("{field:<width$}"))
                .collect::<Vec<_>>()
                .join("  ");
            let _ = writeln!(text, "{}", row.trim_end());
        }
    }
    for warning in &report.warnings {
        let _ = writeln!(text, "Warning: {warning}");
    }
    text
}

fn csv(report: &Report, milestones: &[String]) -> String {
    let row = |cells: Vec<Value>| {
        cells
            .iter()
            .map(|cell| csv_field(&csv_cell(cell)))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut text = row(std::iter::once(json!("Project"))
        .chain(header(milestones).into_iter().map(Value::from))
        .collect());
    for project in &report.projects {
        for point in &project.points {
            let mut fields = vec![json!(project.code)];
            fields.extend(cells(point));
            let _ = write!(text, "\n{}", row(fields));
        }
    }
    text
}

pub(crate) fn run(args: &Args) -> Result<u8, CliError> {
    if let Some(output) = &args.output {
        refuse_existing(output)?;
    }
    let options = Options {
        milestones: &args.milestones,
        near_critical: args.near_critical,
    };
    let report = match args.paths.as_slice() {
        [path] if matches!(locate(path), Located::Store { .. }) => {
            history(path, (args.from.as_deref(), args.to.as_deref()), options)?
        }
        paths if paths.len() > 1 && args.from.is_none() && args.to.is_none() => {
            let points = paths
                .iter()
                .map(|path| {
                    let Located::File(file) = locate(path) else {
                        return Err(CliError::new(
                            "trend-inputs",
                            "files and history stores cannot be mixed",
                            "give one store or several XER files",
                        ));
                    };
                    let loaded = Loaded::new(crate::location::read(&file)?);
                    Ok(measure(&path.display().to_string(), None, &loaded, options))
                })
                .collect::<Result<Vec<_>, CliError>>()?;
            read_files(points)
        }
        _ => {
            return Err(CliError::new(
                "trend-inputs",
                "trend needs one history store or several files",
                "--from and --to, or `from` and `to` over MCP, select a range in a history store",
            ));
        }
    };
    let text = if args.json {
        serde_json::to_string_pretty(&report).map_err(|error| {
            CliError::new(
                "trend-json",
                error.to_string(),
                "check the selected snapshots",
            )
        })?
    } else if args.csv {
        for warning in &report.warnings {
            eprintln!("Warning: {warning}");
        }
        csv(&report, &args.milestones)
    } else if args.html {
        document(&report, &args.milestones, Format::Html)
    } else if args.markdown {
        document(&report, &args.milestones, Format::Markdown)
    } else {
        table(&report, &args.milestones)
    };
    if let Some(output) = &args.output {
        create_new_text(&text, output)?;
        print_line(&format!("Wrote {}", output.display()));
    } else {
        print_line(text.trim_end());
    }
    Ok(exit::OK)
}

#[cfg(test)]
mod tests;
