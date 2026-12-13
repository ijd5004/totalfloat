//! `schedule --level` on `fixtures/xer/leveling.xer`
//! (docs/rules/TF-043-resource-leveling.md): a crew limited to 1 unit an
//! hour with work in progress on it, and a second task on a six-day calendar
//! that needs it at the same time.

#![allow(clippy::unwrap_used, reason = "test code")]

use std::path::Path;
use std::process::Command;

use totalfloat_model as m;
use totalfloat_xer::fresh::{FreshOptions, write};
use totalfloat_xer::{raw, to_model};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

const FIXTURE: &str = "../../fixtures/xer/leveling.xer";

fn date(text: &str) -> m::DateTime {
    text.parse().unwrap()
}

/// Adds a not-started task of `hours` on the five-day calendar.
fn task(s: &mut m::Schedule, id: u64, code: &str, name: &str, hours: i64) {
    let mut a = m::Activity::new(
        m::ActivityId(id),
        s.project.id,
        m::WbsId(12),
        m::CalendarId(10),
        code,
        name,
    );
    a.original_duration = m::Minutes::new(hours * 60);
    a.remaining_duration = a.original_duration;
    s.activities.insert(a.id, a);
}

fn link(s: &mut m::Schedule, id: u64, from: u64, to: u64) {
    let project = s.project.id;
    s.relationships.insert(
        m::RelationshipId(id),
        m::Relationship {
            id: m::RelationshipId(id),
            predecessor: m::ActivityId(from),
            successor: m::ActivityId(to),
            predecessor_project: project,
            successor_project: project,
            kind: m::RelationshipType::FinishToStart,
            lag: m::Minutes::ZERO,
            source: None,
        },
    );
}

/// Assigns `resource` to `activity` with `units` left, copying
/// assignment 801's other fields.
fn assign(
    s: &mut m::Schedule,
    template: &m::Assignment,
    id: u64,
    activity: u64,
    resource: u64,
    units: f64,
) {
    let mut a = template.clone();
    a.id = m::AssignmentId(id);
    a.activity = m::ActivityId(activity);
    a.resource = Some(m::ResourceId(resource));
    a.udfs.clear();
    a.source = None;
    a.amounts.budgeted_units = Some(units);
    a.amounts.actual_units = Some(0.0);
    a.amounts.remaining_units = Some(units);
    s.assignments.insert(a.id, a);
}

/// The model the fixture is written from, on a Monday-to-Friday, 8-hour
/// calendar, with the data date Monday 2026-01-05:
///
/// - CREW can work 1 unit an hour. A1 is in progress on it with 24h left.
/// - A2, 24h on a Monday-to-Saturday calendar, needs CREW at 1 unit an
///   hour. Nothing comes before it, so its plain CPM dates overlap A1's.
/// - A3, 8h with no resources, follows A2; the finish milestone M1 follows
///   A1 and A3.
fn authored() -> m::Schedule {
    let input =
        raw::read(std::fs::read(root().join("fixtures/xer/model-mapping.xer")).unwrap()).unwrap();
    let mut s = to_model(&input).0.swap_remove(0);
    s.relationships.clear();
    s.project.must_finish_by = None;
    let mut six_day = s.calendars[&m::CalendarId(10)].clone();
    six_day.id = m::CalendarId(11);
    "Synthetic six-day week".clone_into(&mut six_day.name);
    six_day.is_default = false;
    let monday = six_day.work_week.0[1].clone();
    six_day.work_week.0[6].clone_from(&monday);
    six_day.source = None;
    s.calendars.insert(six_day.id, six_day);
    let crew = s.resources.get_mut(&m::ResourceId(501)).unwrap();
    "CREW".clone_into(&mut crew.short_name);
    crew.rates = vec![m::ResourceRate {
        id: m::ResourceRateId(1),
        effective: Some(date("2026-01-01 00:00")),
        prices: [Some(50.0), None, None, None, None],
        max_units_per_hour: Some(1.0),
        source: None,
    }];

    let a1 = s.activities.get_mut(&m::ActivityId(101)).unwrap();
    a1.remaining_duration = m::Minutes::new(24 * 60);
    a1.actual_start = Some(date("2026-01-01 08:00"));
    a1.expected_finish = None;
    let m1 = s.activities.get_mut(&m::ActivityId(102)).unwrap();
    m1.primary_constraint = None;
    m1.secondary_constraint = None;
    let template = s.assignments[&m::AssignmentId(801)].clone();
    let first = s.assignments.get_mut(&m::AssignmentId(801)).unwrap();
    first.amounts.budgeted_units = Some(40.0);
    first.amounts.actual_units = Some(16.0);
    first.amounts.remaining_units = Some(24.0);
    task(&mut s, 103, "A2", "Synthetic second crew task", 24);
    s.activities.get_mut(&m::ActivityId(103)).unwrap().calendar = m::CalendarId(11);
    task(&mut s, 104, "A3", "Synthetic follow-on task", 8);
    assign(&mut s, &template, 803, 103, 501, 24.0);
    link(&mut s, 901, 103, 104);
    link(&mut s, 902, 104, 102);
    link(&mut s, 903, 101, 102);
    s
}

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
    let (status, stdout, stderr) = run(args);
    assert_eq!(status, Some(0), "{args:?}\n{stdout}{stderr}");
    stdout
}

