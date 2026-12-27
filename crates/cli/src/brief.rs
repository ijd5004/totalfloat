//! `totalfloat brief`: one digest of an update against the previous one.
//! Every figure comes from the code behind another command: `variance`,
//! `attribute`, `diff`, `trend`, `check` and the `look-ahead` report.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;
use totalfloat_check::{Thresholds, assess};
use totalfloat_diff::{Finding, compare, pairs as activity_pairs};
use totalfloat_model::{Activity, ActivityStatus, DateTime, Minutes, Schedule};

use crate::diff::commands::NotCarried;
use crate::error::{CliError, exit};
use crate::loaded::Loaded;
use crate::location::{Located, locate};
use crate::output::{counted, hours_of, print_line, rounded};
use crate::page::{Format, Page};
use crate::query::{Calendars, critical};

const SCHEMA: &str = "totalfloat.brief/1";

/// The `look-ahead` report's window, in days after the data date.
const WINDOW_DAYS: i64 = 21;

#[derive(Debug, clap::Args)]
pub(crate) struct Args {
    /// The current update: an XER file, a history point (STORE@POINT), or a
    /// store, whose checked-out head is the current update.
    current: PathBuf,
    /// The previous update. With a store, the default is the point `trend`
    /// lists before the head.
    #[arg(long)]
    previous: Option<PathBuf>,
    /// A baseline: an XER file or a history point. With a store, a baseline's
    /// name in that store.
    #[arg(long)]
    baseline: Option<PathBuf>,
    /// The most items in each list. Counts are always complete.
    #[arg(long, default_value_t = 5)]
    top: usize,
    /// Print a Markdown report.
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// Print JSON (schema `totalfloat.brief/1`).
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Report {
    #[schemars(extend("const" = "totalfloat.brief/1"))]
    schema: &'static str,
    current: String,
    previous: String,
    /// Absent when no baseline was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline: Option<String>,
    /// The most items in each list.
    top: usize,
    projects: Vec<ProjectBrief>,
    /// Projects only in the current update.
    unmatched_current: Vec<String>,
    /// Projects only in the previous update.
    unmatched_previous: Vec<String>,
    /// Projects left out because a file lost some of their rows when read.
    incomplete: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct ProjectBrief {
    code: String,
    data_date: Option<String>,
    previous_data_date: Option<String>,
    finish: Finish,
    why: Why,
    milestones: Milestones,
    critical: Critical,
    due: Due,
    worth_a_look: WorthALook,
    next: Next,
}

/// The stored project finish, as `variance` measures it.
#[derive(Debug, Serialize, JsonSchema)]
struct Finish {
    date: Option<String>,
    previous_date: Option<String>,
    /// Previous less current, in working hours on the project calendar.
    /// Negative is later.
    variance_hours: Option<f64>,
    /// Absent when no baseline was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline: Option<Against>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Against {
    date: Option<String>,
    /// Baseline less current, in working hours on the project calendar.
    /// Negative is later.
    variance_hours: Option<f64>,
}

/// How progress and each kind of revision moved the calculated finish, as
/// `attribute` reports it.
#[derive(Debug, Serialize, JsonSchema)]
struct Why {
    /// The steps with edits, in replay order.
    steps: Vec<WhyStep>,
    /// Working hours from the previous calculated finish to the last step.
    /// Positive is later.
    total_hours: Option<f64>,
    /// Working hours from the last step to the current calculated finish.
    residual_hours: Option<f64>,
    /// Differences the edits couldn't express, counted in full.
    not_carried: usize,
    not_carried_listed: Vec<NotCarried>,
    /// Why the steps couldn't be measured, when they couldn't.
    #[serde(skip_serializing_if = "Option::is_none")]
    refusal: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct WhyStep {
    kind: crate::attribute::Kind,
    edits: usize,
    /// Calculated finish after the step.
    date: Option<String>,
    /// Working hours since the previous step. Positive is later.
    moved_hours: Option<f64>,
}

/// Milestones that slipped since the previous update, latest first.
#[derive(Debug, Serialize, JsonSchema)]
struct Milestones {
    /// Milestones in both updates.
    total: usize,
    slipped: usize,
    listed: Vec<Slip>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Slip {
    code: String,
    name: String,
    date: Option<String>,
    previous_date: Option<String>,
    /// Previous less current, in working hours on the milestone's calendar.
    /// Negative is later.
    variance_hours: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Critical {
    /// Activities that joined the critical path, as `diff` counts them.
    joined: usize,
    /// Activities that left it.
    left: usize,
    /// Lowest total float among unfinished work, in hours, as `trend` reports it.
    lowest_float_hours: Option<f64>,
    previous_lowest_float_hours: Option<f64>,
    /// Unfinished activities with negative total float.
    negative_float: Option<usize>,
    previous_negative_float: Option<usize>,
}

/// Work the previous update forecast to start or finish before the current
/// data date that hasn't.
#[derive(Debug, Serialize, JsonSchema)]
struct Due {
    starts: usize,
    finishes: usize,
    /// Least total float first.
    late_starts: Vec<Late>,
    late_finishes: Vec<Late>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct Late {
    code: String,
    name: String,
    /// The previous update's forecast date.
    forecast: Option<String>,
    /// Current total float, in hours.
    total_float_hours: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct WorthALook {
    /// Checks that fail now and didn't in the previous update.
    newly_failing: usize,
    checks: Vec<FailingCheck>,
    /// Changes `diff` flags for a look.
    flagged: usize,
    findings: Vec<Finding>,
}

#[derive(Debug, Serialize, JsonSchema)]
struct FailingCheck {
    id: &'static str,
    name: &'static str,
    measure: String,
}

/// Unfinished work due to start in the `look-ahead` report's window.
#[derive(Debug, Serialize, JsonSchema)]
struct Next {
    /// 21 days after the data date.
    window_end: Option<String>,
    activities: usize,
    critical: usize,
}

fn text(date: Option<DateTime>) -> Option<String> {
    date.map(|date| date.to_string())
}

/// The baseline project for one current project.
#[derive(Clone, Copy)]
enum Base<'a> {
    /// No baseline was given.
    None,
    /// The baseline has no complete project paired with this one.
    Unpaired,
    Paired(&'a Schedule),
}

fn finish(
    (previous, current): (&Schedule, &Schedule),
    baseline: Base<'_>,
    calendars: &mut Calendars,
) -> Finish {
    let now = current.project.stored.scheduled_finish;
    let calendar = (current, current.project.default_calendar);
    let mut against = |schedule: &Schedule| {
        let was = schedule.project.stored.scheduled_finish;
        (
            text(was),
            crate::variance::variance(calendar, (was, now), calendars),
        )
    };
    let (previous_date, variance_hours) = against(previous);
    let baseline = match baseline {
        Base::None => None,
        Base::Unpaired => Some((None, None)),
        Base::Paired(schedule) => Some(against(schedule)),
    }
    .map(|(date, variance_hours)| Against {
        date,
        variance_hours,
    });
    Finish {
        date: text(now),
        previous_date,
        variance_hours,
        baseline,
    }
}

fn why((previous, current): (&Schedule, &Schedule), top: usize) -> Why {
    match crate::attribute::steps(previous, current) {
        Ok(attribution) => Why {
            steps: attribution
                .steps
                .into_iter()
                .filter(|step| step.edits > 0)
                .take(top)
                .map(|step| WhyStep {
                    kind: step.kind,
                    edits: step.edits,
                    date: step.finish.date,
                    moved_hours: step.finish.moved_hours,
                })
                .collect(),
            total_hours: attribution.finish.total_hours,
            residual_hours: attribution.finish.residual_hours,
            not_carried: attribution.not_carried.len(),
            not_carried_listed: attribution.not_carried.into_iter().take(top).collect(),
            refusal: None,
        },
        Err(error) => Why {
            steps: Vec::new(),
            total_hours: None,
            residual_hours: None,
            not_carried: 0,
            not_carried_listed: Vec::new(),
            refusal: Some(error.message),
        },
    }
}

fn milestones(
    matched: &[(&Activity, &Activity)],
    current: &Schedule,
    calendars: &mut Calendars,
    top: usize,
) -> Milestones {
    let (all, _) = crate::variance::moves(matched, current, calendars);
    let slipped: Vec<_> = all
        .iter()
        .filter(|moved| moved.variance_hours.is_some_and(|hours| hours < 0.0))
        .collect();
    Milestones {
        total: all.len(),
        slipped: slipped.len(),
        listed: slipped
            .into_iter()
            .take(top)
            .map(|moved| Slip {
                code: moved.code.clone(),
                name: moved.name.clone(),
                date: moved.current.clone(),
                previous_date: moved.baseline.clone(),
                variance_hours: moved.variance_hours,
            })
            .collect(),
    }
}

fn late(current: &Activity, forecast: Option<DateTime>) -> Late {
    Late {
        code: current.code.clone(),
        name: current.name.clone(),
        forecast: text(forecast),
        total_float_hours: current.stored.total_float.map(hours_of),
    }
}

fn least_float(list: &mut [Late]) {
    list.sort_by(|a, b| {
        let key = |late: &Late| late.total_float_hours.unwrap_or(f64::INFINITY);
        key(a).total_cmp(&key(b)).then_with(|| a.code.cmp(&b.code))
    });
}

fn due(matched: &[(&Activity, &Activity)], data_date: Option<DateTime>, top: usize) -> Due {
    let (mut starts, mut finishes) = (Vec::new(), Vec::new());
    if let Some(date) = data_date {
        for (was, now) in matched {
            if was.activity_type.is_span() {
                continue;
            }
            let before = |forecast: Option<DateTime>| forecast.is_some_and(|d| d < date);
            if was.status == ActivityStatus::NotStarted
                && now.status == ActivityStatus::NotStarted
                && before(was.stored.early_start)
            {
                starts.push(late(now, was.stored.early_start));
            }
            if was.status != ActivityStatus::Completed
                && now.status != ActivityStatus::Completed
                && before(was.stored.early_finish)
            {
                finishes.push(late(now, was.stored.early_finish));
            }
        }
    }
    least_float(&mut starts);
    least_float(&mut finishes);
    let counts = (starts.len(), finishes.len());
    starts.truncate(top);
    finishes.truncate(top);
    Due {
        starts: counts.0,
        finishes: counts.1,
        late_starts: starts,
        late_finishes: finishes,
    }
}

fn worth_a_look(
    (previous, every_previous): (&Schedule, &[Schedule]),
    (current, every_current): (&Schedule, &[Schedule]),
    findings: Vec<Finding>,
    top: usize,
) -> WorthALook {
    let thresholds = Thresholds::default();
    let moved = crate::edit::check_changes(
        &assess(previous, every_previous, &thresholds).checks,
        &assess(current, every_current, &thresholds).checks,
    );
    WorthALook {
        newly_failing: moved.newly_failing.len(),
        checks: moved
            .newly_failing
            .into_iter()
            .take(top)
            .map(|check| FailingCheck {
                id: check.id,
                name: check.name,
                measure: check.measure,
            })
            .collect(),
        flagged: findings.len(),
        findings: findings.into_iter().take(top).collect(),
    }
}

/// The `look-ahead` report's rows: unfinished work whose early start is at
/// most 21 days after the data date.
fn next(current: &Schedule) -> Next {
    let end = current
        .project
        .data_date
        .and_then(|date| date.checked_add(Minutes(WINDOW_DAYS * 1440)));
    let (mut activities, mut on_path) = (0, 0);
    if let Some(end) = end {
        for activity in current.activities.values() {
            if activity.status != ActivityStatus::Completed
                && activity
                    .stored
                    .early_start
                    .is_some_and(|start| start <= end)
            {
                activities += 1;
                on_path += usize::from(critical(current, activity));
            }
        }
    }
    Next {
        window_end: text(end),
        activities,
        critical: on_path,
    }
}

fn project(
    (previous, every_previous): (&Schedule, &[Schedule]),
    (current, every_current): (&Schedule, &[Schedule]),
    baseline: Base<'_>,
    top: usize,
) -> ProjectBrief {
    let mut calendars = Calendars::new();
    let matched = activity_pairs(previous, current);
    let comparison = compare(previous, current);
    let (lowest, negative) = crate::trend::float(current);
    let (previous_lowest, previous_negative) = crate::trend::float(previous);
    ProjectBrief {
        code: current.project.short_name.clone(),
        data_date: text(current.project.data_date),
        previous_data_date: text(previous.project.data_date),
        finish: finish((previous, current), baseline, &mut calendars),
        why: why((previous, current), top),
        milestones: milestones(&matched, current, &mut calendars, top),
        critical: Critical {
            joined: comparison.counts.became_critical,
            left: comparison.counts.left_critical,
            lowest_float_hours: lowest,
            previous_lowest_float_hours: previous_lowest,
            negative_float: negative,
            previous_negative_float: previous_negative,
        },
        due: due(&matched, current.project.data_date, top),
        worth_a_look: worth_a_look(
            (previous, every_previous),
            (current, every_current),
            comparison.findings,
            top,
        ),
        next: next(current),
    }
}

/// Briefs each project of `current` against its project in `previous`.
pub(crate) fn report(
    (current_label, current): (&str, &Loaded),
    (previous_label, previous): (&str, &Loaded),
    baseline: Option<(&str, &Loaded)>,
    top: usize,
) -> Report {
    let (matched, unmatched_previous, unmatched_current) =
        crate::diff::pairs(&previous.schedules, &current.schedules);
    let based =
        baseline.map(|(_, loaded)| crate::diff::pairs(&loaded.schedules, &current.schedules).0);
    let mut projects = Vec::new();
    let mut incomplete = Vec::new();
    for (was, now) in matched {
        if previous.refuse_incomplete(was).is_err() || current.refuse_incomplete(now).is_err() {
            incomplete.push(now.project.short_name.clone());
            continue;
        }
        let base = match (&based, baseline) {
            (Some(pairs), Some((_, loaded))) => pairs
                .iter()
                .find(|(_, paired)| std::ptr::eq(*paired, now))
                .map(|(base, _)| *base)
                .filter(|base| loaded.refuse_incomplete(base).is_ok())
                .map_or(Base::Unpaired, Base::Paired),
            _ => Base::None,
        };
        projects.push(project(
            (was, &previous.schedules),
            (now, &current.schedules),
            base,
            top,
        ));
    }
    Report {
        schema: SCHEMA,
        current: current_label.to_owned(),
        previous: previous_label.to_owned(),
        baseline: baseline.map(|(label, _)| label.to_owned()),
        top,
        projects,
        unmatched_current,
        unmatched_previous,
        incomplete,
    }
}

/// The point `trend` lists before the head of `store`, as `STORE@CHANGESET`,
/// with its label. Projects whose series give different points are refused,
/// since one brief compares one pair of snapshots.
fn previous_point(store: &Path, path: &Path) -> Result<(String, PathBuf), CliError> {
    let options = crate::trend::Options {
        milestones: &[],
        near_critical: None,
    };
    let at = match locate(path) {
        Located::Store { at, .. } => at,
        Located::File(_) => None,
    };
    let history = crate::history::open(store)?;
    if let Some(name) = &at
        && history
            .get_ref(name)
            .map_err(crate::history::store_error)?
            .is_none()
    {
        return Err(CliError::new(
            "brief-inputs",
            format!("{name} isn't a branch or baseline, so brief can't find the point before it"),
            "give --previous STORE@POINT; over MCP, open both points and pass `current` and `previous` handles",
        ));
    }
    let (_, head) = crate::history::branch_head(&history, at.as_deref())?;
    let series = crate::trend::history(path, (None, None), options)?;
    // Projects the head holds, read whole. A project the head added has no
    // previous point and is left to `unmatched_current`.
    let mut points = series
        .projects
        .iter()
        .filter(|project| {
            project
                .points
                .last()
                .is_some_and(|last| last.changeset.as_deref() == Some(head.as_str()))
                && project.points.len() > 1
        })
        .map(|project| {
            let [.., previous, _] = project.points.as_slice() else {
                return None;
            };
            Some((previous.source.as_str(), previous.changeset.as_deref()?))
        });
    let Some(Some((source, changeset))) = points.next() else {
        return Err(CliError::new(
            "no-previous-update",
            format!(
                "{} has no point with an earlier data date than its head",
                path.display()
            ),
            "record an earlier update in the store, or give --previous; over MCP, open both points and pass `current` and `previous` handles",
        ));
    };
    if points.any(|point| point.is_none_or(|(_, other)| other != changeset)) {
        return Err(CliError::new(
            "previous-differs",
            format!(
                "the projects in {} don't share one previous point",
                path.display()
            ),
            "give --previous STORE@POINT; over MCP, open both points and pass `current` and `previous` handles",
        ));
    }
    Ok((
        source.to_owned(),
        PathBuf::from(format!("{}@{changeset}", store.display())),
    ))
}

fn read(path: &Path) -> Result<Loaded, CliError> {
    Ok(Loaded::new(crate::location::read(path)?))
}

/// Reads the three inputs: a history baseline named alone is read from the
/// current update's store.
pub(crate) fn inputs(
    current: &Path,
    previous: Option<&Path>,
    baseline: Option<&Path>,
    top: usize,
) -> Result<Report, CliError> {
    let store = match locate(current) {
        Located::Store { path, .. } => Some(path),
        Located::File(_) => None,
    };
    let (previous_label, previous_path) = match (previous, &store) {
        (Some(path), _) => (path.display().to_string(), path.to_owned()),
        (None, Some(store)) => previous_point(store, current)?,
        (None, None) => {
            return Err(CliError::new(
                "brief-inputs",
                "brief needs the previous update",
                "give --previous FILE, or `previous` over MCP, or a history store as the current update",
            ));
        }
    };
    let baseline = baseline
        .map(|path| {
            let path = match (&store, locate(path)) {
                (Some(store), Located::File(file)) if !file.exists() => {
                    PathBuf::from(format!("{}@{}", store.display(), path.display()))
                }
                _ => path.to_owned(),
            };
            Ok::<_, CliError>((path.display().to_string(), read(&path)?))
        })
        .transpose()?;
    let now = read(current)?;
    let was = read(&previous_path)?;
    Ok(report(
        (&current.display().to_string(), &now),
        (&previous_label, &was),
        baseline
            .as_ref()
            .map(|(label, loaded)| (label.as_str(), loaded)),
        top,
    ))
}

fn hours(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| format!("{}h", rounded(v)))
}

/// A variance in words: negative is later.
fn later(value: Option<f64>) -> String {
    match value {
        None => "not measured".to_owned(),
        Some(v) if v < 0.0 => format!("{}h later", rounded(-v)),
        Some(v) if v > 0.0 => format!("{}h earlier", rounded(v)),
        Some(_) => "no change".to_owned(),
    }
}

fn signed(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| format!("{:+}h", rounded(v)))
}

fn show(value: Option<&str>) -> &str {
    value.unwrap_or("-")
}

fn count<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

impl Finish {
    fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "{}, {} against the previous update ({})",
                show(self.date.as_deref()),
                later(self.variance_hours),
                show(self.previous_date.as_deref())
            ),
            match &self.baseline {
                Some(base) => format!(
                    "Against the baseline ({}): {}",
                    show(base.date.as_deref()),
                    later(base.variance_hours)
                ),
                None => "No baseline was given.".to_owned(),
            },
        ]
    }
}

impl Why {
    fn lines(&self) -> Vec<String> {
        if let Some(refusal) = &self.refusal {
            return vec![format!("The steps couldn't be measured: {refusal}")];
        }
        let mut lines = Vec::new();
        if self.steps.is_empty() {
            lines.push("No steps listed.".to_owned());
        }
        for step in &self.steps {
            lines.push(format!(
                "{}: {}, {}",
                step.kind.name(),
                signed(step.moved_hours),
                counted(step.edits, "edit", "edits")
            ));
        }
        lines.push(format!(
            "Total {}, residual {}",
            signed(self.total_hours),
            signed(self.residual_hours)
        ));
        if self.not_carried > 0 {
            lines.push(format!("{} differences not carried:", self.not_carried));
            for omitted in &self.not_carried_listed {
                lines.push(format!(
                    "  {} {}: {}",
                    omitted.kind, omitted.name, omitted.reason
                ));
            }
        }
        lines
    }
}

impl Milestones {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("{} of {} slipped", self.slipped, self.total)];
        for slip in &self.listed {
            lines.push(format!(
                "{} {}: {} (previous {}), {}",
                slip.code,
                slip.name,
                show(slip.date.as_deref()),
                show(slip.previous_date.as_deref()),
                later(slip.variance_hours)
            ));
        }
        lines
    }
}

