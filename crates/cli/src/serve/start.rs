//! The start screen: `totalfloat serve` with no location starts the app on a
//! screen that opens an XER or MS Project XML file picked in the page, the
//! built-in sample, or a schedule `serve` opened lately. A file is shown
//! read-only, as a file `serve` is given is; a history store's branch takes
//! changes, and the app follows the store from then on.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::response::Response;
use serde::Serialize;

use super::view::Source;
use super::{App, Params, View, blocking, checked, json, recent};
use crate::error::CliError;
use crate::location::{Located, locate};

/// The largest file the page may send: 512 MiB.
pub const MOST_BYTES: usize = 512 * 1024 * 1024;

/// The sample's name, as the app shows it.
const SAMPLE_NAME: &str = "Sample: Plant & Yard Upgrade";

/// The built-in sample: `fixtures/msproject/plant.xml`, a small schedule
/// authored for TotalFloat's tests (Apache-2.0), read as `import` reads it.
const SAMPLE: &str = include_str!("../../../../fixtures/msproject/plant.xml");

/// `totalfloat.start/1`: whether the page shows the start screen.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Start {
    #[schemars(extend("const" = "totalfloat.start/1"))]
    schema: &'static str,
    /// The start screen is still to be shown: nothing has been opened from
    /// it yet.
    showing: bool,
    /// The app opens schedules from its start screen: `serve` was started
    /// with no location, and no history store has been opened from it yet.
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

/// What a start screen's app holds beyond any other app's.
pub struct StartState {
    /// The start screen is still to be shown.
    showing: AtomicBool,
    /// The list of schedules opened lately, if there's a place for it.
    recent: Option<PathBuf>,
    /// The server's events, for following a store opened from the screen.
    events: OnceLock<totalfloat_server::Events>,
    /// Once a store is opened: what stops its feed, and the feed's thread.
    following: Mutex<Option<Following>>,
}

/// A feed following a store opened from the start screen.
type Following = (std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>);

/// Remembers `location`, which `serve` was given, in the list of schedules
/// opened lately. A list that can't be written is left as it was.
pub fn remember(location: &Path) {
    if let Some(file) = recent::file() {
        let _ = recent::remember(&file, location);
    }
}

/// Gives a start screen's app the server's events, so a store it opens can
/// announce changes. Other apps have their feed already.
pub fn hand_events(app: &App, events: &totalfloat_server::Events) {
    if let Some(start) = &app.start {
        let _ = start.events.set(events.clone());
    }
}

/// Stops the feed of a store opened from the start screen, if one runs.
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

/// The app for `serve` with no location: the sample is held as its view, so
/// every endpoint answers, until the start screen opens something.
///
/// # Errors
///
/// What reading the sample refuses, which would be a bug.
pub fn app() -> Result<App, CliError> {
    app_with(recent::file())
}

/// [`app`], with the list of schedules opened lately at `recent`.
///
/// # Errors
///
/// As [`app`].
pub fn app_with(recent: Option<PathBuf>) -> Result<App, CliError> {
    let mut app = App::new(PathBuf::new(), sample()?);
    app.start = Some(StartState {
        showing: AtomicBool::new(true),
        recent,
        events: OnceLock::new(),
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
        .map(|location| {
            let file_name = |path: &Path| {
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                )
            };
            let (kind, found, name) = match locate(&location) {
                Located::File(file) => ("file", file.is_file(), file_name(&file)),
                Located::Store { path, at } => (
                    "store",
                    path.is_file(),
                    match at {
                        Some(at) => format!("{}@{at}", file_name(&path)),
                        None => file_name(&path),
                    },
                ),
            };
            Recent {
                location: location.display().to_string(),
                name,
                kind,
                found,
            }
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
    /// Whether the start screen opens schedules: `serve` had no location,
    /// and no store has been opened from it, which the app now follows.
    fn opens_files(&self) -> bool {
        self.start.as_ref().is_some_and(|start| {
            start
                .following
                .lock()
                .is_ok_and(|following| following.is_none())
        })
    }

    /// Whether the start screen is still to be shown.
    fn showing_start(&self) -> bool {
        self.start
            .as_ref()
            .is_some_and(|start| start.showing.load(Ordering::SeqCst))
    }

    /// Shows `view`, opened from the start screen, which is then done.
    fn show_opened(&self, view: View) -> Arc<View> {
        let shown = self.show(view);
        if let Some(start) = &self.start {
            start.showing.store(false, Ordering::SeqCst);
        }
        shown
    }

    /// Refuses to open anything when `serve` was given a location, or once a
    /// store opened from the start screen is followed.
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
    let events = start.events.get().cloned().unwrap_or_default();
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
        // Opens from the start screen take turns with each other and with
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
        let Some(location) = locations
            .into_iter()
            .find(|listed| listed.display().to_string() == body.location)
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
        let view = View::open(&location)?;
        if matches!(view.source(), Source::Store { .. }) {
            follow(&app, &view)?;
        }
        app.set_location(&location);
        let shown = app.show_opened(view);
        if let Some(file) = app.start.as_ref().and_then(|start| start.recent.as_deref()) {
            let _ = recent::remember(file, &location);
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
/// read-only, and answers its summary. Nothing is written to disk.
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
        let view = app.show_opened(View::opened(name, raw));
        Ok(json(&view.summary().in_portfolio(None)))
    })
    .await
}