/// Set `TOTALFLOAT_UPDATE_CONTRACT=1` to rewrite the fixture after a
/// deliberate change, and record why in fixtures/xer/MANIFEST.md. The model
/// is written fresh and then calculated, so its stored dates are the
/// engine's plain CPM dates.
#[test]
fn the_fixture_is_the_authored_model_written_fresh_and_calculated() {
    let mut options = FreshOptions::new("2026-01-01".parse().unwrap());
    options.seed = 42;
    let mut written = Vec::new();
    write(&authored(), options)
        .unwrap()
        .write(&mut written)
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let fresh = directory.path().join("fresh.xer");
    let calculated = directory.path().join("calculated.xer");
    std::fs::write(&fresh, &written).unwrap();
    ok(&[
        "schedule",
        fresh.to_str().unwrap(),
        "-o",
        calculated.to_str().unwrap(),
    ]);
    let calculated = std::fs::read(calculated).unwrap();
    let path = root().join("fixtures/xer/leveling.xer");
    if std::env::var_os("TOTALFLOAT_UPDATE_CONTRACT").is_some() {
        std::fs::write(&path, &calculated).unwrap();
        return;
    }
    assert!(
        std::fs::read(&path).unwrap() == calculated,
        "fixtures/xer/leveling.xer is out of date; rerun with TOTALFLOAT_UPDATE_CONTRACT=1"
    );
}

/// TF-043, items 9, 13, 16 and 17: A2 waits for A1 to free the crew, and
/// skips the Saturday its calendar works and the crew's doesn't, with a
/// calendar warning; the finish moves.
#[test]
fn level_resource_limited_as_text() {
    insta::assert_snapshot!(ok(&["schedule", FIXTURE, "--level"]));
}

#[test]
fn level_resource_limited_as_json() {
    let stdout = ok(&["schedule", FIXTURE, "--level", "--json"]);
    insta::assert_snapshot!(stdout);
    matches_the_schema(&stdout);
}

/// TF-043, items 14 and 16: A2 reaches its late start, the data date, and
/// goes over the crew's limit beside A1, which is in progress.
#[test]
fn level_time_limited_as_text() {
    insta::assert_snapshot!(ok(&["schedule", FIXTURE, "--level", "time-limited"]));
}

#[test]
fn level_time_limited_as_json() {
    let stdout = ok(&["schedule", FIXTURE, "--level", "time-limited", "--json"]);
    insta::assert_snapshot!(stdout);
    matches_the_schema(&stdout);
}

