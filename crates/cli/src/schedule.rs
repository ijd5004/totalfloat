//! `totalfloat schedule`: calculate and write results back into
//! the fields P6 stores them in, changing nothing else (ARCHITECTURE.md, Lossless round trips).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use totalfloat_calendar::{CalendarError, WorkCalendar};
use totalfloat_engine::{
    ActivityResult, Calculated, DateField, DateProvenance, EngineError, ScheduleResult,
    schedule_open_together, schedule_reusing,
};
use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, CalendarId, DateTime, FloatPathMode,
    LagCalendar, Leveling, Minutes, ProjectId, Relationship, RelationshipId, Schedule,
    StoredResults,
};
use totalfloat_xer::{RawXer, mapping::Diagnostics, patch_all};

use crate::error::{CliError, exit, parse_date};
use crate::loaded::Loaded;
use crate::output::{
    counted, create_new_text, permissions_of, print_line, refuse_existing, rounded, write_new,
};

mod leveled;
pub use leveled::{LevelArg, Leveled, name as leveling_name};

/// What one run changes for itself. The file's own options stay as they are.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    /// Ignore relationships to and from other projects (TF-030).
    pub ignore_external: bool,
    /// Float paths asked for (docs/rules/TF-002-multiple-float-paths.md).
    pub float_paths: Option<FloatPathAsk>,
    /// Resource leveling, beside the plain CPM result
    /// (docs/rules/TF-043-resource-leveling.md). Files keep the plain dates.
    pub leveling: Leveling,
}

/// Float paths asked for one run: `--float-paths`, `--float-path-to` and
/// `--float-paths-by`.
#[derive(Debug, Clone)]
pub struct FloatPathAsk {
    /// At most this many paths, 1 or more.
    pub paths: u32,
    /// The Activity ID the paths end at; default is the file's own end.
    pub to: Option<String>,
    /// Number them by total or free float; default is the file's own.
    pub by: Option<FloatPathMode>,
}

/// `totalfloat.schedule/1`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Report {
    #[schemars(extend("const" = "totalfloat.schedule/1"))]
    schema: &'static str,
    file: String,
    /// The file written with `-o`, which holds the plain CPM dates.
    output: Option<String>,
    /// Relationships to and from other projects were ignored (`--ignore-external`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    ignore_external: bool,
    /// The leveling asked for (`--level`): `resource_limited` or
    /// `time_limited` (docs/rules/TF-043-resource-leveling.md). Absent when
    /// leveling didn't run.
    #[serde(skip_serializing_if = "Option::is_none")]
    leveling: Option<&'static str>,
    /// `PROJECT` rows that couldn't be mapped, which nothing here calculated.
    skipped_projects: usize,
    /// Relationships whose lag the file holds as a fraction of a minute, each
    /// read as the nearest whole minute (TF-012 item 4): the first 20, one
    /// line each with the row, the relationship, the lag as written and the
    /// minutes used. Absent when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rounded_lags: Vec<String>,
    /// Lags read as the nearest minute, listed or not. Absent when there are
    /// none.
    #[serde(skip_serializing_if = "is_zero")]
    rounded_lags_total: usize,
    projects: Vec<ScheduledProject>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
const fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Report {
    /// Cuts each project's leveled lists to a summary
    /// ([`Leveled::summarize`]), as the MCP schedule tool gives them.
    pub fn summarize_leveling(&mut self) {
        for project in &mut self.projects {
            if let Some(leveled) = &mut project.leveled {
                leveled.summarize();
            }
        }
    }
}

/// A project calculated, with its leveled result when leveling ran.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ScheduledProject {
    #[serde(flatten)]
    report: ProjectReport,
    /// Leveled dates, level float, the leveled finish, and the overload report
    /// (docs/rules/TF-043-resource-leveling.md). Absent when leveling didn't run.
    #[serde(skip_serializing_if = "Option::is_none")]
    leveled: Option<Leveled>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ProjectReport {
    id: u64,
    code: String,
    data_date: Option<String>,
    scheduled_finish: Option<String>,
    previous_finish: Option<String>,
    /// The latest early finish saved on unfinished work. It can disagree with
    /// `previous_finish`, which is one project-level field.
    activity_finish: Option<String>,
    activities: usize,
    critical: usize,
    /// Activities with at least one stored result that changed.
    changed_activities: usize,
    /// Unfinished activities whose early or late dates or total float changed.
    changed_dates_or_float: usize,
    changes: Changes,
}

/// What changed. Counts are complete and lists keep [`MAX_LISTED`] items.
#[derive(Debug, Serialize, schemars::JsonSchema)]
struct Changes {
    /// Activities changed on each stored result.
    by_field: BTreeMap<&'static str, usize>,
    /// Where differences begin: changed early dates with no changed
    /// predecessor, or changed late dates or float with no changed successor.
    starts_at: Vec<String>,
    starts_at_total: usize,
    /// Unfinished activities changed on dates or float, with those fields,
    /// `starts_at` first.
    activities: Vec<ActivityChange>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct ActivityChange {
    code: String,
    name: String,
    fields: Vec<FieldChange>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
struct FieldChange {
    field: &'static str,
    from: Option<String>,
    to: Option<String>,
}

const MAX_LISTED: usize = 25;

/// Where differences begin, as the summary shows them.
const MAX_SHOWN: usize = 10;

const EARLY_FIELDS: [&str; 2] = ["early_start", "early_finish"];
const LATE_FIELDS: [&str; 3] = ["late_start", "late_finish", "total_float"];

fn text(date: Option<DateTime>) -> Option<String> {
    date.map(|date| date.to_string())
}

/// Takes what the engine calculated and keeps the rest: P6 stores fields the
/// engine doesn't set, such as total float on finished work. `replace` takes
/// everything, because moving the data date makes kept values stale. With float
/// paths on, an activity off every path has no path.
fn merge(
    stored: &StoredResults,
    new: &StoredResults,
    replace: bool,
    paths_on: bool,
) -> StoredResults {
    if replace {
        return new.clone();
    }
    let StoredResults {
        early_start,
        early_finish,
        late_start,
        late_finish,
        remaining_early_start,
        remaining_early_finish,
        remaining_late_start,
        remaining_late_finish,
        total_float,
        free_float,
        on_longest_path,
        float_path,
        float_path_order,
    } = new.clone();
    StoredResults {
        early_start: early_start.or(stored.early_start),
        early_finish: early_finish.or(stored.early_finish),
        late_start: late_start.or(stored.late_start),
        late_finish: late_finish.or(stored.late_finish),
        remaining_early_start: remaining_early_start.or(stored.remaining_early_start),
        remaining_early_finish: remaining_early_finish.or(stored.remaining_early_finish),
        remaining_late_start: remaining_late_start.or(stored.remaining_late_start),
        remaining_late_finish: remaining_late_finish.or(stored.remaining_late_finish),
        total_float: total_float.or(stored.total_float),
        free_float: free_float.or(stored.free_float),
        on_longest_path: on_longest_path.or(stored.on_longest_path),
        float_path: if paths_on {
            float_path
        } else {
            float_path.or(stored.float_path)
        },
        float_path_order: if paths_on {
            float_path_order
        } else {
            float_path_order.or(stored.float_path_order)
        },
    }
}

type KeepStored = fn(&mut StoredResults, &StoredResults);

/// The columns results go in. An older export may lack some, and P6 wrote
/// nothing there, so the value isn't kept for that file.
const RESULT_COLUMNS: [(&str, KeepStored); 13] = [
    ("early_start_date", |n, o| n.early_start = o.early_start),
    ("early_end_date", |n, o| n.early_finish = o.early_finish),
    ("late_start_date", |n, o| n.late_start = o.late_start),
    ("late_end_date", |n, o| n.late_finish = o.late_finish),
    ("restart_date", |n, o| {
        n.remaining_early_start = o.remaining_early_start;
    }),
    ("reend_date", |n, o| {
        n.remaining_early_finish = o.remaining_early_finish;
    }),
    ("rem_late_start_date", |n, o| {
        n.remaining_late_start = o.remaining_late_start;
    }),
    ("rem_late_end_date", |n, o| {
        n.remaining_late_finish = o.remaining_late_finish;
    }),
    ("total_float_hr_cnt", |n, o| n.total_float = o.total_float),
    ("free_float_hr_cnt", |n, o| n.free_float = o.free_float),
    ("driving_path_flag", |n, o| {
        n.on_longest_path = o.on_longest_path;
    }),
    ("float_path", |n, o| n.float_path = o.float_path),
    ("float_path_order", |n, o| {
        n.float_path_order = o.float_path_order;
    }),
];

/// Puts a project's results in place. Work not started that moves takes planned
/// dates from its remaining early dates, as files in the corpus hold them.
/// Writes results into `schedule` and says whether anything changed.
fn apply(schedule: &mut Schedule, result: &ScheduleResult, replace: bool, absent: &[&str]) -> bool {
    let paths_on = schedule.project.options.float_paths.enabled;
    let mut changed = false;
    for (id, activity) in &mut schedule.activities {
        let Some(new) = result.activities.get(id) else {
            continue;
        };
        let mut merged = merge(&activity.stored, &new.values, replace, paths_on);
        for (column, keep) in RESULT_COLUMNS {
            if absent.contains(&column) {
                keep(&mut merged, &activity.stored);
            }
        }
        let moved = merged != activity.stored;
        changed |= moved;
        activity.stored = merged;
        if moved && activity.status == ActivityStatus::NotStarted {
            activity.planned_start = activity.stored.remaining_early_start;
            activity.planned_finish = activity.stored.remaining_early_finish;
        }
    }
    if result.project.scheduled_finish.is_some() {
        changed |= schedule.project.stored.scheduled_finish != result.project.scheduled_finish;
        schedule.project.stored.scheduled_finish = result.project.scheduled_finish;
    }
    changed
}

/// A result an activity stores: its name, whether two activities hold
/// different values for it, and its value as text.
type ResultField = (
    &'static str,
    fn(&Activity, &Activity) -> bool,
    fn(&Activity) -> Option<String>,
);

#[allow(
    clippy::cast_precision_loss,
    reason = "display hours; minutes are far below 2^52"
)]
fn span_text(span: Option<Minutes>) -> Option<String> {
    span.map(|span| format!("{}h", rounded(span.get() as f64 / 60.0)))
}

