//! `totalfloat brief` against the commands behind each of its sections.

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn run(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .args(args)
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    assert!(
        matches!(out.status.code(), Some(0 | 3)),
        "{args:?}: {stdout}{stderr}"
    );
    stdout
}

fn json(args: &[&str]) -> Value {
    serde_json::from_str(&run(args)).unwrap()
}

/// Two updates a week apart. The previous one forecasts A and C to finish
/// before the current data date and B to start before it. The current one
/// finishes C only, leaves B unstarted, lengthens B and constrains M.
fn updates(dir: &Path) -> (PathBuf, PathBuf) {
    let path = |name: &str| dir.join(name);
    std::fs::write(
        path("build.json"),
        r#"[
  {"op":"add_activity","code":"A","name":"Excavate","wbs":"PLAN","duration":"24h"},
  {"op":"add_activity","code":"B","name":"Pour","wbs":"PLAN","duration":"80h"},
  {"op":"add_activity","code":"C","name":"Fence","wbs":"PLAN","duration":"16h"},
  {"op":"add_activity","code":"M","name":"Handover","wbs":"PLAN","activity_type":"finish-milestone"},
  {"op":"add_link","predecessor":"A","successor":"B"},
  {"op":"add_link","predecessor":"B","successor":"M"}
]"#,
    )
    .unwrap();
    std::fs::write(
        path("update.json"),
        r#"[
  {"op":"set_progress","activity":"C","actual_start":"2026-01-05 08:00","actual_finish":"2026-01-06 17:00"},
  {"op":"set_progress","activity":"A","actual_start":"2026-01-05 08:00","remaining":"16h"},
  {"op":"set_duration","activity":"B","original":"96h"},
  {"op":"set_constraint","activity":"M","constraint":"finish-on-or-before","date":"2026-03-02 17:00"}
]"#,
    )
    .unwrap();
    let text = |p: &PathBuf| p.to_str().unwrap().to_owned();
    let (previous, current) = (path("previous.xer"), path("current.xer"));
    run(&[
        "new",
        "--code",
        "PLAN",
        "--name",
        "Plant",
        "--data-date",
        "2026-01-05 08:00",
        "--edits",
        &text(&path("build.json")),
        "-o",
        &text(&previous),
    ]);
    run(&[
        "edit",
        &text(&previous),
        "--data-date",
        "2026-01-12 08:00",
        "--edits",
        &text(&path("update.json")),
        "-o",
        &text(&current),
    ]);
    (previous, current)
}

#[test]
fn each_section_equals_the_command_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates(dir.path());
    let (was, now) = (previous.to_str().unwrap(), current.to_str().unwrap());
    let args = ["brief", now, "--previous", was, "--json"];
    let raw = run(&args);
    assert_eq!(raw, run(&args), "two runs give the same bytes");
    let brief: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(brief["schema"], "totalfloat.brief/1");
    let project = &brief["projects"][0];

    let variance = json(&["variance", now, "--baseline", was, "--json"]);
    let measured = &variance["projects"][0];
    assert_eq!(project["finish"]["date"], measured["finish"]);
    assert_eq!(
        project["finish"]["previous_date"],
        measured["baseline_finish"]
    );
    assert_eq!(
        project["finish"]["variance_hours"],
        measured["finish_variance_hours"]
    );
    let slipped: Vec<&Value> = measured["milestones"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["variance_hours"].as_f64().is_some_and(|v| v < 0.0))
        .collect();
    assert_ne!(slipped.len(), 0);
    let listed = project["milestones"]["listed"].as_array().unwrap();
    assert_eq!(project["milestones"]["slipped"], slipped.len());
    for (brief, variance) in listed.iter().zip(&slipped) {
        assert_eq!(brief["code"], variance["code"]);
        assert_eq!(brief["date"], variance["current"]);
        assert_eq!(brief["variance_hours"], variance["variance_hours"]);
    }

    let attribution = json(&["attribute", was, now, "--json"]);
    let replayed = &attribution["projects"][0];
    let steps: Vec<&Value> = replayed["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|step| step["edits"].as_u64() != Some(0))
        .collect();
    let why = &project["why"];
    assert_ne!(steps.len(), 0);
    assert_eq!(why["steps"].as_array().unwrap().len(), steps.len());
    for (brief, step) in why["steps"].as_array().unwrap().iter().zip(steps) {
        assert_eq!(brief["kind"], step["kind"]);
        assert_eq!(brief["edits"], step["edits"]);
        assert_eq!(brief["date"], step["finish"]["date"]);
        assert_eq!(brief["moved_hours"], step["finish"]["moved_hours"]);
    }
    assert_eq!(why["total_hours"], replayed["finish"]["total_hours"]);
    assert_eq!(why["residual_hours"], replayed["finish"]["residual_hours"]);

    let diff = json(&["diff", was, now, "--json"]);
    let compared = &diff["projects"][0];
    assert_eq!(
        project["critical"]["joined"],
        compared["counts"]["became_critical"]
    );
    assert_eq!(
        project["critical"]["left"],
        compared["counts"]["left_critical"]
    );
    let look = &project["worth_a_look"];
    assert_eq!(look["flagged"], compared["counts"]["findings"]);
    assert_ne!(look["flagged"], 0);
    assert_eq!(look["findings"][0], compared["findings"][0]);

    let trend = json(&["trend", was, now, "--json"]);
    let points = trend["projects"][0]["points"].as_array().unwrap();
    let critical = &project["critical"];
    assert_eq!(
        critical["previous_lowest_float_hours"],
        points[0]["lowest_float_hours"]
    );
    assert_eq!(
        critical["lowest_float_hours"],
        points[1]["lowest_float_hours"]
    );
    assert_eq!(critical["negative_float"], points[1]["negative_float"]);

    // Due and not done: A and C were forecast to finish and C did; B was
    // forecast to start and didn't.
    let due = &project["due"];
    assert_eq!(due["finishes"], 1);
    assert_eq!(due["late_finishes"][0]["code"], "A");
    assert_eq!(due["starts"], 1);
    assert_eq!(due["late_starts"][0]["code"], "B");

    // Next: the look-ahead report's rows.
    let look_ahead = run(&["report", "look-ahead", now, "--format", "csv"]);
    assert_eq!(
        project["next"]["activities"],
        look_ahead.lines().count() - 1
    );
}

