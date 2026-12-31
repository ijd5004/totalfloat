//! A schedule's currency goes into MS Project XML's `CurrencyCode`
//! (docs/rules/TF-003-msproject-xml-assignments.md, item 7).

#![allow(clippy::unwrap_used, reason = "test code")]

use std::path::Path;
use std::process::Command;

use serde_json::Value;

const USAGE: &str = "../../fixtures/xer/usage.xer";

fn ok(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .args(args)
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    );
    assert_eq!(out.status.code(), Some(0), "{args:?}\n{stdout}{stderr}");
    stdout
}

/// `file` exported as MS Project XML to `xml`: the file's text and the
/// `currency` notes.
fn exported(file: &Path, xml: &Path) -> (String, usize) {
    let report: Value = serde_json::from_str(&ok(&[
        "export",
        file.to_str().unwrap(),
        "--to",
        "msproject",
        "-o",
        xml.to_str().unwrap(),
        "--json",
    ]))
    .unwrap();
    let notes = report["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "currency")
        .count();
    (std::fs::read_to_string(xml).unwrap(), notes)
}

/// `text` with its first `TASKRSRC` row's budgeted and remaining costs at
/// 1,200.
fn with_cost(text: &str) -> String {
    let mut lines: Vec<String> = text.split("\r\n").map(str::to_owned).collect();
    let table = lines.iter().position(|l| l == "%T\tTASKRSRC").unwrap();
    let header: Vec<String> = lines[table + 1].split('\t').map(str::to_owned).collect();
    let mut row: Vec<String> = lines[table + 2].split('\t').map(str::to_owned).collect();
    for field in ["target_cost", "remain_cost"] {
        let column = header.iter().position(|f| f == field).unwrap();
        "1200".clone_into(&mut row[column]);
    }
    lines[table + 2] = row.join("\t");
    lines.join("\r\n")
}

/// `fixtures/xer/usage.xer`, with a cost on an assignment, its header
/// naming `currency`, and a second `CURRTYPE` row for euros.
fn usage_in(dir: &Path, currency: &str) -> std::path::PathBuf {
    let text = with_cost(&std::fs::read_to_string(USAGE).unwrap())
        .replacen(
            "Project Management\tUSD\r\n",
            &format!("Project Management\t{currency}\r\n"),
            1,
        )
        .replacen(
            "\tUSD\t3\t1\r\n",
            "\tUSD\t3\t1\r\n%R\t2\t2\tE\t,\t.\t1.1E\t-1.1E\tEuro\tEUR\t3\t0.9\r\n",
            1,
        );
    let file = dir.join("priced.xer");
    std::fs::write(&file, text).unwrap();
    file
}

/// TF-003, item 7: an XER file priced in euros exports with its own code,
/// and no note.
#[test]
fn an_xer_file_s_currency_is_exported() {
    let dir = tempfile::tempdir().unwrap();
    let (xml, notes) = exported(&usage_in(dir.path(), "EUR"), &dir.path().join("plan.xml"));
    assert!(xml.contains("<CurrencyCode>EUR</CurrencyCode>"), "{xml}");
    assert!(xml.contains("<Cost>120000</Cost>"), "{xml}");
    assert_eq!(notes, 0);
}

/// TF-003, item 7: an MS Project XML file's `CurrencyCode` comes back out
/// after `import`, through the XER file it writes, and `export`.
#[test]
fn a_currency_code_survives_import_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.xml");
    exported(&usage_in(dir.path(), "EUR"), &source);
    let saved = dir.path().join("saved.xer");
    ok(&[
        "import",
        source.to_str().unwrap(),
        "-o",
        saved.to_str().unwrap(),
    ]);
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(text.lines().next().unwrap().ends_with("\tEUR"), "{text}");
    // Its `CURRTYPE` row names the same currency, since the header alone
    // would give EUR.
    let mut lines = text.lines().skip_while(|line| *line != "%T\tCURRTYPE");
    let fields: Vec<&str> = lines.nth(1).unwrap().split('\t').collect();
    let row: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let short_name = fields.iter().position(|f| *f == "curr_short_name").unwrap();
    assert_eq!(row[short_name], "EUR", "{text}");
    let (again, notes) = exported(&saved, &dir.path().join("again.xml"));
    assert!(
        again.contains("<CurrencyCode>EUR</CurrencyCode>"),
        "{again}"
    );
    assert_eq!(notes, 0);
}

/// TF-003, item 7 (a): a header currency of three letters that no
/// `CURRTYPE` row has is exported as it is, with no note.
#[test]
fn a_header_currency_no_row_has_is_exported() {
    let dir = tempfile::tempdir().unwrap();
    let (xml, notes) = exported(&usage_in(dir.path(), "GBP"), &dir.path().join("plan.xml"));
    assert!(xml.contains("<CurrencyCode>GBP</CurrencyCode>"), "{xml}");
    assert_eq!(notes, 0);
}

/// TF-003, item 7 (c): a header name that isn't a currency code, which no
/// row has, gives no currency, so costs go out as US dollars with a note.
#[test]
fn with_no_currency_usd_is_written_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let (xml, notes) = exported(&usage_in(dir.path(), "KD"), &dir.path().join("plan.xml"));
    assert!(xml.contains("<CurrencyCode>USD</CurrencyCode>"), "{xml}");
    assert_eq!(notes, 1);
}

/// TF-003, item 7: an MS Project XML file with costs and no currency is
/// imported with a note that its costs are taken as US dollars, and the XER
/// file it writes names `USD`, which exports with no second note.
#[test]
fn importing_costs_with_no_currency_says_they_are_taken_as_us_dollars() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.xml");
    exported(&usage_in(dir.path(), "EUR"), &source);
    let text = std::fs::read_to_string(&source).unwrap();
    let bare = text.replacen("<CurrencyCode>EUR</CurrencyCode>", "", 1);
    assert_ne!(text, bare);
    std::fs::write(&source, bare).unwrap();
    let saved = dir.path().join("saved.xer");
    let report: Value = serde_json::from_str(&ok(&[
        "import",
        source.to_str().unwrap(),
        "-o",
        saved.to_str().unwrap(),
        "--json",
    ]))
    .unwrap();
    let notes: Vec<&Value> = report["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "currency")
        .collect();
    assert_eq!(notes.len(), 1, "{report}");
    let written = std::fs::read_to_string(&saved).unwrap();
    assert!(
        written.lines().next().unwrap().ends_with("\tUSD"),
        "{written}"
    );
    let (again, notes) = exported(&saved, &dir.path().join("again.xml"));
    assert!(
        again.contains("<CurrencyCode>USD</CurrencyCode>"),
        "{again}"
    );
    assert_eq!(notes, 0);
}
