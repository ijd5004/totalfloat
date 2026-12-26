//! Why each computed date is what it is.

use totalfloat_model::{
    ActivityId, CalendarId, ConstraintType, Date, DateTime, LagCalendar, Minutes, RelationshipId,
    RelationshipType, ResourceId,
};

/// A date the engine computes for an activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DateField {
    /// XER: `TASK.early_start_date`.
    EarlyStart,
    /// XER: `TASK.early_end_date`.
    EarlyFinish,
    /// XER: `TASK.late_start_date`.
    LateStart,
    /// XER: `TASK.late_end_date`.
    LateFinish,
    /// XER: `TASK.restart_date`.
    RemainingEarlyStart,
    /// XER: `TASK.reend_date`.
    RemainingEarlyFinish,
    /// XER: `TASK.rem_late_start_date`.
    RemainingLateStart,
    /// XER: `TASK.rem_late_end_date`.
    RemainingLateFinish,
    /// XER: `TASK.act_start_date`. An input, kept so a chain can end on it.
    ActualStart,
    /// XER: `TASK.act_end_date`. An input, kept so a chain can end on it.
    ActualFinish,
    /// The start leveling gives the activity (TF-043, item 17). Not stored
    /// in files.
    LeveledStart,
    /// The finish leveling gives the activity (TF-043, item 17). Not stored
    /// in files.
    LeveledFinish,
    /// The latest start in the leveled schedule, from the backward pass over
    /// the leveled dates (TF-043, item 23). Not stored in files.
    LeveledLateStart,
    /// The latest finish in the leveled schedule, from the backward pass over
    /// the leveled dates (TF-043, item 23). Not stored in files.
    LeveledLateFinish,
}

impl DateField {
    /// Whether leveling gives this date (TF-043, items 17 and 23). Such
    /// dates aren't stored in files.
    #[must_use]
    pub const fn is_leveled(self) -> bool {
        matches!(
            self,
            Self::LeveledStart
                | Self::LeveledFinish
                | Self::LeveledLateStart
                | Self::LeveledLateFinish
        )
    }
}