/// Every result an activity stores, so any two can be compared and shown.
/// Equal values always read the same, so only fields that differ are written
/// out to compare.
const RESULT_FIELDS: [ResultField; 15] = [
    (
        "early_start",
        |b, a| b.stored.early_start != a.stored.early_start,
        |a| text(a.stored.early_start),
    ),
    (
        "early_finish",
        |b, a| b.stored.early_finish != a.stored.early_finish,
        |a| text(a.stored.early_finish),
    ),
    (
        "late_start",
        |b, a| b.stored.late_start != a.stored.late_start,
        |a| text(a.stored.late_start),
    ),
    (
        "late_finish",
        |b, a| b.stored.late_finish != a.stored.late_finish,
        |a| text(a.stored.late_finish),
    ),
    (
        "total_float",
        |b, a| b.stored.total_float != a.stored.total_float,
        |a| span_text(a.stored.total_float),
    ),
    (
        "free_float",
        |b, a| b.stored.free_float != a.stored.free_float,
        |a| span_text(a.stored.free_float),
    ),
    (
        "remaining_early_start",
        |b, a| b.stored.remaining_early_start != a.stored.remaining_early_start,
        |a| text(a.stored.remaining_early_start),
    ),
    (
        "remaining_early_finish",
        |b, a| b.stored.remaining_early_finish != a.stored.remaining_early_finish,
        |a| text(a.stored.remaining_early_finish),
    ),
    (
        "remaining_late_start",
        |b, a| b.stored.remaining_late_start != a.stored.remaining_late_start,
        |a| text(a.stored.remaining_late_start),
    ),
    (
        "remaining_late_finish",
        |b, a| b.stored.remaining_late_finish != a.stored.remaining_late_finish,
        |a| text(a.stored.remaining_late_finish),
    ),
    (
        "longest_path",
        |b, a| b.stored.on_longest_path != a.stored.on_longest_path,
        |a| a.stored.on_longest_path.map(|v| v.to_string()),
    ),
    (
        "float_path",
        |b, a| b.stored.float_path != a.stored.float_path,
        |a| a.stored.float_path.map(|v| v.to_string()),
    ),
    (
        "float_path_order",
        |b, a| b.stored.float_path_order != a.stored.float_path_order,
        |a| a.stored.float_path_order.map(|v| v.to_string()),
    ),
    (
        "planned_start",
        |b, a| b.planned_start != a.planned_start,
        |a| text(a.planned_start),
    ),
    (
        "planned_finish",
        |b, a| b.planned_finish != a.planned_finish,
        |a| text(a.planned_finish),
    ),
];

/// The stored results that differ between two activities, a bit for each in
/// [`RESULT_FIELDS`] order. Values that differ always read differently: dates
/// are written exactly, and float in hundredths of an hour, finer than its
/// whole minutes. So the bits say which fields change without writing any
/// out.
fn differing(before: &Activity, after: &Activity) -> u16 {
    RESULT_FIELDS
        .iter()
        .enumerate()
        .filter(|(_, (_, differs, _))| differs(before, after))
        .fold(0, |mask, (at, _)| mask | 1 << at)
}

/// The bits [`differing`] gives `fields`.
fn mask_of(fields: &[&str]) -> u16 {
    RESULT_FIELDS
        .iter()
        .enumerate()
        .filter(|(_, (field, _, _))| fields.contains(field))
        .fold(0, |mask, (at, _)| mask | 1 << at)
}

/// The fields in `mask`, written out.
fn field_changes(before: &Activity, after: &Activity, mask: u16) -> Vec<FieldChange> {
    RESULT_FIELDS
        .iter()
        .enumerate()
        .filter(|(at, _)| mask & 1 << at != 0)
        .map(|(_, (field, _, text))| (*field, text(before), text(after)))
        .filter(|(_, from, to)| from != to)
        .map(|(field, from, to)| FieldChange { field, from, to })
        .collect()
}

/// Changed activities that nothing changed led to: the first in logic to differ
/// on early dates, and the last to differ on late dates.
fn origins(
    schedule: &Schedule,
    early: &BTreeSet<ActivityId>,
    late: &BTreeSet<ActivityId>,
) -> (BTreeSet<ActivityId>, BTreeSet<ActivityId>) {
    let (mut first, mut last) = (early.clone(), late.clone());
    for link in schedule.relationships.values() {
        if early.contains(&link.predecessor) {
            first.remove(&link.successor);
        }
        if late.contains(&link.successor) {
            last.remove(&link.predecessor);
        }
    }
    (first, last)
}

fn changes(before: &Schedule, after: &Schedule) -> (Changes, usize) {
    // Each changed activity, as it was, and the fields that changed.
    let found: Vec<(&Activity, &Activity, u16)> = after
        .activities
        .iter()
        .filter_map(|(id, a)| {
            let was = before.activities.get(id).filter(|was| *was != a)?;
            let fields = differing(was, a);
            (fields != 0).then_some((a, was, fields))
        })
        .collect();
    let on = |fields: &[&str]| -> BTreeSet<ActivityId> {
        let mask = mask_of(fields);
        found
            .iter()
            .filter(|(_, _, changed)| changed & mask != 0)
            .map(|(a, _, _)| a.id)
            .collect()
    };
    // Finished work follows the data date (TF-020), so it isn't news. Spans are
    // measured from other activities, so they start nothing: they only follow.
    let open = |ids: &BTreeSet<ActivityId>, spans: bool| -> BTreeSet<ActivityId> {
        let keep = |id: &&ActivityId| {
            let a = &after.activities[id];
            a.status != ActivityStatus::Completed && (spans || !a.activity_type.is_span())
        };
        ids.iter().filter(keep).copied().collect()
    };
    let (early, late) = (on(&EARLY_FIELDS), on(&LATE_FIELDS));
    let (early_starts, late_starts) = origins(before, &open(&early, false), &open(&late, false));
    let starts: BTreeSet<ActivityId> = early_starts.union(&late_starts).copied().collect();
    let (early, late) = (open(&early, true), open(&late, true));
    let mut by_field = BTreeMap::new();
    for (_, _, changed) in &found {
        for (at, (field, _, _)) in RESULT_FIELDS.iter().enumerate() {
            if changed & 1 << at != 0 {
                *by_field.entry(*field).or_default() += 1;
            }
        }
    }
    let shown = mask_of(&EARLY_FIELDS) | mask_of(&LATE_FIELDS);
    let mut listed: Vec<_> = found
        .into_iter()
        .filter(|(a, _, _)| early.contains(&a.id) || late.contains(&a.id))
        .collect();
    let total = listed.len();
    listed.sort_by_key(|(a, _, _)| (!starts.contains(&a.id), a.stored.early_start, a.id));
    let starts_at: Vec<String> = listed
        .iter()
        .filter(|(a, _, _)| starts.contains(&a.id))
        .take(MAX_LISTED)
        .map(|(a, _, _)| a.code.clone())
        .collect();
    // Only the activities listed are written out.
    let activities = listed
        .into_iter()
        .take(MAX_LISTED)
        .map(|(a, was, changed)| {
            let mut fields = field_changes(was, a, changed & shown);
            // The field shown first is the one that makes this a starting place.
            if late_starts.contains(&a.id) && !early_starts.contains(&a.id) {
                fields.sort_by_key(|c| EARLY_FIELDS.contains(&c.field));
            }
            ActivityChange {
                code: a.code.clone(),
                name: a.name.clone(),
                fields,
            }
        })
        .collect();
    let changes = Changes {
        by_field,
        starts_at,
        starts_at_total: starts.len(),
        activities,
    };
    (changes, total)
}

