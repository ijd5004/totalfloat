//! Tests for the resource critical path and which activities are critical
//! after leveling (`docs/rules/TF-043-resource-leveling.md`, item 25).
//! Monday 2026-01-05 08:00 is the data date; the five-day calendar works
//! 08:00 to 16:00.

use super::fixture::*;
use super::late_tests::hand_off;
use super::link_tests::kim;
use super::tests::{crewed, cross_link, level, level_with, store, store_with};
use crate::{DateField, ResourceLinkSource, ScheduleResult};
use totalfloat_model::{
    ActivityId, CriticalDefinition, Minutes, RelationshipId, RelationshipType, Schedule,
};

/// The activities on the resource critical path, in ID order.
fn path(r: &ScheduleResult) -> Vec<u64> {
    r.activities
        .iter()
        .filter(|(_, a)| a.on_resource_critical_path == Some(true))
        .map(|(id, _)| id.0)
        .collect()
}

/// The activities critical after leveling, in ID order.
fn critical(r: &ScheduleResult) -> Vec<u64> {
    r.activities
        .iter()
        .filter(|(_, a)| a.leveled_critical == Some(true))
        .map(|(id, _)| id.0)
        .collect()
}

/// TF-043, item 25, on Kim's worked example: the resource critical path is
/// A, B, C and G, through the resource link from B to C; the float check's
/// link from E to F has slack and isn't on it.
#[test]
fn kim_s_resource_critical_path() {
    let r = level(&kim()).unwrap();
    assert_eq!(path(&r), [1, 2, 3, 7]);
    assert_eq!(critical(&r), [1, 2, 3, 7]);
    let links = &r.leveling.as_ref().unwrap().resource_links;
    let drives: Vec<(u64, u64, ResourceLinkSource, bool)> = links
        .iter()
        .map(|l| (l.predecessor.0, l.successor.0, l.source, l.driving))
        .collect();
    assert_eq!(
        drives,
        [
            (2, 3, ResourceLinkSource::Placement, true),
            (5, 6, ResourceLinkSource::FloatCheck, false),
        ]
    );
    // The chain back from G's leveled start runs through the link.
    let chain: Vec<(u64, DateField)> = r
        .driving_chain(ActivityId(7), DateField::LeveledStart)
        .iter()
        .map(|l| (l.activity.0, l.field))
        .collect();
    assert!(chain.contains(&(2, DateField::LeveledFinish)), "{chain:?}");
}

/// TF-043, item 25, with TF-026 item 7: critical by resource-aware float or
/// by the resource critical path. With a deadline two days after the
/// leveled finish, the path has float.
#[test]
fn critical_by_float_or_by_the_path() {
    let mut s = hand_off();
    s.project.must_finish_by = Some(at("2026-01-08 16:00"));
    let r = level(&s).unwrap();
    assert_eq!(path(&r), [1, 2]);
    assert_eq!(critical(&r), Vec::<u64>::new());
    s.project.options.critical = CriticalDefinition::LongestPath;
    let r = level(&s).unwrap();
    assert_eq!(critical(&r), [1, 2]);
    s.project.options.critical = CriticalDefinition::TotalFloatAtMost(Minutes(16 * 60));
    let r = level(&s).unwrap();
    assert_eq!(critical(&r), [1, 2]);
}

/// TF-043, item 25: a branch ends at a start that waited for a limit to
/// rise, with no link; the explanation names the resource and the day.
#[test]
fn a_path_ends_at_a_start_held_by_a_limit_rise() {
    let mut s = project();
    // One unit an hour, two from Wednesday.
    resource(&mut s, 1, Some(FIVE_DAY), Some(1.0))
        .rates
        .push(rate(11, Some(at("2026-01-07 00:00")), Some(2.0)));
    crewed(&mut s, 1, 8, 1.0);
    // Three units an hour for eight hours: from 13:20 Tuesday.
    crewed(&mut s, 2, 8, 3.0);
    let r = level(&s).unwrap();
    assert_eq!(path(&r), [2]);
    let lines = crate::explain(&s, &r, ActivityId(2), DateField::LeveledStart)
        .unwrap()
        .lines();
    assert_eq!(
        lines,
        [
            "A2 leveled start 2026-01-06 13:20: waited for resource R1: a minute earlier it needed \
          more of it on 2026-01-06 than its limit"
        ]
    );
}

/// Project 2's A102 leads project 1's A1, which leads project 2's A101,
/// each link held by the successor's project, with their stored dates
/// settled.
fn across() -> [Schedule; 2] {
    let fs = RelationshipType::FinishToStart;
    let mut p2 = project_with_id(2);
    task(&mut p2, 101, 8);
    task(&mut p2, 102, 8);
    store(&mut p2);
    let mut p1 = project();
    task(&mut p1, 1, 8);
    cross_link(&mut p1, 1, (2, 102), 1);
    store_with(&mut p1, &[p2.clone()]);
    cross_link(&mut p2, 2, (1, 1), 101);
    let edge = p2.relationships.get_mut(&RelationshipId(2)).unwrap();
    edge.kind = fs;
    store_with(&mut p2, &[p1.clone()]);
    [p1, p2]
}

/// TF-043, items 19 and 25: project 2's path runs back from A101 through
/// project 1's A1 to its own A102.
#[test]
fn a_path_across_two_projects_opened_together() {
    let [p1, p2] = across();
    let all = [p1.clone(), p2.clone()];
    let r2 = level_with(&p2, &all);
    assert_eq!(
        r2.activities[&ActivityId(101)].leveled_start,
        Some(at("2026-01-07 08:00"))
    );
    assert_eq!(path(&r2), [101, 102]);
    let r1 = level_with(&p1, &all);
    assert_eq!(path(&r1), [1]);
}
