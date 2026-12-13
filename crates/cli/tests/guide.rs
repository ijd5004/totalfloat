//! Runs every `totalfloat` command in the user guide, so it can't drift. A
//! `serve` line runs until it prints its link.
//!
//! Where an `sh` block holds one `totalfloat` command and the next fenced
//! block is `text`, the command's output, trimmed, must be that block: its
//! standard output, or its errors when it prints nothing else. A `text`
//! block that isn't meant as the command's exact output is marked
//! ```` ```text unchecked ````, which renders as plain text too.

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

const FIRST: &str = "../../fixtures/xer/batches/001/rel-fs-positive.xer";
const SECOND: &str = "../../fixtures/xer/batches/001/rel-fs-negative.xer";

/// Splits a command line, keeping double-quoted arguments whole.
fn words(line: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quoted = false;
    for letter in line.chars() {
        match letter {
            '"' => quoted = !quoted,
            ' ' if !quoted => words.push(String::new()),
            other => words.last_mut().unwrap().push(other),
        }
    }
    words
}

/// A page's fenced blocks in order: each one's info string, such as `sh`
/// or `text`, and its lines.
fn blocks(text: &str) -> Vec<(String, Vec<String>)> {
    let mut blocks = Vec::new();
    let mut open: Option<(String, Vec<String>)> = None;
    for line in text.lines() {
        match (open.as_mut(), line.strip_prefix("```")) {
            (Some(_), Some("")) => blocks.extend(open.take()),
            (Some((_, lines)), _) => lines.push(line.to_owned()),
            (None, Some(info)) => open = Some((info.trim().to_owned(), Vec::new())),
            (None, None) => {}
        }
    }
    blocks
}

/// Each `sh` block's `totalfloat` lines, with the output the page shows
/// after it when it holds one: the next block, if that is `text`.
fn commands(text: &str) -> Vec<(Vec<String>, Option<String>)> {
    let blocks = blocks(text);
    blocks
        .iter()
        .enumerate()
        .filter(|(_, (info, _))| info == "sh")
        .map(|(k, (_, lines))| {
            let commands: Vec<String> = lines
                .iter()
                .filter(|line| line.starts_with("totalfloat "))
                .cloned()
                .collect();
            let shown = blocks
                .get(k + 1)
                .filter(|(info, _)| info == "text" && commands.len() == 1)
                .map(|(_, lines)| lines.join("\n"));
            (commands, shown)
        })
        .collect()
}

