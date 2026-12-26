//! The schedules `serve` opened lately, which the start screen lists: a file
//! in the person's own data folder, holding each location once, latest first.
//! Nothing here is sent anywhere; a list that can't be read or written is
//! left as it is, and `serve` carries on.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::location::{Located, locate};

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

/// What a location in the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A plain file, which opens read-only.
    File,
    /// A history store, or a point in one.
    Store,
}

impl Kind {
    /// The kind as the start screen's JSON gives it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Store => "store",
        }
    }
}

/// A location in the list, with what it was when it was remembered, so the
/// list still says what it is once the file has gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The location as `serve` takes it: the file or store as an absolute
    /// path, with a store's point after `@` as written.
    pub location: String,
    /// The file or store alone, to see whether it's still there.
    pub path: PathBuf,
    /// What it is.
    pub kind: Kind,
    /// Its file's name, with a store's point after `@`, for showing.
    pub name: String,
}

impl Entry {
    /// The entry for `location`, which must be there to tell a store from a
    /// file.
    fn of(location: &Path) -> std::io::Result<Self> {
        let (path, kind, at) = match locate(location) {
            Located::File(path) => (std::path::absolute(path)?, Kind::File, None),
            Located::Store { path, at } => (std::path::absolute(path)?, Kind::Store, at),
        };
        let file_name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let (location, name) = match at {
            Some(at) => (
                format!("{}@{at}", path.display()),
                format!("{file_name}@{at}"),
            ),
            None => (path.display().to_string(), file_name),
        };
        Ok(Self {
            location,
            path,
            kind,
            name,
        })
    }
}

/// The entries in the list at `file`, latest first. A list that is missing
/// or can't be read is empty.
pub fn read(file: &Path) -> Vec<Entry> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<Entry>>(&bytes).ok())
        .unwrap_or_default()
        .into_iter()
        .take(MOST)
        .collect()
}

/// Puts `location` first in the list at `file`, and keeps at most [`MOST`].
/// Another `serve` updating the list waits its turn, and the list is written
/// whole to a file of its own, then moved into place, so a reader never sees
/// half of it.
pub fn remember(file: &Path, location: &Path) -> std::io::Result<()> {
    static PARTIALS: AtomicU64 = AtomicU64::new(0);
    let entry = Entry::of(location)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Opened without truncating: on Windows, truncating a file another
    // process holds locked is refused.
    let turn = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file.with_extension("lock"))?;
    turn.lock()?;
    let mut entries = read(file);
    entries.retain(|kept| kept.location != entry.location);
    entries.insert(0, entry);
    entries.truncate(MOST);
    let text = serde_json::to_vec_pretty(&entries).map_err(std::io::Error::other)?;
    let partial = file.with_extension(format!(
        "{}.{}.partial",
        std::process::id(),
        PARTIALS.fetch_add(1, Ordering::Relaxed)
    ));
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
        let list: Vec<PathBuf> = read(&file).into_iter().map(|e| e.path).collect();
        assert_eq!(list.len(), MOST);
        assert_eq!(list[0], at(5));
        assert_eq!(list[1], at(11));
        assert_eq!(list.iter().filter(|l| **l == at(5)).count(), 1);
        assert!(!list.contains(&at(0)));
    }

    /// A store's point is kept as written, whatever its name holds.
    #[test]
    fn a_store_s_point_is_kept_as_written() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("recent.json");
        let store = folder.path().join("plant.tfdb");
        std::fs::write(&store, b"SQLite format 3\0").unwrap();
        let mut point = store.clone().into_os_string();
        point.push("@what-if/steel-late");
        remember(&file, Path::new(&point)).unwrap();
        let list = read(&file);
        // As text, since paths on Windows treat `/` and `\\` alike.
        assert_eq!(list[0].location, point.to_string_lossy());
        assert_eq!(list[0].name, "plant.tfdb@what-if/steel-late");
        // Once the store has gone, the list still says what it was.
        std::fs::remove_file(&store).unwrap();
        assert_eq!(read(&file)[0].kind, Kind::Store);
        assert_eq!(read(&file)[0].path, store);
    }

    /// A list that isn't one reads as empty, and remembering replaces it.
    #[test]
    fn a_damaged_list_starts_again() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("recent.json");
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(read(&file), Vec::<Entry>::new());
        remember(&file, &folder.path().join("plant.tfdb")).unwrap();
        let list = read(&file);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, folder.path().join("plant.tfdb"));
        assert_eq!(list[0].kind, Kind::File);
    }
}
