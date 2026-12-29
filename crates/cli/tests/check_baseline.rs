//! `totalfloat check --baseline`: DCMA checks 11 (missed tasks) and 14
//! (baseline execution index) against an earlier update (docs/CHECKS.md),
//! and `query --baseline` with an MS Project XML baseline.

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
    updates_finishing(dir, None)
}

/// [`updates`], with a required finish when `must_finish` names one.
fn updates_finishing(dir: &Path, must_finish: Option<&str>) -> (PathBuf, PathBuf) {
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
    let mut new = vec![
        "new",
        "--code",
        "PLAN",
        "--name",
        "Plant",
        "--data-date",
        "2026-01-05 08:00",
    ];
    if let Some(date) = must_finish {
        new.extend(["--must-finish", date]);
    }
    let edits = path("build.json");
    new.extend(["--edits", text(&edits), "-o", text(&previous)]);
    ok(&new);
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
/// The project has no required finish, so the total float consumption
/// index can't answer, with a baseline or without.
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
    // No required finish: the float consumption index can't answer.
    assert_eq!(
        check_of(&report, "total-float-consumption-index")["measure"],
        "the project has no required finish date"
    );

    let plain: Value = serde_json::from_str(&ok(&["check", text(&current), "--json"])).unwrap();
    for id in ["current-execution-index", "total-float-consumption-index"] {
        assert_eq!(check_of(&plain, id)["outcome"], "not-applicable", "{id}");
    }

    // Limits from the config change the outcomes.
    let config = dir.path().join("indexes.toml");
    std::fs::write(&config, "current_execution_index = 0.6\n").unwrap();
    let mut with_config = args.to_vec();
    with_config.extend(["--config", text(&config)]);
    let report: Value = serde_json::from_str(&ok(&with_config)).unwrap();
    assert_eq!(
        check_of(&report, "current-execution-index")["outcome"],
        "pass"
    );
}

/// The float consumption index passes or fails only with a baseline. With a
/// required finish the forecast misses, it fails against a baseline, and a
/// plain check of the same file shows the measure as n/a and exits as it
/// did before the check was added.
#[test]
fn the_float_consumption_index_fails_only_with_a_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = updates_finishing(dir.path(), Some("2026-01-16 17:00"));
    let against: Value = serde_json::from_str(&ok(&[
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--json",
    ]))
    .unwrap();
    let float = check_of(&against, "total-float-consumption-index");
    assert_eq!(float["outcome"], "fail", "{float}");
    let measure = float["measure"].as_str().unwrap().to_owned();
    assert!(
        measure.contains("days of float to the required finish"),
        "{measure}"
    );

    let (code, stdout, stderr) = run(&["check", text(&current), "--json"]);
    let plain: Value = serde_json::from_str(&stdout).unwrap();
    let alone = check_of(&plain, "total-float-consumption-index");
    assert_eq!(alone["outcome"], "not-applicable", "{alone}");
    assert_eq!(
        alone["measure"],
        format!("{measure}; it counts with a baseline")
    );
    let others_failed = plain["projects"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["outcome"] == "fail");
    assert_eq!(code, Some(if others_failed { 3 } else { 0 }), "{stderr}");

    // Limits from the config change the outcome against a baseline.
    let config = dir.path().join("lenient.toml");
    std::fs::write(&config, "total_float_consumption_index = -100.0\n").unwrap();
    let lenient: Value = serde_json::from_str(&ok(&[
        "check",
        text(&current),
        "--baseline",
        text(&previous),
        "--config",
        text(&config),
        "--json",
    ]))
    .unwrap();
    assert_eq!(
        check_of(&lenient, "total-float-consumption-index")["outcome"],
        "pass"
    );
}