/// Text as compared: each line without trailing spaces, and the whole
/// trimmed.
fn tidy(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// The lines where `printed` differs from `shown`, as `-` for the page's
/// and `+` for the program's, numbered from 1.
fn differences(shown: &str, printed: &str) -> String {
    let (shown, printed): (Vec<&str>, Vec<&str>) =
        (shown.lines().collect(), printed.lines().collect());
    let mut out = String::new();
    for n in 0..shown.len().max(printed.len()) {
        let (a, b) = (shown.get(n), printed.get(n));
        if a != b {
            let _ = write!(
                out,
                "line {}:\n- {}\n+ {}\n",
                n + 1,
                a.unwrap_or(&"(none)"),
                b.unwrap_or(&"(none)")
            );
        }
    }
    out
}

/// Runs a `serve` line until it prints its link, then stops it, as Ctrl-C
/// would; what it printed. `--open` is refused, so the test never opens a
/// browser.
fn serve_until_linked(parts: &[String], directory: &Path) -> String {
    assert!(
        !parts.iter().any(|part| part == "--open"),
        "`{}`: the guide's runnable `serve` lines can't use --open; say it in the text",
        parts.join(" ")
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .args(&parts[1..])
        .current_dir(directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut printed = String::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        printed.push_str(&line);
        printed.push('\n');
        if line.trim().starts_with("http://127.0.0.1:") {
            let _ = child.kill();
            let _ = child.wait();
            return printed;
        }
    }
    let mut errors = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut errors)
        .unwrap();
    let code = child.wait().unwrap().code();
    panic!(
        "`{}` stopped ({code:?}) without printing a link: {printed}{errors}",
        parts.join(" ")
    );
}

fn seed(directory: &Path) {
    std::fs::copy(
        "../../fixtures/msproject/plant.xml",
        directory.join("plan.xml"),
    )
    .unwrap();
    std::fs::copy(FIRST, directory.join("plant.xer")).unwrap();
    std::fs::write(
        directory.join("plan.tfs"),
        "totalfloat-schedule 1\n\nproject PLANT \"New Plant\"\n  data-date 2026-03-02 08:00\nwbs PLANT.CIV   \"Civil works\"\n\nactivity A1010 \"Excavate\"   5d\nactivity A1020 \"Pour foundations\" 10d after A1010 FS\n",
    )
    .unwrap();
    std::fs::copy(
        "../../fixtures/xer/two-projects.xer",
        directory.join("two-projects.xer"),
    )
    .unwrap();
    // A crew shared by two activities at once, for leveling.
    std::fs::copy(
        "../../fixtures/xer/leveling.xer",
        directory.join("leveling.xer"),
    )
    .unwrap();
    // A crew at work, and its timesheet for the week of 5 January, filled in.
    std::fs::copy("../../fixtures/xer/usage.xer", directory.join("crew.xer")).unwrap();
    std::fs::write(
        directory.join("crew.csv"),
        "activity,name,resource,planned_start,planned_finish,budget_hours,actual_hours,hours,remaining_hours,actual_start,actual_finish,percent\nA1,Synthetic active task,CREW,2026-01-01 08:00,2026-01-12 08:00,40.0,16.0,8,16,,,60\n",
    )
    .unwrap();
    std::fs::copy(FIRST, directory.join("update-1.xer")).unwrap();
    std::fs::copy(SECOND, directory.join("update-2.xer")).unwrap();
    std::fs::write(
        directory.join("status.csv"),
        "activity,actual_start,actual_finish,remaining,percent\nA1,2026-01-12 08:00,2026-01-12 17:00,,\nA2,2026-01-13 08:00,,4h,50\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("float.toml"),
        "title = \"Work with float\"\ncolumns = [\"code\", \"name\", \"total_float_hours\"]\ngroup = \"wbs\"\nsort = [{ column = \"total_float_hours\", descending = true }]\n\n[filter]\nfloat_min = 1\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("my-edits.json"),
        r#"[{"op": "set_duration", "activity": "A1", "original": "15d"}]"#,
    )
    .unwrap();
    std::fs::write(
        directory.join("my-build.json"),
        r#"[
  {"op": "add_activity", "code": "A1", "name": "Excavate", "wbs": "PLANT", "duration": "5d"},
  {"op": "add_activity", "code": "A2", "name": "Pour", "wbs": "PLANT", "duration": "10d"},
  {"op": "add_link", "predecessor": "A1", "successor": "A2"}
]"#,
    )
    .unwrap();
    // A spreadsheet to build from, as CSV files and as a workbook.
    let plan = directory.join("plan");
    std::fs::create_dir(&plan).unwrap();
    let sheets = [
        (
            "project",
            "code,name,data_date\nPLANT,New Plant,2026-03-02 08:00\n",
        ),
        (
            "activities",
            "code,name,wbs_path,duration\nA1010,Excavate,PLANT.CIV,5d\nA1020,Pour foundations,PLANT.CIV,10d\n",
        ),
        ("relationships", "predecessor,successor\nA1010,A1020\n"),
    ];
    let mut book = rust_xlsxwriter::Workbook::new();
    for (name, text) in sheets {
        std::fs::write(plan.join(format!("{name}.csv")), text).unwrap();
        let mut title = name.to_owned();
        title[..1].make_ascii_uppercase();
        let sheet = book.add_worksheet().set_name(title).unwrap();
        for (r, line) in text.lines().enumerate() {
            for (c, cell) in line.split(',').enumerate() {
                let (r, c) = (u32::try_from(r).unwrap(), u16::try_from(c).unwrap());
                sheet.write_string(r, c, cell).unwrap();
            }
        }
    }
    book.save(directory.join("plan.xlsx")).unwrap();
    std::fs::write(
        directory.join("risk.json"),
        r#"{"default": {"min": -10, "max": 25}, "estimates": {"A1": {"min": "4h", "likely": "8h", "max": "16h", "distribution": "pert"}}, "correlations": [{"activities": ["A1", "A2"], "coefficient": 0.5}]}"#,
    )
    .unwrap();
    std::fs::write(
        directory.join("my-thresholds.toml"),
        "logic_percent = 3.0\nhigh_float_days = 30.0\n",
    )
    .unwrap();
}