#[test]
fn without_a_baseline_the_variance_is_absent_and_the_text_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates(dir.path());
    let (was, now) = (previous.to_str().unwrap(), current.to_str().unwrap());
    let brief = json(&["brief", now, "--previous", was, "--json"]);
    assert!(brief.get("baseline").is_none());
    assert!(brief["projects"][0]["finish"].get("baseline").is_none());
    let text = run(&["brief", now, "--previous", was]);
    assert!(text.contains("No baseline was given."), "{text}");

    let based = json(&["brief", now, "--previous", was, "--baseline", was, "--json"]);
    let finish = &based["projects"][0]["finish"];
    assert_eq!(
        finish["baseline"]["variance_hours"],
        finish["variance_hours"]
    );
    let capped = json(&["brief", now, "--previous", was, "--top", "0", "--json"]);
    let project = &capped["projects"][0];
    assert_eq!(project["why"]["steps"], serde_json::json!([]));
    assert_eq!(project["due"]["late_finishes"], serde_json::json!([]));
    assert_eq!(project["due"]["finishes"], 1);
    let markdown = run(&["brief", now, "--previous", was, "--markdown"]);
    assert!(markdown.contains("### Due and not done"), "{markdown}");
}

#[test]
fn a_store_takes_the_point_trend_lists_before_the_head() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, _) = updates(dir.path());
    let store = dir.path().join("previous.tfdb");
    let store_text = store.to_str().unwrap();
    let update = dir.path().join("update.json");
    run(&[
        "history",
        "init",
        previous.to_str().unwrap(),
        "-m",
        "First update",
    ]);
    run(&["history", "baseline", store_text, "contract"]);
    run(&[
        "edit",
        store_text,
        "--data-date",
        "2026-01-12 08:00",
        "--edits",
        update.to_str().unwrap(),
        "-m",
        "Second update",
    ]);
    // A later changeset at the same data date replaces it in the trend.
    run(&["edit", store_text, "--duration", "B=104h", "-m", "Revision"]);
    let trend = json(&["trend", store_text, "--json"]);
    let points = trend["projects"][0]["points"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    let brief = json(&["brief", store_text, "--baseline", "contract", "--json"]);
    assert_eq!(brief["previous"], points[0]["source"]);
    assert_eq!(
        brief["projects"][0]["previous_data_date"],
        points[0]["data_date"]
    );
    assert_eq!(brief["baseline"], format!("{store_text}@contract").as_str());
    assert!(brief["projects"][0]["finish"]["baseline"].is_object());

    // A changeset has no branch to walk back from, so it needs --previous.
    let head = points[1]["changeset"].as_str().unwrap();
    let point = format!("{store_text}@{head}");
    let out = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .args(["brief", &point, "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["error"]["code"], "brief-inputs");
    let earlier = points[0]["changeset"].as_str().unwrap();
    let previous = format!("{store_text}@{earlier}");
    let pinned = json(&["brief", &point, "--previous", &previous, "--json"]);
    assert_eq!(
        pinned["projects"][0]["previous_data_date"],
        points[0]["data_date"]
    );
}
