#![allow(clippy::unwrap_used, reason = "test fixtures and assertions")]

use std::path::Path;

use serde_json::json;

use super::*;

#[test]
fn the_published_schema_matches_the_report() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/schemas/brief-1.schema.json");
    let mut schema = serde_json::to_value(schemars::schema_for!(Report)).unwrap();
    schema["$id"] = json!(SCHEMA);
    schema["title"] = json!(SCHEMA);
    let contents = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    if std::env::var_os("TOTALFLOAT_WRITE_SCHEMAS").is_some() {
        std::fs::write(&path, &contents).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), contents);
}

#[test]
fn a_variance_reads_as_later_or_earlier() {
    assert_eq!(later(Some(-8.0)), "8h later");
    assert_eq!(later(Some(4.5)), "4.5h earlier");
    assert_eq!(later(Some(0.0)), "no change");
    assert_eq!(later(None), "not measured");
}