fn describe(before: &Schedule, after: &Schedule, result: &ScheduleResult) -> ProjectReport {
    let any_result = after
        .activities
        .iter()
        .filter(|(id, a)| before.activities.get(id).is_none_or(|b| a != &b))
        .count();
    let (changes, dates_or_float) = changes(before, after);
    // As the engine takes the project finish: spans count only if nothing else does.
    let finish_of = |spans: bool| {
        before
            .activities
            .values()
            .filter(|a| a.status != ActivityStatus::Completed && a.activity_type.is_span() == spans)
            .filter_map(|a| a.stored.early_finish)
            .max()
    };
    let activity_finish = finish_of(false).or_else(|| finish_of(true));
    let critical = result
        .activities
        .values()
        .filter(|a| a.critical == Some(true))
        .count();
    ProjectReport {
        id: before.project.id.0,
        code: before.project.short_name.clone(),
        data_date: text(after.project.data_date),
        scheduled_finish: text(after.project.stored.scheduled_finish),
        previous_finish: text(before.project.stored.scheduled_finish),
        activity_finish: text(activity_finish),
        activities: before.activities.len(),
        critical,
        changed_activities: any_result,
        changed_dates_or_float: dates_or_float,
        changes,
    }
}

/// A project that couldn't be calculated or written, in a file of
/// `projects` projects. The hint names the way on: `--ignore-external` when
/// the project links to one the file doesn't hold (`external`), and
/// `--project` when the file has others to schedule.
fn refused(
    project: u64,
    error: impl std::fmt::Display,
    (projects, external): (usize, bool),
) -> CliError {
    let hint = if external {
        "nothing was changed; --ignore-external, or `ignore_external` over MCP, calculates each \
         project on its own logic, without its links to other projects"
    } else if projects > 1 {
        "nothing was changed; --project, or `project` over MCP, schedules one of the file's other projects"
    } else {
        "nothing was changed"
    };
    CliError::new(
        "schedule-refused",
        format!("project {project}: {error}"),
        hint,
    )
}

/// Passes before results across projects count as unsettled.
const MAX_PASSES: usize = 64;

/// A loop through relationships among the open projects that passes through
/// more than one of them, as `PROJECT: ACTIVITY` labels with the first again at
/// the end. A loop within one project is the engine's to report.
fn loop_across(schedules: &[Schedule], open: &[ProjectId]) -> Option<Vec<String>> {
    let mut activities: BTreeMap<ActivityId, (&Schedule, &Activity)> = BTreeMap::new();
    for s in schedules.iter().filter(|s| open.contains(&s.project.id)) {
        // A span takes no part in the passes, so a link to one can't make a loop.
        for a in s.activities.values().filter(|a| !a.activity_type.is_span()) {
            activities.insert(a.id, (s, a));
        }
    }
    let mut successors: BTreeMap<ActivityId, BTreeSet<ActivityId>> = BTreeMap::new();
    for s in schedules.iter().filter(|s| open.contains(&s.project.id)) {
        for r in s.relationships.values() {
            if activities.contains_key(&r.predecessor) && activities.contains_key(&r.successor) {
                successors
                    .entry(r.predecessor)
                    .or_default()
                    .insert(r.successor);
            }
        }
    }
    // Depth first without recursion: 1 on the current path, 2 done.
    let mut state: BTreeMap<ActivityId, u8> = BTreeMap::new();
    let empty = BTreeSet::new();
    for &root in activities.keys() {
        if state.contains_key(&root) {
            continue;
        }
        state.insert(root, 1);
        let mut stack = vec![(root, successors.get(&root).unwrap_or(&empty).iter())];
        while let Some((node, next)) = stack.last_mut() {
            let node = *node;
            let Some(&succ) = next.next() else {
                state.insert(node, 2);
                stack.pop();
                continue;
            };
            match state.get(&succ) {
                Some(1) => {
                    let mut ids: Vec<ActivityId> = stack
                        .iter()
                        .map(|(n, _)| *n)
                        .skip_while(|n| *n != succ)
                        .collect();
                    ids.push(succ);
                    let projects: BTreeSet<_> =
                        ids.iter().map(|id| activities[id].0.project.id).collect();
                    if projects.len() < 2 {
                        // The engine names a loop within one project.
                        continue;
                    }
                    return Some(
                        ids.iter()
                            .map(|id| {
                                let (s, a) = activities[id];
                                format!("{}: {}", s.project.short_name, a.code)
                            })
                            .collect(),
                    );
                }
                Some(_) => {}
                None => {
                    state.insert(succ, 1);
                    stack.push((succ, successors.get(&succ).unwrap_or(&empty).iter()));
                }
            }
        }
    }
    None
}

/// Gives linked activities that have no stored dates a first set, from a run
/// of their project on its own logic, so the projects they link to can read
/// them. The passes that follow replace every one: in a network without loops
/// the results don't depend on where they start. A project that can't be
/// calculated on its own is left for the passes to report.
fn seed(schedules: &mut [Schedule], open: &[ProjectId], absent: &[&str]) {
    let linked: BTreeSet<ActivityId> = schedules
        .iter()
        .flat_map(|s| {
            s.relationships
                .values()
                .filter(|r| s.is_external(r))
                .flat_map(|r| [r.predecessor, r.successor])
        })
        .collect();
    for index in 0..schedules.len() {
        let s = &schedules[index];
        let undated = s.activities.values().any(|a| {
            linked.contains(&a.id)
                && (a.stored.early_finish.is_none() || a.stored.late_finish.is_none())
        });
        if !open.contains(&s.project.id) || !undated {
            continue;
        }
        let mut options = s.project.options.clone();
        options.ignore_external_relationships = true;
        if let Ok(result) = schedule_open_together(s, &options, schedules, None) {
            apply(&mut schedules[index], &result, false, absent);
        }
    }
}

impl ProjectReport {
    /// Critical activities after calculating.
    #[must_use]
    pub const fn critical(&self) -> usize {
        self.critical
    }

    /// The project's `proj_id`.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// `Project CODE (id)`.
    #[must_use]
    pub fn heading(&self) -> String {
        format!("Project {} ({})", self.code, self.id)
    }

    /// `finish: DATE (was DATE)`.
    #[must_use]
    pub fn finish_line(&self) -> String {
        format!(
            "finish: {} (was {})",
            self.scheduled_finish.as_deref().unwrap_or("none"),
            self.previous_finish.as_deref().unwrap_or("none")
        )
    }
}

struct Run {
    edited: Vec<Schedule>,
    /// Each project's calculation, by project ID.
    kept: Kept,
    reports: Vec<ProjectReport>,
    skipped: usize,
    /// Relationships that drive their successor, in the projects calculated.
    driving: BTreeSet<RelationshipId>,
    /// Activities the engine found critical.
    critical: BTreeSet<ActivityId>,
    /// Activities on the engine's longest path.
    longest: BTreeSet<ActivityId>,
    /// Each project's leveled result, by project ID, when leveling ran.
    leveled: BTreeMap<u64, ScheduleResult>,
}

/// What the engine found across the projects calculated.
#[derive(Default)]
struct Findings {
    /// The links that drive their successor.
    driving: BTreeSet<RelationshipId>,
    /// The activities that are critical.
    critical: BTreeSet<ActivityId>,
    /// The activities on the longest path, whether or not the file has a
    /// column to keep the flag in.
    longest: BTreeSet<ActivityId>,
}

/// What the engine found across the projects calculated.
fn findings(results: &Kept, schedules: &[Schedule]) -> Findings {
    let mut found = Findings::default();
    for schedule in schedules {
        let Some(result) = results.get(&schedule.project.id.0).map(Calculated::result) else {
            continue;
        };
        for (id, activity) in &result.activities {
            found.driving.extend(driving_into(schedule, activity));
            if activity.critical == Some(true) {
                found.critical.insert(*id);
            }
            if activity.values.on_longest_path == Some(true) {
                found.longest.insert(*id);
            }
        }
    }
    found
}

/// The links that drive an activity's early dates: the engine's, which are its
/// own project's links with no slack, and a link from another project that set
/// one of them. The engine weighs slack only within its project, so a tie
/// between links from another project lists the one that won. A link within
/// the project is left to the engine: one that set a date before a move to
/// working time can still have slack (TF-026).
fn driving_into(schedule: &Schedule, activity: &ActivityResult) -> Vec<RelationshipId> {
    let forward = [
        DateField::EarlyStart,
        DateField::EarlyFinish,
        DateField::RemainingEarlyStart,
        DateField::RemainingEarlyFinish,
    ];
    let mut links = activity.driving_relationships.clone();
    for field in forward {
        let mut cause = activity.provenance.get(&field);
        // A date moved to working time keeps what set it underneath.
        while let Some(DateProvenance::CalendarAdjustment { cause: inner, .. }) = cause {
            cause = Some(inner);
        }
        if let Some(DateProvenance::Relationship { relationship, .. }) = cause
            && schedule
                .relationships
                .get(relationship)
                .is_some_and(|link| schedule.is_external(link))
        {
            links.push(*relationship);
        }
    }
    links
}

