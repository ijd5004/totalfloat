//! The start screen: `totalfloat serve` with no location starts the app on a
//! screen that opens an XER or MS Project XML file picked in the page, or the
//! built-in sample. Each is shown read-only, as a file `serve` is given is.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::response::Response;
use serde::Serialize;

use super::{App, Params, View, blocking, checked, json};
use crate::error::CliError;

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
    /// with no location.
    opens_files: bool,
}

/// The app for `serve` with no location: the sample is held as its view, so
/// every endpoint answers, until the start screen opens something.
///
/// # Errors
///
/// What reading the sample refuses, which would be a bug.
pub fn app() -> Result<App, CliError> {
    let mut app = App::new(std::path::PathBuf::new(), sample()?);
    app.start = Some(AtomicBool::new(true));
    Ok(app)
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
    /// Whether the start screen opens schedules: `serve` had no location.
    fn opens_files(&self) -> bool {
        self.start.is_some()
    }

    /// Whether the start screen is still to be shown.
    fn showing_start(&self) -> bool {
        self.start
            .as_ref()
            .is_some_and(|start| start.load(Ordering::SeqCst))
    }

    /// Shows `view`, opened from the start screen, which is then done.
    /// Other open pages hear a `view` event, so a tab that opened something
    /// earlier fetches what it shows again rather than mixing two schedules.
    fn show_opened(&self, view: View) -> Arc<View> {
        let shown = self.show(view);
        if let Some(start) = &self.start {
            start.store(false, Ordering::SeqCst);
        }
        if let Some(events) = self.events.get() {
            let event = serde_json::json!({
                "schema": "totalfloat.event/1",
                "event": "view",
                "label": shown.label(),
                "branch": null,
                "head": null,
            });
            // None listening is fine.
            let _ = events.send("view", event.to_string());
        }
        shown
    }

    /// Refuses to open anything when `serve` was given a location.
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

/// `GET /api/1/start`.
pub async fn get(State(app): State<Arc<App>>) -> Response {
    json(&Start {
        schema: "totalfloat.start/1",
        showing: app.showing_start(),
        opens_files: app.opens_files(),
    })
}

/// `POST /api/1/start/sample`: shows the sample, and answers its summary.
pub async fn sample_post(State(app): State<Arc<App>>) -> Response {
    blocking(move || {
        app.check_opens_files()?;
        let view = app.show_opened(sample()?);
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
        let view = app.show_opened(View::opened(name, raw));
        Ok(json(&view.summary().in_portfolio(None)))
    })
    .await
}