#[test]
fn every_command_in_the_guide_runs() {
    let mut count = 0;
    let mut mismatches = Vec::new();
    let mut pages: Vec<_> = std::fs::read_dir("../../docs/guide")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    pages.sort();
    for page in pages {
        let directory = tempfile::tempdir().unwrap();
        seed(directory.path());
        for (block, shown) in commands(&std::fs::read_to_string(&page).unwrap()) {
            for command in &block {
                let parts = words(command);
                if parts[1] == "serve" {
                    let printed = serve_until_linked(&parts, directory.path());
                    assert!(printed.contains("TotalFloat is serving"), "{printed}");
                    count += 1;
                    continue;
                }
                let output = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
                    .args(&parts[1..])
                    .current_dir(directory.path())
                    .stdin(Stdio::null())
                    .output()
                    .unwrap();
                let code = output.status.code();
                assert!(
                    matches!(code, Some(0 | 3)),
                    "{}: `{command}` exited {code:?}: {}",
                    page.display(),
                    String::from_utf8_lossy(&output.stderr)
                );
                assert!(!output.stdout.is_empty(), "`{command}` printed nothing");
                count += 1;
                if let Some(shown) = &shown {
                    let printed = if output.stdout.is_empty() {
                        &output.stderr
                    } else {
                        &output.stdout
                    };
                    let (shown, printed) = (tidy(shown), tidy(&String::from_utf8_lossy(printed)));
                    if shown != printed {
                        mismatches.push(format!(
                            "{}: `{command}` printed what the page doesn't show:\n{}",
                            page.display(),
                            differences(&shown, &printed)
                        ));
                    }
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    assert!(count >= 15, "only {count} commands found");
}

/// The output a page shows is the `text` block right after a block of one
/// command; two commands, another block between, or `text unchecked` show
/// none.
#[test]
fn the_output_shown_is_the_text_block_after_one_command() {
    let page = "```sh\ntotalfloat inspect a.xer\n```\n\nSome words.\n\n```text\nshown  \n```\n\n\
                ```sh\ntotalfloat inspect a.xer\ntotalfloat inspect b.xer\n```\n```text\nnot one command\n```\n\
                ```sh\ntotalfloat inspect c.xer\n```\n```text unchecked\nleft out\n```\n\
                ```sh\ntotalfloat inspect d.xer\n```\n```json\n{}\n```\n```text\nnot next\n```\n";
    let found = commands(page);
    let shown: Vec<Option<&str>> = found.iter().map(|(_, shown)| shown.as_deref()).collect();
    assert_eq!(shown, [Some("shown  "), None, None, None]);
    assert_eq!(found[1].0.len(), 2);
    assert_eq!(tidy("\n  a  \nb \n\n"), "a\nb");
    assert_eq!(
        differences("same\nold", "same\nnew\nmore"),
        "line 2:\n- old\n+ new\nline 3:\n- (none)\n+ more\n"
    );
}

#[test]
fn every_command_has_a_page() {
    let guide: String = std::fs::read_dir("../../docs/guide")
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    for command in [
        "inspect",
        "schedule",
        "query",
        "explain",
        "check",
        "diff",
        "trend",
        "attribute",
        "brief",
        "roundtrip",
        "anonymize",
        "history",
        "textconv",
        "fmt",
        "serve",
        "report",
        "timesheet",
    ] {
        assert!(
            guide.contains(&format!("totalfloat {command} ")),
            "the guide doesn't run {command}"
        );
    }
    assert!(guide.contains("totalfloat mcp"));
}

/// The install guide's PowerShell lines that add a folder to the user `Path`,
/// run against a scratch user variable in its place: they keep every entry,
/// add the folder once, and work when the variable doesn't exist yet.
#[cfg(windows)]
#[test]
fn the_windows_path_lines_keep_entries_and_add_once() {
    const NAME: &str = "TOTALFLOAT_GUIDE_TEST_PATH";

    /// Removes the scratch variable, even when an assertion fails.
    struct Scratch;
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = powershell(&format!(
                "[Environment]::SetEnvironmentVariable('{NAME}', $null, 'User')"
            ));
        }
    }

    fn powershell(script: &str) -> String {
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "`{script}` failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    let page = std::fs::read_to_string("../../docs/guide/install.md").unwrap();
    let mut blocks = Vec::new();
    let mut block: Option<String> = None;
    for line in page.lines() {
        let line = line.trim_end();
        if let Some(text) = block.as_mut() {
            if line == "```" {
                blocks.push(block.take().unwrap());
            } else {
                text.push_str(line);
                text.push('\n');
            }
        } else if line == "```powershell" {
            block = Some(String::new());
        }
    }
    let lines = blocks
        .into_iter()
        .find(|block| block.contains("SetEnvironmentVariable('Path'"))
        .expect("install.md has no PowerShell lines that set Path");
    let script = lines.replace("'Path'", &format!("'{NAME}'"));
    assert!(!script.contains("'Path'"));

    let _scratch = Scratch;
    let read = format!("[Environment]::GetEnvironmentVariable('{NAME}', 'User')");

    // A new account's Path: one entry, stored with %USERPROFILE% unexpanded.
    powershell(&format!(
        "New-ItemProperty -Path HKCU:\\Environment -Name {NAME} -PropertyType ExpandString -Force -Value '%USERPROFILE%\\AppData\\Local\\Microsoft\\WindowsApps;C:\\Other;' | Out-Null"
    ));
    powershell(&script);
    powershell(&script);
    let profile = std::env::var("USERPROFILE").unwrap();
    assert_eq!(
        powershell(&read),
        format!(
            "{profile}\\AppData\\Local\\Microsoft\\WindowsApps;C:\\Other;C:\\Tools\\totalfloat"
        )
    );

    // No user Path at all.
    powershell(&format!(
        "[Environment]::SetEnvironmentVariable('{NAME}', $null, 'User')"
    ));
    powershell(&script);
    powershell(&script);
    assert_eq!(powershell(&read), "C:\\Tools\\totalfloat");
}
