//! Where `cargo build --release` puts the `totalfloat` program: in the
//! folder cargo builds into, which `CARGO_TARGET_DIR` or `build.target-dir`
//! can move out of the workspace.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The release build of the `totalfloat` program, in cargo's target folder
/// (`target_directory` from `cargo metadata`).
///
/// # Errors
///
/// When `cargo metadata` fails or gives no target folder.
pub(crate) fn binary(root: &Path) -> Result<PathBuf, Box<dyn Error>> {
    Ok(binary_in(&target_directory(metadata(root))?))
}

/// `cargo metadata` for the workspace at `root`, without its dependencies.
fn metadata(root: &Path) -> Command {
    let mut command = Command::new("cargo");
    command
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(root);
    command
}

/// Runs `command`, a `cargo metadata`, and reads its `target_directory`.
fn target_directory(mut command: Command) -> Result<PathBuf, Box<dyn Error>> {
    let out = command.output()?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    let metadata: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    metadata
        .get("target_directory")
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| "cargo metadata gave no target_directory".into())
}

/// The release `totalfloat` program in the target folder `target`.
fn binary_in(target: &Path) -> PathBuf {
    target
        .join("release")
        .join(format!("totalfloat{}", std::env::consts::EXE_SUFFIX))
}

#[cfg(test)]
mod tests {
    use super::{binary_in, metadata, target_directory};
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    #[test]
    fn the_program_is_in_the_target_folders_release_build() {
        let expected = Path::new("builds")
            .join("release")
            .join(format!("totalfloat{}", std::env::consts::EXE_SUFFIX));
        assert_eq!(binary_in(Path::new("builds")), expected);
    }

    #[test]
    fn the_target_folder_follows_cargo_target_dir() {
        let elsewhere = tempfile::tempdir().unwrap();
        let mut command = metadata(&root());
        command.env("CARGO_TARGET_DIR", elsewhere.path());
        assert_eq!(target_directory(command).unwrap(), elsewhere.path());
    }

    #[test]
    fn the_target_folder_is_the_workspaces_without_cargo_target_dir() {
        let mut command = metadata(&root());
        command.env_remove("CARGO_TARGET_DIR");
        command.env_remove("CARGO_BUILD_TARGET_DIR");
        let found = target_directory(command).unwrap();
        // A Cargo config file can still move it; in this repository none does.
        assert_eq!(found, root().join("target"));
    }
}
