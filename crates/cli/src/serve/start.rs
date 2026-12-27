//! Opening from the page: `totalfloat serve` with no location starts the app
//! on an empty schedule, and its open menu opens an XER or MS Project XML
//! file picked in the page, the built-in sample, or a schedule `serve` opened
//! lately. A file is shown read-only, as a file `serve` is given is; a
//! history store's branch takes changes, and the app follows the store from
//! then on. A file picked in the page is kept as a copy in the data folder,
//! so it can be listed and opened again.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::response::Response;
use serde::Serialize;

use super::{App, Params, View, blocking, checked, json, recent};
use crate::error::CliError;

/// The largest file the page may send: 512 MiB.
pub const MOST_BYTES: usize = 512 * 1024 * 1024;

/// The sample's name, as the app shows it.
const SAMPLE_NAME: &str = "Sample: Plant & Yard Upgrade";

/// The built-in sample: `fixtures/msproject/plant.xml`, a small schedule
/// authored for TotalFloat's tests (Apache-2.0), read as `import` reads it.
const SAMPLE: &str = include_str!("../../../../fixtures/msproject/plant.xml");

/// The empty schedule's name, as the app shows it until something is opened.
const EMPTY_NAME: &str = "No schedule open";

/// The empty schedule the app shows until something is opened: an MS Project
/// XML file with one calendar and no tasks, so every endpoint answers with
/// nothing in it.
const EMPTY: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
    r#"<Project xmlns="http://schemas.microsoft.com/project">"#,
    "<Name>empty.xml</Name><Title>No schedule open</Title>",
    "<StartDate>2026-01-05T08:00:00</StartDate><CalendarUID>1</CalendarUID>",
    "<Calendars><Calendar><UID>1</UID><Name>Standard</Name>",
    "<IsBaseCalendar>1</IsBaseCalendar></Calendar></Calendars>",
    "<Tasks></Tasks></Project>",
);

/// The folder in the data folder that keeps copies of files picked in the
/// page, beside `recent.json`.
const KEPT: &str = "opened";

/// `totalfloat.start/1`: whether anything has been opened from the page, and
/// what the open menu lists.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Start {
    #[schemars(extend("const" = "totalfloat.start/1"))]
    schema: &'static str,
    /// Nothing has been opened yet: the app shows an empty schedule.
    showing: bool,
    /// The app opens schedules from its open menu: `serve` was started with
    /// no location, and no history store has been opened from it yet.
    opens_files: bool,
    /// The schedules `serve` opened lately, latest first, at most 10. Empty
    /// when the app doesn't open files.
    recent: Vec<Recent>,
}

/// A schedule `serve` opened lately.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Recent {
    /// Its location as `serve` takes it: a file, a store, or a store's point
    /// after `@`.
    location: String,
    /// Its file's name, with a store's point after `@`, for showing.
    name: String,
    /// `file` for a plain file, which opens read-only, or `store` for a
    /// history store.
    kind: &'static str,
    /// Whether the file or store is still there.
    found: bool,
}

/// What an app started with no location holds beyond any other app's.
pub struct StartState {
    /// Nothing has been opened yet.
    showing: AtomicBool,
    /// The list of schedules opened lately, if there's a place for it.
    recent: Option<PathBuf>,
    /// Once a store is opened: what stops its feed, and the feed's thread.
    following: Mutex<Option<Following>>,
}

/// A feed following a store opened from the page.
type Following = (std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>);

/// Remembers `location`, which `serve` was given, in the list of schedules
/// opened lately. A list that can't be written is left as it was.
pub fn remember(location: &Path) {
    if let Some(file) = recent::file() {
        let _ = recent::remember(&file, location);
    }
}

/// Stops the feed of a store opened from the page, if one runs.
pub fn stop_following(app: &App) {
    let following = app
        .start
        .as_ref()
        .and_then(|start| start.following.lock().ok()?.take());
    if let Some((stop, thread)) = following {
        drop(stop);
        let _ = thread.join();
    }
}

