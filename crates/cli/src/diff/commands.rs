//! Turn the model differences between one pair of projects into ordinary edits.

mod unsupported;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use totalfloat_edit::{
    CommandOptions, Commands, Edit, Kind, LinkType, NextIds, Scope, Span, apply,
};
use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, CalendarId, CalendarType, CodeScope,
    Constraint, Minutes, RelationshipType, Schedule, WbsId,
};

use crate::error::{CliError, exit};
use crate::loaded::Loaded;
use crate::output::{create_new_text, print_line, refuse_existing};

const SCHEMA: &str = "totalfloat.diff-commands/1";

#[derive(Debug, Serialize)]
pub(crate) struct CommandReport {
    schema: &'static str,
    pub(crate) commands: Commands,
    pub(crate) not_carried: BTreeSet<NotCarried>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct NotCarried {
    kind: &'static str,
    name: String,
    reason: String,
}

/// Select the source project, then use the same pairing as the ordinary diff.
pub(crate) fn report(
    from: &Loaded,
    to: &Loaded,
    project: Option<u64>,
) -> Result<CommandReport, CliError> {
    if project.is_none() && (from.schedules.len() > 1 || to.schedules.len() > 1) {
        return Err(CliError::new(
            "needs-project",
            "command export needs one project",
            "use --project (project over MCP) with the earlier file's project ID from inspect",
        ));
    }
    let (pairs, ..) = super::pairs(&from.schedules, &to.schedules);
    let (first, last) = pairs
        .into_iter()
        .find(|(first, _)| project.is_none_or(|id| first.project.id.0 == id))
        .ok_or_else(|| {
            CliError::new(
                "no-project-pair",
                "no matching project pair",
                "inspect both files for their project names and IDs",
            )
        })?;
    from.refuse_incomplete(first)?;
    to.refuse_incomplete(last)?;
    let mut report = between(first, last);
    report.commands.options.project = project;
    Ok(report)
}

pub(crate) fn run(
    from: &Path,
    to: &Path,
    project: Option<u64>,
    output: Option<&Path>,
    json: bool,
) -> Result<u8, CliError> {
    if let Some(path) = output {
        refuse_existing(path)?;
    }
    let from = Loaded::new(crate::location::read(from)?);
    let to = Loaded::new(crate::location::read(to)?);
    let result = report(&from, &to, project)?;
    let json_error = |error: serde_json::Error| {
        CliError::new(
            "commands-json",
            error.to_string(),
            "check the compared schedules",
        )
    };
    if let Some(path) = output {
        let document = serde_json::to_string_pretty(&result.commands).map_err(json_error)?;
        create_new_text(&format!("{document}\n"), path)?;
    }
    if json {
        print_line(&serde_json::to_string_pretty(&result).map_err(json_error)?);
    } else {
        if let Some(path) = output {
            print_line(&format!(
                "Wrote {} edits to {}",
                result.commands.edits.len(),
                path.display()
            ));
        } else {
            print_line(&serde_json::to_string_pretty(&result.commands).map_err(json_error)?);
        }
        for warning in &result.not_carried {
            eprintln!(
                "warning: {} {}: {}",
                warning.kind, warning.name, warning.reason
            );
        }
    }
    Ok(exit::OK)
}

struct Replay {
    schedule: Schedule,
    edits: Vec<Edit>,
    ids: NextIds,
    first_new_wbs: u64,
    omitted: BTreeSet<NotCarried>,
}

impl Replay {
    fn new(from: &Schedule) -> Self {
        let last_activity = from.activities.keys().next_back().map(|id| id.0);
        let last_link = from.relationships.keys().next_back().map(|id| id.0);
        let last_wbs = from.wbs.keys().next_back().map(|id| id.0);
        let next = |last: Option<u64>| last.unwrap_or_default().saturating_add(1);
        let first_new_wbs = next(last_wbs);
        Self {
            schedule: from.clone(),
            edits: Vec::new(),
            ids: NextIds {
                activity: next(last_activity),
                relationship: next(last_link),
                wbs: first_new_wbs,
                ..NextIds::default()
            },
            first_new_wbs,
            omitted: BTreeSet::new(),
        }
    }

    fn omit(&mut self, kind: &'static str, name: impl Into<String>, reason: impl Into<String>) {
        self.omitted.insert(NotCarried {
            kind,
            name: name.into(),
            reason: reason.into(),
        });
    }

