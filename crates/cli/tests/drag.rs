//! Critical path drag in `query` and `explain`
//! (docs/rules/TF-046-critical-path-drag.md).

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn ok(args: &[&str]) -> String {
    let (code, stdout, stderr) = run(args);
    assert_eq!(code, Some(0), "{args:?}: {stdout}{stderr}");
    stdout
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A (24h) and B (16h) both lead to C (16h), and the finish milestone M
/// follows C. B has 8 hours of float beside A. D finished before the data
/// date.
fn plant(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // A run before this one left its files, which the commands won't
    // write over.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let edits = dir.join("build.json");
    std::fs::write(
        &edits,
        r#"[
  {"op":"add_activity","code":"A","name":"Excavate","wbs":"PLAN","duration":"24h"},
  {"op":"add_activity","code":"B","name":"Order rebar","wbs":"PLAN","duration":"16h"},
  {"op":"add_activity","code":"C","name":"Pour","wbs":"PLAN","duration":"16h"},
  {"op":"add_activity","code":"D","name":"Survey","wbs":"PLAN","duration":"8h"},
  {"op":"add_activity","code":"M","name":"Handover","wbs":"PLAN","activity_type":"finish-milestone"},
  {"op":"add_link","predecessor":"A","successor":"C"},
  {"op":"add_link","predecessor":"B","successor":"C"},
  {"op":"add_link","predecessor":"C","successor":"M"}
]"#,
    )
    .unwrap();
    let built = dir.join("built.xer");
    ok(&[
        "new",
        "--code",
        "PLAN",
        "--name",
        "Plant",
        "--data-date",
        "2026-01-05 08:00",
        "--edits",
        text(&edits),
        "-o",
        text(&built),
    ]);
    let progress = dir.join("progress.json");
    std::fs::write(
        &progress,
        r#"[
  {"op":"set_progress","activity":"D","actual_start":"2026-01-05 08:00","actual_finish":"2026-01-05 17:00"}
]"#,
    )
    .unwrap();
    let file = dir.join("plant.xer");
    ok(&[
        "edit",
        text(&built),
        "--data-date",
        "2026-01-06 08:00",
        "--edits",
        text(&progress),
        "-o",
        text(&file),
    ]);
    file
}

#[test]
fn query_gives_each_activitys_drag() {
    // TF-046, items 2, 4, 5 and 7.
    let file = plant("drag-query");
    let json = ok(&[
        "query",
        text(&file),
        "--columns",
        "code,drag_hours",
        "--json",
    ]);
    let doc: Value = serde_json::from_str(&json).unwrap();
    let drags: Vec<(String, Value)> = doc["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["code"].as_str().unwrap().to_owned(),
                row["drag_hours"].clone(),
            )
        })
        .collect();
    assert_eq!(
        drags,
        [
            ("A".to_owned(), Value::from(8.0)),
            ("B".to_owned(), Value::from(0.0)),
            ("C".to_owned(), Value::from(16.0)),
            ("D".to_owned(), Value::Null),
            ("M".to_owned(), Value::from(0.0)),
        ]
    );
}

#[test]
fn all_columns_leave_drag_out() {
    let file = plant("drag-all");
    let json = ok(&[
        "query",
        text(&file),
        "--columns",
        "all",
        "--limit",
        "1",
        "--json",
    ]);
    let doc: Value = serde_json::from_str(&json).unwrap();
    let columns = doc["columns"].as_array().unwrap();
    assert!(!columns.contains(&Value::from("drag_hours")));
}

#[test]
fn explain_gives_drag_with_total_float_on_the_longest_path() {
    let file = plant("drag-explain");
    let human = ok(&["explain", text(&file), "A", "--field", "total_float"]);
    assert!(
        human.contains("Drag 8 working hours on this activity's calendar (TF-046)."),
        "{human}"
    );
    let json = ok(&[
        "explain",
        text(&file),
        "A",
        "--field",
        "total_float",
        "--json",
    ]);
    let doc: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(doc["drag_hours"], 8.0);

    // B is off the longest path, so there's no drag line.
    let json = ok(&[
        "explain",
        text(&file),
        "B",
        "--field",
        "total_float",
        "--json",
    ]);
    let doc: Value = serde_json::from_str(&json).unwrap();
    assert!(doc.get("drag_hours").is_none(), "{doc}");
}
