//! Resource leveling (`docs/rules/TF-043-resource-leveling.md`).

use totalfloat_model::{ActivityId, CalendarId, Date, ResourceId};

pub(crate) mod capacity;
pub(crate) mod search;

/// What leveling reports beside the leveled dates (TF-043, item 16).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelingReport {
    /// Each resource and day still over its limit after leveling, in
    /// resource ID order, then by day.
    pub overloads: Vec<Overload>,
    /// Where an activity's work skips days its own calendar works because a
    /// resource's calendar doesn't, in activity ID order, then resource ID.
    pub warnings: Vec<CalendarWarning>,
}

/// A resource over its limit on a day after leveling (TF-043, item 16).
#[derive(Debug, Clone, PartialEq)]
pub struct Overload {
    /// The resource.
    pub resource: ResourceId,
    /// The day.
    pub day: Date,
    /// The demand on it that day from all work, spans included, to
    /// hundredths.
    pub demand: f64,
    /// Its limit that day (TF-043, item 10), to hundredths.
    pub limit: f64,
    /// Each activity using it that day, in activity ID order.
    pub activities: Vec<OverloadUse>,
}

/// One activity's part in an overload.
#[derive(Debug, Clone, PartialEq)]
pub struct OverloadUse {
    /// The activity.
    pub activity: ActivityId,
    /// Its units on the resource that day, to hundredths. Each is rounded
    /// on its own, so they can differ from the demand in the last hundredth.
    pub units: f64,
    /// Why leveling left it there; `None` for work leveling placed where it
    /// fit.
    pub held: Option<Held>,
}

/// Why leveling left an activity on a day its resource is over its limit
/// (TF-043, item 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Held {
    /// Work in progress, which leveling doesn't move.
    InProgress,
    /// A mandatory start or finish, which leveling doesn't move.
    MandatoryDate,
    /// A milestone, which leveling doesn't move.
    Milestone,
    /// A level of effort or WBS summary, which leveling measures and doesn't
    /// place.
    Span,
    /// Under `time_limited`, it fit at no working minute up to its late
    /// start and went over the limit (item 14).
    LateStart,
}

/// An activity whose leveled work skips a day its own calendar works,
/// because a resource assigned to it doesn't work that day (TF-043, items 9
/// and 16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarWarning {
    /// The activity.
    pub activity: ActivityId,
    /// The resource.
    pub resource: ResourceId,
    /// The activity's calendar (TF-028).
    pub activity_calendar: CalendarId,
    /// The resource's calendar, as its limit is set by (TF-043, item 10).
    pub resource_calendar: CalendarId,
    /// The first day from the activity's earliest start to its leveled
    /// finish, not before the data date, that its calendar works and the
    /// resource's doesn't.
    pub first_day: Date,
}

#[cfg(test)]
pub(crate) mod fixture;

#[cfg(test)]
mod tests;