/// A plain check, with no baseline, exits as it did before the two indexes
/// were added: on every XER fixture both are n/a, so neither can count
/// towards `failed`, which sets the exit code.
#[test]
fn a_plain_check_never_fails_on_the_indexes() {
    let mut files: Vec<PathBuf> = std::fs::read_dir("../../fixtures/xer")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "xer"))
        .collect();
    files.sort();
    assert!(files.len() > 10, "{files:?}");
    let mut checked = 0;
    for file in &files {
        let (code, stdout, _) = run(&["check", text(file), "--json"]);
        let report: Value = serde_json::from_str(&stdout).unwrap();
        if let Some(error) = report.get("error") {
            // A file check refuses fails before any check runs.
            assert_eq!(code, Some(1), "{file:?}: {error}");
            continue;
        }
        for project in report["projects"].as_array().unwrap() {
            for check in project["checks"].as_array().unwrap() {
                if ["current-execution-index", "total-float-consumption-index"]
                    .contains(&check["id"].as_str().unwrap())
                {
                    assert_eq!(check["outcome"], "not-applicable", "{file:?}: {check}");
                }
            }
        }
        // `failed` counts every failure, the file's own thresholds included.
        let failed = report["failed"].as_u64().unwrap();
        assert_eq!(code, Some(if failed > 0 { 3 } else { 0 }), "{file:?}");
        checked += 1;
    }
    assert!(checked > 10, "{checked}");
}

const TWO_PROJECTS: &str = "../../fixtures/xer/two-projects.xer";
const UNREADABLE_LAGS: &str = "../../fixtures/xer/unreadable-lags.xer";

/// `two-projects.xer` with its data dates a week later, 2026-01-12 08:00.
/// In the fixture A1 (SYN1) has its early finish on 2026-01-10 and B1 (SYN2)
/// on 2026-01-06, so both are due by the later data date and neither has
/// finished.
fn a_week_later(dir: &Path) -> PathBuf {
    let text = std::fs::read_to_string(TWO_PROJECTS).unwrap();
    let mut table = "";
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            if let Some(name) = line.strip_prefix("%T\t") {
                table = name.trim_end();
            }
            if table == "PROJECT" && line.starts_with("%R\t") {
                line.replace("2026-01-05 08:00", "2026-01-12 08:00")
            } else {
                line.to_owned()
            }
        })
        .collect();
    let path = dir.join("later.xer");
    std::fs::write(&path, lines.join("\n")).unwrap();
    path
}

fn measured(report: &Value, id: &str) -> (Value, Value) {
    let check = check_of(report, id);
    (check["outcome"].clone(), check["listed"].clone())
}

/// `--baseline-project` names which of the baseline's projects this file's
/// project is measured against.
#[test]
fn baseline_project_picks_the_baseline_s_project() {
    let dir = tempfile::tempdir().unwrap();
    let later = a_week_later(dir.path());
    let against = |baseline_project: &str| -> Value {
        let (code, stdout, stderr) = run(&[
            "check",
            text(&later),
            "--project",
            "1",
            "--baseline",
            TWO_PROJECTS,
            "--baseline-project",
            baseline_project,
            "--json",
        ]);
        assert_eq!(code, Some(3), "{stderr}");
        serde_json::from_str(&stdout).unwrap()
    };
    // SYN1 against its own earlier self: A1 was due and hasn't finished.
    let own = against("1");
    assert_eq!(
        measured(&own, "dcma-11-missed-tasks"),
        (Value::from("fail"), serde_json::json!(["A1"]))
    );
    assert_eq!(
        check_of(&own, "dcma-14-bei")["measure"],
        "0.00 (0 finished of 1 due), limit 0.95"
    );
    // SYN1 against SYN2: no activity is in both, so nothing is due, and the
    // measure counts the two left out (A1 here, B1 there).
    let other = against("2");
    let missed = check_of(&other, "dcma-11-missed-tasks");
    assert_eq!(missed["outcome"], "not-applicable");
    assert_eq!(
        missed["measure"],
        "no activity's baseline finish is on or before the data date; 2 in only one of the \
         file and the baseline, left out"
    );
    // Without --project, one baseline project can't stand for both.
    let (code, _, stderr) = run(&[
        "check",
        text(&later),
        "--baseline",
        TWO_PROJECTS,
        "--baseline-project",
        "1",
    ]);
    assert_eq!(code, Some(1));
    assert!(stderr.contains("needs-project"), "{stderr}");
}

