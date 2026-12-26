//! Changes outside the edit export's scope, compared without source row positions.

use std::collections::{BTreeMap, BTreeSet};

use totalfloat_model::{Activity, ActivityId, Schedule, WbsId};
use totalfloat_xer::RawXer;

use super::{NotCarried, Replay, keys, link_lags};

const OUTSIDE: &str = "outside the scope of command export";

pub(super) fn collect(
    replay: &mut Replay,
    from: &Schedule,
    to: &Schedule,
    activities: &BTreeMap<ActivityId, ActivityId>,
    wbs: &BTreeMap<WbsId, WbsId>,
    sources: Option<(&RawXer, &RawXer)>,
) {
    calendars(replay, to, sources);
    code_definitions(replay, to);
    project(replay, from, to);
    external_links(replay, from, to);
    resources(&mut replay.omitted, &replay.schedule, to);
    dictionaries(&mut replay.omitted, &replay.schedule, to);
    for a in to.activities.values() {
        let old = activities.get(&a.id).and_then(|id| from.activity(*id));
        activity(replay, old, a);
    }
    for node in to.wbs.values() {
        let old = wbs.get(&node.id).and_then(|id| from.wbs.get(id));
        if old.map(|w| &w.udfs).filter(|v| !v.is_empty())
            != Some(&node.udfs).filter(|v| !v.is_empty())
        {
            replay.omit("user_defined_field", &node.code, OUTSIDE);
        }
        if old.map(|w| note_text(&w.notes)).unwrap_or_default() != note_text(&node.notes) {
            replay.omit("note", &node.code, OUTSIDE);
        }
        if let Some(old) = old
            && (old.obs != node.obs || old.earned_value != node.earned_value)
        {
            replay.omit("wbs_properties", &node.code, OUTSIDE);
        }
    }
}

