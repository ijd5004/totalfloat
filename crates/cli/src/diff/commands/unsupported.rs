//! Changes outside the edit export's scope, compared without source row positions.

use std::collections::{BTreeMap, BTreeSet};

use totalfloat_model::{Activity, ActivityId, ProjectId, Schedule, WbsId};

use super::{Replay, keys};

const OUTSIDE: &str = "outside the scope of command export";

pub(super) fn collect(
    replay: &mut Replay,
    from: &Schedule,
    to: &Schedule,
    activities: &BTreeMap<ActivityId, ActivityId>,
    wbs: &BTreeMap<WbsId, WbsId>,
) {
    calendars(replay, from, to);
    code_definitions(replay, to);
    project(replay, from, to);
    external_links(replay, from, to);
    resources(replay, from, to);
    for a in to.activities.values() {
        let old = activities.get(&a.id).and_then(|id| from.activity(*id));
        activity(replay, old, a);
    }
    let matched: BTreeSet<_> = activities.values().copied().collect();
    for a in from
        .activities
        .values()
        .filter(|a| !matched.contains(&a.id))
    {
        if !a.udfs.is_empty() {
            replay.omit("user_defined_field", &a.code, OUTSIDE);
        }
        if !a.notes.is_empty() {
            replay.omit("note", &a.code, OUTSIDE);
        }
        if !a.steps.is_empty() {
            replay.omit("step", &a.code, OUTSIDE);
        }
    }
    let mut changes = Vec::new();
    for node in to.wbs.values() {
        let old = wbs.get(&node.id).and_then(|id| from.wbs.get(id));
        if old.map(|w| &w.udfs).filter(|v| !v.is_empty())
            != Some(&node.udfs).filter(|v| !v.is_empty())
        {
            changes.push(("user_defined_field", &node.code));
        }
        if old.map(|w| note_text(&w.notes)).unwrap_or_default() != note_text(&node.notes) {
            changes.push(("note", &node.code));
        }
        if let Some(old) = old
            && (old.obs != node.obs || old.earned_value != node.earned_value)
        {
            changes.push(("wbs_properties", &node.code));
        }
    }
    for (kind, name) in changes {
        replay.omit(kind, name, OUTSIDE);
    }
}

fn calendars(replay: &mut Replay, from: &Schedule, to: &Schedule) {
    fn definitions(schedule: &Schedule) -> BTreeMap<&str, Vec<&totalfloat_model::Calendar>> {
        let mut by_name: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for calendar in schedule.calendars.values() {
            by_name
                .entry(calendar.name.as_str())
                .or_default()
                .push(calendar);
        }
        by_name
    }
    let before = definitions(from);
    let after = definitions(to);
    let base_name = |schedule: &Schedule, id| schedule.calendars.get(&id).map(|c| c.name.clone());
    for name in keys(&before, &after) {
        let (a, b) = (before.get(name), after.get(name));
        let equal = a.zip(b).is_some_and(|(a, b)| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| {
                    a.kind == b.kind
                        && a.is_default == b.is_default
                        && a.base.and_then(|id| base_name(from, id))
                            == b.base.and_then(|id| base_name(to, id))
                        && a.hours_per_period == b.hours_per_period
                        && a.work_week == b.work_week
                        && a.exceptions == b.exceptions
                })
        });
        if !equal {
            replay.omit(
                "calendar",
                *name,
                "calendar definitions are outside the scope of command export",
            );
        }
    }
}

fn code_definitions(replay: &mut Replay, to: &Schedule) {
    fn types(schedule: &Schedule) -> BTreeMap<&str, (totalfloat_model::CodeScope, Option<u32>)> {
        schedule
            .activity_code_types
            .values()
            .map(|t| (t.name.as_str(), (t.scope, t.max_length)))
            .collect()
    }
    fn values(schedule: &Schedule) -> BTreeMap<(&str, &str), (&str, Option<&str>)> {
        schedule
            .activity_codes
            .values()
            .filter_map(|value| {
                let kind = schedule.activity_code_types.get(&value.code_type)?;
                let parent = value.parent.and_then(|id| schedule.activity_codes.get(&id));
                Some((
                    (kind.name.as_str(), value.value.as_str()),
                    (value.description.as_str(), parent.map(|p| p.value.as_str())),
                ))
            })
            .collect()
    }
    let (before_types, after_types) = (types(&replay.schedule), types(to));
    let (before_values, after_values) = (values(&replay.schedule), values(to));
    let types: Vec<_> = keys(&before_types, &after_types)
        .into_iter()
        .filter(|name| before_types.get(*name) != after_types.get(*name))
        .map(|name| (*name).to_owned())
        .collect();
    let values: Vec<_> = keys(&before_values, &after_values)
        .into_iter()
        .filter(|key| before_values.get(*key) != after_values.get(*key))
        .map(|(kind, code)| format!("{kind}={code}"))
        .collect();
    for name in types {
        replay.omit(
            "code_type",
            name,
            "the type's definition could not be carried",
        );
    }
    for name in values {
        replay.omit(
            "code_value",
            name,
            "the value's definition could not be carried",
        );
    }
}

