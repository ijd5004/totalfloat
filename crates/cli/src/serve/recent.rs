//! The schedules `serve` opened lately, which the start screen lists: a file
//! in the person's own data folder, holding each location once, latest first.
//! Nothing here is sent anywhere; a list that can't be read or written is
//! left as it is, and `serve` carries on.

use std::path::{Path, PathBuf};

/// The most locations kept.
pub const MOST: usize = 10;

/// The list's file: `recent.json` in `TOTALFLOAT_DATA_DIR` if that is set,
/// and otherwise in the platform's folder for an app's own data:
/// `%APPDATA%\TotalFloat` on Windows, `~/Library/Application Support/TotalFloat`
/// on macOS, and `$XDG_DATA_HOME/totalfloat` (by default
/// `~/.local/share/totalfloat`) elsewhere. `None` when none of those is known.
pub fn file() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let folder = if let Some(folder) = set("TOTALFLOAT_DATA_DIR") {
        PathBuf::from(folder)
    } else if cfg!(windows) {
        PathBuf::from(set("APPDATA")?).join("TotalFloat")
    } else if cfg!(target_os = "macos") {
        PathBuf::from(set("HOME")?).join("Library/Application Support/TotalFloat")
    } else if let Some(data) = set("XDG_DATA_HOME") {
        PathBuf::from(data).join("totalfloat")
    } else {
        PathBuf::from(set("HOME")?).join(".local/share/totalfloat")
    };
    Some(folder.join("recent.json"))
}

/// The locations in the list at `file`, latest first. A list that is missing
/// or can't be read is empty.
pub fn read(file: &Path) -> Vec<PathBuf> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<PathBuf>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .take(MOST)
        .collect()
}

/// Puts `location` first in the list at `file`, as an absolute path, and
/// keeps at most [`MOST`]. Written whole to a file of its own, then moved
/// into place, so a reader never sees half of it.
pub fn remember(file: &Path, location: &Path) -> std::io::Result<()> {
    let location = std::path::absolute(location)?;
    let mut locations = read(file);
    locations.retain(|kept| *kept != location);
    locations.insert(0, location);
    locations.truncate(MOST);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let text = serde_json::to_vec_pretty(&locations).map_err(std::io::Error::other)?;
    let partial = file.with_extension(format!("{}.partial", std::process::id()));
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The latest location comes first, each is kept once, and at most
    /// [`MOST`] are kept.
    #[test]
    fn the_latest_comes_first_once() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("deep/recent.json");
        let at = |n: usize| folder.path().join(format!("plan{n}.xer"));
        for n in 0..12 {
            remember(&file, &at(n)).unwrap();
        }
        remember(&file, &at(5)).unwrap();
        let list = read(&file);
        assert_eq!(list.len(), MOST);
        assert_eq!(list[0], at(5));
        assert_eq!(list[1], at(11));
        assert_eq!(list.iter().filter(|l| **l == at(5)).count(), 1);
        assert!(!list.contains(&at(0)));
    }

    /// A list that isn't one reads as empty, and remembering replaces it.
    #[test]
    fn a_damaged_list_starts_again() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("recent.json");
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(read(&file), Vec::<PathBuf>::new());
        remember(&file, &folder.path().join("plant.tfdb")).unwrap();
        assert_eq!(read(&file), [folder.path().join("plant.tfdb")]);
    }
}