/// The app for `serve` with no location: an empty schedule is held as its
/// view, so every endpoint answers, until something is opened.
///
/// # Errors
///
/// What reading the empty schedule refuses, which would be a bug.
pub fn app() -> Result<App, CliError> {
    app_with(recent::file())
}

/// [`app`], with the list of schedules opened lately at `recent`.
///
/// # Errors
///
/// As [`app`].
pub fn app_with(recent: Option<PathBuf>) -> Result<App, CliError> {
    let mut app = App::new(
        PathBuf::new(),
        View::opened(EMPTY_NAME.to_owned(), from_xml(EMPTY_NAME, EMPTY)?),
    );
    app.start = Some(StartState {
        showing: AtomicBool::new(true),
        recent,
        following: Mutex::new(None),
    });
    Ok(app)
}

/// The locations in the list, with their kinds and whether they're there.
fn listed(file: Option<&Path>) -> Vec<Recent> {
    let Some(file) = file else {
        return Vec::new();
    };
    recent::read(file)
        .into_iter()
        .map(|entry| Recent {
            found: entry.path.is_file(),
            location: entry.location,
            name: entry.name,
            kind: entry.kind.as_str(),
        })
        .collect()
}

/// The sample's view.
fn sample() -> Result<View, CliError> {
    Ok(View::opened(
        SAMPLE_NAME.to_owned(),
        from_xml(SAMPLE_NAME, SAMPLE)?,
    ))
}

