//! `schedule --level`: leveled dates beside the plain CPM result
//! (docs/rules/TF-043-resource-leveling.md).

use std::collections::BTreeMap;

use serde::Serialize;
use totalfloat_engine::{
    Calculated, CalendarWarning, EngineError, Held, OpenProject, Overload, ResourceLink,
    ResourceLinkSource, ScheduleResult, level_open_together,
};
use totalfloat_model::{
    ActivityId, ActivityStatus, CalendarId, DateTime, Leveling, ProjectId, ResourceId, Schedule,
    ScheduleOptions,
};

use super::{Kept, MAX_SHOWN, text};
use crate::error::CliError;
use crate::output::{counted, rounded};

/// `--level`'s values (TF-043, Options).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum LevelArg {
    /// Keep every resource within its limit, however far the finish moves.
    ResourceLimited,
    /// Keep each activity within its plain CPM float, and go over a limit
    /// once its late start is reached.
    TimeLimited,
    /// Level as time-limited does, then even out each resource's daily
    /// demand inside float, with the finish held (TF-045).
    Smoothed,
}

impl LevelArg {
    /// The `leveling` option it sets.
    #[must_use]
    pub const fn leveling(self) -> Leveling {
        match self {
            Self::ResourceLimited => Leveling::ResourceLimited,
            Self::TimeLimited => Leveling::TimeLimited,
            Self::Smoothed => Leveling::Smoothed,
        }
    }
}

/// The `leveling` option's value as TF-043 spells it; `None` when off.
#[must_use]
pub const fn name(leveling: Leveling) -> Option<&'static str> {
    match leveling {
        Leveling::Off => None,
        Leveling::ResourceLimited => Some("resource_limited"),
        Leveling::TimeLimited => Some("time_limited"),
        Leveling::Smoothed => Some("smoothed"),
    }
}

/// A project's leveled result (TF-043, items 16 and 17), present only when
/// leveling ran.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Leveled {
    /// The latest early finish of the project's own work, from the plain
    /// CPM pass.
    plain_finish: Option<String>,
    /// The latest leveled finish of its activities (TF-043, item 17).
    finish: Option<String>,
    /// Unfinished activities whose leveled start or finish is later than
    /// their plain CPM start or finish.
    delayed: usize,
    /// Each activity with leveled dates, in activity ID order. In a
    /// summarized report, only delayed activities, the first 25.
    activities: Vec<LeveledActivity>,
    /// Each resource and day still over its limit after leveling, that
    /// this project's work is part of, in resource ID order, then by day
    /// (TF-043, item 16). In a summarized report, the first 25.
    overloads: Vec<OverloadEntry>,
    /// Resource-days over a limit, listed or not.
    overloads_total: usize,
    /// Activities whose leveled work skips a day their own calendar works,
    /// because an assigned resource's calendar doesn't, in activity ID
    /// order, then resource ID (TF-043, item 16). In a summarized report,
    /// the first 25.
    calendar_warnings: Vec<WarningEntry>,
    /// Calendar warnings, listed or not.
    calendar_warnings_total: usize,
    /// The project's resource critical path: its activities on the chain of
    /// driving relationships and resource links back from its leveled
    /// finish, by leveled start, then Activity ID (TF-043, item 25). In a
    /// summarized report, the first 25.
    resource_critical_path: Vec<String>,
    /// Activities on the resource critical path, listed or not.
    resource_critical_path_total: usize,
    /// Activities critical after leveling, under the project's definition,
    /// with resource-aware float and the resource critical path (TF-043,
    /// item 25).
    critical: usize,
    /// The resource links leveling found, each with this project's work at
    /// one end or both, by successor, then predecessor, then resource
    /// (TF-043, items 22 and 24). In a summarized report, the first 25.
    resource_links: Vec<LinkEntry>,
    /// Resource links, listed or not.
    resource_links_total: usize,
    /// What smoothing did, under `smoothed` leveling (TF-045, items 7 and
    /// 9). Absent under other leveling.
    #[serde(skip_serializing_if = "Option::is_none")]
    smoothing: Option<SmoothingEntry>,
    /// A summary, as the MCP schedule tool gives it: `activities` holds only
    /// delayed activities, and each list, an overload's activities included,
    /// at most 25 entries. Absent from the command line's report, which
    /// lists every entry.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    summarized: bool,
}