fn project(replay: &mut Replay, from: &Schedule, to: &Schedule) {
    let a = &from.project;
    let b = &to.project;
    let calendar = |schedule: &Schedule| {
        schedule
            .project
            .default_calendar
            .and_then(|id| schedule.calendars.get(&id))
            .map(|calendar| calendar.name.clone())
    };
    if a.short_name != b.short_name
        || a.name != b.name
        || a.planned_start != b.planned_start
        || a.must_finish_by != b.must_finish_by
        || a.options != b.options
        || a.percent_from_steps != b.percent_from_steps
        || a.codes != b.codes
        || calendar(from) != calendar(to)
    {
        replay.omit("project", &b.short_name, OUTSIDE);
    }
    if a.udfs != b.udfs {
        replay.omit("user_defined_field", &b.short_name, OUTSIDE);
    }
}

fn external_links(replay: &mut Replay, from: &Schedule, to: &Schedule) {
    fn links(
        schedule: &Schedule,
    ) -> BTreeMap<
        (String, String, totalfloat_model::RelationshipType),
        Vec<totalfloat_model::Minutes>,
    > {
        let mut links: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let end = |project: ProjectId, activity: ActivityId| {
            if project == schedule.project.id
                && let Some(a) = schedule.activity(activity)
            {
                return a.code.clone();
            }
            format!("{}:{}", project.0, activity.0)
        };
        for link in schedule
            .relationships
            .values()
            .filter(|r| schedule.is_external(r))
        {
            let key = (
                end(link.predecessor_project, link.predecessor),
                end(link.successor_project, link.successor),
                link.kind,
            );
            links.entry(key).or_default().push(link.lag);
        }
        for lags in links.values_mut() {
            lags.sort_unstable();
        }
        links
    }
    let (before, after) = (links(from), links(to));
    for key in keys(&before, &after) {
        if before.get(key) != after.get(key) {
            replay.omit(
                "external_relationship",
                format!("{} → {} ({:?})", key.0, key.1, key.2),
                OUTSIDE,
            );
        }
    }
}

fn resources(replay: &mut Replay, from: &Schedule, to: &Schedule) {
    rows(
        replay,
        "resource",
        &from.resources,
        &to.resources,
        |row| row.short_name.clone(),
        |row| {
            let mut row = row.clone();
            row.source = None;
            for rate in &mut row.rates {
                rate.source = None;
            }
            row
        },
    );
    rows(
        replay,
        "assignment",
        &from.assignments,
        &to.assignments,
        |row| {
            let owner = to
                .activity(row.activity)
                .or_else(|| from.activity(row.activity));
            let activity = owner.map_or_else(|| row.activity.0.to_string(), |a| a.code.clone());
            format!("{activity} / {}", row.id.0)
        },
        |row| {
            let mut row = row.clone();
            row.source = None;
            row
        },
    );
    rows(
        replay,
        "expense",
        &from.expenses,
        &to.expenses,
        |row| row.name.clone(),
        |row| {
            let mut row = row.clone();
            row.source = None;
            row
        },
    );
    rows(
        replay,
        "user_defined_field",
        &from.udf_types,
        &to.udf_types,
        |row| row.label.clone(),
        |row| {
            let mut row = row.clone();
            row.source = None;
            row
        },
    );
}

fn rows<K: Ord, V, T: PartialEq>(
    replay: &mut Replay,
    kind: &'static str,
    from: &BTreeMap<K, V>,
    to: &BTreeMap<K, V>,
    name: impl Fn(&V) -> String,
    contents: impl Fn(&V) -> T,
) {
    for id in keys(from, to) {
        let (a, b) = (from.get(id), to.get(id));
        if let Some(row) = b.or(a)
            && a.map(&contents) != b.map(&contents)
        {
            replay.omit(kind, name(row), OUTSIDE);
        }
    }
}

fn note_text<K: Ord>(notes: &BTreeMap<K, totalfloat_model::Note>) -> BTreeMap<&K, &str> {
    notes
        .iter()
        .map(|(kind, note)| (kind, note.html.as_str()))
        .collect()
}

fn activity(replay: &mut Replay, a: Option<&Activity>, b: &Activity) {
    let empty = Activity::new(b.id, b.project, b.wbs, b.calendar, "", "");
    let a = a.unwrap_or(&empty);
    if a.udfs != b.udfs {
        replay.omit("user_defined_field", &b.code, OUTSIDE);
    }
    if note_text(&a.notes) != note_text(&b.notes) {
        replay.omit("note", &b.code, OUTSIDE);
    }
    rows(
        replay,
        "step",
        &a.steps,
        &b.steps,
        |row| format!("{} / {}", b.code, row.name),
        |row| {
            let mut row = row.clone();
            row.source = None;
            row
        },
    );
    if a.duration_type != b.duration_type
        || a.percent_complete_type != b.percent_complete_type
        || a.external_early_start != b.external_early_start
        || a.external_late_finish != b.external_late_finish
    {
        replay.omit("activity_properties", &b.code, OUTSIDE);
    }
}