    /// Apply in replay order. The edit layer leaves the model intact on refusal.
    fn push(&mut self, edit: Edit, kind: &'static str, name: &str) -> bool {
        match apply(&mut self.schedule, &edit, &mut self.ids) {
            Ok(_) => {
                self.edits.push(edit);
                true
            }
            Err(err) => {
                self.omit(kind, name, err.code);
                false
            }
        }
    }
}

pub(crate) fn between(from: &Schedule, to: &Schedule) -> CommandReport {
    let mut replay = Replay::new(from);
    let mut options = CommandOptions::default();
    if from.project.data_date != to.project.data_date {
        match to.project.data_date {
            Some(date) => {
                options.data_date = Some(date.to_string());
                replay.schedule.project.data_date = Some(date);
            }
            None => replay.omit(
                "data_date",
                &to.project.short_name,
                "the command document cannot clear a data date",
            ),
        }
    }
    let paired = totalfloat_diff::pairs(from, to);
    let old_ids: BTreeSet<_> = paired.iter().map(|(a, _)| a.id).collect();
    let by_later_id: BTreeMap<_, _> = paired.iter().map(|(a, b)| (b.id, a.id)).collect();
    let names: BTreeMap<_, _> = paired
        .iter()
        .map(|(a, b)| (b.id, a.code.as_str()))
        .collect();
    let (before_links, after_links) = (
        link_lags(from, &BTreeMap::new(), false),
        link_lags(to, &names, false),
    );
    replay.links(&before_links, &after_links, true);
    for a in from
        .activities
        .values()
        .filter(|a| !old_ids.contains(&a.id))
    {
        if from
            .activity_by_code(&a.code)
            .is_some_and(|held| held.id == a.id)
        {
            replay.push(
                Edit::DeleteActivity {
                    activity: a.code.clone(),
                },
                "activity",
                &a.code,
            );
        } else {
            replay.omit("activity", &a.code, "duplicate Activity ID");
        }
    }
    let wbs = replay.wbs(to);
    let calendars = replay.calendars(to);
    replay.code_dictionary(to);
    for b in to.activities.values() {
        let node = wbs.get(&b.wbs).copied();
        let calendar = calendars.get(&b.calendar);
        let id = by_later_id
            .get(&b.id)
            .copied()
            .or_else(|| replay.add_activity(b, node, calendar));
        if let Some(id) = id {
            replay.activity(id, b, to, node, calendar);
        }
    }
    replay.links(&before_links, &after_links, false);
    unsupported::collect(&mut replay, from, to, &by_later_id, &wbs);
    CommandReport {
        schema: SCHEMA,
        commands: Commands::new(replay.edits, options),
        not_carried: replay.omitted,
    }
}

impl Replay {
    /// Pair by parent and code. Visiting parents first also prepares new paths.
    fn wbs(&mut self, to: &Schedule) -> BTreeMap<WbsId, WbsId> {
        let mut mapped = BTreeMap::new();
        let mut pending: Vec<_> = to.wbs.values().collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|node| {
                let parent = node.parent.and_then(|id| mapped.get(&id).copied());
                if node.parent.is_some() && parent.is_none() {
                    return true;
                }
                let locate = |schedule: &Schedule| {
                    schedule
                        .wbs
                        .values()
                        .find(|candidate| {
                            candidate.parent == parent
                                && (candidate.code == node.code
                                    || node.is_project_node && candidate.is_project_node)
                        })
                        .map(|w| w.id)
                };
                let held = locate(&self.schedule);
                if held.is_none()
                    && let Some(parent) = self.wbs_code(parent)
                {
                    self.push(
                        Edit::AddWbs {
                            code: node.code.clone(),
                            name: node.name.clone(),
                            parent,
                        },
                        "wbs",
                        &node.code,
                    );
                }
                if let Some(id) = held.or_else(|| locate(&self.schedule)) {
                    mapped.insert(node.id, id);
                    let found = &self.schedule.wbs[&id];
                    if found.code != node.code || found.name != node.name {
                        self.omit(
                            "wbs",
                            &node.code,
                            "the existing WBS node has a different code or name",
                        );
                    }
                } else {
                    self.omit("wbs", &node.code, "the node could not be added");
                }
                false
            });
            if pending.len() == before {
                for node in pending {
                    self.omit("wbs", &node.code, "its parent could not be carried");
                }
                break;
            }
        }
        let used: BTreeSet<_> = mapped.values().copied().collect();
        self.omitted.extend(
            self.schedule
                .wbs
                .values()
                .filter(|w| !used.contains(&w.id))
                .map(|w| NotCarried {
                    kind: "wbs",
                    name: w.code.clone(),
                    reason: "the node is only in the earlier schedule".to_owned(),
                }),
        );
        mapped
    }

    fn wbs_code(&self, node: Option<WbsId>) -> Option<String> {
        let node = self.schedule.wbs.get(&node?)?;
        let nodes = self.schedule.wbs.values();
        if nodes.clone().filter(|w| w.code == node.code).count() == 1 {
            return Some(node.code.clone());
        }
        let id = node.id.0.to_string();
        // IDs of newly created rows depend on the whole input file.
        (node.id.0 < self.first_new_wbs && !nodes.clone().any(|w| w.code == id)).then_some(id)
    }

    fn calendars(&self, to: &Schedule) -> BTreeMap<CalendarId, (CalendarId, String)> {
        let mut names: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for cal in self
            .schedule
            .calendars
            .values()
            .filter(|c| c.kind != CalendarType::Resource)
        {
            let name = (cal.name.as_str(), cal.kind);
            names.entry(name).or_default().push(cal.id);
        }
        to.calendars
            .values()
            .filter_map(|cal| {
                let candidates = names.get(&(cal.name.as_str(), cal.kind))?;
                let id = match candidates.as_slice() {
                    [only] => *only,
                    many if many.contains(&cal.id) => cal.id,
                    _ => return None,
                };
                let name = if totalfloat_edit::calendars_named(&self.schedule, &cal.name) == [id] {
                    cal.name.clone()
                } else {
                    id.0.to_string()
                };
                Some((cal.id, (id, name)))
            })
            .collect()
    }

    fn add_activity(
        &mut self,
        b: &Activity,
        node: Option<WbsId>,
        calendar: Option<&(CalendarId, String)>,
    ) -> Option<ActivityId> {
        let (Some(wbs), Some(activity_type), Some((_, calendar))) =
            (self.wbs_code(node), edit_kind(b.activity_type), calendar)
        else {
            self.omit(
                "activity",
                &b.code,
                "adding it needs an editable type, calendar and WBS node",
            );
            return None;
        };
        let duration =
            Span::hours_of(b.original_duration).filter(|_| !b.activity_type.is_milestone());
        if self.push(
            Edit::AddActivity {
                code: b.code.clone(),
                name: b.name.clone(),
                wbs,
                activity_type: Some(activity_type),
                calendar: Some(calendar.clone()),
                duration,
            },
            "activity",
            &b.code,
        ) {
            self.schedule.activities.keys().next_back().copied()
        } else {
            None
        }
    }

    fn activity(
        &mut self,
        id: ActivityId,
        b: &Activity,
        to: &Schedule,
        node: Option<WbsId>,
        calendar: Option<&(CalendarId, String)>,
    ) {
        let Some(a) = self.schedule.activity(id).cloned() else {
            return;
        };
        let code = a.code.as_str();
        let activity = || code.to_owned();
        if code != b.code {
            self.omit(
                "activity_id",
                &b.code,
                "an edit cannot rename an Activity ID",
            );
        }
        if a.name != b.name {
            self.push(
                Edit::SetName {
                    activity: activity(),
                    name: b.name.clone(),
                },
                "name",
                &b.code,
            );
        }
        if Some(a.wbs) != node {
            if let Some(wbs) = self.wbs_code(node) {
                self.push(
                    Edit::SetWbs {
                        activity: activity(),
                        wbs,
                    },
                    "activity_wbs",
                    &b.code,
                );
            } else {
                self.omit(
                    "activity_wbs",
                    &b.code,
                    "its WBS node cannot be addressed for replay",
                );
            }
        }
        if b.activity_type == ActivityType::ResourceDependent {
            self.set_calendar(&a, b, to, calendar);
        }

        let clear = (a.actual_start.is_some() && b.actual_start.is_none())
            || (a.actual_finish.is_some() && b.actual_finish.is_none())
            || (a.status != ActivityStatus::NotStarted && b.status == ActivityStatus::NotStarted);
        if clear {
            self.push(
                Edit::ClearProgress {
                    activity: activity(),
                },
                "progress",
                &b.code,
            );
        }
        if a.activity_type != b.activity_type {
            if let Some(activity_type) = edit_kind(b.activity_type) {
                let duration = Span::hours_of(b.original_duration)
                    .filter(|_| a.activity_type.is_milestone() && !b.activity_type.is_milestone());
                self.push(
                    Edit::SetType {
                        activity: activity(),
                        activity_type,
                        duration,
                    },
                    "activity_type",
                    &b.code,
                );
            } else {
                self.omit(
                    "activity_type",
                    &b.code,
                    "this activity type cannot be set by an edit",
                );
            }
        }
        if b.activity_type != ActivityType::ResourceDependent {
            self.set_calendar(&a, b, to, calendar);
        }
        self.constraints(code, &a, b);
        self.durations(id, b, true);
        self.progress(id, b);
        self.durations(id, b, false);
        self.activity_codes(id, b, to);
    }

    fn set_calendar(
        &mut self,
        a: &Activity,
        b: &Activity,
        to: &Schedule,
        slot: Option<&(CalendarId, String)>,
    ) {
        match slot {
            Some((id, name)) if *id != a.calendar => {
                self.push(
                    Edit::SetCalendar {
                        activity: a.code.clone(),
                        calendar: name.clone(),
                    },
                    "activity_calendar",
                    &b.code,
                );
            }
            None if a.calendar != b.calendar
                || calendar_name(&self.schedule, a) != calendar_name(to, b) =>
            {
                self.omit(
                    "activity_calendar",
                    &b.code,
                    "its calendar cannot be resolved in the earlier file",
                );
            }
            _ => {}
        }
    }

    fn constraints(&mut self, code: &str, a: &Activity, b: &Activity) {
        // A secondary constraint must be cleared before its primary.
        if a.secondary_constraint.is_some() && b.secondary_constraint.is_none() {
            self.constraint(code, &b.code, None, true);
        }
        if a.primary_constraint != b.primary_constraint {
            self.constraint(code, &b.code, b.primary_constraint, false);
        }
        if a.secondary_constraint != b.secondary_constraint && b.secondary_constraint.is_some() {
            self.constraint(code, &b.code, b.secondary_constraint, true);
        }
        if a.expected_finish != b.expected_finish {
            self.push(
                Edit::SetExpectedFinish {
                    activity: code.to_owned(),
                    date: b.expected_finish.map(|date| date.to_string()),
                },
                "expected_finish",
                &b.code,
            );
        }
    }

    fn constraint(
        &mut self,
        code: &str,
        name: &str,
        constraint: Option<Constraint>,
        secondary: bool,
    ) {
        let activity = code.to_owned();
        let edit = match constraint {
            Some(c) => Edit::SetConstraint {
                activity,
                constraint: c.kind.into(),
                date: c.date.map(|date| date.to_string()),
                secondary,
            },
            None => Edit::ClearConstraint {
                activity,
                secondary,
            },
        };
        let kind = if secondary {
            "secondary_constraint"
        } else {
            "primary_constraint"
        };
        self.push(edit, kind, name);
    }

    fn durations(&mut self, id: ActivityId, b: &Activity, before_progress: bool) {
        let Some(a) = self.schedule.activity(id) else {
            return;
        };
        let original = before_progress && a.original_duration != b.original_duration;
        let remaining = if before_progress {
            original
                && a.status == ActivityStatus::NotStarted
                && b.status == ActivityStatus::NotStarted
        } else {
            a.remaining_duration != b.remaining_duration
        };
        let span = |needed: bool, value| Span::hours_of(value).filter(|_| needed);
        let (original_span, remaining_span) = (
            span(original, b.original_duration),
            span(remaining, b.remaining_duration),
        );
        let activity = a.code.clone();
        if original && original_span.is_none() || remaining && remaining_span.is_none() {
            self.omit(
                "duration",
                &b.code,
                "the duration falls outside the command span range",
            );
        }
        if original_span.is_some() || remaining_span.is_some() {
            self.push(
                Edit::SetDuration {
                    activity,
                    original: original_span,
                    remaining: remaining_span,
                },
                "duration",
                &b.code,
            );
        }
    }

    fn progress(&mut self, id: ActivityId, b: &Activity) {
        let Some(a) = self.schedule.activity(id) else {
            return;
        };
        let code = a.code.clone();
        let activity = || code.clone();
        let dates_changed = (a.actual_start, a.actual_finish) != (b.actual_start, b.actual_finish);
        let percent_changed = a.physical_percent_complete.map(f64::to_bits)
            != b.physical_percent_complete.map(f64::to_bits);
        let suspension_changed = (a.suspend, a.resume) != (b.suspend, b.resume);
        let has_suspension = a.suspend.is_some() || a.resume.is_some();
        let starts_after_suspend = b
            .actual_start
            .zip(a.suspend)
            .is_some_and(|(start, suspend)| start > suspend);
        if has_suspension
            && suspension_changed
            && (b.suspend.is_none() && b.resume.is_none() || starts_after_suspend)
        {
            self.push(
                Edit::ClearSuspend {
                    activity: activity(),
                },
                "suspension",
                &b.code,
            );
        }
        let percent = b.physical_percent_complete.filter(|_| percent_changed);
        let start = b
            .actual_start
            .filter(|_| dates_changed)
            .map(|d| d.to_string());
        let finish = b
            .actual_finish
            .filter(|_| dates_changed)
            .map(|d| d.to_string());
        if start.is_some() || finish.is_some() || percent.is_some() {
            let remaining = Span::hours_of(b.remaining_duration).filter(|_| {
                b.status == ActivityStatus::InProgress && !b.activity_type.is_milestone()
            });
            self.push(
                Edit::SetProgress {
                    activity: activity(),
                    actual_start: start,
                    actual_finish: finish,
                    remaining,
                    percent,
                },
                "progress",
                &b.code,
            );
        }
        if suspension_changed {
            match (b.suspend, b.resume) {
                (Some(suspend), Some(resume)) => {
                    self.push(
                        Edit::SetSuspend {
                            activity: activity(),
                            suspend: suspend.to_string(),
                            resume: resume.to_string(),
                        },
                        "suspension",
                        &b.code,
                    );
                }
                (None, None) => {}
                _ => self.omit(
                    "suspension",
                    &b.code,
                    "a suspension command needs both dates",
                ),
            }
        }
        if let Some(a) = self.schedule.activity(id)
            && (a.status != b.status
                || a.actual_start != b.actual_start
                || a.actual_finish != b.actual_finish
                || a.physical_percent_complete.map(f64::to_bits)
                    != b.physical_percent_complete.map(f64::to_bits))
            && !self
                .omitted
                .iter()
                .any(|item| item.kind == "progress" && item.name == b.code)
        {
            self.omit(
                "progress",
                &b.code,
                "the stored progress cannot be expressed by the edit fields",
            );
        }
    }

    fn code_dictionary(&mut self, to: &Schedule) {
        for t in to.activity_code_types.values() {
            if self
                .schedule
                .activity_code_types
                .values()
                .any(|held| held.name == t.name)
            {
                continue;
            }
            let scope = match t.scope {
                CodeScope::Global => Scope::Global,
                CodeScope::Project => Scope::Project,
                CodeScope::Eps => {
                    self.omit("code_type", &t.name, "an edit cannot add an EPS code type");
                    continue;
                }
            };
            self.push(
                Edit::AddCodeType {
                    name: t.name.clone(),
                    scope: Some(scope),
                    max_length: t.max_length,
                },
                "code_type",
                &t.name,
            );
        }
        for value in to.activity_codes.values() {
            let Some(kind) = to.activity_code_types.get(&value.code_type) else {
                continue;
            };
            let label = format!("{}={}", kind.name, value.value);
            if !self.schedule.activity_codes.values().any(|held| {
                held.value == value.value
                    && self
                        .schedule
                        .activity_code_types
                        .get(&held.code_type)
                        .is_some_and(|t| t.name == kind.name)
            }) {
                self.push(
                    Edit::AddCodeValue {
                        code_type: kind.name.clone(),
                        value: value.value.clone(),
                        description: Some(value.description.clone()),
                    },
                    "code_value",
                    &label,
                );
            }
        }
    }

    fn activity_codes(&mut self, id: ActivityId, b: &Activity, to: &Schedule) {
        let Some(a) = self.schedule.activity(id) else {
            return;
        };
        let code = a.code.clone();
        let before = codes(&self.schedule, a);
        let after = codes(to, b);
        for kind in keys(&before, &after) {
            let activity = code.clone();
            let code_type = kind.clone();
            let label = format!("{} / {kind}", b.code);
            if before.get(kind) == after.get(kind) {
                continue;
            }
            let edit = match after.get(kind) {
                Some(value) => Edit::SetCode {
                    activity,
                    code_type,
                    value: value.clone(),
                },
                None => Edit::ClearCode {
                    activity,
                    code_type,
                },
            };
            self.push(edit, "activity_code", &label);
        }
    }
}