impl Leveled {
    /// What `schedule --log` records of it: the leveled finish, the
    /// activities leveling delayed, the resource-days still over a limit,
    /// and the calendar warnings, each counted whether listed or not.
    #[must_use]
    pub fn counts(&self) -> (Option<&str>, usize, usize, usize) {
        (
            self.finish.as_deref(),
            self.delayed,
            self.overloads_total,
            self.calendar_warnings_total,
        )
    }
}

/// What smoothing did (docs/rules/TF-045-resource-smoothing.md, items 7 and
/// 9).
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SmoothingEntry {
    /// The sweeps that ran.
    sweeps: u32,
    /// The activities whose start smoothing moved.
    moved: usize,
    /// The sweeps stopped at the cap of 100 with moves still to make.
    capped: bool,
    /// Placing work again from the smoothed starts broke one of smoothing's
    /// guarantees (TF-045, item 9), so the time-limited dates stand.
    dropped: bool,
}

/// The most entries a summarized list keeps; the docs above say 25.
pub const SUMMARY: usize = 25;

impl Leveled {
    /// Cuts the lists to a summary: the delayed activities, and the first
    /// [`SUMMARY`] entries of each list.
    pub fn summarize(&mut self) {
        self.activities.retain(|a| a.delayed);
        self.activities.truncate(SUMMARY);
        self.overloads.truncate(SUMMARY);
        for overload in &mut self.overloads {
            overload.activities.truncate(SUMMARY);
        }
        self.calendar_warnings.truncate(SUMMARY);
        self.resource_critical_path.truncate(SUMMARY);
        self.resource_links.truncate(SUMMARY);
        self.summarized = true;
    }
}

/// One activity's leveled dates (TF-043, item 17).
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct LeveledActivity {
    code: String,
    /// Leveled start.
    start: String,
    /// Leveled finish.
    finish: String,
    /// The plain CPM late finish less the leveled finish, in work hours on
    /// the activity's calendar; negative when leveling pushed it past its
    /// late finish. Absent for finished work.
    #[serde(skip_serializing_if = "Option::is_none")]
    level_float_hours: Option<f64>,
    /// Its leveled start or finish is later than its plain CPM start or
    /// finish. Finished work is never delayed.
    delayed: bool,
    /// Its leveled late start: the latest it can start in the leveled
    /// schedule, through relationships and resource links (TF-043, item
    /// 23).
    #[serde(skip_serializing_if = "Option::is_none")]
    leveled_late_start: Option<String>,
    /// Its leveled late finish (TF-043, item 23).
    #[serde(skip_serializing_if = "Option::is_none")]
    leveled_late_finish: Option<String>,
    /// How far it can slip from its leveled dates without moving the
    /// leveled finish, through relationships and resource links, in work
    /// hours on its leveling calendar (TF-043, item 23). Absent for
    /// finished work.
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_aware_float_hours: Option<f64>,
    /// Critical after leveling (TF-043, item 25).
    leveled_critical: bool,
    /// On the resource critical path (TF-043, item 25).
    on_resource_critical_path: bool,
    /// Its plain CPM start: the remaining early start, or the early start.
    #[serde(skip)]
    plain_start: Option<DateTime>,
    /// Its plain CPM finish, as `plain_start`.
    #[serde(skip)]
    plain_finish: Option<DateTime>,
}

/// A resource link: the predecessor hands a resource on to the successor
/// (TF-043, items 22 and 24).
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct LinkEntry {
    /// The activity that hands the resource on; `PROJECT: CODE` for
    /// another project's.
    predecessor: String,
    /// The activity that takes it, named the same way.
    successor: String,
    /// The resource's ID (`rsrc_short_name`).
    resource: String,
    /// The day the hand-off was found on, `YYYY-MM-DD`.
    day: String,
    /// The work hours from the predecessor's leveled finish to the
    /// successor's leveled start, on the predecessor's leveling calendar.
    lag_hours: f64,
    /// What found it: `placement`, when the resource delayed the
    /// successor, or `float_check`, when the successor held the
    /// predecessor's float short.
    found_by: &'static str,
    /// It has no slack at the leveled dates, so it drives the successor
    /// (TF-043, item 25).
    driving: bool,
}

