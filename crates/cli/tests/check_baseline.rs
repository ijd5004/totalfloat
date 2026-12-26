//! `totalfloat check --baseline`: DCMA checks 11 (missed tasks) and 14
//! (baseline execution index) against an earlier update (docs/CHECKS.md).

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
    assert!(matches!(code, Some(0 | 3)), "{args:?}: {stdout}{stderr}");
    stdout
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A baseline with the data date Monday 2026-01-05 08:00, and an update a
/// week later. The baseline has D, C and A due by the update's data date. In
/// the update C finished early, D finished late, A is still in progress,
/// and E is new.
fn updates(dir: &Path) -> (PathBuf, PathBuf) {
    let path = |name: &str| dir.join(name);
    std::fs::write(
        path("build.json"),
        r#"[
  {"op":"add_activity","code":"A","name":"Excavate","wbs":"PLAN","duration":"24h"},
  {"op":"add_activity","code":"B","name":"Pour","wbs":"PLAN","duration":"80h"},
  {"op":"add_activity","code":"C","name":"Fence","wbs":"PLAN","duration":"16h"},
  {"op":"add_activity","code":"D","name":"Survey","wbs":"PLAN","duration":"8h"},
  {"op":"add_activity","code":"M","name":"Handover","wbs":"PLAN","activity_type":"finish-milestone"},
  {"op":"add_link","predecessor":"A","successor":"B"},
  {"op":"add_link","predecessor":"B","successor":"M"}
]"#,
    )
    .unwrap();
    std::fs::write(
        path("update.json"),
        r#"[
  {"op":"set_progress","activity":"C","actual_start":"2026-01-05 08:00","actual_finish":"2026-01-06 10:00"},
  {"op":"set_progress","activity":"D","actual_start":"2026-01-08 08:00","actual_finish":"2026-01-09 17:00"},
  {"op":"set_progress","activity":"A","actual_start":"2026-01-05 08:00","remaining":"16h"},
  {"op":"add_activity","code":"E","name":"Signage","wbs":"PLAN","duration":"8h"}
]"#,
    )
    .unwrap();
    let (previous, current) = (path("previous.xer"), path("current.xer"));
    ok(&[
        "new",
        "--code",
        "PLAN",
        "--name",
        "Plant",
        "--data-date",
        "2026-01-05 08:00",
        "--edits",
        text(&path("build.json")),
        "-o",
        text(&previous),
    ]);
    ok(&[
        "edit",
        text(&previous),
        "--data-date",
        "2026-01-12 08:00",
        "--edits",
        text(&path("update.json")),
        "-o",
        text(&current),
    ]);
    (previous, current)
}

fn check_of<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["projects"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()
}

#[test]
fn missed_tasks_and_the_baseline_execution_index_read_the_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates(dir.path());
    let args = [
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--json",
    ];
    let report: Value = serde_json::from_str(&ok(&args)).unwrap();
    let missed = check_of(&report, "dcma-11-missed-tasks");
    assert_eq!(missed["outcome"], "fail", "{missed}");
    assert_eq!(
        (&missed["offenders"], &missed["population"]),
        (&2.into(), &3.into())
    );
    assert_eq!(missed["listed"], serde_json::json!(["A", "D"]));
    assert_eq!(
        missed["measure"],
        "66.7%, limit 5%; 1 in only one of the file and the baseline, left out"
    );
    let index = check_of(&report, "dcma-14-bei");
    assert_eq!(index["outcome"], "fail", "{index}");
    assert_eq!(index["listed"], serde_json::json!(["A"]));
    assert_eq!(
        index["measure"],
        "0.67 (2 finished of 3 due), limit 0.95; 1 in only one of the file and the baseline, left out"
    );
    // The text report shows both.
    let human = ok(&["check", text(&current), "--baseline", text(&previous)]);
    assert!(human.contains("FAIL Missed tasks: 66.7%"), "{human}");
    assert!(
        human.contains("FAIL Baseline execution index: 0.67"),
        "{human}"
    );
    // Without a baseline, both are n/a.
    let plain: Value = serde_json::from_str(&ok(&["check", text(&current), "--json"])).unwrap();
    assert_eq!(
        check_of(&plain, "dcma-11-missed-tasks")["outcome"],
        "not-applicable"
    );
    assert_eq!(check_of(&plain, "dcma-14-bei")["outcome"], "not-applicable");
}