fn codes(schedule: &Schedule, a: &Activity) -> BTreeMap<String, String> {
    a.codes
        .iter()
        .filter_map(|(kind, id)| {
            Some((
                schedule.activity_code_types.get(kind)?.name.clone(),
                schedule.activity_codes.get(id)?.value.clone(),
            ))
        })
        .collect()
}

fn calendar_name<'a>(schedule: &'a Schedule, a: &Activity) -> Option<&'a str> {
    schedule.activity_calendar(a).map(|c| c.name.as_str())
}

fn edit_kind(kind: ActivityType) -> Option<Kind> {
    match kind {
        ActivityType::TaskDependent => Some(Kind::Task),
        ActivityType::ResourceDependent => Some(Kind::Resource),
        ActivityType::StartMilestone => Some(Kind::StartMilestone),
        ActivityType::FinishMilestone => Some(Kind::FinishMilestone),
        ActivityType::LevelOfEffort | ActivityType::WbsSummary => None,
    }
}

fn keys<'a, K: Ord, V>(a: &'a BTreeMap<K, V>, b: &'a BTreeMap<K, V>) -> BTreeSet<&'a K> {
    a.keys().chain(b.keys()).collect()
}

type Link<'a> = (Cow<'a, str>, Cow<'a, str>, RelationshipType);
type Links<'a> = BTreeMap<Link<'a>, Vec<Minutes>>;

