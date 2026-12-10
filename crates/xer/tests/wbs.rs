//! Deleted WBS nodes written back (TF-034 item 11): an empty node's
//! `PROJWBS` row goes with its notes and UDF values, and nothing else changes.
#![allow(clippy::unwrap_used, reason = "test code")]

use std::path::Path;

use totalfloat_model as m;
use totalfloat_xer::raw::{self, RawXer};
use totalfloat_xer::rawdiff::diff_lines;
use totalfloat_xer::{PatchError, patch, to_model};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn read(name: &str) -> RawXer {
    raw::read(std::fs::read(root().join("fixtures/xer").join(name)).unwrap()).unwrap()
}

fn bytes(xer: &RawXer) -> Vec<u8> {
    let mut out = Vec::new();
    xer.write(&mut out).unwrap();
    out
}

/// WBS 12 holds a UDF value in `model-mapping.xer` and a note in
/// `notebooks.xer`.
const NODE: m::WbsId = m::WbsId(12);

/// `NODE` emptied into its parent, as edits to its activities and nodes
/// would leave it, and the schedule that's then written without it.
fn emptied(raw: &RawXer) -> (m::Schedule, m::Schedule) {
    let mut s = to_model(raw).0.swap_remove(0);
    let parent = s.wbs[&NODE].parent.unwrap();
    for a in s.activities.values_mut().filter(|a| a.wbs == NODE) {
        a.wbs = parent;
    }
    for w in s.wbs.values_mut().filter(|w| w.parent == Some(NODE)) {
        w.parent = Some(parent);
    }
    let emptied = to_model(&raw::read(bytes(&patch(raw, &s).unwrap())).unwrap())
        .0
        .swap_remove(0);
    let mut without = emptied.clone();
    without.wbs.remove(&NODE);
    (emptied, without)
}

/// The rows of `table` that give `column` the value `id`.
fn rows_naming(raw: &RawXer, table: &str, column: &str, id: u64) -> usize {
    raw.tables()
        .iter()
        .filter(|t| t.name == table)
        .map(|t| {
            let at = t.field_index(column).unwrap();
            t.rows
                .iter()
                .filter(|row| row.get(at) == Some(id.to_string().as_str()))
                .count()
        })
        .sum()
}

#[test]
fn an_empty_node_goes_with_its_udf_values() {
    let raw = read("model-mapping.xer");
    let (emptied, without) = emptied(&raw);
    assert!(!emptied.wbs[&NODE].udfs.is_empty());
    let before = raw::read(bytes(&patch(&raw, &emptied).unwrap())).unwrap();
    let out = patch(&before, &without).unwrap();
    let written = bytes(&out);
    let d = diff_lines(before.source(), &written);
    // The node's row and its one UDF value; nothing added.
    assert_eq!((d.removed.len(), d.added.len()), (2, 0), "{d:?}");
    let back = raw::read(written).unwrap();
    assert_eq!(rows_naming(&back, "PROJWBS", "wbs_id", NODE.0), 0);
    assert_eq!(rows_naming(&back, "UDFVALUE", "fk_id", NODE.0), 0);
    let schedules = to_model(&back).0;
    let read_back = schedules.into_iter().next().unwrap();
    assert!(!read_back.wbs.contains_key(&NODE));
    assert_eq!(read_back.validate(), []);
    assert_eq!(read_back.activities, without.activities);
}

#[test]
fn an_empty_node_goes_with_its_notes() {
    let raw = read("notebooks.xer");
    let (emptied, without) = emptied(&raw);
    assert!(!emptied.wbs[&NODE].notes.is_empty());
    let before = raw::read(bytes(&patch(&raw, &emptied).unwrap())).unwrap();
    let back = raw::read(bytes(&patch(&before, &without).unwrap())).unwrap();
    assert_eq!(rows_naming(&back, "PROJWBS", "wbs_id", NODE.0), 0);
    assert_eq!(rows_naming(&back, "WBSMEMO", "wbs_id", NODE.0), 0);
    let read_back = to_model(&back).0.swap_remove(0);
    assert_eq!(read_back.validate(), []);
}

