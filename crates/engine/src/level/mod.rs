//! Resource leveling (`docs/rules/TF-043-resource-leveling.md`).

use totalfloat_model::{ActivityId, CalendarId, Date, ResourceId};

pub(crate) mod capacity;
pub(crate) mod search;

/// What leveling reports beside the leveled dates (TF-043, item 16).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelingReport {
    /// Where an activity's work skips days its own calendar works because a
    /// resource's calendar doesn't, in activity ID order, then resource ID.
    pub warnings: Vec<CalendarWarning>,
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