/// What controlled a computed date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateProvenance {
    /// A relationship drove this date. In the forward pass `from` is the
    /// predecessor; in the backward pass it is the successor.
    Relationship {
        /// The driving relationship.
        relationship: RelationshipId,
        /// The activity at the other end.
        from: ActivityId,
        /// The date on `from` that drove this one. Walking a chain follows it.
        from_date: DateField,
        /// Relationship type.
        kind: RelationshipType,
        /// Lag applied, in working minutes: the relationship's lag, or what was
        /// left of it if that side of the link had already happened.
        lag: Minutes,
        /// The calendar option the lag was measured on.
        lag_calendar: LagCalendar,
    },
    /// A constraint on the activity.
    Constraint {
        /// Constraint type.
        kind: ConstraintType,
        /// Constraint date.
        date: DateTime,
    },
    /// A date stored for a link to a project outside this schedule.
    ExternalDate {
        /// The external date.
        date: DateTime,
    },
    /// A selected expected finish date controls the activity's finish and
    /// effective remaining duration.
    ExpectedFinish,
    /// Free float was consumed by an as-late-as-possible constraint.
    AsLateAsPossible {
        /// Successor or project boundary that limited the move.
        cause: Box<DateProvenance>,
    },
    /// The project data date.
    DataDate,
    /// The activity's resume date, later than the data date.
    Resume,
    /// An actual date recorded on the activity.
    Actual,
    /// The project planned start.
    ProjectStart,
    /// The project must-finish-by date.
    MustFinishBy,
    /// The project's scheduled finish.
    ProjectFinish,
    /// The latest finish of the projects open together, later than this
    /// project's own finish. Late dates count back from it when float isn't
    /// measured from each project's own finish (TF-031, item 5).
    OpenedProjectsFinish,
    /// The activity has no predecessor (forward) or successor (backward).
    OpenEnd,
    /// This date is another of the activity's own dates plus or minus its
    /// duration, such as a finish that follows from its start.
    Duration {
        /// The date it was measured from.
        from_date: DateField,
    },
    /// The span of a level-of-effort activity's neighbors.
    LoeSpan,
    /// The span of a WBS summary activity's members.
    WbsSummarySpan,
    /// Leveling delayed the start for room on a resource (TF-043, item 18):
    /// started at the working minute before its leveled start, the activity
    /// had no room on `resource` on `day`, the first day of its work without
    /// room, and the lowest resource ID on it.
    ResourceLimit {
        /// The resource.
        resource: ResourceId,
        /// The day.
        day: Date,
        /// The activities using the resource that day, in ID order.
        using: Vec<ActivityId>,
        /// The activities that hand a resource on to it: the predecessors
        /// of the resource links into it (items 22 and 27), in ID order.
        /// Empty when it waited for a limit or a calendar.
        links: Vec<ActivityId>,
    },
    /// Under time-limited leveling, the activity fit at no working minute up
    /// to its late start and went over a limit (TF-043, items 14 and 18): at
    /// its start, `resource` is over its limit on `day`, the first such day,
    /// and the lowest resource ID on it.
    LateStartReached {
        /// The resource.
        resource: ResourceId,
        /// The day.
        day: Date,
    },
    /// Under smoothed leveling, smoothing moved the activity's start here to
    /// even out demand (TF-045, item 8): `resource` is the resource whose
    /// part of the score its last move lowered most, and `from` the start
    /// time-limited placement gave it.
    Smoothed {
        /// The resource.
        resource: ResourceId,
        /// The start before smoothing.
        from: DateTime,
    },
    /// A resource link drove this date (TF-043, items 22 and 27): in the
    /// leveled backward pass `from` is the successor the activity hands the
    /// resource on to.
    ResourceLink {
        /// The activity at the other end.
        from: ActivityId,
        /// The date on `from` that drove this one.
        from_date: DateField,
        /// The resource handed on.
        resource: ResourceId,
        /// The link's lag, in work time on the predecessor's leveling
        /// calendar.
        lag: Minutes,
    },
    /// The float check bounded the leveled late start (TF-043, items 24 and
    /// 27): started any later, the activity had no room on `resource` on
    /// `day`, and no one activity's hand-off took it.
    FloatCheckBound {
        /// The resource.
        resource: ResourceId,
        /// The first day of its work without room on the resource, started a
        /// working minute after the bound.
        day: Date,
        /// The activities using the resource that day, in ID order.
        using: Vec<ActivityId>,
    },
    /// `cause` gave a time the calendar doesn't work, so the date moved.
    CalendarAdjustment {
        /// The time before moving to working time.
        unadjusted: DateTime,
        /// The calendar that moved it.
        calendar: CalendarId,
        /// What gave the unadjusted time.
        cause: Box<DateProvenance>,
    },
}

impl DateProvenance {
    /// A stable name for this cause, for reports and JSON output.
    #[must_use]
    pub const fn origin_code(&self) -> &'static str {
        match self {
            Self::Relationship { .. } => "relationship",
            Self::Constraint { .. } => "constraint",
            Self::ExternalDate { .. } => "external-date",
            Self::ExpectedFinish => "expected-finish",
            Self::AsLateAsPossible { .. } => "as-late-as-possible",
            Self::DataDate => "data-date",
            Self::Resume => "resume",
            Self::Actual => "actual",
            Self::ProjectStart => "project-start",
            Self::MustFinishBy => "must-finish-by",
            Self::ProjectFinish => "project-finish",
            Self::OpenedProjectsFinish => "opened-projects-finish",
            Self::OpenEnd => "open-end",
            Self::Duration { .. } => "duration",
            Self::LoeSpan => "level-of-effort-span",
            Self::WbsSummarySpan => "wbs-summary-span",
            Self::ResourceLimit { .. } => "resource-limit",
            Self::LateStartReached { .. } => "late-start-reached",
            Self::Smoothed { .. } => "smoothed",
            Self::ResourceLink { .. } => "resource-link",
            Self::FloatCheckBound { .. } => "float-check-bound",
            Self::CalendarAdjustment { .. } => "calendar-adjustment",
        }
    }

    /// The underlying cause, looking through calendar and ALAP wrappers.
    #[must_use]
    pub fn driver(&self) -> &Self {
        match self {
            Self::CalendarAdjustment { cause, .. } | Self::AsLateAsPossible { cause } => {
                cause.driver()
            }
            other => other,
        }
    }
}