/// A note the mapping leaves out, under a topic the file lacks, goes too.
#[test]
fn an_empty_node_goes_with_notes_the_model_left_out() {
    let mut raw = read("notebooks.xer");
    let t = raw.table_index("WBSMEMO").unwrap();
    let column = raw.tables()[t].field_index("memo_type_id").unwrap();
    raw.set_cell(t, 0, column, "99").unwrap();
    let raw = raw::read(bytes(&raw)).unwrap();
    let (emptied, without) = emptied(&raw);
    assert!(emptied.wbs[&NODE].notes.is_empty());
    let before = raw::read(bytes(&patch(&raw, &emptied).unwrap())).unwrap();
    assert_eq!(rows_naming(&before, "WBSMEMO", "wbs_id", NODE.0), 1);
    let back = raw::read(bytes(&patch(&before, &without).unwrap())).unwrap();
    assert_eq!(rows_naming(&back, "WBSMEMO", "wbs_id", NODE.0), 0);
}

#[test]
fn a_node_something_still_names_isn_t_written_away() {
    let raw = read("model-mapping.xer");
    let full = to_model(&raw).0.swap_remove(0);
    // An activity in it.
    let mut s = full.clone();
    let held = s.activities.values().find(|a| a.wbs == NODE).unwrap().id;
    s.wbs.remove(&NODE);
    assert_eq!(
        patch(&raw, &s).unwrap_err(),
        PatchError::DanglingActivity(held)
    );
    // The project's own node.
    let mut s = full.clone();
    let own = s.wbs.values().find(|w| w.is_project_node).unwrap().id;
    s.wbs.remove(&own);
    assert_eq!(patch(&raw, &s).unwrap_err(), PatchError::Unsupported("WBS"));
    // A node under it.
    let (emptied, mut without) = emptied(&raw);
    let id = m::WbsId(9000);
    let child = m::Wbs {
        id,
        parent: Some(NODE),
        code: "UNDER".to_owned(),
        is_project_node: false,
        notes: std::collections::BTreeMap::new(),
        udfs: std::collections::BTreeMap::new(),
        source: None,
        ..emptied.wbs[&NODE].clone()
    };
    without.wbs.insert(id, child);
    let before = raw::read(bytes(&patch(&raw, &emptied).unwrap())).unwrap();
    assert_eq!(
        patch(&before, &without).unwrap_err(),
        PatchError::Unsupported("deleting a WBS node with nodes under it")
    );
}

/// `model-mapping.xer` with an issue on A1 (`task_id` 101) in `NODE`, in a
/// table the model doesn't hold.
fn with_an_issue() -> RawXer {
    let text = String::from_utf8(bytes(&read("model-mapping.xer"))).unwrap();
    let at = text.rfind("%E").unwrap();
    let issue = "%T\tPROJISSU\n%F\tissue_id\tproj_id\twbs_id\ttask_id\n%R\t1\t1\t12\t101\n";
    raw::read(format!("{}{issue}{}", &text[..at], &text[at..]).into_bytes()).unwrap()
}

#[test]
fn a_row_the_model_doesn_t_hold_keeps_its_node_until_its_activity_goes() {
    let raw = with_an_issue();
    let (emptied, without) = emptied(&raw);
    let raw = raw::read(bytes(&patch(&raw, &emptied).unwrap())).unwrap();
    assert_eq!(
        patch(&raw, &without).unwrap_err(),
        PatchError::Unsupported(
            "deleting a WBS node that rows the patch writer doesn't hold name, such as thresholds or issues"
        )
    );
    // With A1 deleted, its issue goes with it, and the node can go too.
    let mut gone = without;
    gone.activities.remove(&m::ActivityId(101));
    gone.relationships
        .retain(|_, r| r.predecessor != m::ActivityId(101) && r.successor != m::ActivityId(101));
    gone.assignments
        .retain(|_, a| a.activity != m::ActivityId(101));
    gone.expenses
        .retain(|_, x| x.activity != m::ActivityId(101));
    let back = raw::read(bytes(&patch(&raw, &gone).unwrap())).unwrap();
    assert_eq!(rows_naming(&back, "PROJISSU", "wbs_id", NODE.0), 0);
    assert_eq!(rows_naming(&back, "PROJWBS", "wbs_id", NODE.0), 0);
}
