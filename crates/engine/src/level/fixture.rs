//! Schedules for leveling tests. Monday 2026-01-05 is the data date.

use std::collections::BTreeMap;

use totalfloat_model::{
    Activity, ActivityId, Assignment, AssignmentId, Calendar, CalendarId, CalendarType, Date,
    DateTime, HoursPerPeriod, Minutes, Project, ProjectId, Resource, ResourceId, ResourceRate,
    Relationship, RelationshipId, RelationshipType, ResourceRateId, ResourceType, Schedule,
    TimeOfDay, WbsId, WorkInterval, WorkWeek,
};

pub fn at(text: &str) -> DateTime {
    text.parse().unwrap()
}

pub fn day(text: &str) -> Date {
    text.parse().unwrap()
}

/// A calendar working `days` (0 is Sunday) from `start` to `finish` hours.
pub fn calendar(id: u64, name: &str, days: &[usize], (start, finish): (u8, u8)) -> Calendar {
    let shift = WorkInterval::new(
        TimeOfDay::from_hm(start, 0).unwrap(),
        if finish == 24 {
            TimeOfDay::END_OF_DAY
        } else {
            TimeOfDay::from_hm(finish, 0).unwrap()
        },
    )
    .unwrap();
    Calendar {
        id: CalendarId(id),
        name: name.to_owned(),
        kind: CalendarType::Global,
        project: None,
        base: None,
        is_default: false,
        hours_per_period: HoursPerPeriod::default(),
        work_week: WorkWeek(std::array::from_fn(|i| {
            if days.contains(&i) {
                vec![shift]
            } else {
                vec![]
            }
        })),
        exceptions: BTreeMap::new(),
        source: None,
    }
}

/// Calendar 1: Monday to Friday, 08:00 to 16:00.
pub const FIVE_DAY: CalendarId = CalendarId(1);
/// Calendar 2: every day, 08:00 to 16:00.
pub const SEVEN_DAY: CalendarId = CalendarId(2);

/// Project 1 with data date and planned start Monday 2026-01-05 08:00, the
/// five-day calendar as its default, and the seven-day calendar.
pub fn project() -> Schedule {
    project_with_id(1)
}

/// [`project`] with another ID.
pub fn project_with_id(id: u64) -> Schedule {
    let mut project = Project::new(ProjectId(id), "LEVEL");
    project.planned_start = Some(at("2026-01-05 08:00"));
    project.data_date = project.planned_start;
    project.default_calendar = Some(FIVE_DAY);
    let mut s = Schedule::new(project);
    s.calendars
        .insert(FIVE_DAY, calendar(1, "Five-day", &[1, 2, 3, 4, 5], (8, 16)));
    s.calendars.insert(
        SEVEN_DAY,
        calendar(2, "Seven-day", &[0, 1, 2, 3, 4, 5, 6], (8, 16)),
    );
    s
}

/// Adds a task of `hours` on the five-day calendar.
pub fn task(s: &mut Schedule, id: u64, hours: i64) -> &mut Activity {
    let id = ActivityId(id);
    let mut a = Activity::new(
        id,
        s.project.id,
        WbsId(1),
        FIVE_DAY,
        format!("A{}", id.0),
        "Leveled task",
    );
    a.remaining_duration = Minutes(hours * 60);
    a.original_duration = a.remaining_duration;
    s.activities.insert(id, a);
    s.activities.get_mut(&id).unwrap()
}

/// Adds a resource on `calendar` with a maximum of `per_hour` units an
/// hour, or no rate at all.
pub fn resource(
    s: &mut Schedule,
    id: u64,
    calendar: Option<CalendarId>,
    per_hour: Option<f64>,
) -> &mut Resource {
    let id = ResourceId(id);
    s.resources.insert(
        id,
        Resource {
            id,
            short_name: format!("R{}", id.0),
            name: "Crew".to_owned(),
            kind: ResourceType::Labor,
            calendar,
            parent: None,
            default_units_per_hour: None,
            rates: per_hour
                .map(|max| rate(id.0 * 10, None, Some(max)))
                .into_iter()
                .collect(),
            default_cost_follows_units: false,
            roles: Vec::new(),
            udfs: BTreeMap::new(),
            source: None,
        },
    );
    s.resources.get_mut(&id).unwrap()
}

/// A rate taking effect at `effective` with a maximum of `per_hour`.
pub fn rate(id: u64, effective: Option<DateTime>, per_hour: Option<f64>) -> ResourceRate {
    ResourceRate {
        id: ResourceRateId(id),
        effective,
        prices: [None; 5],
        max_units_per_hour: per_hour,
        source: None,
    }
}

/// Assigns `resource` (or a role alone, with `None`) to `activity` with
/// `units` remaining.
pub fn assign(
    s: &mut Schedule,
    id: u64,
    activity: u64,
    resource: Option<u64>,
    units: f64,
) -> &mut Assignment {
    let id = AssignmentId(id);
    s.assignments.insert(
        id,
        Assignment {
            id,
            activity: ActivityId(activity),
            resource: resource.map(ResourceId),
            role: None,
            cost_account: None,
            project: s.project.id,
            curve: None,
            typed_spread: None,
            amounts: totalfloat_model::Amounts {
                remaining_units: Some(units),
                ..Default::default()
            },
            udfs: BTreeMap::new(),
            source: None,
        },
    );
    s.assignments.get_mut(&id).unwrap()
}

/// Links `pred` to `succ` with `lag` hours.
pub fn link(s: &mut Schedule, id: u64, pred: u64, succ: u64, kind: RelationshipType, lag: i64) {
    let project = s.project.id;
    s.relationships.insert(
        RelationshipId(id),
        Relationship {
            id: RelationshipId(id),
            predecessor: ActivityId(pred),
            successor: ActivityId(succ),
            predecessor_project: project,
            successor_project: project,
            kind,
            lag: Minutes(lag * 60),
            source: None,
        },
    );
}