impl Critical {
    fn lines(&self) -> Vec<String> {
        vec![
            format!("{} joined, {} left", self.joined, self.left),
            format!(
                "Lowest float {} (previous {})",
                hours(self.lowest_float_hours),
                hours(self.previous_lowest_float_hours)
            ),
            format!(
                "Negative float {} (previous {})",
                count(self.negative_float),
                count(self.previous_negative_float)
            ),
        ]
    }
}

impl Due {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "{} not started, {} not finished",
            self.starts, self.finishes
        )];
        for (what, list) in [
            ("start", &self.late_starts),
            ("finish", &self.late_finishes),
        ] {
            for late in list {
                lines.push(format!(
                    "{what} {} {}: forecast {}, float {}",
                    late.code,
                    late.name,
                    show(late.forecast.as_deref()),
                    hours(late.total_float_hours)
                ));
            }
        }
        lines
    }
}

impl WorthALook {
    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "Checks newly failing: {}. Changes flagged: {}.",
            self.newly_failing, self.flagged
        )];
        for check in &self.checks {
            lines.push(format!("check {}: {}", check.name, check.measure));
        }
        for finding in &self.findings {
            lines.push(format!("flagged {}: {}", finding.subject, finding.detail));
        }
        lines
    }
}

/// Each section as a heading and its lines, shared by text and Markdown.
fn sections(project: &ProjectBrief) -> [(&'static str, Vec<String>); 7] {
    let next = &project.next;
    [
        ("Finish", project.finish.lines()),
        ("Why it moved", project.why.lines()),
        ("Milestones", project.milestones.lines()),
        ("Critical path", project.critical.lines()),
        ("Due and not done", project.due.lines()),
        ("Worth a look", project.worth_a_look.lines()),
        (
            "Next",
            vec![format!(
                "{} unfinished activities start by {}, {} of them critical",
                next.activities,
                show(next.window_end.as_deref()),
                next.critical
            )],
        ),
    ]
}

fn warnings(report: &Report) -> Vec<String> {
    let mut out = Vec::new();
    for (what, list) in [
        ("only in the current update", &report.unmatched_current),
        ("only in the previous update", &report.unmatched_previous),
        ("left out, rows lost when read", &report.incomplete),
    ] {
        if !list.is_empty() {
            out.push(format!("Projects {what}: {}", list.join(", ")));
        }
    }
    if report.projects.is_empty() {
        out.push("No project could be compared with the previous update.".to_owned());
    }
    out
}

fn human(report: &Report) -> String {
    let mut out = String::new();
    for p in &report.projects {
        let _ = writeln!(
            out,
            "Project {}: data date {} (previous {})",
            p.code,
            show(p.data_date.as_deref()),
            show(p.previous_data_date.as_deref())
        );
        for (heading, lines) in sections(p) {
            let _ = writeln!(out, "  {heading}");
            for line in lines {
                let _ = writeln!(out, "    {line}");
            }
        }
    }
    for warning in warnings(report) {
        let _ = writeln!(out, "{warning}");
    }
    out
}

/// The brief as a document.
pub(crate) fn render(report: &Report, format: Format) -> String {
    let mut page = Page::new(format!(
        "Brief: {} against {}",
        report.current, report.previous
    ));
    for p in &report.projects {
        page.heading(2, &p.code);
        page.paragraph(format!(
            "Data date {} (previous {})",
            show(p.data_date.as_deref()),
            show(p.previous_data_date.as_deref())
        ));
        for (heading, lines) in sections(p) {
            page.heading(3, heading);
            for line in lines {
                page.paragraph(line);
            }
        }
    }
    for warning in warnings(report) {
        page.paragraph(warning);
    }
    page.render(format)
}

pub(crate) fn run(args: &Args) -> Result<u8, CliError> {
    let report = inputs(
        &args.current,
        args.previous.as_deref(),
        args.baseline.as_deref(),
        args.top,
    )?;
    let output = if args.json {
        serde_json::to_string_pretty(&report)
            .map_err(|error| CliError::new("brief-json", error.to_string(), "check the updates"))?
    } else if args.markdown {
        render(&report, Format::Markdown)
    } else {
        human(&report)
    };
    print_line(output.trim_end());
    Ok(exit::OK)
}

#[cfg(test)]
mod tests;