/// A resource over its limit on a day after leveling.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct OverloadEntry {
    /// The resource's ID (`rsrc_short_name`).
    resource: String,
    /// The day, `YYYY-MM-DD`.
    day: String,
    /// The demand that day from all work, spans included, to hundredths.
    demand: f64,
    /// The resource's limit that day (TF-043, item 10), to hundredths.
    limit: f64,
    /// Each activity using the resource that day, in activity ID order. In
    /// a summarized report, the first 25.
    activities: Vec<OverloadUseEntry>,
    /// Activities using the resource that day, listed or not.
    activities_total: usize,
}

/// One activity's part in an overload.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct OverloadUseEntry {
    /// Its Activity ID; `PROJECT: CODE` for another project's activity.
    activity: String,
    /// Its units on the resource that day, to hundredths.
    units: f64,
    /// Why leveling left it there: `in_progress`, `mandatory_date`,
    /// `milestone`, `span`, or `late_start` under time-limited leveling.
    /// Absent for work leveling placed where it fit.
    #[serde(skip_serializing_if = "Option::is_none")]
    held: Option<&'static str>,
}

/// An activity whose leveled work skips a day its own calendar works.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct WarningEntry {
    /// The activity's ID (`task_code`).
    activity: String,
    /// The resource's ID (`rsrc_short_name`).
    resource: String,
    /// The activity's calendar's name.
    activity_calendar: String,
    /// The resource's calendar's name.
    resource_calendar: String,
    /// The first such day, `YYYY-MM-DD`.
    first_day: String,
}

/// Names for what the engine reports by internal ID, from every loaded
/// project.
pub struct Names {
    activities: BTreeMap<ActivityId, (ProjectId, String)>,
    projects: BTreeMap<ProjectId, String>,
    resources: BTreeMap<ResourceId, String>,
    calendars: BTreeMap<CalendarId, String>,
}

impl Names {
    /// The names in `schedules`.
    #[must_use]
    pub fn new(schedules: &[Schedule]) -> Self {
        let mut names = Self {
            activities: BTreeMap::new(),
            projects: BTreeMap::new(),
            resources: BTreeMap::new(),
            calendars: BTreeMap::new(),
        };
        for s in schedules {
            names
                .projects
                .insert(s.project.id, s.project.short_name.clone());
            for a in s.activities.values() {
                names
                    .activities
                    .insert(a.id, (s.project.id, a.code.clone()));
            }
            for r in s.resources.values() {
                names.resources.insert(r.id, r.short_name.clone());
            }
            for c in s.calendars.values() {
                names.calendars.insert(c.id, c.name.clone());
            }
        }
        names
    }

    /// An activity's code, with its project's for another project's.
    fn activity(&self, id: ActivityId, project: ProjectId) -> String {
        match self.activities.get(&id) {
            Some((own, code)) if *own == project => code.clone(),
            Some((other, code)) => format!(
                "{}: {code}",
                self.projects.get(other).map_or("?", String::as_str)
            ),
            None => format!("task_id {}", id.0),
        }
    }

    /// `project N: ` for the project that holds an activity.
    fn project_of(&self, id: ActivityId) -> String {
        self.activities
            .get(&id)
            .map(|(project, _)| format!("project {}: ", project.0))
            .unwrap_or_default()
    }

    /// An activity's code.
    fn code(&self, id: ActivityId) -> String {
        self.activities
            .get(&id)
            .map_or_else(|| format!("task_id {}", id.0), |(_, code)| code.clone())
    }

    fn resource(&self, id: ResourceId) -> String {
        self.resources
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("rsrc_id {}", id.0))
    }

    fn calendar(&self, id: CalendarId) -> String {
        self.calendars
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("clndr_id {}", id.0))
    }
}