/// Turns float paths on in the selected projects for this run, as asked.
/// The end activity is looked up by Activity ID in each; a project that
/// doesn't hold it keeps its own end, and none holding it is refused.
fn ask_for_paths(
    schedules: &mut [Schedule],
    selected: &impl Fn(&Schedule) -> bool,
    ask: &FloatPathAsk,
) -> Result<(), CliError> {
    if ask.paths == 0 {
        return Err(CliError::new(
            "bad-float-paths",
            "float paths need at least 1 path",
            "ask for 1 or more paths, such as 3",
        ));
    }
    let mut ended = false;
    for schedule in schedules.iter_mut().filter(|s| selected(s)) {
        let end = match &ask.to {
            None => None,
            Some(code) => {
                // Only the project that holds the end activity is asked.
                let Some(activity) = schedule.activities.values().find(|a| a.code == *code) else {
                    continue;
                };
                if activity.status == ActivityStatus::Completed
                    || matches!(
                        activity.activity_type,
                        ActivityType::LevelOfEffort | ActivityType::WbsSummary
                    )
                {
                    return Err(CliError::new(
                        "bad-float-path-end",
                        format!(
                            "float paths can't end at {code}: it's finished, a level of effort or a WBS summary"
                        ),
                        "give an unfinished task or milestone, as `query` lists them",
                    ));
                }
                Some(activity.id)
            }
        };
        let options = &mut schedule.project.options.float_paths;
        options.enabled = true;
        options.max_paths = Some(ask.paths);
        if let Some(by) = ask.by {
            options.mode = by;
        }
        if let Some(end) = end {
            options.end_activity = Some(end);
            ended = true;
        }
    }
    match &ask.to {
        Some(code) if !ended => Err(CliError::new(
            "no-such-activity",
            format!("no project calculated here has activity {code}"),
            "give the Activity ID the paths end at, as `query` lists them",
        )),
        _ => Ok(()),
    }
}

/// Each project's calculation, by project ID, kept so the next calculation
/// of the same project can take from it what an edit doesn't reach.
pub type Kept = BTreeMap<u64, Calculated>;

/// A file as read, its schedules, and what mapping it found: a [`Loaded`]'s
/// parts, which a dry run's edited schedules can stand in for.
type Parts<'a> = (&'a RawXer, &'a [Schedule], &'a Diagnostics);

/// Selected projects are scheduled together: each reads the others' latest
/// results, until a pass changes nothing. Fails before anything is written if a
/// selected project can't be calculated. Relationships to and from other
/// projects are ignored when `ignore_external` is set (TF-030): each project is calculated on its own logic
/// only. Each calculation takes what it can from `previous`.
fn calculate_with(
    file: Parts<'_>,
    reach: (Option<u64>, Option<DateTime>),
    overrides: &Overrides,
    previous: Option<&Kept>,
) -> Result<Run, CliError> {
    calculate(file, reach, overrides, previous, true)
}

/// [`calculate_with`], leaving out the reports and what the engine found
/// unless `reported`.
fn calculate(
    (raw, before, diagnostics): Parts<'_>,
    (project, data_date): (Option<u64>, Option<DateTime>),
    overrides: &Overrides,
    previous: Option<&Kept>,
    reported: bool,
) -> Result<Run, CliError> {
    let ignore_external = overrides.ignore_external;
    let mut schedules = before.to_vec();
    let selected = |s: &Schedule| project.is_none_or(|id| s.project.id.0 == id);
    if !schedules.iter().any(selected) {
        return Err(match project {
            Some(id) => CliError::new(
                "no-such-project",
                format!("the file has no project {id}"),
                "`inspect` lists the projects in the file",
            ),
            None => CliError::new(
                "no-projects",
                "the file has no project that can be calculated",
                "`inspect` reports what the file holds and what was left out",
            ),
        });
    }
    let table = |name: &str| raw.tables().iter().find(|t| t.name == name);
    for schedule in schedules.iter_mut().filter(|s| selected(s)) {
        crate::loaded::refuse_incomplete((raw, diagnostics), schedule)?;
        if data_date.is_some() {
            schedule.project.data_date = data_date;
        }
    }
    if let Some(ask) = &overrides.float_paths {
        ask_for_paths(&mut schedules, &selected, ask)?;
    }
    let absent: Vec<&str> = RESULT_COLUMNS
        .iter()
        .map(|(column, _)| *column)
        .filter(|column| table("TASK").is_none_or(|t| t.field_index(column).is_none()))
        .collect();
    if overrides.float_paths.is_some()
        && absent
            .iter()
            .any(|c| matches!(*c, "float_path" | "float_path_order"))
    {
        return Err(CliError::new(
            "no-float-path-columns",
            "the file's TASK table has no float_path and float_path_order columns, so float paths can't be written to it",
            "use an export that has those columns",
        ));
    }
    // Only another project's results can move a project's dates again.
    let results = settle(
        &mut schedules,
        &selected,
        (data_date.is_some(), ignore_external),
        &absent,
        previous,
    )?;
    // Leveling runs once the plain rounds have settled (TF-043, item 19).
    let leveled = if overrides.leveling == Leveling::Off {
        BTreeMap::new()
    } else {
        leveled::level(
            &schedules,
            &selected,
            (overrides.leveling, ignore_external),
            &results,
        )?
    };
    let (reports, found) = if reported {
        let reports = before
            .iter()
            .zip(&schedules)
            .filter(|(b, _)| selected(b))
            .filter_map(|(b, a)| Some(describe(b, a, results.get(&b.project.id.0)?.result())))
            .collect();
        (reports, findings(&results, &schedules))
    } else {
        (Vec::new(), Findings::default())
    };
    let Findings {
        driving,
        critical,
        longest,
    } = found;
    let edited = schedules.into_iter().filter(selected).collect();
    let skipped = diagnostics
        .omitted
        .iter()
        .filter(|row| raw.tables()[row.table].name == "PROJECT")
        .count();
    Ok(Run {
        edited,
        kept: results,
        reports,
        skipped,
        driving,
        critical,
        longest,
        leveled,
    })
}

/// Calculates the selected projects, the ones open together, until a pass
/// changes nothing, and gives each one's last result. Results replace every
/// stored value when `replace` is set, as when the data date moves. Each
/// calculation takes what it can from the project's last one, or from
/// `previous`; the engine checks what changed, so the results are a
/// full calculation's whatever it is given.
fn settle(
    schedules: &mut [Schedule],
    selected: &impl Fn(&Schedule) -> bool,
    (replace, ignore_external): (bool, bool),
    absent: &[&str],
    previous: Option<&Kept>,
) -> Result<Kept, CliError> {
    let links_out: usize = schedules
        .iter()
        .map(|s| {
            s.relationships
                .values()
                .filter(|r| s.is_external(r))
                .count()
        })
        .sum();
    // Ignored, they move nothing.
    let linked = links_out > 0 && !ignore_external;
    // The projects calculated are the ones open together (TF-031).
    let open: Vec<ProjectId> = schedules
        .iter()
        .filter(|s| selected(s))
        .map(|s| s.project.id)
        .collect();
    // Float from the opened projects' finish reads the others' finishes, so
    // those projects move each other's late dates even with no link between them.
    let float_together = open.len() > 1
        && schedules
            .iter()
            .any(|s| selected(s) && !s.project.options.float_from_project_finish);
    if linked {
        if let Some(cycle) = loop_across(schedules, &open) {
            return Err(CliError::new(
                "schedule-refused",
                format!(
                    "relationships between projects make a loop: {}",
                    cycle.join(" -> ")
                ),
                LOOP_HINT,
            ));
        }
        seed(schedules, &open, absent);
    }
    let mut results: Kept = BTreeMap::new();
    // A change crosses at least one link between projects each pass, so early
    // dates settle within a pass per link, plus one to show it. The opened
    // projects' finish then takes a pass, and late dates as many again.
    let passes = if linked || float_together {
        (2 * links_out + 3).min(MAX_PASSES)
    } else {
        1
    };
    // Each open project's own finish, from its latest result. It doesn't
    // depend on the others' finishes, so it settles with the early dates.
    let mut finishes: BTreeMap<ProjectId, DateTime> = BTreeMap::new();
    let mut moved = false;
    for _ in 0..passes {
        moved = false;
        for index in 0..schedules.len() {
            if !selected(&schedules[index]) {
                continue;
            }
            let project = schedules[index].project.id;
            let opened = finishes
                .iter()
                .filter(|(other, _)| **other != project)
                .map(|(_, finish)| *finish)
                .max();
            // Asked for this run only: the project's own options, and so the
            // file, are left as they are.
            let mut options = schedules[index].project.options.clone();
            options.ignore_external_relationships |= ignore_external;
            let prior = results
                .get(&project.0)
                .or_else(|| previous.and_then(|kept| kept.get(&project.0)));
            let calculated =
                schedule_reusing(&schedules[index], &options, (schedules, opened), prior).map_err(
                    |e| {
                        engine_refused(
                            &schedules[index],
                            (options.ignore_external_relationships, schedules),
                            e,
                        )
                    },
                )?;
            let result = calculated.result();
            if let Some(finish) = result.project.network_finish {
                moved |= finishes.insert(project, finish) != Some(finish);
            }
            moved |= apply(&mut schedules[index], result, replace, absent);
            results.insert(project.0, calculated);
        }
        if !moved {
            break;
        }
    }
    if (linked || float_together) && moved {
        return Err(CliError::new(
            "schedule-refused",
            format!("results across projects hadn't settled after {passes} passes"),
            "schedule one project at a time with --project, or `project` over MCP",
        ));
    }
    Ok(results)
}