/// A baseline that lost rows in mapping is refused, since a lost row would
/// read as an activity or link taken out, with the rows named.
#[test]
fn a_baseline_that_lost_rows_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (_, current) = updates(dir.path());
    let (code, stdout, stderr) = run(&["check", text(&current), "--baseline", UNREADABLE_LAGS]);
    assert_eq!(code, Some(1), "{stdout}");
    assert!(stderr.contains("incomplete-network"), "{stderr}");
    assert!(stderr.contains("TASKPRED row 3"), "{stderr}");
    assert!(stdout.is_empty(), "{stdout}");
}

/// A project `--project` picks alone that pairs with nothing in the
/// baseline gets n/a for checks 11 and 14, when another project in the file
/// pairs; the other checks still run.
#[test]
fn a_project_picked_alone_that_pairs_with_nothing_is_n_a() {
    let dir = tempfile::tempdir().unwrap();
    let later = a_week_later(dir.path());
    let edits = dir.path().join("syn1.json");
    std::fs::write(
        &edits,
        r#"[{"op":"add_activity","code":"A1","name":"Work","wbs":"SYN1","duration":"8h"}]"#,
    )
    .unwrap();
    let baseline = dir.path().join("syn1.xer");
    ok(&[
        "new",
        "--code",
        "SYN1",
        "--name",
        "Synthetic one",
        "--data-date",
        "2026-01-05 08:00",
        "--edits",
        text(&edits),
        "-o",
        text(&baseline),
    ]);
    let report: Value = serde_json::from_str(&ok(&[
        "check",
        text(&later),
        "--project",
        "2",
        "--baseline",
        text(&baseline),
        "--json",
    ]))
    .unwrap();
    assert_eq!(report["projects"][0]["code"], "SYN2");
    for id in ["dcma-11-missed-tasks", "dcma-14-bei"] {
        let check = check_of(&report, id);
        assert_eq!(check["outcome"], "not-applicable", "{id}");
        assert_eq!(
            check["measure"], "no project in the baseline pairs with this one",
            "{id}"
        );
    }
    let checks = report["projects"][0]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 23);
    assert!(checks.iter().any(|c| c["outcome"] != "not-applicable"));
}

/// A synthetic MS Project XML plan whose stored dates are the ones the engine
/// calculates for it.
const XML_PLAN: &str = "../../fixtures/msproject/baseline-plan.xml";

/// The XML plan imported as XER, and an update of it a week later: A1
/// finished on time, A3 late, and A2, due by then, hasn't started.
fn xml_plan_and_update(dir: &Path) -> (PathBuf, PathBuf) {
    let path = |name: &str| dir.join(name);
    let (plan, current) = (path("plan.xer"), path("current.xer"));
    ok(&["import", XML_PLAN, "-o", text(&plan)]);
    // The XML's stored finishes, which an XML baseline reads, are the
    // imported plan's, so the two are the same plan.
    let rows: Value = serde_json::from_str(&ok(&[
        "query",
        text(&plan),
        "--columns",
        "code,early_finish",
        "--json",
    ]))
    .unwrap();
    let finishes: Vec<(&str, &str)> = rows["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["code"].as_str().unwrap(),
                r["early_finish"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        finishes,
        [
            ("A1", "2026-01-06 17:00"),
            ("A2", "2026-01-07 17:00"),
            ("A3", "2026-01-07 17:00"),
            ("A4", "2026-01-14 17:00"),
            ("A5", "2026-01-16 17:00"),
        ]
    );
    std::fs::write(
        path("update.json"),
        r#"[
  {"op":"set_progress","activity":"A1","actual_start":"2026-01-05 08:00","actual_finish":"2026-01-06 17:00"},
  {"op":"set_progress","activity":"A3","actual_start":"2026-01-05 08:00","actual_finish":"2026-01-09 17:00"}
]"#,
    )
    .unwrap();
    ok(&[
        "edit",
        text(&plan),
        "--data-date",
        "2026-01-12 08:00",
        "--edits",
        text(&path("update.json")),
        "-o",
        text(&current),
    ]);
    (plan, current)
}