/// Levels the opened projects together, once, from their settled plain CPM
/// results (TF-043, item 19), and gives each one's result by project ID.
/// Only the opened projects are passed to the engine, so demand from the
/// others isn't counted.
///
/// # Errors
///
/// A link from an opened project to a loaded project that isn't opened,
/// whose dates leveling can't read without counting its demand; and a
/// leveling refusal, naming what refused it.
pub(super) fn level(
    schedules: &[Schedule],
    selected: &impl Fn(&Schedule) -> bool,
    (leveling, ignore_external): (Leveling, bool),
    settled: &Kept,
) -> Result<BTreeMap<u64, ScheduleResult>, CliError> {
    let opened: Vec<Schedule> = schedules.iter().filter(|s| selected(s)).cloned().collect();
    let names = Names::new(schedules);
    if !ignore_external {
        refuse_links_to_unopened(schedules, &opened, &names)?;
    }
    // The options the settled rounds calculated each project with.
    let options: Vec<ScheduleOptions> = opened
        .iter()
        .map(|s| {
            let mut options = s.project.options.clone();
            options.ignore_external_relationships |= ignore_external;
            options
        })
        .collect();
    let each: Vec<OpenProject<'_>> = opened
        .iter()
        .zip(&options)
        .map(|(s, options)| OpenProject {
            options,
            plain: settled.get(&s.project.id.0).map(Calculated::result),
        })
        .collect();
    let results = level_open_together(&opened, &each, leveling).map_err(|e| refused(&names, e))?;
    Ok(opened.iter().map(|s| s.project.id.0).zip(results).collect())
}

/// Refuses a link from an opened project to a loaded one that isn't
/// opened: leveling counts the demand of every project it reads dates from
/// (TF-043, item 19), so it can't read that project's stored dates and
/// leave its demand out.
fn refuse_links_to_unopened(
    schedules: &[Schedule],
    opened: &[Schedule],
    names: &Names,
) -> Result<(), CliError> {
    let is_open = |id: ProjectId| opened.iter().any(|s| s.project.id == id);
    for s in opened {
        if s.project.options.ignore_external_relationships {
            continue;
        }
        for link in s.relationships.values().filter(|r| s.is_external(r)) {
            let other = if link.predecessor_project == s.project.id {
                link.successor_project
            } else {
                link.predecessor_project
            };
            if !is_open(other) && schedules.iter().any(|l| l.project.id == other) {
                return Err(CliError::new(
                    "leveling-refused",
                    format!(
                        "project {} links to project {} ({}), which isn't opened with it; \
                         leveling can't read that project's dates without counting its demand",
                        s.project.id.0,
                        other.0,
                        names.projects.get(&other).map_or("?", String::as_str),
                    ),
                    "level every project in the file together (leave out --project), or pass \
                     --ignore-external",
                ));
            }
        }
    }
    Ok(())
}

/// What the hint says for a project leveling refused.
const HINT: &str = "check the resource's limit (max units per hour) and its calendar, or level \
                    time-limited (`--level time-limited`; `level: time_limited` over MCP), which \
                    goes over a limit once an activity reaches its late start";

fn refused(names: &Names, error: EngineError) -> CliError {
    match error {
        EngineError::NoRoom {
            activity,
            resource,
            day,
        } => CliError::new(
            "leveling-refused",
            format!(
                "{}leveling can't place activity {}: resource {} has no room for it on {day}, \
                 even with no other work that day",
                names.project_of(activity),
                names.code(activity),
                names.resource(resource),
            ),
            HINT,
        ),
        EngineError::LevelingCalendar {
            activity,
            calendar,
            resource_calendars,
        } => {
            let theirs: Vec<String> = resource_calendars
                .into_iter()
                .map(|c| names.calendar(c))
                .collect();
            CliError::new(
                "leveling-refused",
                format!(
                    "{}activity {} can't be leveled: its calendar {} and its resources' \
                     calendars ({}) share no working day",
                    names.project_of(activity),
                    names.code(activity),
                    names.calendar(calendar),
                    theirs.join(", "),
                ),
                "give the activity or its resources calendars that share a working day",
            )
        }
        other => CliError::new(
            "leveling-refused",
            format!("leveling refused the projects: {other}"),
            "check that every assigned resource has a calendar and its units can be spread, or \
             schedule without leveling",
        ),
    }
}

const fn held_name(held: Held) -> &'static str {
    match held {
        Held::InProgress => "in_progress",
        Held::MandatoryDate => "mandatory_date",
        Held::Milestone => "milestone",
        Held::Span => "span",
        Held::LateStart => "late_start",
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "display hours; minutes are far below 2^52"
)]
fn hours(minutes: totalfloat_model::Minutes) -> f64 {
    rounded(minutes.get() as f64 / 60.0)
}