/// [`refused`], for the engine's `error` on `schedule`, one of `schedules`.
/// A loop is named by its activities, with its own hint.
fn engine_refused(
    schedule: &Schedule,
    (ignore_external, schedules): (bool, &[Schedule]),
    error: EngineError,
) -> CliError {
    let project = schedule.project.id.0;
    if let Some(named) = loop_named(schedule, schedules, &error) {
        return CliError::new(
            "schedule-refused",
            format!("project {project}: {named}"),
            LOOP_HINT,
        );
    }
    if let (Some(named), Some(hint)) = (
        calendar_named_ignoring(schedule, ignore_external, schedules, &error),
        calendar_hint(&error),
    ) {
        return CliError::new(
            "schedule-refused",
            format!("project {project}: {named}"),
            hint,
        );
    }
    let external = error.is_external_link();
    refused(project, error, (schedules.len(), external))
}

/// What to do about a loop through relationships.
pub const LOOP_HINT: &str = "remove or reverse one of the relationships in the loop";

/// The loop the engine found in `schedule`, named by its activities' Activity
/// IDs in order with the first again at the end, an activity of another of
/// `schedules` as `PROJECT: CODE`. `None` for any other refusal: the engine
/// knows activities only by `task_id`.
#[must_use]
pub fn loop_named(
    schedule: &Schedule,
    schedules: &[Schedule],
    error: &EngineError,
) -> Option<String> {
    let EngineError::Cycle(ids) = error else {
        return None;
    };
    let label = |id: &ActivityId| {
        if let Some(a) = schedule.activities.get(id) {
            return a.code.clone();
        }
        schedules
            .iter()
            .find_map(|s| {
                let a = s.activities.get(id)?;
                Some(format!("{}: {}", s.project.short_name, a.code))
            })
            .unwrap_or_else(|| format!("task_id {}", id.0))
    };
    let names: Vec<String> = ids.iter().map(label).collect();
    Some(format!("relationships make a loop: {}", names.join(" -> ")))
}

/// The hint for the engine's `error`: [`LOOP_HINT`] for a loop, `otherwise`
/// for anything else.
#[must_use]
pub fn engine_hint<'a>(error: &EngineError, otherwise: &'a str) -> &'a str {
    if matches!(error, EngineError::Cycle(_)) {
        LOOP_HINT
    } else {
        calendar_hint(error).unwrap_or(otherwise)
    }
}

/// What to do about a calendar the engine refused (TF-013 item 9).
fn calendar_hint(error: &EngineError) -> Option<&'static str> {
    match error {
        EngineError::Calendar(CalendarError::EmptyWeek) => Some(
            "give the calendar working time in its week; working exceptions alone don't make one",
        ),
        EngineError::Calendar(CalendarError::InvalidIntervals) => {
            Some("correct the calendar's shifts, so each ends after it starts and none overlap")
        }
        _ => None,
    }
}

/// The calendars the engine compiles for `schedule` that it refuses with
/// `error`, by name, such as `calendar "Weekdays": the recurring workweek
/// contains no work`. They're picked as the engine picks them: each
/// activity's calendar ([`totalfloat_engine::activity_calendar`]); the
/// project's when lag counts on it and a relationship the engine keeps
/// needs it; and, when none of those is refused, the calendars of the
/// activities in other `schedules` it links to, found by project and
/// activity and named with their project. With the project's own options,
/// as every caller but `schedule` calculates. `None` for any other refusal:
/// the engine's error doesn't say which calendar.
#[must_use]
pub fn calendar_named(
    schedule: &Schedule,
    schedules: &[Schedule],
    error: &EngineError,
) -> Option<String> {
    let ignore_external = schedule.project.options.ignore_external_relationships;
    calendar_named_ignoring(schedule, ignore_external, schedules, error)
}

/// [`calendar_named`], with relationships to other projects ignored when
/// `ignore_external` is set, as the engine ignores them.
fn calendar_named_ignoring(
    schedule: &Schedule,
    ignore_external: bool,
    schedules: &[Schedule],
    error: &EngineError,
) -> Option<String> {
    let EngineError::Calendar(wrong) = error else {
        return None;
    };
    let broken = |s: &Schedule, id: CalendarId| {
        s.calendars
            .get(&id)
            .filter(|c| WorkCalendar::new(c).err() == Some(*wrong))
            .map(|c| c.name.clone())
    };
    let works_on = |s: &Schedule, a: &Activity| totalfloat_engine::activity_calendar(s, a).ok();
    let mut own: BTreeSet<CalendarId> = schedule
        .activities
        .values()
        .filter_map(|a| works_on(schedule, a))
        .collect();
    let kept = |r: &Relationship| !ignore_external || !schedule.is_external(r);
    if schedule.project.options.lag_calendar == LagCalendar::ProjectDefault
        && schedule.relationships.values().any(kept)
    {
        own.extend(schedule.project.default_calendar);
    }
    let mut names: Vec<String> = own
        .into_iter()
        .filter_map(|id| broken(schedule, id))
        .map(|name| format!("calendar \"{name}\""))
        .collect();
    if names.is_empty() && !ignore_external {
        for link in schedule.relationships.values() {
            let ends = [
                (link.predecessor_project, link.predecessor),
                (link.successor_project, link.successor),
            ];
            for (project, end) in ends {
                if project == schedule.project.id {
                    continue;
                }
                let Some((other, a)) = schedules
                    .iter()
                    .filter(|s| s.project.id == project)
                    .find_map(|s| Some((s, s.activities.get(&end)?)))
                else {
                    continue;
                };
                let Some(id) = works_on(other, a) else {
                    continue;
                };
                if let Some(name) = broken(other, id) {
                    let label = format!("{}: calendar \"{name}\"", other.project.short_name);
                    if !names.contains(&label) {
                        names.push(label);
                    }
                }
            }
        }
    }
    if names.is_empty() {
        return None;
    }
    Some(format!("{}: {wrong}", names.join(", ")))
}

/// The engine's `error` on `schedule`, in words: a loop by its activities'
/// Activity IDs ([`loop_named`]), a calendar by its name
/// ([`calendar_named`]), anything else as the engine says it.
#[must_use]
pub fn engine_words(schedule: &Schedule, schedules: &[Schedule], error: &EngineError) -> String {
    loop_named(schedule, schedules, error)
        .or_else(|| calendar_named(schedule, schedules, error))
        .unwrap_or_else(|| error.to_string())
}

fn differences(lines: &mut Vec<String>, changes: &Changes) {
    if changes.by_field.is_empty() {
        return;
    }
    let mut fields: Vec<_> = changes.by_field.iter().collect();
    fields.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    let fields: Vec<String> = fields
        .into_iter()
        .map(|(field, count)| format!("{field} {count}"))
        .collect();
    lines.push(format!("  changed fields: {}", fields.join(", ")));
    if changes.starts_at.is_empty() {
        return;
    }
    lines.push("  differences start at:".to_owned());
    let starts = changes
        .activities
        .iter()
        .filter(|a| changes.starts_at.contains(&a.code));
    for activity in starts.take(MAX_SHOWN) {
        if let Some(change) = activity.fields.first() {
            lines.push(format!(
                "    {} {}: {} to {}",
                activity.code,
                change.field,
                change.from.as_deref().unwrap_or("none"),
                change.to.as_deref().unwrap_or("none")
            ));
        }
    }
    if changes.starts_at_total > MAX_SHOWN {
        lines.push(format!(
            "    and {} more",
            changes.starts_at_total - MAX_SHOWN
        ));
    }
}