/// `check --baseline plan.xml` gives the checks against a baseline that the
/// same plan as XER gives (#313).
#[test]
fn an_ms_project_xml_baseline_checks_as_the_same_plan_in_xer() {
    let dir = tempfile::tempdir().unwrap();
    let (plan, current) = xml_plan_and_update(dir.path());
    let check = |baseline: &str| -> Value {
        serde_json::from_str(&ok(&[
            "check",
            text(&current),
            "--baseline",
            baseline,
            "--json",
        ]))
        .unwrap()
    };
    let (xer, xml) = (check(text(&plan)), check(XML_PLAN));
    for id in [
        "dcma-11-missed-tasks",
        "dcma-14-bei",
        "current-execution-index",
        "total-float-consumption-index",
    ] {
        assert_eq!(check_of(&xml, id), check_of(&xer, id), "{id}");
    }
    let missed = check_of(&xml, "dcma-11-missed-tasks");
    assert_eq!(missed["outcome"], "fail", "{missed}");
    assert_eq!(
        missed["listed"],
        serde_json::json!(["A2", "A3"]),
        "{missed}"
    );
    let index = check_of(&xml, "dcma-14-bei");
    assert_eq!(index["listed"], serde_json::json!(["A2"]), "{index}");
}

/// `query --baseline plan.xml` matches activities by Activity ID, as the same
/// plan as XER does, and gives the XML's stored dates (#313).
#[test]
fn query_matches_an_ms_project_xml_baseline_by_activity_id() {
    let dir = tempfile::tempdir().unwrap();
    let (plan, current) = xml_plan_and_update(dir.path());
    let query = |baseline: &str| -> Value {
        serde_json::from_str(&ok(&[
            "query",
            text(&current),
            "--baseline",
            baseline,
            "--columns",
            "code,baseline_start,baseline_finish,finish_variance_hours",
            "--json",
        ]))
        .unwrap()
    };
    let (xer, xml) = (query(text(&plan)), query(XML_PLAN));
    assert_eq!(xml["rows"], xer["rows"]);
    let summary = &xml["baseline"];
    assert_eq!(
        (
            &summary["matched"],
            &summary["only_here"],
            &summary["only_in_baseline"]
        ),
        (&5.into(), &0.into(), &0.into()),
        "{summary}"
    );
    let a3 = xml["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "A3")
        .unwrap();
    assert_eq!(a3["baseline_finish"], "2026-01-07 17:00", "{a3}");
    // The XML's dates are read as it stores them, never calculated: a Finish
    // a day later than the engine would give is the one shown.
    let moved = dir.path().join("moved.xml");
    let xml = std::fs::read_to_string(XML_PLAN).unwrap();
    let a3_finish = "<Name>Order steel</Name><OutlineLevel>1</OutlineLevel><OutlineNumber>3</OutlineNumber>\
                     <Start>2026-01-05T08:00:00</Start><Finish>2026-01-07T17:00:00</Finish>";
    assert!(xml.contains(a3_finish));
    std::fs::write(
        &moved,
        xml.replace(
            a3_finish,
            &a3_finish.replace("2026-01-07T17:00:00", "2026-01-08T17:00:00"),
        ),
    )
    .unwrap();
    let doc = query(text(&moved));
    let a3 = doc["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "A3")
        .unwrap();
    assert_eq!(a3["baseline_finish"], "2026-01-08 17:00", "{a3}");
}

/// An MS Project XML baseline the reader refuses reports `import-refused`,
/// as `import` does, and exits 1, as any XML baseline did before XML was
/// accepted (#313).
#[test]
fn an_ms_project_xml_baseline_the_reader_refuses_is_import_refused() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.xml");
    std::fs::write(
        &broken,
        "<Project><Tasks><Task><UID>x</UID><Name>A</Name></Task></Tasks></Project>",
    )
    .unwrap();
    for command in ["check", "query"] {
        let (code, stdout, _) =
            run(&[command, TWO_PROJECTS, "--baseline", text(&broken), "--json"]);
        assert_eq!(code, Some(1), "{command}: {stdout}");
        let doc: Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(
            doc["error"]["code"], "import-refused",
            "{command}: {stdout}"
        );
    }
}