/// Keeps a copy of a file picked in the page in the data folder beside the
/// list at `list`, and puts it first in the list, so it can be opened again.
/// The copy is `opened/<digest>/<name>`, where the digest is the file's
/// SHA-256, so the same file picked again is kept once. Copies the list no
/// longer holds are deleted. A copy that can't be written is skipped.
fn keep(list: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    use sha2::Digest;
    use std::fmt::Write;
    let folder = list.parent().unwrap_or(Path::new(".")).join(KEPT);
    let digest =
        sha2::Sha256::digest(bytes)
            .iter()
            .take(16)
            .fold(String::new(), |mut digest, byte| {
                let _ = write!(digest, "{byte:02x}");
                digest
            });
    let copy = folder.join(digest).join(safe_name(name));
    if std::fs::read(&copy).ok().as_deref() != Some(bytes) {
        if let Some(parent) = copy.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let partial = copy.with_extension("partial");
        std::fs::write(&partial, bytes)?;
        std::fs::rename(&partial, &copy).inspect_err(|_| {
            let _ = std::fs::remove_file(&partial);
        })?;
    }
    recent::remember(list, &copy)?;
    let listed: Vec<PathBuf> = recent::read(list)
        .into_iter()
        .filter_map(|entry| entry.path.parent().map(Path::to_path_buf))
        .collect();
    for kept in std::fs::read_dir(&folder)?.flatten() {
        let path = std::path::absolute(kept.path()).unwrap_or_else(|_| kept.path());
        if !listed.contains(&path) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
    Ok(())
}

/// A name the page gave, as a file name of its own: the part after any
/// folder, with characters a file name can't hold replaced.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let replaced: String = last
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_matches(['.', ' ']);
    if trimmed.is_empty() {
        "schedule".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Whether `path` is a copy [`keep`] made beside the list at `list`.
fn is_kept(list: &Path, path: &Path) -> bool {
    let folder = list.parent().unwrap_or(Path::new(".")).join(KEPT);
    std::path::absolute(folder).is_ok_and(|folder| path.starts_with(folder))
}

/// An MS Project XML file's text as XER, as `import` writes it.
fn from_xml(name: &str, text: &str) -> Result<totalfloat_xer::RawXer, CliError> {
    crate::import::convert(name, name, text).map(|(_, raw)| raw)
}

/// A file the page sent, by its first characters: an XER file starts with
/// `ERMHDR`, an MS Project XML file with `<`.
fn read(name: &str, bytes: Vec<u8>) -> Result<totalfloat_xer::RawXer, CliError> {
    let not_a_schedule = |why: String| {
        CliError::new(
            "not-a-schedule",
            format!("{name} can't be opened: {why}"),
            "pick a Primavera P6 .xer export, or a file saved from MS Project as XML",
        )
    };
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let start = text
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(0);
    if text[start..].starts_with(b"ERMHDR") {
        return totalfloat_xer::read(bytes).map_err(|e| not_a_schedule(e.to_string()));
    }
    if text[start..].starts_with(b"<") {
        let text = String::from_utf8(bytes)
            .map_err(|_| not_a_schedule("an XML file must be UTF-8".to_owned()))?;
        return from_xml(name, &text).map_err(|e| not_a_schedule(e.message));
    }
    Err(not_a_schedule(
        "it isn't an XER file or an MS Project XML file".to_owned(),
    ))
}

impl App {
    /// Whether the app opens schedules from the page: `serve` had no
    /// location, and no store has been opened, which the app now follows.
    fn opens_files(&self) -> bool {
        self.start.as_ref().is_some_and(|start| {
            start
                .following
                .lock()
                .is_ok_and(|following| following.is_none())
        })
    }

    /// Whether nothing has been opened yet.
    fn showing_start(&self) -> bool {
        self.start
            .as_ref()
            .is_some_and(|start| start.showing.load(Ordering::SeqCst))
    }

    /// Shows `view`, opened from the page. Other open pages hear a `view` event, so a tab that opened something
    /// earlier fetches what it shows again rather than mixing two schedules.
    fn show_opened(&self, view: View) -> Arc<View> {
        let shown = self.show(view);
        if let Some(start) = &self.start {
            start.showing.store(false, Ordering::SeqCst);
        }
        if let Some(events) = self.events.get() {
            let point = shown.point();
            let event = serde_json::json!({
                "schema": "totalfloat.event/1",
                "event": "view",
                "label": shown.label(),
                "branch": point.as_ref().map(|(branch, _)| branch),
                "head": point.as_ref().map(|(_, head)| head),
            });
            // None listening is fine.
            let _ = events.send("view", event.to_string());
        }
        shown
    }

    /// Refuses to open anything when `serve` was given a location, or once a
    /// store opened from the page is followed.
    fn check_opens_files(&self) -> Result<(), CliError> {
        if self.opens_files() {
            return Ok(());
        }
        Err(CliError::new(
            "read-only",
            format!(
                "this app serves {}, so it doesn't open other files",
                self.current().label()
            ),
            "start `totalfloat serve` with no file to open one from the page",
        ))
    }
}

/// Starts following the store `view` reads, before `app` shows it, so
/// changes made to it from the CLI or MCP show in the page, as they do for a
/// store `serve` is given. The caller holds `app.writing` until `view` is
/// shown, so the feed looks only once it is. Nothing changes when this fails.
fn follow(app: &Arc<App>, view: &View) -> Result<(), CliError> {
    let Some(start) = &app.start else {
        return Ok(());
    };
    let Some(feed) = super::feed::Feed::of(view)? else {
        return Ok(());
    };
    let events = app.events.get().cloned().unwrap_or_default();
    let (stop, stopping) = std::sync::mpsc::channel::<()>();
    let followed = Arc::clone(app);
    let thread = std::thread::Builder::new()
        .name("feed".to_owned())
        .spawn(move || feed.run(&followed, &events, &stopping))
        .map_err(|e| {
            CliError::new(
                "serve-failed",
                format!("the store can't be followed: {e}"),
                "start `totalfloat serve` with the store named instead",
            )
        })?;
    if let Ok(mut following) = start.following.lock() {
        *following = Some((stop, thread));
    }
    Ok(())
}

/// `GET /api/1/start`.
pub async fn get(State(app): State<Arc<App>>) -> Response {
    json(&Start {
        schema: "totalfloat.start/1",
        showing: app.showing_start(),
        opens_files: app.opens_files(),
        recent: if app.opens_files() {
            let file = app.start.as_ref().and_then(|start| start.recent.clone());
            tokio::task::spawn_blocking(move || listed(file.as_deref()))
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        },
    })
}

/// What `POST /api/1/start/recent` takes: a location from the list.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RecentBody {
    location: String,
}

/// `POST /api/1/start/recent` with `{"location": …}`: opens a schedule from
/// the list as `serve` would open it, and answers its summary. A store's
/// branch takes changes, and the app follows the store from then on.
pub async fn recent_post(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    blocking(move || {
        // Opens from the page take turns with each other and with
        // writes, so the location and the view change together.
        let _turn = app.writing.blocking_lock();
        app.check_opens_files()?;
        let body: RecentBody = serde_json::from_slice(&body).map_err(|e| {
            CliError::new(
                "bad-body",
                format!("the open request doesn't fit: {e}"),
                "send {\"location\": …}, a location `GET /api/1/start` lists",
            )
        })?;
        let locations = app
            .start
            .as_ref()
            .and_then(|start| start.recent.as_deref())
            .map(recent::read)
            .unwrap_or_default();
        let Some(entry) = locations
            .into_iter()
            .find(|listed| listed.location == body.location)
        else {
            return Err(CliError::new(
                "not-recent",
                format!(
                    "{} isn't in the list of schedules opened lately",
                    body.location
                ),
                "`GET /api/1/start` lists them",
            ));
        };
        let list = app.start.as_ref().and_then(|start| start.recent.as_deref());
        let location = PathBuf::from(&entry.location);
        if list.is_some_and(|list| is_kept(list, &entry.path)) {
            // A copy of a file picked in the page opens as it did then.
            let bytes = std::fs::read(&entry.path).map_err(|e| {
                CliError::new(
                    "file-not-readable",
                    format!("{} can't be read: {e}", entry.name),
                    "pick the file again with Open a schedule…",
                )
            })?;
            let raw = read(&entry.name, bytes)?;
            app.set_location(Path::new(""));
            let shown = app.show_opened(View::opened(entry.name, raw));
            if let Some(list) = list {
                let _ = recent::remember(list, &location);
            }
            return Ok(json(&shown.summary().in_portfolio(None)));
        }
        let view = View::open(&location)?;
        follow(&app, &view)?;
        app.set_location(&location);
        let shown = app.show_opened(view);
        if let Some(list) = list {
            let _ = recent::remember(list, &location);
        }
        Ok(json(&shown.summary().in_portfolio(None)))
    })
    .await
}

/// `POST /api/1/start/sample`: shows the sample, and answers its summary.
pub async fn sample_post(State(app): State<Arc<App>>) -> Response {
    blocking(move || {
        let _turn = app.writing.blocking_lock();
        app.check_opens_files()?;
        let sample = sample()?;
        // Nothing is read from disk, so nothing is followed or written back.
        app.set_location(Path::new(""));
        let view = app.show_opened(sample);
        Ok(json(&view.summary().in_portfolio(None)))
    })
    .await
}

/// `POST /api/1/start/open?name=plant.xer`: shows the file in the body,
/// read-only, and answers its summary. A copy is kept in the data folder and
/// listed first among the schedules opened lately.
pub async fn open(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
    body: axum::body::Bytes,
) -> Response {
    blocking(move || {
        let _turn = app.writing.blocking_lock();
        app.check_opens_files()?;
        let params = checked(params, &["name"])?;
        let name = params
            .get("name")
            .map(String::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                CliError::new(
                    "missing-argument",
                    "name the file: ?name=plant.xer",
                    "send the file's name as `name`, and the file as the body",
                )
            })?
            .to_owned();
        let raw = read(&name, body.to_vec())?;
        app.set_location(Path::new(""));
        let view = app.show_opened(View::opened(name.clone(), raw));
        if let Some(list) = app.start.as_ref().and_then(|start| start.recent.as_deref()) {
            let _ = keep(list, &name, &body);
        }
        Ok(json(&view.summary().in_portfolio(None)))
    })
    .await
}