fn human(report: &Report) -> String {
    let mut lines = Vec::new();
    if report.ignore_external {
        lines.push(
            "Relationships to and from other projects ignored, as asked; the file keeps its own setting".to_owned(),
        );
    }
    for ScheduledProject { report: p, leveled } in &report.projects {
        lines.push(p.heading());
        lines.push(format!(
            "  data date: {}",
            p.data_date.as_deref().unwrap_or("none")
        ));
        lines.push(format!("  {}", p.finish_line()));
        if let (Some(project), Some(activities)) = (&p.previous_finish, &p.activity_finish)
            && project != activities
        {
            lines.push(format!(
                "  note: the file's project finish is {project}, but its unfinished work finishes {activities}"
            ));
        }
        lines.push(format!(
            "  activities: {}, critical: {}, changed: {}, on dates or float: {}",
            p.activities, p.critical, p.changed_activities, p.changed_dates_or_float
        ));
        differences(&mut lines, &p.changes);
        if let (Some(leveling), Some(leveled)) = (report.leveling, leveled) {
            leveled::human(&mut lines, leveling, leveled);
        }
    }
    for lag in &report.rounded_lags {
        lines.push(format!("warning: {lag}"));
    }
    if report.rounded_lags_total > report.rounded_lags.len() {
        lines.push(format!(
            "warning: and {} more lags read as the nearest minute",
            report.rounded_lags_total - report.rounded_lags.len()
        ));
    }
    if report.skipped_projects > 0 {
        lines.push(format!(
            "Skipped {} that couldn't be mapped",
            counted(report.skipped_projects, "project", "projects")
        ));
    }
    lines.push(match (&report.output, report.leveling) {
        (Some(path), Some(_)) => {
            format!("Wrote {path}, with the plain CPM dates; leveled dates aren't written to files")
        }
        (Some(path), None) => format!("Wrote {path}"),
        (None, _) => "Nothing written; pass -o to write a new file".to_owned(),
    });
    lines.join("\n")
}

/// Calculates a file that's already been read, returning it with results in
/// place when `write` is set. Without `write`, nothing goes near the patch writer.
pub fn report(
    file: &str,
    loaded: &Loaded,
    (project, data_date): (Option<u64>, Option<&str>),
    (write, overrides): (bool, &Overrides),
) -> Result<(Report, Option<RawXer>), CliError> {
    let (report, scheduled, _) = logged(
        file,
        loaded,
        (project, data_date),
        (write, false),
        overrides,
    )?;
    Ok((report, scheduled))
}

/// [`report`], and the run's log (`schedule --log`) when `log`.
///
/// # Errors
///
/// As [`report`].
pub fn logged(
    file: &str,
    loaded: &Loaded,
    (project, data_date): (Option<u64>, Option<&str>),
    (write, log): (bool, bool),
    overrides: &Overrides,
) -> Result<(Report, Option<RawXer>, Option<String>), CliError> {
    let ignore_external = overrides.ignore_external;
    let data_date = data_date.map(parse_date).transpose()?;
    let parts = (
        &loaded.raw,
        loaded.schedules.as_slice(),
        &loaded.diagnostics,
    );
    let mut run = calculate_with(parts, (project, data_date), overrides, None)?;
    let names = leveled::Names::new(&loaded.schedules);
    let mut leveled: BTreeMap<u64, Leveled> = run
        .leveled
        .iter()
        .filter_map(|(id, result)| {
            let schedule = run.edited.iter().find(|s| s.project.id.0 == *id)?;
            Some((*id, leveled::describe(schedule, result, &names)))
        })
        .collect();
    let text = log.then(|| {
        crate::schedlog::text(
            file,
            (&loaded.schedules, &run.edited),
            &run.critical,
            ignore_external,
            leveled::name(overrides.leveling).map(|name| (name, &leveled)),
        )
    });
    // The log shows the paths this run asked for; the file keeps its own.
    if overrides.float_paths.is_some() {
        for edited in &mut run.edited {
            if let Some(was) = loaded
                .schedules
                .iter()
                .find(|b| b.project.id == edited.project.id)
            {
                edited.project.options.float_paths = was.project.options.float_paths.clone();
            }
        }
    }
    let scheduled = write
        .then(|| {
            patch_all(&loaded.raw, &loaded.schedules, &run.edited)
                .map_err(|(id, e)| refused(id.0, e, (loaded.schedules.len(), false)))
        })
        .transpose()?;
    let projects = run
        .reports
        .into_iter()
        .map(|report| {
            let leveled = leveled.remove(&report.id);
            ScheduledProject { report, leveled }
        })
        .collect();
    let (rounded_lags, rounded_lags_total) =
        crate::loaded::rounded_lags(&loaded.raw, &loaded.diagnostics);
    let report = Report {
        schema: "totalfloat.schedule/1",
        file: file.to_owned(),
        output: None,
        ignore_external,
        leveling: leveled::name(overrides.leveling),
        skipped_projects: run.skipped,
        rounded_lags,
        rounded_lags_total,
        projects,
    };
    Ok((report, scheduled, text))
}

/// A calculated file. Results the engine doesn't give, such as float on finished
/// work, stay as stored, as they do in `schedule`.
pub struct Fresh {
    /// One report per project calculated.
    pub projects: Vec<ProjectReport>,
    /// Those projects with their results.
    pub schedules: Vec<Schedule>,
    /// The file with those results.
    pub raw: RawXer,
    /// Relationships that drive their successor's dates.
    pub driving: BTreeSet<RelationshipId>,
    /// Activities the engine found critical, by the project's definition.
    pub critical: BTreeSet<ActivityId>,
    /// Activities on the engine's longest path.
    pub longest: BTreeSet<ActivityId>,
    /// Each project's calculation, for the next one to take from.
    pub kept: Kept,
}

/// Calculates a file for `edit`.
pub fn fresh(
    loaded: &Loaded,
    project: Option<u64>,
    data_date: Option<DateTime>,
) -> Result<Fresh, CliError> {
    fresh_reusing(loaded, (project, data_date), None)
}

/// [`fresh`], taking what it can from `previous`, calculations of the same
/// projects.
///
/// # Errors
///
/// As [`fresh`].
pub fn fresh_reusing(
    loaded: &Loaded,
    (project, data_date): (Option<u64>, Option<DateTime>),
    previous: Option<&Kept>,
) -> Result<Fresh, CliError> {
    let file = (
        &loaded.raw,
        loaded.schedules.as_slice(),
        &loaded.diagnostics,
    );
    let run = calculate_with(file, (project, data_date), &Overrides::default(), previous)?;
    let raw = patch_all(&loaded.raw, &loaded.schedules, &run.edited)
        .map_err(|(id, e)| refused(id.0, e, (loaded.schedules.len(), false)))?;
    Ok(Fresh {
        projects: run.reports,
        schedules: run.edited,
        raw,
        driving: run.driving,
        critical: run.critical,
        longest: run.longest,
        kept: run.kept,
    })
}

/// [`fresh_reusing`] for schedules that stand for the file mapped, as
/// [`unwritten_from`] takes them: a recorded edit's edited schedules. The
/// edits and the results go into the file in one patch. `base` is what the
/// file maps to, and `edited` the edited schedules, from which a project the
/// calculation doesn't reach is written as it is.
///
/// # Errors
///
/// As [`fresh`].
pub fn fresh_from(
    file: Parts<'_>,
    (base, edited): (&[Schedule], &[Schedule]),
    reach: (Option<u64>, Option<DateTime>),
    previous: Option<&Kept>,
) -> Result<Fresh, CliError> {
    let mut run = calculate_with(file, reach, &Overrides::default(), previous)?;
    let calculated = run.edited.len();
    let unreached: Vec<Schedule> = edited
        .iter()
        .filter(|s| !run.edited.iter().any(|c| c.project.id == s.project.id))
        .cloned()
        .collect();
    run.edited.extend(unreached);
    let raw = patch_all(file.0, base, &run.edited);
    run.edited.truncate(calculated);
    Ok(Fresh {
        projects: run.reports,
        schedules: run.edited,
        raw: raw.map_err(|(id, e)| refused(id.0, e, (base.len(), false)))?,
        driving: run.driving,
        critical: run.critical,
        longest: run.longest,
        kept: run.kept,
    })
}

/// [`fresh`] without writing the results into the file, for a report that
/// won't be written: its projects' reports and calculated schedules. Where
/// writing them could fail, they're written anyway, so a dry run fails as
/// the edit itself would.
///
/// # Errors
///
/// As [`fresh`].
pub fn fresh_unwritten(
    loaded: &Loaded,
    (project, data_date): (Option<u64>, Option<DateTime>),
    previous: Option<&Kept>,
) -> Result<Unwritten, CliError> {
    unwritten_critical(loaded, (project, data_date), previous).map(|(unwritten, _)| unwritten)
}

/// [`fresh_unwritten`], with the activities the engine found critical.
fn unwritten_critical(
    loaded: &Loaded,
    (project, data_date): (Option<u64>, Option<DateTime>),
    previous: Option<&Kept>,
) -> Result<(Unwritten, BTreeSet<ActivityId>), CliError> {
    if !totalfloat_xer::patch::holds_every_project_and_activity_column(&loaded.raw) {
        let fresh = fresh_reusing(loaded, (project, data_date), previous)?;
        return Ok((
            (fresh.projects, fresh.schedules, fresh.kept),
            fresh.critical,
        ));
    }
    let file = (
        &loaded.raw,
        loaded.schedules.as_slice(),
        &loaded.diagnostics,
    );
    let run = calculate_with(file, (project, data_date), &Overrides::default(), previous)?;
    Ok(((run.reports, run.edited, run.kept), run.critical))
}