/// Runs after the calendar edits, so it names only what they couldn't carry.
fn calendars(replay: &mut Replay, to: &Schedule, sources: Option<(&RawXer, &RawXer)>) {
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
    let from = &replay.schedule;
    let before = definitions(from);
    let after = definitions(to);
    let base_name = |schedule: &Schedule, id| schedule.calendars.get(&id).map(|c| c.name.clone());
    let mut left = Vec::new();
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
                        && super::calendars::local_exceptions_equal((a, b), sources)
                })
        });
        if !equal {
            let chained = |schedule, held: Option<&Vec<&totalfloat_model::Calendar>>| {
                held.is_some_and(|held| {
                    held.iter()
                        .any(|c| super::calendars::in_base_chain(schedule, c))
                })
            };
            let reason = match (a, b) {
                (_, None) => "the calendar is only in the earlier schedule",
                _ if sources.is_none() && (chained(from, a) || chained(to, b)) => {
                    "the calendar is built on another or is the base of one"
                }
                (Some(a), Some(b)) if a.iter().chain(b).any(|c| c.base.is_some()) => {
                    "the dependent calendar differs after inheriting the base edits"
                }
                (None, _) => "an edit can add only a project calendar with an unused name",
                _ => "the edits cannot express this calendar difference",
            };
            left.push(((*name).to_owned(), reason));
        }
    }
    for (name, reason) in left {
        // A refused edit has already named the calendar.
        if !replay
            .omitted
            .iter()
            .any(|item| item.kind == "calendar" && item.name == name)
        {
            replay.omit("calendar", name, reason);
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
    let from = &replay.schedule;
    rows(
        &mut replay.omitted,
        "code_type",
        (&types(from), &types(to)),
        |name, _| (*name).to_owned(),
        |_| {},
    );
    rows(
        &mut replay.omitted,
        "code_value",
        (&values(from), &values(to)),
        |(kind, code), _| format!("{kind}={code}"),
        |_| {},
    );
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
    let names = BTreeMap::new();
    rows(
        &mut replay.omitted,
        "external_relationship",
        (&link_lags(from, &names, true), &link_lags(to, &names, true)),
        |(from, to, kind), _| format!("{from} → {to} ({kind:?})"),
        |_| {},
    );
}

fn resources(omitted: &mut BTreeSet<NotCarried>, from: &Schedule, to: &Schedule) {
    rows(
        omitted,
        "resource",
        (&from.resources, &to.resources),
        |_, row| row.short_name.clone(),
        |row| {
            row.source = None;
            for rate in &mut row.rates {
                rate.source = None;
            }
            for role in &mut row.roles {
                role.source = None;
            }
        },
    );
    rows(
        omitted,
        "role",
        (&from.roles, &to.roles),
        |_, row| row.short_name.clone(),
        |row| {
            row.source = None;
            for rate in &mut row.rates {
                rate.source = None;
            }
        },
    );
    rows(
        omitted,
        "resource_curve",
        (&from.resource_curves, &to.resource_curves),
        |_, row| row.name.clone(),
        |row| row.source = None,
    );
    rows(
        omitted,
        "assignment",
        (&from.assignments, &to.assignments),
        |_, row| {
            let owner = to
                .activity(row.activity)
                .or_else(|| from.activity(row.activity));
            let activity = owner.map_or_else(|| row.activity.0.to_string(), |a| a.code.clone());
            format!("{activity} / {}", row.id.0)
        },
        |row| row.source = None,
    );
    rows(
        omitted,
        "expense",
        (&from.expenses, &to.expenses),
        |_, row| row.name.clone(),
        |row| row.source = None,
    );
    rows(
        omitted,
        "user_defined_field",
        (&from.udf_types, &to.udf_types),
        |_, row| row.label.clone(),
        |row| row.source = None,
    );
}

/// The file's other dictionaries, which no edit in the document changes.
/// Names that repeat, such as a topic for activities and one for WBS nodes,
/// or a cost account's short name under two parents, carry the row's ID.
fn dictionaries(omitted: &mut BTreeSet<NotCarried>, from: &Schedule, to: &Schedule) {
    rows(
        omitted,
        "obs",
        (&from.obs, &to.obs),
        unique((&from.obs, &to.obs), |row| row.name.clone(), |id| id.get()),
        |row| row.source = None,
    );
    rows(
        omitted,
        "project_code_type",
        (&from.project_code_types, &to.project_code_types),
        unique(
            (&from.project_code_types, &to.project_code_types),
            |row| row.name.clone(),
            |id| id.get(),
        ),
        |row| row.source = None,
    );
    // A value is named by its type in the schedule that holds it.
    let value_name = |row: &totalfloat_model::ProjectCode| {
        let held = if to.project_codes.contains_key(&row.id) {
            to
        } else {
            from
        };
        let kind = held
            .project_code_types
            .get(&row.code_type)
            .map_or_else(|| row.code_type.get().to_string(), |t| t.name.clone());
        format!("{kind}={}", row.value)
    };
    rows(
        omitted,
        "project_code_value",
        (&from.project_codes, &to.project_codes),
        unique((&from.project_codes, &to.project_codes), value_name, |id| {
            id.get()
        }),
        |row| row.source = None,
    );
    rows(
        omitted,
        "cost_account",
        (&from.cost_accounts, &to.cost_accounts),
        unique(
            (&from.cost_accounts, &to.cost_accounts),
            |row| row.short_name.clone(),
            |id| id.get(),
        ),
        |row| row.source = None,
    );
    rows(
        omitted,
        "expense_category",
        (&from.expense_categories, &to.expense_categories),
        unique(
            (&from.expense_categories, &to.expense_categories),
            |row| row.name.clone(),
            |id| id.get(),
        ),
        |row| row.source = None,
    );
    rows(
        omitted,
        "notebook_topic",
        (&from.notebook_topics, &to.notebook_topics),
        unique(
            (&from.notebook_topics, &to.notebook_topics),
            |row| row.name.clone(),
            |id| id.get(),
        ),
        |row| row.source = None,
    );
}

/// Names each row by `name`, with ` (ID)` after a name that two rows of
/// either schedule share.
fn unique<K: Ord, V>(
    (from, to): (&BTreeMap<K, V>, &BTreeMap<K, V>),
    name: impl Fn(&V) -> String,
    id: impl Fn(&K) -> u64,
) -> impl Fn(&K, &V) -> String {
    let mut names: BTreeMap<String, BTreeSet<&K>> = BTreeMap::new();
    for (key, row) in from.iter().chain(to) {
        names.entry(name(row)).or_default().insert(key);
    }
    let shared: BTreeSet<String> = names
        .into_iter()
        .filter(|(_, keys)| keys.len() > 1)
        .map(|(name, _)| name)
        .collect();
    move |key: &K, row: &V| {
        let named = name(row);
        if shared.contains(&named) {
            format!("{named} ({})", id(key))
        } else {
            named
        }
    }
}

fn rows<K: Ord, V: Clone + PartialEq>(
    omitted: &mut BTreeSet<NotCarried>,
    kind: &'static str,
    (from, to): (&BTreeMap<K, V>, &BTreeMap<K, V>),
    name: impl Fn(&K, &V) -> String,
    strip_sources: impl Fn(&mut V),
) {
    let content = |row: &V| {
        let mut row = row.clone();
        strip_sources(&mut row);
        row
    };
    for id in keys(from, to) {
        let (a, b) = (from.get(id), to.get(id));
        if let Some(row) = b.or(a)
            && a.map(content) != b.map(content)
        {
            omitted.insert(NotCarried {
                kind,
                name: name(id, row),
                reason: OUTSIDE.to_owned(),
            });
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
        &mut replay.omitted,
        "step",
        (&a.steps, &b.steps),
        |_, row| format!("{} / {}", b.code, row.name),
        |row| row.source = None,
    );
    if a.duration_type != b.duration_type
        || a.percent_complete_type != b.percent_complete_type
        || a.external_early_start != b.external_early_start
        || a.external_late_finish != b.external_late_finish
    {
        replay.omit("activity_properties", &b.code, OUTSIDE);
    }
}
