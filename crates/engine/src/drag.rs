//! Critical path drag (`docs/rules/TF-046-critical-path-drag.md`).
//!
//! An activity's drag is how much it adds to the project's finish: how much
//! earlier the finish comes when its remaining work is taken away and the
//! project is calculated again, capped at its remaining duration.
use std::collections::BTreeMap;

use totalfloat_calendar::WorkCalendar;
use totalfloat_model::{
    Activity, ActivityId, ActivityStatus, ActivityType, Leveling, Minutes, Schedule,
    ScheduleOptions,
};

use crate::{EngineError, cpm};

/// Each activity's critical path drag, for every activity in `schedule`
/// (TF-046).
///
/// `None` for finished work, level of effort and WBS summaries, which have
/// no drag; zero for unfinished work off the longest path, milestones and
/// work with no remaining duration. Each activity on the longest path is
/// calculated again with its remaining duration taken away, and its drag is
/// how much earlier the project's finish (its latest early finish, the end
/// of the longest path) comes, in working time on the activity's own
/// calendar, never more than its remaining duration and never less than
/// zero. The calculation runs without leveling (item 6).
///
/// `projects` are the projects loaded alongside, as for
/// [`schedule_with_projects`](crate::schedule_with_projects).
///
/// # Errors
///
/// As [`schedule_with_projects`](crate::schedule_with_projects), for the
/// schedule or any of the calculations with an activity's work taken away.
pub fn drag(
    schedule: &Schedule,
    options: &ScheduleOptions,
    projects: &[Schedule],
) -> Result<BTreeMap<ActivityId, Option<Minutes>>, EngineError> {
    let mut work = Work::new(schedule, options, projects)?;
    schedule
        .activities
        .keys()
        .map(|id| Ok((*id, work.of(*id)?)))
        .collect()
}

/// One activity's critical path drag, as [`drag`] gives it: `None` for an
/// activity the schedule doesn't hold.
///
/// # Errors
///
/// As [`drag`].
pub fn drag_of(
    schedule: &Schedule,
    options: &ScheduleOptions,
    projects: &[Schedule],
    activity: ActivityId,
) -> Result<Option<Minutes>, EngineError> {
    Work::new(schedule, options, projects)?.of(activity)
}

/// The calculation drag is measured from, and a copy of the schedule to
/// take work away from.
struct Work<'a> {
    schedule: &'a Schedule,
    projects: &'a [Schedule],
    options: ScheduleOptions,
    opened: Option<totalfloat_model::DateTime>,
    base: crate::Calculated,
    without: Schedule,
}

impl<'a> Work<'a> {
    fn new(
        schedule: &'a Schedule,
        options: &ScheduleOptions,
        projects: &'a [Schedule],
    ) -> Result<Self, EngineError> {
        let options = ScheduleOptions {
            leveling: Leveling::Off,
            ..options.clone()
        };
        let opened = cpm::stored_finish(schedule, projects);
        let base = crate::schedule_reusing(schedule, &options, (projects, opened), None)?;
        Ok(Self {
            schedule,
            projects,
            options,
            opened,
            base,
            without: schedule.clone(),
        })
    }

    fn of(&mut self, id: ActivityId) -> Result<Option<Minutes>, EngineError> {
        let Some(activity) = self.schedule.activities.get(&id) else {
            return Ok(None);
        };
        let on_path = self
            .base
            .result
            .activities
            .get(&id)
            .is_some_and(|a| a.values.on_longest_path == Some(true));
        let finish = self.base.result.project.network_finish;
        let finish = match (measured(activity, on_path), finish) {
            (Measure::None, _) => return Ok(None),
            (Measure::Zero, _) | (Measure::Calculate, None) => return Ok(Some(Minutes::ZERO)),
            (Measure::Calculate, Some(finish)) => finish,
        };
        if let Some(a) = self.without.activities.get_mut(&id) {
            a.remaining_duration = Minutes::ZERO;
        }
        let again = crate::schedule_reusing(
            &self.without,
            &self.options,
            (self.projects, self.opened),
            Some(&self.base),
        );
        if let Some(a) = self.without.activities.get_mut(&id) {
            a.remaining_duration = activity.remaining_duration;
        }
        let earlier = again?.result.project.network_finish;
        let calendar = WorkCalendar::new(
            self.schedule
                .calendars
                .get(&cpm::calendar_of(self.schedule, activity)?)
                .ok_or(EngineError::InvalidInput("activity calendar missing"))?,
        )?;
        let gained = earlier
            .filter(|earlier| *earlier < finish)
            .map_or(Minutes::ZERO, |earlier| {
                calendar.work_between(earlier, finish)
            });
        Ok(Some(gained.min(activity.remaining_duration)))
    }
}

/// What [`measured`] decides for an activity.
pub(crate) enum Measure {
    None,
    Zero,
    Calculate,
}

/// Which activities have no drag, which have zero, and which are calculated
/// again (TF-046, items 4 and 5).
pub(crate) fn measured(activity: &Activity, on_path: bool) -> Measure {
    let span = matches!(
        activity.activity_type,
        ActivityType::LevelOfEffort | ActivityType::WbsSummary
    );
    if activity.status == ActivityStatus::Completed || span {
        Measure::None
    } else if !on_path
        || activity.activity_type.is_milestone()
        || activity.remaining_duration <= Minutes::ZERO
    {
        Measure::Zero
    } else {
        Measure::Calculate
    }
}