/// Each calculated project's report, its schedule calculated, and its
/// calculation.
pub type Unwritten = (Vec<ProjectReport>, Vec<Schedule>, Kept);

/// A file's projects calculated as `serve` shows the file, and the activities
/// the engine found critical, for figures that must agree with the grid
///. The results are written into the file only where writing them
/// could fail, so a file `serve` would show with its stored results fails
/// here too.
///
/// # Errors
///
/// As [`fresh`].
pub fn calculated(loaded: &Loaded) -> Result<(Vec<Schedule>, BTreeSet<ActivityId>), CliError> {
    let ((_, schedules, _), critical) = unwritten_critical(loaded, (None, None), None)?;
    Ok((schedules, critical))
}

/// [`fresh_unwritten`] for schedules that stand for the file mapped: a dry
/// run's edited schedules, which the patched file would map back to. `None`
/// where the file can't take every result, so writing them must be tried.
/// The schedules come without their reports, which [`reports_of`] gives,
/// so a caller can work them out beside other work.
///
/// # Errors
///
/// As [`fresh`].
pub fn unwritten_from(
    file: Parts<'_>,
    (project, data_date): (Option<u64>, Option<DateTime>),
    previous: Option<&Kept>,
) -> Option<Result<(Vec<Schedule>, Kept), CliError>> {
    if !totalfloat_xer::patch::holds_every_project_and_activity_column(file.0) {
        return None;
    }
    let reach = (project, data_date);
    Some(
        calculate(file, reach, &Overrides::default(), previous, false)
            .map(|run| (run.edited, run.kept)),
    )
}

/// The reports [`calculate_with`] gives for `after`, the schedules
/// [`unwritten_from`] calculated from `before`: one for each schedule in
/// `after`, in its order, against the schedule of the same project in
/// `before`.
pub fn reports_of(before: &[Schedule], after: &[Schedule], kept: &Kept) -> Vec<ProjectReport> {
    after
        .iter()
        .filter_map(|a| {
            let b = before.iter().find(|b| b.project.id == a.project.id)?;
            Some(describe(b, a, kept.get(&b.project.id.0)?.result()))
        })
        .collect()
}

/// Projects calculated and leveled together: each project's schedule with
/// its plain CPM results in place, and its leveled result by project ID.
pub type LeveledRun = (Vec<Schedule>, BTreeMap<u64, ScheduleResult>);

/// The selected projects, `project` or else every project in the file,
/// calculated and leveled together as `schedule --level` gives them, without
/// writing anything: each project's schedule with its plain CPM results in
/// place, and its leveled result by project ID
/// (docs/rules/TF-043-resource-leveling.md). `explain --level` and
/// `query --usage --level` read them.
///
/// # Errors
///
/// As [`report`], and a leveling refusal.
pub fn leveled(
    loaded: &Loaded,
    project: Option<u64>,
    leveling: Leveling,
) -> Result<LeveledRun, CliError> {
    let file = (
        &loaded.raw,
        loaded.schedules.as_slice(),
        &loaded.diagnostics,
    );
    let overrides = Overrides {
        leveling,
        ..Overrides::default()
    };
    let run = calculate_with(file, (project, None), &overrides, None)?;
    Ok((run.edited, run.leveled))
}

/// Runs the command. The source file is never changed: results go to a new
/// file, and only with `-o`.
pub fn run(
    input: &Path,
    (output, log): (Option<&Path>, Option<&Path>),
    (project, data_date): (Option<u64>, Option<&str>),
    json: bool,
    overrides: &Overrides,
) -> Result<u8, CliError> {
    for path in output.into_iter().chain(log) {
        refuse_existing(path)?;
    }
    if output.is_some() && output == log {
        return Err(CliError::new(
            "output-exists",
            "the log and the output are the same file",
            "give the log a path of its own",
        ));
    }
    data_date.map(parse_date).transpose()?;
    let raw = crate::location::read(input)?;
    let label = input.display().to_string();
    let loaded = Loaded::new(raw);
    let (mut report, scheduled, text) = logged(
        &label,
        &loaded,
        (project, data_date),
        (output.is_some(), log.is_some()),
        overrides,
    )?;
    if let (Some(output), Some(scheduled)) = (output, scheduled) {
        write_new(&scheduled, permissions_of(input)?, output)?;
        report.output = Some(output.display().to_string());
    }
    if let (Some(log), Some(text)) = (log, text) {
        create_new_text(&text, log)?;
    }
    if json {
        print_line(&serde_json::to_string_pretty(&report).unwrap_or_default());
    } else {
        print_line(&human(&report));
    }
    Ok(exit::OK)
}

#[cfg(test)]
mod tests {
    use totalfloat_model::{
        ActivityStatus, ActivityType, CalendarId, Project, ProjectId, Relationship, RelationshipId,
        RelationshipType, WbsId, WorkWeek,
    };

    use super::*;