/// A project's leveled result, as `schedule --json` reports it.
#[must_use]
pub fn describe(schedule: &Schedule, result: &ScheduleResult, names: &Names) -> Leveled {
    let project = schedule.project.id;
    let activities: Vec<LeveledActivity> = result
        .activities
        .iter()
        .filter_map(|(id, a)| {
            let (start, finish) = (a.leveled_start?, a.leveled_finish?);
            let finished = schedule
                .activities
                .get(id)
                .is_none_or(|a| a.status == ActivityStatus::Completed);
            let plain_start = a.values.remaining_early_start.or(a.values.early_start);
            let plain_finish = a.values.remaining_early_finish.or(a.values.early_finish);
            let later =
                |leveled: DateTime, plain: Option<DateTime>| plain.is_some_and(|p| leveled > p);
            Some(LeveledActivity {
                code: names.activity(*id, project),
                start: start.to_string(),
                finish: finish.to_string(),
                level_float_hours: a.level_float.map(hours),
                delayed: !finished && (later(start, plain_start) || later(finish, plain_finish)),
                leveled_late_start: text(a.leveled_late_start),
                leveled_late_finish: text(a.leveled_late_finish),
                resource_aware_float_hours: a.resource_aware_float.map(hours),
                leveled_critical: a.leveled_critical == Some(true),
                on_resource_critical_path: a.on_resource_critical_path == Some(true),
                plain_start,
                plain_finish,
            })
        })
        .collect();
    let report = result.leveling.clone().unwrap_or_default();
    // From start to finish: by leveled start, then Activity ID.
    let mut on_path: Vec<&LeveledActivity> = activities
        .iter()
        .filter(|a| a.on_resource_critical_path)
        .collect();
    on_path.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.code.cmp(&b.code)));
    let resource_critical_path: Vec<String> = on_path.iter().map(|a| a.code.clone()).collect();
    Leveled {
        resource_critical_path_total: resource_critical_path.len(),
        resource_critical_path,
        critical: activities.iter().filter(|a| a.leveled_critical).count(),
        resource_links_total: report.resource_links.len(),
        resource_links: report
            .resource_links
            .iter()
            .map(|l| link(l, project, names))
            .collect(),
        overloads_total: report.overloads.len(),
        calendar_warnings_total: report.warnings.len(),
        smoothing: report.smoothing.map(|s| SmoothingEntry {
            sweeps: s.sweeps,
            moved: s.moved,
            capped: s.capped,
            dropped: s.dropped,
        }),
        summarized: false,
        plain_finish: text(result.project.network_finish),
        finish: text(result.project.leveled_finish),
        delayed: activities.iter().filter(|a| a.delayed).count(),
        activities,
        overloads: report
            .overloads
            .iter()
            .map(|o| overload(o, project, names))
            .collect(),
        calendar_warnings: report
            .warnings
            .iter()
            .map(|w| warning(w, project, names))
            .collect(),
    }
}

fn link(l: &ResourceLink, project: ProjectId, names: &Names) -> LinkEntry {
    LinkEntry {
        predecessor: names.activity(l.predecessor, project),
        successor: names.activity(l.successor, project),
        resource: names.resource(l.resource),
        day: l.day.to_string(),
        lag_hours: hours(l.lag),
        found_by: match l.source {
            ResourceLinkSource::Placement => "placement",
            ResourceLinkSource::FloatCheck => "float_check",
        },
        driving: l.driving,
    }
}

fn overload(o: &Overload, project: ProjectId, names: &Names) -> OverloadEntry {
    OverloadEntry {
        resource: names.resource(o.resource),
        day: o.day.to_string(),
        demand: o.demand,
        limit: o.limit,
        activities_total: o.activities.len(),
        activities: o
            .activities
            .iter()
            .map(|u| OverloadUseEntry {
                activity: names.activity(u.activity, project),
                units: u.units,
                held: u.held.map(held_name),
            })
            .collect(),
    }
}

fn warning(w: &CalendarWarning, project: ProjectId, names: &Names) -> WarningEntry {
    WarningEntry {
        activity: names.activity(w.activity, project),
        resource: names.resource(w.resource),
        activity_calendar: names.calendar(w.activity_calendar),
        resource_calendar: names.calendar(w.resource_calendar),
        first_day: w.first_day.to_string(),
    }
}

/// How `held` reads in the human summary.
fn held_text(held: &str) -> &str {
    match held {
        "in_progress" => "in progress",
        "mandatory_date" => "mandatory date",
        "late_start" => "late start reached",
        other => other,
    }
}