#[test]
fn the_config_sets_both_limits() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates(dir.path());
    let config = dir.path().join("limits.toml");
    std::fs::write(
        &config,
        "missed_tasks_percent = 70.0\nbaseline_execution_index = 0.6\n",
    )
    .unwrap();
    let report: Value = serde_json::from_str(&ok(&[
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--config",
        text(&config),
        "--json",
    ]))
    .unwrap();
    assert_eq!(check_of(&report, "dcma-11-missed-tasks")["outcome"], "pass");
    assert_eq!(check_of(&report, "dcma-14-bei")["outcome"], "pass");
}

#[test]
fn a_history_point_is_a_baseline_and_a_missing_project_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates(dir.path());
    let store = dir.path().join("previous.tfdb");
    ok(&[
        "history",
        "init",
        text(&previous),
        "-m",
        "Baseline",
        "--author",
        "Pat",
    ]);
    let point = format!("{}@main", text(&store));
    let from_store: Value = serde_json::from_str(&ok(&[
        "check",
        text(&current),
        "--baseline",
        &point,
        "--json",
    ]))
    .unwrap();
    let from_file: Value = serde_json::from_str(&ok(&[
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--json",
    ]))
    .unwrap();
    for id in ["dcma-11-missed-tasks", "dcma-14-bei"] {
        assert_eq!(
            check_of(&from_store, id)["measure"],
            check_of(&from_file, id)["measure"],
            "{id}"
        );
    }
    let (code, _, stderr) = run(&[
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--baseline-project",
        "999999",
    ]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("no-such-project"), "{stderr}");
    let (code, _, stderr) = run(&["check", text(&current), "--baseline-project", "1"]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("missing-argument"), "{stderr}");
}

/// NDIA PASEG §10.4.5 and §10.4.6 (#255). The baseline, a week earlier,
/// forecast A, C and D to finish by the update's data date; C and D did.
/// The project has no required finish, so float runs to the baseline's
/// finish, and without a baseline the total float consumption index can't
/// answer.
#[test]
fn the_execution_and_float_consumption_indexes_read_the_previous_update() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates(dir.path());
    let args = [
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--json",
    ];
    let report: Value = serde_json::from_str(&ok(&args)).unwrap();
    let index = check_of(&report, "current-execution-index");
    assert_eq!(index["outcome"], "fail", "{index}");
    assert_eq!(index["listed"], serde_json::json!(["A"]));
    assert_eq!(
        index["measure"],
        "0.67 (2 finished of 3 forecast from 2026-01-05 08:00 to 2026-01-12 08:00), limit 0.8; \
         1 in only one of the file and the baseline, left out"
    );
    let float = check_of(&report, "total-float-consumption-index");
    assert_ne!(float["outcome"], "not-applicable", "{float}");
    let measure = float["measure"].as_str().unwrap();
    assert!(
        measure.contains("in elapsed time; at this rate"),
        "{measure}"
    );
    assert!(measure.contains("to the baseline finish"), "{measure}");

    let plain: Value = serde_json::from_str(&ok(&["check", text(&current), "--json"])).unwrap();
    for id in ["current-execution-index", "total-float-consumption-index"] {
        assert_eq!(check_of(&plain, id)["outcome"], "not-applicable", "{id}");
    }

    // Limits from the config change the outcomes.
    let config = dir.path().join("indexes.toml");
    std::fs::write(
        &config,
        "current_execution_index = 0.6\ntotal_float_consumption_index = -100.0\n",
    )
    .unwrap();
    let mut with_config = args.to_vec();
    with_config.extend(["--config", text(&config)]);
    let report: Value = serde_json::from_str(&ok(&with_config)).unwrap();
    for id in ["current-execution-index", "total-float-consumption-index"] {
        assert_eq!(check_of(&report, id)["outcome"], "pass", "{id}");
    }
}
