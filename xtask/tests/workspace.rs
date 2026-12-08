//! Exercises the compiled xtask from a workspace other than its build checkout.

use std::fs;
use std::process::Command;

#[test]
fn rules_use_the_workspace_above_the_working_directory() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let member = root.join("member");
    let cwd = member.join("src");
    for directory in [&cwd, &root.join("docs/rules"), &root.join("corpus")] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"member\"]\n",
    )
    .unwrap();
    fs::write(
        member.join("Cargo.toml"),
        "[package]\nname = \"member\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(root.join("docs/rules/sources.md"), "").unwrap();
    fs::write(root.join("corpus/manifest.toml"), "").unwrap();

    let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("rules")
        .current_dir(cwd)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).trim_end(),
        "rules: 0 rules in docs/rules checked, no problems"
    );
}