/// How many activities of the resource critical path the human summary
/// names.
const PATH_SHOWN: usize = 10;

/// The resource critical path, its first ten activities and the driving
/// resource links on it, and how many activities are critical after
/// leveling (TF-043, item 25).
fn path_lines(lines: &mut Vec<String>, leveled: &Leveled) {
    let path = &leveled.resource_critical_path;
    let listed = path
        .iter()
        .take(PATH_SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let shown = match leveled.resource_critical_path_total {
        0 => "none".to_owned(),
        total if total > PATH_SHOWN => format!("{listed} and {} more", total - PATH_SHOWN),
        _ => listed,
    };
    let on_path = leveled
        .resource_links
        .iter()
        .filter(|l| l.driving && path.contains(&l.successor))
        .count();
    lines.push(format!(
        "  resource critical path: {shown} ({})",
        counted(on_path, "resource link", "resource links")
    ));
    lines.push(format!(
        "  critical after leveling: {}",
        counted(leveled.critical, "activity", "activities")
    ));
}

/// The human summary of a project's leveled result.
pub fn human(lines: &mut Vec<String>, leveling: &str, leveled: &Leveled) {
    lines.push(format!(
        "  leveled ({leveling}): finish {}, plain CPM finish {}",
        leveled.finish.as_deref().unwrap_or("none"),
        leveled.plain_finish.as_deref().unwrap_or("none"),
    ));
    path_lines(lines, leveled);
    if let Some(s) = &leveled.smoothing {
        let ended = if s.dropped {
            "; dropped, since placing work again broke one of its guarantees, so the time-limited dates stand"
        } else if s.capped {
            "; stopped at 100 sweeps"
        } else {
            ""
        };
        lines.push(format!(
            "  smoothing: {} moved in {}{ended}",
            counted(s.moved, "activity", "activities"),
            counted(s.sweeps, "sweep", "sweeps"),
        ));
    }
    lines.push(format!(
        "  delayed by leveling: {}",
        counted(leveled.delayed, "activity", "activities")
    ));
    for a in leveled
        .activities
        .iter()
        .filter(|a| a.delayed)
        .take(MAX_SHOWN)
    {
        let (field, from, to) = if a.plain_start.is_some_and(|p| p.to_string() != a.start) {
            ("start", a.plain_start, &a.start)
        } else {
            ("finish", a.plain_finish, &a.finish)
        };
        lines.push(format!(
            "    {} {field}: {} to {to}",
            a.code,
            text(from).as_deref().unwrap_or("none"),
        ));
    }
    if leveled.delayed > MAX_SHOWN {
        lines.push(format!("    and {} more", leveled.delayed - MAX_SHOWN));
    }
    if leveled.overloads.is_empty() {
        lines.push("  over a limit after leveling: none".to_owned());
    } else {
        lines.push(format!(
            "  over a limit after leveling: {}",
            counted(leveled.overloads.len(), "resource-day", "resource-days")
        ));
        for o in leveled.overloads.iter().take(MAX_SHOWN) {
            let uses: Vec<String> = o
                .activities
                .iter()
                .map(|u| match u.held {
                    Some(held) => format!("{} {} ({})", u.activity, u.units, held_text(held)),
                    None => format!("{} {}", u.activity, u.units),
                })
                .collect();
            lines.push(format!(
                "    {} {}: {} units, limit {}; {}",
                o.resource,
                o.day,
                o.demand,
                o.limit,
                uses.join(", ")
            ));
        }
        if leveled.overloads.len() > MAX_SHOWN {
            lines.push(format!(
                "    and {} more",
                leveled.overloads.len() - MAX_SHOWN
            ));
        }
    }
    if !leveled.calendar_warnings.is_empty() {
        lines.push(format!(
            "  calendar warnings: {}",
            leveled.calendar_warnings.len()
        ));
        for w in leveled.calendar_warnings.iter().take(MAX_SHOWN) {
            lines.push(format!(
                "    {}: from {}, skips days {}'s calendar {} doesn't work and its calendar {} does",
                w.activity, w.first_day, w.resource, w.resource_calendar, w.activity_calendar
            ));
        }
        if leveled.calendar_warnings.len() > MAX_SHOWN {
            lines.push(format!(
                "    and {} more",
                leveled.calendar_warnings.len() - MAX_SHOWN
            ));
        }
    }
}