    /// A dry run's reports, worked out apart from its calculation, are the
    /// ones the calculation gives with them, field for field, for each
    /// project alone and for both together; and leaving them out changes
    /// none of the calculated schedules.
    #[test]
    fn reports_worked_out_apart_are_the_calculation_s_own() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/xer/two-projects.xer");
        let loaded = Loaded::new(crate::error::read_xer(&path).unwrap());
        let mut edited = loaded.schedules.clone();
        // Every project's first activity a day longer, so each one changes.
        for schedule in &mut edited {
            let a = schedule.activities.values_mut().next().unwrap();
            a.remaining_duration = Minutes(a.remaining_duration.get() + 480);
            a.original_duration = Minutes(a.original_duration.get() + 480);
        }
        let file = (&loaded.raw, edited.as_slice(), &loaded.diagnostics);
        let ids: Vec<u64> = edited.iter().map(|s| s.project.id.0).collect();
        assert_eq!(ids.len(), 2);
        let overrides = Overrides::default();
        for scope in [None, Some(ids[0]), Some(ids[1])] {
            let full = calculate_with(file, (scope, None), &overrides, None).unwrap();
            let bare = calculate(file, (scope, None), &overrides, None, false).unwrap();
            assert!(bare.reports.is_empty());
            assert_eq!(bare.edited, full.edited, "{scope:?}");
            let apart = reports_of(&edited, &bare.edited, &bare.kept);
            assert!(!apart.is_empty(), "{scope:?}");
            assert_eq!(
                serde_json::to_value(&apart).unwrap(),
                serde_json::to_value(&full.reports).unwrap(),
                "{scope:?}"
            );
        }
    }

    /// `two-projects.xer`'s schedules: SYN1 (A1, M1) and SYN2 (B1), every
    /// activity on calendar 10, and SYN2's only link from SYN1's A1.
    fn two_projects() -> Vec<Schedule> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/xer/two-projects.xer");
        Loaded::new(crate::error::read_xer(&path).unwrap()).schedules
    }

    /// Calendar `id` of `s` with no working time in its week.
    fn empty_week(s: &mut Schedule, id: u64) {
        s.calendars.get_mut(&CalendarId(id)).unwrap().work_week = WorkWeek::default();
    }

    const EMPTY: EngineError = EngineError::Calendar(CalendarError::EmptyWeek);

    /// The project's calendar counts for lag only on a relationship the
    /// engine keeps, so with links to other projects ignored it isn't named
    /// (#316).
    #[test]
    fn an_ignored_link_names_no_lag_calendar() {
        let mut all = two_projects();
        let syn2 = &mut all[1];
        let mut lag = syn2.calendars[&CalendarId(10)].clone();
        lag.id = CalendarId(20);
        lag.name = "Lag only".to_owned();
        lag.work_week = WorkWeek::default();
        syn2.calendars.insert(lag.id, lag);
        syn2.project.default_calendar = Some(CalendarId(20));
        syn2.project.options.lag_calendar = LagCalendar::ProjectDefault;
        empty_week(syn2, 10);
        let syn2 = &all[1];
        let words = |ignore| calendar_named_ignoring(syn2, ignore, &all, &EMPTY);
        assert_eq!(
            words(true).as_deref(),
            Some("calendar \"Synthetic workweek\": the recurring workweek contains no work")
        );
        assert_eq!(
            words(false).as_deref(),
            Some(
                "calendar \"Synthetic workweek\", calendar \"Lag only\": the recurring \
                 workweek contains no work"
            )
        );
        // With only the lag calendar broken, nothing the engine compiles is.
        let mut fine = all.clone();
        fine[1]
            .calendars
            .insert(CalendarId(10), all[0].calendars[&CalendarId(10)].clone());
        // SYN1's calendar, at the other end of SYN2's only link, is broken,
        // but with the link ignored the engine doesn't use it.
        empty_week(&mut fine[0], 10);
        assert_eq!(calendar_named_ignoring(&fine[1], true, &fine, &EMPTY), None);
    }

    /// An activity's calendar is the one the engine gives it: for
    /// resource-dependent work, its resource's (#316).
    #[test]
    fn resource_dependent_work_names_its_resource_s_calendar() {
        let mut all = two_projects();
        let syn2 = &mut all[1];
        let mut crew = syn2.calendars[&CalendarId(10)].clone();
        crew.id = CalendarId(30);
        crew.name = "Crew".to_owned();
        crew.work_week = WorkWeek::default();
        syn2.calendars.insert(crew.id, crew);
        let resource = totalfloat_model::Resource {
            id: totalfloat_model::ResourceId(7),
            short_name: "CREW".to_owned(),
            name: "Crew".to_owned(),
            kind: totalfloat_model::ResourceType::Labor,
            calendar: Some(CalendarId(30)),
            parent: None,
            default_units_per_hour: None,
            default_cost_follows_units: false,
            rates: Vec::new(),
            roles: Vec::new(),
            udfs: BTreeMap::new(),
            source: None,
        };
        syn2.resources.insert(resource.id, resource);
        let b1 = ActivityId(201);
        syn2.activities.get_mut(&b1).unwrap().activity_type = ActivityType::ResourceDependent;
        // B1's own resource is on calendar 10; the crew takes its place, so
        // B1 has one resource calendar.
        let own: Vec<_> = syn2
            .assignments
            .values()
            .filter(|a| a.activity == b1)
            .cloned()
            .collect();
        syn2.assignments.retain(|_, a| a.activity != b1);
        let assignment = totalfloat_model::Assignment {
            id: totalfloat_model::AssignmentId(1),
            activity: b1,
            resource: Some(totalfloat_model::ResourceId(7)),
            role: None,
            cost_account: None,
            project: syn2.project.id,
            curve: None,
            typed_spread: None,
            amounts: totalfloat_model::Amounts::default(),
            udfs: BTreeMap::new(),
            source: None,
        };
        syn2.assignments.insert(assignment.id, assignment);
        assert_eq!(
            calendar_named(&all[1], &all, &EMPTY).as_deref(),
            Some("calendar \"Crew\": the recurring workweek contains no work")
        );
        // With its own resource back, B1 has two resource calendars, which
        // the engine refuses before it compiles either, so the crew's isn't
        // named.
        for assignment in own {
            all[1].assignments.insert(assignment.id, assignment);
        }
        assert_eq!(calendar_named(&all[1], &all, &EMPTY), None);
    }

    /// The other end of a link is found by its project and activity, so
    /// another project with the same activity ID isn't named (#316).
    #[test]
    fn a_linked_activity_is_found_in_its_own_project() {
        let mut all = two_projects();
        let mut decoy = all[0].clone();
        decoy.project.id = ProjectId(3);
        decoy.project.short_name = "DECOY".to_owned();
        decoy.calendars.get_mut(&CalendarId(10)).unwrap().name = "Decoy".to_owned();
        empty_week(&mut decoy, 10);
        empty_week(&mut all[0], 10);
        let list = [decoy, all[0].clone(), all[1].clone()];
        assert_eq!(
            calendar_named(&list[2], &list, &EMPTY).as_deref(),
            Some("SYN1: calendar \"Synthetic workweek\": the recurring workweek contains no work")
        );
    }

    /// Float reads in hundredths of an hour, so every whole minute reads
    /// differently, and a changed result can be counted without writing it
    /// out.
    #[test]
    fn float_text_tells_every_minute_apart() {
        let mut seen = BTreeSet::new();
        for minutes in -300_000..300_000 {
            let text = span_text(Some(Minutes::new(minutes))).unwrap();
            assert!(seen.insert(text), "{minutes}");
        }
    }

    fn at(text: &str) -> DateTime {
        text.parse().unwrap()
    }

    /// A1 to A2 to A3.
    fn chain() -> Schedule {
        let mut s = Schedule::new(Project::new(ProjectId(1), "AUTHORED"));
        for n in 1..=3 {
            let a = Activity::new(
                ActivityId(n),
                ProjectId(1),
                WbsId(1),
                CalendarId(1),
                format!("A{n}"),
                "Authored",
            );
            s.activities.insert(a.id, a);
        }
        for (id, from, to) in [(1, 1, 2), (2, 2, 3)] {
            s.relationships.insert(
                RelationshipId(id),
                Relationship {
                    id: RelationshipId(id),
                    predecessor: ActivityId(from),
                    successor: ActivityId(to),
                    predecessor_project: ProjectId(1),
                    successor_project: ProjectId(1),
                    kind: RelationshipType::FinishToStart,
                    lag: Minutes::ZERO,
                    source: None,
                },
            );
        }
        s
    }

    fn set(s: &mut Schedule, n: u64, change: impl Fn(&mut Activity)) {
        change(s.activities.get_mut(&ActivityId(n)).unwrap());
    }

    #[test]
    fn early_differences_start_at_the_first_in_logic() {
        let before = chain();
        let mut after = before.clone();
        for n in [2, 3] {
            set(&mut after, n, |a| {
                a.stored.early_start = Some(at("2026-01-05 08:00"));
            });
        }
        let (changes, total) = changes(&before, &after);
        assert_eq!(total, 2);
        assert_eq!(changes.starts_at, ["A2"]);
        assert_eq!(changes.starts_at_total, 1);
        assert_eq!(changes.by_field["early_start"], 2);
        assert_eq!(changes.activities[0].code, "A2");
        assert_eq!(changes.activities[0].fields[0].field, "early_start");
        assert_eq!(changes.activities[0].fields[0].from, None);
    }

    #[test]
    fn late_differences_start_at_the_last_in_logic() {
        let before = chain();
        let mut after = before.clone();
        for n in [1, 2] {
            set(&mut after, n, |a| {
                a.stored.late_finish = Some(at("2026-01-05 17:00"));
            });
        }
        assert_eq!(changes(&before, &after).0.starts_at, ["A2"]);
    }

    #[test]
    fn finished_work_following_the_data_date_starts_nothing() {
        let mut before = chain();
        set(&mut before, 1, |a| a.status = ActivityStatus::Completed);
        let mut after = before.clone();
        for n in [1, 2] {
            set(&mut after, n, |a| {
                a.stored.early_start = Some(at("2026-01-05 08:00"));
            });
        }
        let (changes, total) = changes(&before, &after);
        assert_eq!(total, 1);
        assert_eq!(changes.starts_at, ["A2"]);
        assert_eq!(changes.by_field["early_start"], 2);
    }

    #[test]
    fn spans_follow_other_activities_so_they_start_nothing() {
        let mut before = chain();
        set(&mut before, 1, |a| {
            a.activity_type = ActivityType::WbsSummary;
        });
        let mut after = before.clone();
        for n in [1, 2] {
            set(&mut after, n, |a| {
                a.stored.early_start = Some(at("2026-01-05 08:00"));
            });
        }
        let (changes, total) = changes(&before, &after);
        assert_eq!(total, 2);
        assert_eq!(changes.starts_at, ["A2"]);
    }

    #[test]
    fn a_late_starting_place_shows_the_late_field_first() {
        let before = chain();
        let mut after = before.clone();
        set(&mut after, 1, |a| {
            a.stored.early_start = Some(at("2026-01-05 08:00"));
        });
        set(&mut after, 2, |a| {
            a.stored.early_start = Some(at("2026-01-06 08:00"));
            a.stored.late_finish = Some(at("2026-01-07 17:00"));
        });
        let (changes, _) = changes(&before, &after);
        assert_eq!(changes.starts_at, ["A1", "A2"]);
        assert_eq!(changes.activities[1].fields[0].field, "late_finish");
    }

    #[test]
    fn changes_outside_dates_and_float_are_counted_but_not_listed() {
        let before = chain();
        let mut after = before.clone();
        set(&mut after, 1, |a| a.stored.float_path = Some(1));
        let (changes, total) = changes(&before, &after);
        assert_eq!(total, 0);
        assert_eq!(changes.by_field["float_path"], 1);
        assert!(changes.activities.is_empty());
    }

    #[test]
    fn lists_stop_at_the_limit_and_counts_do_not() {
        let mut before = Schedule::new(Project::new(ProjectId(1), "AUTHORED"));
        for n in 1..=60 {
            let a = Activity::new(
                ActivityId(n),
                ProjectId(1),
                WbsId(1),
                CalendarId(1),
                format!("A{n}"),
                "Authored",
            );
            before.activities.insert(a.id, a);
        }
        let mut after = before.clone();
        for n in 1..=60 {
            set(&mut after, n, |a| {
                a.stored.early_start = Some(at("2026-01-05 08:00"));
            });
        }
        let (changes, total) = changes(&before, &after);
        assert_eq!(total, 60);
        assert_eq!(changes.starts_at_total, 60);
        assert_eq!(changes.starts_at.len(), MAX_LISTED);
        assert_eq!(changes.activities.len(), MAX_LISTED);
    }
}