fn link_lags<'a>(
    schedule: &'a Schedule,
    names: &BTreeMap<ActivityId, &'a str>,
    external: bool,
) -> Links<'a> {
    let mut links = Links::new();
    let name = |project: totalfloat_model::ProjectId, id: ActivityId| {
        if project != schedule.project.id {
            return Some(Cow::Owned(format!("{}:{}", project.0, id.0)));
        }
        names
            .get(&id)
            .copied()
            .or_else(|| schedule.activity(id).map(|a| a.code.as_str()))
            .map(Cow::Borrowed)
    };
    for link in schedule
        .relationships
        .values()
        .filter(|r| schedule.is_external(r) == external)
    {
        if let (Some(from), Some(to)) = (
            name(link.predecessor_project, link.predecessor),
            name(link.successor_project, link.successor),
        ) {
            links
                .entry((from, to, link.kind))
                .or_default()
                .push(link.lag);
        }
    }
    for lags in links.values_mut() {
        lags.sort_unstable();
    }
    links
}

impl Replay {
    fn links(&mut self, before: &Links<'_>, after: &Links<'_>, removing: bool) {
        for key in keys(before, after) {
            let from = before.get(key).map_or(&[][..], Vec::as_slice);
            let to = after.get(key).map_or(&[][..], Vec::as_slice);
            if from == to || removing != to.is_empty() {
                continue;
            }
            let (predecessor, successor, kind) = key;
            let link_type = Some(match kind {
                RelationshipType::FinishToStart => LinkType::FS,
                RelationshipType::StartToStart => LinkType::SS,
                RelationshipType::FinishToFinish => LinkType::FF,
                RelationshipType::StartToFinish => LinkType::SF,
            });
            let label = format!("{predecessor} → {successor} ({kind:?})");
            let predecessor = predecessor.to_string();
            let successor = successor.to_string();
            let edit = match (from, to) {
                ([_], []) => Edit::RemoveLink {
                    predecessor,
                    successor,
                    link_type,
                },
                ([] | [_], [lag]) => {
                    let Some(lag) = Span::hours_of(*lag) else {
                        self.omit(
                            "relationship",
                            label,
                            "the lag falls outside the command span range",
                        );
                        continue;
                    };
                    let lag = Some(lag);
                    if from.is_empty() {
                        Edit::AddLink {
                            predecessor,
                            successor,
                            link_type,
                            lag,
                        }
                    } else {
                        Edit::ChangeLink {
                            predecessor,
                            successor,
                            link_type,
                            new_type: None,
                            lag,
                        }
                    }
                }
                _ => {
                    self.omit(
                        "relationship",
                        label,
                        "a command cannot address duplicate links of the same type",
                    );
                    continue;
                }
            };
            self.push(edit, "relationship", &label);
        }
    }
}

#[cfg(test)]
mod tests;
