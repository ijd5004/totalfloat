//! Each command's `--json` document against its published schema in
//! `docs/schemas/`.

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::collections::BTreeSet;
use std::process::Command;

use serde_json::Value;

const FIXTURE: &str = "../../fixtures/xer/fresh-writer.xer";
const PLANT: &str = "../../fixtures/msproject/plant.xml";

fn run(args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {stdout}{stderr}");
    serde_json::from_str(&stdout).unwrap()
}

fn keys(value: &Value) -> BTreeSet<String> {
    value.as_object().unwrap().keys().cloned().collect()
}

/// The document's `schema` names the file, its keys are all published, and
/// it has every key the schema requires.
fn matches(doc: &Value, name: &str) {
    let text = std::fs::read_to_string(format!("../../docs/schemas/{name}")).unwrap();
    let published: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["schema"], published["$id"], "{name}");
    let printed = keys(doc);
    let properties = keys(&published["properties"]);
    assert!(
        printed.is_subset(&properties),
        "{name}: {printed:?} {properties:?}"
    );
    let required: BTreeSet<String> = published["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| key.as_str().unwrap().to_owned())
        .collect();
    assert!(
        required.is_subset(&printed),
        "{name}: {required:?} {printed:?}"
    );
}

#[test]
fn each_document_matches_its_published_schema() {
    let directory = tempfile::tempdir().unwrap();
    let out = |name: &str| directory.path().join(name).display().to_string();
    matches(
        &run(&["inspect", FIXTURE, "--json"]),
        "inspect-1.schema.json",
    );
    matches(
        &run(&["calendar", FIXTURE, "100", "--json"]),
        "calendar-1.schema.json",
    );
    let xml = out("plant.xml");
    matches(
        &run(&["export", FIXTURE, "--to", "msproject", "-o", &xml, "--json"]),
        "export-1.schema.json",
    );
    let xer = out("plant.xer");
    matches(
        &run(&["import", PLANT, "-o", &xer, "--json"]),
        "import-1.schema.json",
    );
    let new = out("new.xer");
    let args = [
        "new",
        "--code",
        "N1",
        "--name",
        "Plant",
        "--data-date",
        "2026-01-05 08:00",
        "-o",
        &new,
        "--json",
    ];
    matches(&run(&args), "new-1.schema.json");
    matches(
        &run(&["roundtrip", FIXTURE, "--json"]),
        "roundtrip-1.schema.json",
    );
    let scrubbed = out("scrubbed.xer");
    let args = ["anonymize", FIXTURE, "-o", &scrubbed, "--report", "--json"];
    matches(&run(&args), "anonymize-1.schema.json");
}
