//! What a batch of edits looks up again and again: each activity's ID by its
//! code, and each activity's successors. Without these, every added link
//! scanned every activity and every link, so a schedule built from text took
//! time that grew with the square of its links.

use std::collections::{BTreeMap, BTreeSet};

use totalfloat_model::{ActivityId, ProjectId, RelationshipId, RelationshipType, Schedule};

/// Lookups for one project, kept across a batch of edits by
/// [`apply_with`](crate::apply_with). Built on first use, kept current by the
/// edits that add activities and links, used as they are by a resource
/// assignment, which changes neither, and dropped by any other edit through
/// `apply_with`. A project with rows added or removed some other way
/// is noticed by its counts and last IDs, and the lookups are built again.
/// A change that keeps those, such as a renamed activity or a link given a
/// new type, isn't: call [`forget`](Self::forget) after changing the project
/// without `apply_with`.
#[derive(Debug, Default)]
pub struct Lookups {
    held: Option<Held>,
}

impl Lookups {
    /// The lookups for `schedule`, built again unless they're current.
    pub(crate) fn current(&mut self, schedule: &Schedule) -> &mut Held {
        let stamp = Stamp::of(schedule);
        if self.held.as_ref().is_some_and(|held| held.stamp != stamp) {
            self.held = None;
        }
        self.held
            .get_or_insert_with(|| Held::build(schedule, stamp))
    }

    /// The lookups for `schedule` if they're current, without building them:
    /// for an edit that only reads them, so it's never slower than searching.
    pub(crate) fn if_current(&self, schedule: &Schedule) -> Option<&Held> {
        self.held
            .as_ref()
            .filter(|held| held.stamp == Stamp::of(schedule))
    }

    /// Drops the lookups, after an edit that may have changed what they hold.
    /// Call it after changing a project without
    /// [`apply_with`](crate::apply_with).
    pub fn forget(&mut self) {
        self.held = None;
    }
}

/// What tells a project's activities and links apart from before: an added
/// row raises the count and the last ID, and a removed one lowers the count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    project: ProjectId,
    activities: (usize, Option<ActivityId>),
    relationships: (usize, Option<RelationshipId>),
}

impl Stamp {
    fn of(schedule: &Schedule) -> Self {
        Self {
            project: schedule.project.id,
            activities: (
                schedule.activities.len(),
                schedule.activities.keys().next_back().copied(),
            ),
            relationships: (
                schedule.relationships.len(),
                schedule.relationships.keys().next_back().copied(),
            ),
        }
    }
}

/// The lookups themselves.
#[derive(Debug)]
pub(crate) struct Held {
    stamp: Stamp,
    /// The first activity with each code, as `Schedule::activity_by_code`
    /// finds it.
    codes: BTreeMap<String, ActivityId>,
    /// Each predecessor's successors, in relationship ID order.
    next: BTreeMap<ActivityId, Vec<(ActivityId, RelationshipType)>>,
}

impl Held {
    fn build(schedule: &Schedule, stamp: Stamp) -> Self {
        let mut codes = BTreeMap::new();
        for activity in schedule.activities.values() {
            codes.entry(activity.code.clone()).or_insert(activity.id);
        }
        let mut next: BTreeMap<ActivityId, Vec<(ActivityId, RelationshipType)>> = BTreeMap::new();
        for link in schedule.relationships.values() {
            next.entry(link.predecessor)
                .or_default()
                .push((link.successor, link.kind));
        }
        Self { stamp, codes, next }
    }

    /// The ID of the first activity with this code. An ID whose activity is
    /// gone or has another code now is looked up again in `schedule`, so a
    /// stale entry never names the wrong activity, or one that isn't there.
    pub(crate) fn id_of(&self, schedule: &Schedule, code: &str) -> Option<ActivityId> {
        let id = self.codes.get(code).copied()?;
        if schedule.activities.get(&id).is_some_and(|a| a.code == code) {
            Some(id)
        } else {
            schedule.activity_by_code(code).map(|a| a.id)
        }
    }

    /// Whether a link of this kind already runs from `predecessor` to
    /// `successor`.
    pub(crate) fn linked(
        &self,
        predecessor: ActivityId,
        successor: ActivityId,
        kind: RelationshipType,
    ) -> bool {
        self.next
            .get(&predecessor)
            .is_some_and(|after| after.contains(&(successor, kind)))
    }

    /// A path of links from `from` to `to`, as `route` finds it.
    pub(crate) fn route(&self, from: ActivityId, to: ActivityId) -> Option<Vec<ActivityId>> {
        let mut came_from = BTreeMap::new();
        let mut seen = BTreeSet::from([from]);
        let mut pending = vec![from];
        while let Some(at) = pending.pop() {
            if at == to {
                let mut path = vec![to];
                let mut step = to;
                while let Some(previous) = came_from.get(&step) {
                    path.push(*previous);
                    step = *previous;
                }
                path.reverse();
                return Some(path);
            }
            for (after, _) in self.next.get(&at).into_iter().flatten() {
                if seen.insert(*after) {
                    came_from.insert(*after, at);
                    pending.push(*after);
                }
            }
        }
        None
    }

    /// Takes in an activity just added to `schedule`.
    pub(crate) fn added_activity(&mut self, schedule: &Schedule, code: &str, id: ActivityId) {
        self.codes.entry(code.to_owned()).or_insert(id);
        self.stamp = Stamp::of(schedule);
    }

    /// Takes in a link just added to `schedule`.
    pub(crate) fn added_link(
        &mut self,
        schedule: &Schedule,
        (predecessor, successor): (ActivityId, ActivityId),
        kind: RelationshipType,
    ) {
        self.next
            .entry(predecessor)
            .or_default()
            .push((successor, kind));
        self.stamp = Stamp::of(schedule);
    }
}