/// Without `--level`, the report has no leveling in it.
#[test]
fn without_level_nothing_is_leveled() {
    let stdout = ok(&["schedule", FIXTURE, "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(report.get("leveling").is_none());
    assert!(report["projects"][0].get("leveled").is_none());
    assert!(!ok(&["schedule", FIXTURE]).contains("level"));
}

/// TF-043, item 13: in `usage.xer`, A2 needs the crew at 1.5 units an hour
/// against a limit of 1, so it fits at no working minute.
#[test]
fn a_refusal_names_the_activity_the_resource_and_the_day() {
    let usage = "../../fixtures/xer/usage.xer";
    let (status, stdout, stderr) = run(&["schedule", usage, "--level"]);
    assert_eq!(status, Some(1), "{stdout}");
    insta::assert_snapshot!("level_refused_text", stderr);
    let (status, stdout, _) = run(&["schedule", usage, "--level", "--json"]);
    assert_eq!(status, Some(1));
    insta::assert_snapshot!("level_refused_json", stdout);
}

/// TF-043, item 19: leveling counts the demand of every project it reads
/// dates from, so a project linked to one `--project` leaves out is refused.
#[test]
fn a_link_to_a_project_not_opened_is_refused() {
    let two = "../../fixtures/xer/two-projects.xer";
    let (status, _, stderr) = run(&["schedule", two, "--project", "2", "--level"]);
    assert_eq!(status, Some(1));
    assert!(
        stderr.contains("leveling-refused") && stderr.contains("project 2 links to project 1"),
        "{stderr}"
    );
    ok(&[
        "schedule",
        two,
        "--project",
        "2",
        "--level",
        "--ignore-external",
    ]);
    ok(&["schedule", two, "--level"]);
}

/// TF-043, item 20: a file written after leveling holds the plain CPM
/// dates, byte for byte what it holds without leveling.
#[test]
fn a_file_written_with_level_holds_the_plain_dates() {
    let directory = tempfile::tempdir().unwrap();
    let plain = directory.path().join("plain.xer");
    let leveled = directory.path().join("leveled.xer");
    ok(&["schedule", FIXTURE, "-o", plain.to_str().unwrap()]);
    let stdout = ok(&[
        "schedule",
        FIXTURE,
        "--level",
        "-o",
        leveled.to_str().unwrap(),
    ]);
    assert!(stdout.contains("with the plain CPM dates"), "{stdout}");
    assert!(
        std::fs::read(plain).unwrap() == std::fs::read(leveled).unwrap(),
        "the file written with --level differs from the one written without it"
    );
}

/// Every key in the report is one `docs/schemas/schedule-1.schema.json`
/// gives, and every key it requires is there, leveled parts included.
fn matches_the_schema(stdout: &str) {
    let report: serde_json::Value = serde_json::from_str(stdout).unwrap();
    let schema = schema("schedule-1");
    let defined = |name: &str| &schema["$defs"][name];
    fits(&report, &schema);
    let project = &report["projects"][0];
    fits(project, defined("ScheduledProject"));
    let leveled = &project["leveled"];
    fits(leveled, defined("Leveled"));
    for activity in leveled["activities"].as_array().unwrap() {
        fits(activity, defined("LeveledActivity"));
    }
    for overload in leveled["overloads"].as_array().unwrap() {
        fits(overload, defined("OverloadEntry"));
        for used in overload["activities"].as_array().unwrap() {
            fits(used, defined("OverloadUseEntry"));
        }
    }
    for warning in leveled["calendar_warnings"].as_array().unwrap() {
        fits(warning, defined("WarningEntry"));
    }
    for link in leveled["resource_links"].as_array().unwrap() {
        fits(link, defined("LinkEntry"));
    }
}

/// TF-043, item 18: A2's leveled start records the crew, the day it had no
/// room, and A1, which was using it.
#[test]
fn explain_level_names_the_resource_that_held_an_activity_back() {
    insta::assert_snapshot!(ok(&["explain", FIXTURE, "A2", "--level"]));
}

#[test]
fn explain_level_as_json() {
    let stdout = ok(&["explain", FIXTURE, "A2", "--level", "--json"]);
    insta::assert_snapshot!(stdout);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let schema = schema("explain-1");
    fits(&report, &schema);
    for chain in report["chains"].as_array().unwrap() {
        fits(chain, &schema["$defs"]["Chain"]);
        for step in chain["steps"].as_array().unwrap() {
            fits(step, &schema["$defs"]["Step"]);
            if let Some(cause) = step.get("cause") {
                fits(cause, &schema["$defs"]["Cause"]);
            }
        }
    }
    for warning in report["calendar_warnings"].as_array().unwrap() {
        fits(warning, &schema["$defs"]["CalendarWarning"]);
    }
    let start = &report["chains"][0]["steps"][0]["cause"];
    assert_eq!(start["kind"], "resource-limit");
    assert_eq!(start["resource"], "CREW");
    assert_eq!(start["using"], serde_json::json!(["A1"]));
    // TF-043, items 23, 25 and 27: the link A1 hands the crew on by, the
    // leveled late dates, the resource-aware float and the path.
    assert_eq!(start["handed_on_by"], serde_json::json!(["A1"]));
    let fields: Vec<&str> = report["chains"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap())
        .collect();
    assert_eq!(
        fields,
        [
            "leveled_start",
            "leveled_finish",
            "leveled_late_start",
            "leveled_late_finish"
        ]
    );
    assert_eq!(report["resource_aware_float_hours"], 0.0);
    assert_eq!(report["on_resource_critical_path"], true);
}

/// A leveled date needs a leveled calculation.
#[test]
fn a_leveled_field_without_level_is_refused() {
    let (status, _, stderr) = run(&["explain", FIXTURE, "A2", "--field", "leveled_start"]);
    assert_eq!(status, Some(1));
    assert!(stderr.contains("needs-leveling"), "{stderr}");
}

/// TF-043, items 11 and 12: spread over the stored plain dates, the crew is
/// over its limit in the first week; over the leveled dates, no week is.
#[test]
fn usage_level_shows_no_week_over_the_limit() {
    let over = |table: &str| table.lines().any(|line| line.ends_with("  over"));
    let plain = ok(&["query", FIXTURE, "--usage", "CREW"]);
    assert!(over(&plain), "{plain}");
    let leveled = ok(&["query", FIXTURE, "--usage", "CREW", "--level"]);
    assert!(!over(&leveled), "{leveled}");
    insta::assert_snapshot!(leveled);
}

#[test]
fn usage_level_as_json() {
    let stdout = ok(&["query", FIXTURE, "--usage", "CREW", "--level", "--json"]);
    insta::assert_snapshot!(stdout);
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let schema = schema("usage-1");
    fits(&report, &schema);
    for period in report["periods"].as_array().unwrap() {
        fits(period, &schema["$defs"]["Usage"]);
        assert_eq!(period["over"], false);
    }
    assert_eq!(report["leveling"], "resource_limited");
}

fn schema(name: &str) -> serde_json::Value {
    serde_json::from_str(
        &std::fs::read_to_string(root().join(format!("docs/schemas/{name}.schema.json"))).unwrap(),
    )
    .unwrap()
}

/// Every key in `value` is one `definition` gives, and every key it requires
/// is there.
fn fits(value: &serde_json::Value, definition: &serde_json::Value) {
    let object = value.as_object().unwrap();
    let properties = definition["properties"].as_object().unwrap();
    for key in object.keys() {
        assert!(properties.contains_key(key), "{key} isn't in the schema");
    }
    for key in definition["required"].as_array().unwrap() {
        assert!(
            object.contains_key(key.as_str().unwrap()),
            "{key} is missing"
        );
    }
}

/// `--log` with `--level` records the leveling asked for and what it did;
/// without `--level`, the log has none of it.
#[test]
fn the_log_records_leveling() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("run.log");
    let plain = directory.path().join("plain.log");
    ok(&[
        "schedule",
        FIXTURE,
        "--level",
        "--log",
        log.to_str().unwrap(),
    ]);
    ok(&["schedule", FIXTURE, "--log", plain.to_str().unwrap()]);
    let log = std::fs::read_to_string(log).unwrap();
    let plain = std::fs::read_to_string(plain).unwrap();
    for line in [
        "  Leveling: resource_limited\n",
        "  Leveled finish: 2026-01-13 17:00\n",
        "  Activities delayed by leveling: 3\n",
        "  Resource-days over a limit after leveling: 0\n",
        "  Leveling calendar warnings: 1\n",
    ] {
        assert!(log.contains(line), "{line:?} missing from\n{log}");
    }
    assert!(
        !plain.contains("Leveling") && !plain.contains("Leveled"),
        "{plain}"
    );
    // The rest of the log is the plain run's, line for line.
    let rest: String = log
        .lines()
        .filter(|l| {
            !l.contains("Leveling")
                && !l.contains("Leveled")
                && !l.contains("by leveling")
                && !l.contains("after leveling")
        })
        .flat_map(|l| [l, "\n"])
        .collect();
    assert_eq!(rest, plain);
    // Time-limited leveling keeps the finish and leaves days over a limit.
    let timed = directory.path().join("timed.log");
    ok(&[
        "schedule",
        FIXTURE,
        "--level=time-limited",
        "--log",
        timed.to_str().unwrap(),
    ]);
    let timed = std::fs::read_to_string(timed).unwrap();
    assert!(timed.contains("  Leveling: time_limited\n"), "{timed}");
    assert!(
        timed.contains("  Leveled finish: 2026-01-08 17:00\n"),
        "{timed}"
    );
    assert!(
        timed.contains("  Resource-days over a limit after leveling: 3\n"),
        "{timed}"
    );
}
