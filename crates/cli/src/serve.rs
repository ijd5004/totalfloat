//! `totalfloat serve`: the local app (ARCHITECTURE.md, Local app). The `server` crate is the HTTP
//! shell; this adds the API, built on the same reports as the CLI and MCP.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use axum::Router;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Serialize;
use totalfloat_check::Thresholds;

use crate::error::{CliError, exit};
use crate::output::print_line;
use crate::{check, explain};

mod assets;
mod assignments;
mod feed;
mod filters;
mod find;
mod layouts;
mod recent;
mod shelf;
mod start;
mod view;
mod write;

use view::{Encoded, Source, View};

/// The query parameters a request gives, by name.
type Params = BTreeMap<String, String>;

/// What every handler shares: the location served, the view of it shown now,
/// and a turn for changes, which are made one at a time.
pub struct App {
    /// The location served: empty for `serve` with no location until a
    /// schedule on disk is opened from the page.
    location: RwLock<PathBuf>,
    /// The portfolio file served, if `serve` was given one.
    portfolio: Option<PathBuf>,
    /// The view shown, and its number: each view shown gets the next one.
    view: RwLock<(u64, Arc<View>)>,
    writing: tokio::sync::Mutex<()>,
    /// Set while a risk analysis runs: each uses every core, so a second
    /// waits its turn rather than splitting them.
    risk_running: Arc<std::sync::atomic::AtomicBool>,
    /// For `serve` with no location, which opens schedules from the page.
    /// `None` when `serve` was given a location.
    start: Option<start::StartState>,
    /// The server's events, once it's listening, for an open from the page
    /// to tell other pages the schedule shown has changed, and for a store
    /// opened from it to announce changes.
    events: std::sync::OnceLock<totalfloat_server::Events>,
}

impl App {
    /// An app showing `view`, read from `location`.
    pub fn new(location: PathBuf, view: View) -> Self {
        let view = Arc::new(view);
        assess_aside(&view);
        App {
            location: RwLock::new(location),
            portfolio: None,
            view: RwLock::new((1, view)),
            writing: tokio::sync::Mutex::new(()),
            risk_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            start: None,
            events: std::sync::OnceLock::new(),
        }
    }

    /// Shows `view` from now on; requests already running keep theirs.
    fn show(&self, view: View) -> Arc<View> {
        let view = Arc::new(view);
        assess_aside(&view);
        encode_aside(&view);
        let mut shown = match self.view.write() {
            Ok(shown) => shown,
            Err(poisoned) => poisoned.into_inner(),
        };
        *shown = (shown.0 + 1, Arc::clone(&view));
        view
    }

    /// The location served now.
    fn location(&self) -> PathBuf {
        match self.location.read() {
            Ok(location) => location.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// Serves `location` from now on.
    fn set_location(&self, location: &Path) {
        match self.location.write() {
            Ok(mut served) => location.clone_into(&mut served),
            Err(poisoned) => location.clone_into(&mut poisoned.into_inner()),
        }
    }

    /// The view now. A request keeps the one it started with.
    fn current(&self) -> Arc<View> {
        self.numbered().1
    }

    /// The view now, with its number, which [`VIEW_HEADER`] gives.
    fn numbered(&self) -> (u64, Arc<View>) {
        let shown = match self.view.read() {
            Ok(shown) => shown,
            Err(poisoned) => poisoned.into_inner(),
        };
        (shown.0, Arc::clone(&shown.1))
    }
}

/// Assesses a held view's quality checks on a thread of their own, so the
/// app's first edit preview at this head, which asks for them, needn't wait
/// for the "before" side. A preview that comes sooner waits for this
/// one assessment rather than making its own.
fn assess_aside(view: &Arc<View>) {
    if view.held().is_none() {
        return;
    }
    let view = Arc::clone(view);
    let spawned = std::thread::Builder::new()
        .name("assess-held".to_owned())
        .spawn(move || view.assess_held());
    // Without the thread, the first preview assesses it instead.
    drop(spawned);
}

/// Encodes a newly shown view's rows, links and WBS on a thread of their own,
/// while the answer to the change that showed it is on its way: the page
/// fetches them as soon as it reads that answer. A request that comes sooner
/// waits for this one encoding rather than making its own.
fn encode_aside(view: &Arc<View>) {
    let view = Arc::clone(view);
    let spawned = std::thread::Builder::new()
        .name("encode-shown".to_owned())
        .spawn(move || {
            // A failure is kept with the view, and its request answers it.
            let _ = view.rows();
            let _ = view.links();
            let _ = view.wbs();
        });
    // Without the thread, the page's requests encode them instead.
    drop(spawned);
}

/// The view of `location` as it is now, if it points somewhere other than
/// `shown` does: `None` when nothing moved, so nothing is calculated. After a
/// recorded edit, `after` stands for reading and calculating its head again.
///
/// # Errors
///
/// What reading the store refuses, or a view that can't be calculated.
fn moved(
    location: &Path,
    shown: &View,
    after: Option<view::After>,
) -> Result<Option<View>, CliError> {
    if View::point_of(location)? == shown.point() {
        return Ok(None);
    }
    View::open_after(location, after).map(Some)
}

/// The API's routes, under `/api/1/`.
pub fn api(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/1/summary", get(summary))
        .route("/api/1/rows", get(rows))
        .route("/api/1/links", get(links))
        .route("/api/1/wbs", get(wbs))
        .route("/api/1/explain", get(explain))
        .route("/api/1/check", get(check))
        .route("/api/1/usage", get(usage))
        .route("/api/1/trend", get(trend))
        .route("/api/1/risk", post(risk))
        .route("/api/1/portfolio", get(portfolio_show))
        .route("/api/1/portfolio/capacity", get(portfolio_capacity))
        .route("/api/1/portfolio/open", post(portfolio_open))
        .route("/api/1/start", get(start::get))
        .route("/api/1/start/sample", post(start::sample_post))
        .route("/api/1/start/recent", post(start::recent_post))
        .route(
            "/api/1/start/open",
            post(start::open).layer(axum::extract::DefaultBodyLimit::max(start::MOST_BYTES)),
        )
        .route("/api/1/query", get(find::query))
        .route("/api/1/fields", get(fields))
        .route("/api/1/assignments", get(assignments::get))
        .route("/api/1/edit", post(write::post_edit))
        .route("/api/1/history/log", get(write::log))
        .route("/api/1/history/show/{*at}", get(write::show))
        .route("/api/1/history/diff", get(write::diff))
        .route("/api/1/history/attribute", get(write::attribute))
        .route("/api/1/history/proposals", get(write::proposals))
        .route("/api/1/history/export", get(write::export))
        .route("/api/1/history/revert", post(write::revert))
        .route("/api/1/history/branch", post(write::branch))
        .route("/api/1/history/baseline", post(write::baseline))
        .route("/api/1/history/merge", post(write::merge))
        .route("/api/1/history/accept", post(write::accept))
        .route("/api/1/history/reject", post(write::reject))
        .route("/api/1/layouts", get(layouts::get_list))
        .route(
            "/api/1/layouts/{name}",
            get(layouts::get_one)
                .put(layouts::put_one)
                .delete(layouts::delete_one),
        )
        .route("/api/1/filters", get(filters::get_list))
        .route(
            "/api/1/filters/{name}",
            get(filters::get_one)
                .put(filters::put_one)
                .delete(filters::delete_one),
        )
        .with_state(app)
}

/// The view `serve` shows first: the schedule at `location`, or a portfolio's
/// first one.
///
/// # Errors
///
/// What opening the location refuses, the same codes as `open`.
fn first_view(location: &Path) -> Result<View, CliError> {
    if is_portfolio(location) {
        first_of_portfolio(location)
    } else {
        View::open(location)
    }
}

/// The app showing `view`, read from `location`, and the feed that follows
/// its store, if it has one to follow.
///
/// # Errors
///
/// What opening the store refuses.
fn app_of(location: &Path, view: View) -> Result<(Arc<App>, Option<feed::Feed>), CliError> {
    let portfolio = is_portfolio(location);
    let mut app = App::new(location.to_owned(), view);
    if portfolio {
        app.portfolio = Some(location.to_owned());
    }
    let app = Arc::new(app);
    // A portfolio's schedules are shown read-only, so nothing changes to follow.
    let feed = if portfolio {
        None
    } else {
        feed::Feed::new(&app)?
    };
    Ok((app, feed))
}

/// The server for `app`, with the built web app if this binary has one,
/// listening on `port` or any free one.
fn bind(
    app: &Arc<App>,
    events: &totalfloat_server::Events,
    port: Option<u16>,
) -> Result<totalfloat_server::Bound, totalfloat_server::ServerError> {
    assets::with_ui(totalfloat_server::Server::new(api(Arc::clone(app))))
        .with_events(events.clone())
        .bind(port)
}

/// Runs the command: calculates the schedule, prints the URL, and serves until
/// Ctrl-C.
pub fn run(location: Option<&Path>, port: Option<u16>, open: bool) -> Result<u8, CliError> {
    let failed = |hint: &str, error: &dyn std::fmt::Display| {
        CliError::new("serve-failed", format!("the server stopped: {error}"), hint)
    };
    let (app, feed) = match location {
        Some(location) => {
            let view = first_view(location)?;
            if !view.writable() {
                print_line(&format!("{} is shown read-only.", view.label()));
            }
            if !is_portfolio(location) {
                start::remember(location);
            }
            app_of(location, view)?
        }
        None => (Arc::new(start::app()?), None),
    };
    let events = totalfloat_server::Events::default();
    let _ = app.events.set(events.clone());
    let bound = bind(&app, &events, port).map_err(|e| {
        failed(
            "check that nothing else is using the port, or leave --port out",
            &e,
        )
    })?;
    let url = bound.url();
    match location {
        Some(location) => print_line(&format!("TotalFloat is serving {} at", location.display())),
        None => print_line("TotalFloat is serving the app, with no schedule open yet, at"),
    }
    print_line(&format!("  {url}"));
    print_line("The link signs a browser in; treat it as a password. Press Ctrl-C to stop.");
    if open && let Err(error) = ::open::that_detached(&url) {
        eprintln!("note: couldn't open a browser ({error}); open the link above instead");
    }
    // The feed looks at the store on its own thread until the server stops.
    let (stop, stopping) = std::sync::mpsc::channel::<()>();
    let watcher = feed.map(|feed| {
        let app = Arc::clone(&app);
        std::thread::spawn(move || feed.run(&app, &events, &stopping))
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| failed("the system refused to start the server's threads", &e))?;
    runtime
        .block_on(bound.serve(async {
            // Without a Ctrl-C handler, serve until the process is stopped.
            if tokio::signal::ctrl_c().await.is_err() {
                std::future::pending::<()>().await;
            }
        }))
        .map_err(|e| failed("the listener failed; start `serve` again", &e))?;
    drop(stop);
    if let Some(watcher) = watcher {
        let _ = watcher.join();
    }
    start::stop_following(&app);
    print_line("Stopped.");
    Ok(exit::OK)
}

/// The app `serve` runs, started on a thread of its own for MCP's `open_app`.
/// It prints nothing to stdout, which carries the MCP messages; a failure
/// after it starts is said on stderr. It serves until [`Background::stop`],
/// or until the process ends.
pub struct Background {
    url: String,
    label: String,
    shows: Shows,
    /// For a plain file, its size and modification time when it was read,
    /// since nothing follows it.
    read: Option<FileStamp>,
    /// Sent on, or dropped, to stop serving.
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    /// Closed when the thread has finished.
    done: std::sync::mpsc::Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// What kind of place a [`Background`] app shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// A plain file, read-only.
    File,
    /// A store's branch, where edits are recorded.
    Branch,
    /// A fixed point in a store, such as a baseline, read-only.
    Point,
    /// A portfolio's schedules, read-only.
    Portfolio,
}

/// A file's size and modification time.
type FileStamp = (u64, Option<std::time::SystemTime>);

fn stamp_of(file: &Path) -> Option<FileStamp> {
    let metadata = std::fs::metadata(file).ok()?;
    Some((metadata.len(), metadata.modified().ok()))
}

/// How long a [`Background`] app's requests in progress get to finish when
/// it stops.
const GRACE: std::time::Duration = std::time::Duration::from_secs(1);

/// Whether this binary has the web app built in. Without it, the page at
/// the link says how to build it.
pub const WEB_APP: bool = assets::BUILT;

impl Background {
    /// Calculates the schedule at `location` and serves the app on it at a
    /// free port of `127.0.0.1`, with a new sign-in token, from a thread of
    /// its own.
    ///
    /// # Errors
    ///
    /// What opening the location refuses, with the same codes as `open`, and
    /// `serve-failed` when no port or thread could be had. Nothing is left
    /// running after an error.
    pub fn start(location: &Path) -> Result<Background, CliError> {
        let failed = |hint: &str, error: &dyn std::fmt::Display| {
            CliError::new(
                "serve-failed",
                format!("the app couldn't start: {error}"),
                hint,
            )
        };
        // Taken first, so a file replaced while it is read looks changed.
        let before = stamp_of(location);
        let view = first_view(location)?;
        let label = view.label().to_owned();
        let shows = if is_portfolio(location) {
            Shows::Portfolio
        } else if view.writable() {
            Shows::Branch
        } else if matches!(view.source(), Source::Store { .. }) {
            Shows::Point
        } else {
            Shows::File
        };
        let read = before.filter(|_| shows == Shows::File);
        let (app, feed) = app_of(location, view)?;
        let events = totalfloat_server::Events::default();
        let bound = bind(&app, &events, None)
            .map_err(|e| failed("the system gave no free local port; try again", &e))?;
        let url = bound.url();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| failed("the system refused to start the server's threads", &e))?;
        let (stop, stopping) = tokio::sync::oneshot::channel::<()>();
        let (finished, done) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("app".to_owned())
            .spawn(move || {
                let (feed_stop, feed_stopping) = std::sync::mpsc::channel::<()>();
                let watcher = feed.map(|feed| {
                    std::thread::spawn(move || feed.run(&app, &events, &feed_stopping))
                });
                let served = runtime.block_on(async {
                    let (stopped, told) = tokio::sync::watch::channel(false);
                    let serving = bound.serve(async move {
                        let mut told = told;
                        let _ = told.wait_for(|stop| *stop).await;
                    });
                    // Requests in progress get a moment to finish; then they are let go.
                    let grace = async {
                        // A dropped sender stops it as well.
                        let _ = stopping.await;
                        stopped.send_replace(true);
                        tokio::time::sleep(GRACE).await;
                    };
                    tokio::select! {
                        served = serving => served,
                        () = grace => Ok(()),
                    }
                });
                if let Err(error) = served {
                    eprintln!("note: the app stopped: {error}");
                }
                // A request still running, such as a risk analysis, is let go.
                runtime.shutdown_timeout(GRACE);
                drop(feed_stop);
                if let Some(watcher) = watcher {
                    let _ = watcher.join();
                }
                drop(finished);
            })
            .map_err(|e| failed("the system refused to start the app's thread", &e))?;
        Ok(Background {
            url,
            label,
            shows,
            read,
            stop: Some(stop),
            done,
            thread: Some(thread),
        })
    }

    /// The link that signs a browser in. Treat it as a password.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// What is shown, as given.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// What kind of place it shows. Edits can be made only on a branch.
    pub fn shows(&self) -> Shows {
        self.shows
    }

    /// Whether it still serves.
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Whether it shows a plain file that changed on disk since it was read.
    pub fn outdated(&self) -> bool {
        self.shows == Shows::File && stamp_of(Path::new(&self.label)) != self.read
    }

    /// Tells it to stop, without waiting.
    pub fn signal(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    /// Stops serving and waits up to `wait` for its thread to finish, which
    /// it says. Open pages lose their connection.
    pub fn stop(&mut self, wait: std::time::Duration) -> bool {
        self.signal();
        // The thread drops its end when it finishes.
        let finished = !matches!(
            self.done.recv_timeout(wait),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        );
        if let Some(thread) = self.thread.take()
            && thread.is_finished()
        {
            let _ = thread.join();
        }
        finished
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        // One that was stopped has had its wait.
        if self.stop.is_some() {
            let _ = self.stop(std::time::Duration::from_secs(2));
        }
    }
}

/// A JSON answer, or a 500 if it couldn't be serialized.
fn json_bytes(encoded: Encoded) -> Response {
    match encoded {
        Ok(bytes) => ([(CONTENT_TYPE, "application/json")], bytes).into_response(),
        Err(error) => refusal(&CliError::new(
            "serve-failed",
            format!("the answer couldn't be written as JSON: {error}"),
            "this is a bug; the schedule shown is unaffected",
        )),
    }
}

fn json(value: &impl Serialize) -> Response {
    json_bytes(
        serde_json::to_vec(value)
            .map(Into::into)
            .map_err(|error| error.to_string()),
    )
}

/// Request errors that are the caller's to fix.
const BAD_REQUEST: [&str; 20] = [
    "bad-layout",
    "bad-layout-name",
    "bad-filter",
    "bad-filter-name",
    "bad-query",
    "bad-body",
    "unknown-argument",
    "missing-argument",
    "bad-field",
    "bad-level",
    "needs-leveling",
    "bad-project",
    "bad-id",
    "bad-limit",
    "bad-all",
    "no-history",
    "ambiguous-id",
    "name-needed",
    "reason-needed",
    "wrong-ref-kind",
];

/// Failures of the server or its files, not of the request.
const SERVER_FAULT: [&str; 6] = [
    "serve-failed",
    "tool-failed",
    "store-error",
    "store-damaged",
    "file-not-readable",
    "not-an-xer",
];

/// A refusal, as `totalfloat.error/1`: 404 for a name that matches nothing,
/// 409 for an edit on a branch that moved since the page saw it, 403 for a
/// change to something read-only, 400 for a request to fix, 500 for the
/// server's own failure, and 422 for a schedule that can't give the answer,
/// such as one that can't be calculated or a batch of refused edits.
fn refusal(error: &CliError) -> Response {
    let status = if SERVER_FAULT.contains(&error.code) {
        // The server's own failure, even one that lists what it found.
        StatusCode::INTERNAL_SERVER_ERROR
    } else if !error.problems.is_empty() {
        // A refused batch, whatever its one problem was.
        StatusCode::UNPROCESSABLE_ENTITY
    } else if error.code.starts_with("no-such-") {
        StatusCode::NOT_FOUND
    } else if [
        "branch-moved",
        "not-checked-out",
        "branch-shown",
        "view-moved",
    ]
    .contains(&error.code)
    {
        StatusCode::CONFLICT
    } else if error.code == "read-only" {
        StatusCode::FORBIDDEN
    } else if BAD_REQUEST.contains(&error.code) {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    let document = serde_json::json!({ "schema": "totalfloat.error/1", "error": error });
    (
        status,
        [(CONTENT_TYPE, "application/json")],
        document.to_string(),
    )
        .into_response()
}

/// The query parameters, refusing any not in `allowed`.
fn checked(
    params: Result<Query<Params>, QueryRejection>,
    allowed: &[&str],
) -> Result<Params, CliError> {
    let Query(params) = params.map_err(|rejection| {
        CliError::new(
            "bad-query",
            format!("the query couldn't be read: {rejection}"),
            "parameters are name=value pairs, percent-encoded",
        )
    })?;
    if let Some(name) = params.keys().find(|name| !allowed.contains(&name.as_str())) {
        return Err(CliError::new(
            "unknown-argument",
            format!("this endpoint has no parameter {name}"),
            if allowed.is_empty() {
                "it takes none".to_owned()
            } else {
                format!("it takes: {}", allowed.join(", "))
            },
        ));
    }
    Ok(params)
}

/// Runs `work` on the view a request reads (`?at=` or the current one), off
/// the async runtime, after checking the parameters against `allowed`.
async fn on_view(
    app: Arc<App>,
    params: Result<Query<Params>, QueryRejection>,
    allowed: &'static [&'static str],
    work: impl FnOnce(&View, &Params) -> Result<Response, CliError> + Send + 'static,
) -> Response {
    let mut takes = allowed.to_vec();
    takes.extend(["at", "view"]);
    let params = match checked(params, &takes) {
        Ok(params) => params,
        Err(error) => return refusal(&error),
    };
    let (number, view) = app.numbered();
    // The view shown, numbered, unless the request reads another point.
    let shown = !params.contains_key("at");
    if let Some(asked) = params.get("view").filter(|_| shown)
        && asked.parse::<u64>().ok() != Some(number)
    {
        return refusal(&view_moved(asked));
    }
    let answer = tokio::task::spawn_blocking(move || match params.get("at") {
        Some(at) => work(&elsewhere(&view, at)?, &params),
        None => work(&view, &params),
    })
    .await;
    match answer {
        Ok(Ok(mut response)) => {
            if shown {
                response.headers_mut().insert(
                    HeaderName::from_static(VIEW_HEADER),
                    HeaderValue::from(number),
                );
            }
            response
        }
        Ok(Err(error)) => refusal(&error),
        Err(_) => refusal(&CliError::new(
            "serve-failed",
            "the request stopped unexpectedly",
            "this is a bug; the schedule shown is unaffected",
        )),
    }
}

/// The header that numbers the view a read of what's shown came from. A page
/// that sends the number back as `?view=` with its other reads gets them all
/// from that view, or [`view_moved`].
pub const VIEW_HEADER: &str = "x-totalfloat-view";

/// A read asked for view `asked` after the server moved on to another.
fn view_moved(asked: &str) -> CliError {
    CliError::new(
        "view-moved",
        format!("the view shown is no longer view {asked}"),
        "read what's shown again, starting with the summary",
    )
}

/// The view of another point in the same store, for `?at=`.
fn elsewhere(view: &View, at: &str) -> Result<View, CliError> {
    match view.source() {
        Source::Store { path, .. } => {
            View::at(format!("{}@{at}", path.display()), path, Some(at)).map(View::elsewhere)
        }
        Source::File(file) => Err(CliError::new(
            "no-history",
            format!(
                "{} is a file, which has no history to read `at`",
                file.display()
            ),
            "serve a history store (`totalfloat history init`) to read other points",
        )),
        Source::Opened { name, .. } => Err(CliError::new(
            "no-history",
            format!("{name} was opened in the page, so it has no history to read `at`"),
            "serve a history store (`totalfloat history init`) to read other points",
        )),
    }
}

async fn summary(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    let portfolio = app.portfolio.clone();
    on_view(app, params, &[], move |view, _| {
        Ok(json(&view.summary().in_portfolio(portfolio.as_deref())))
    })
    .await
}

/// `GET /api/1/fields`: every activity code type, value and user field.
async fn fields(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(app, params, &[], |view, _| {
        Ok(json(&crate::inspect::fields(&view.loaded.schedules)))
    })
    .await
}

async fn rows(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(app, params, &["level"], |view, params| {
        Ok(json_bytes(view.rows_leveled(leveling(params)?)?))
    })
    .await
}

async fn links(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(app, params, &[], |view, _| Ok(json_bytes(view.links()))).await
}

async fn wbs(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(app, params, &[], |view, _| Ok(json_bytes(view.wbs()))).await
}

async fn explain(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(
        app,
        params,
        &["activity", "field", "project", "level"],
        |view, params| {
            let Some(activity) = params.get("activity") else {
                return Err(CliError::new(
                    "missing-argument",
                    "explain needs an activity",
                    "add ?activity=CODE, with the Activity ID",
                ));
            };
            let field = params
                .get("field")
                .map(|text| {
                    serde_json::from_value(serde_json::Value::from(text.as_str())).map_err(|_| {
                        CliError::new(
                            "bad-field",
                            format!("explain has no field {text}"),
                            "field is early_start, early_finish, late_start, late_finish or \
                         total_float, or with level leveled, leveled_start, leveled_finish, \
                         leveled_late_start or leveled_late_finish",
                        )
                    })
                })
                .transpose()?;
            let project = project(params)?;
            let leveling = leveling(params)?;
            let run = view.leveled(leveling)?.map(|run| (leveling, run));
            let (report, _) =
                explain::report_on(view.label(), &view.loaded, activity, (field, project), run)?;
            Ok(json(&report))
        },
    )
    .await
}

async fn usage(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(
        app,
        params,
        &["resource", "by", "project", "level"],
        |view, params| {
            let Some(resource) = params.get("resource") else {
                return Err(CliError::new(
                    "missing-argument",
                    "usage needs a resource",
                    "add ?resource=CODE, with the resource's short name",
                ));
            };
            let by = match params.get("by") {
                None => crate::usage::By::Week,
                Some(text) => {
                    <crate::usage::By as clap::ValueEnum>::from_str(text, true).map_err(|_| {
                        CliError::new(
                            "bad-period",
                            format!("usage has no period {text}"),
                            "by is week or month",
                        )
                    })?
                }
            };
            let leveling = leveling(params)?;
            let run = view.leveled(leveling)?.map(|run| (leveling, run));
            let report = crate::usage::report_on(
                view.label(),
                &view.loaded,
                resource,
                (by, project(params)?),
                run,
            )?;
            Ok(json(&report))
        },
    )
    .await
}

async fn check(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    on_view(app, params, &["project"], |view, params| {
        let report = check::report(
            view.label(),
            &view.loaded,
            (project(params)?, check::Against::default()),
            (&Thresholds::default(), &check::Own::default()),
        )?;
        Ok(json(&report))
    })
    .await
}

/// `GET /api/1/trend?from=&to=&milestone=&near_critical=`: `trend`'s report
/// on the branch shown, up to the head shown unless `to` says otherwise, or
/// one point for a plain file or a fixed point. `milestone` takes Activity
/// IDs separated by commas.
async fn trend(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    let params = match checked(params, &["from", "to", "milestone", "near_critical"]) {
        Ok(params) => params,
        Err(error) => return refusal(&error),
    };
    let view = app.current();
    let answer = tokio::task::spawn_blocking(move || {
        let milestones: Vec<String> = params
            .get("milestone")
            .map(|codes| {
                codes
                    .split(',')
                    .map(str::trim)
                    .filter(|code| !code.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let near_critical = params
            .get("near_critical")
            .map(|text| {
                text.parse::<totalfloat_edit::Span>().map_err(|error| {
                    CliError::new(
                        "bad-query",
                        format!("near_critical {text} isn't a span: {error}"),
                        "give a span such as 10d or 80h",
                    )
                })
            })
            .transpose()?;
        let options = crate::trend::Options {
            milestones: &milestones,
            near_critical,
        };
        let range = (
            params.get("from").map(String::as_str),
            params.get("to").map(String::as_str),
        );
        match view.source() {
            Source::Store {
                path,
                branch: Some(branch),
                head,
            } => crate::trend::history(
                &PathBuf::from(format!("{}@{branch}", path.display())),
                (range.0, range.1.or(Some(head))),
                options,
            ),
            _ if range.0.is_some() || range.1.is_some() => Err(CliError::new(
                "bad-query",
                format!(
                    "{} isn't a branch, so it has no points to choose from",
                    view.label()
                ),
                "serve a branch of a history store, or leave out from and to",
            )),
            // The file or snapshot as stored, as `trend` reads it: the view
            // shown is calculated afresh.
            Source::File(file) => {
                let stored = crate::loaded::Loaded::new(crate::location::read(file)?);
                Ok(crate::trend::handles([(view.label(), &stored)], options))
            }
            Source::Opened { stored, .. } => {
                let stored = crate::loaded::Loaded::new((**stored).clone());
                Ok(crate::trend::handles([(view.label(), &stored)], options))
            }
            Source::Store { path, head, .. } => {
                let at = PathBuf::from(format!("{}@{head}", path.display()));
                let stored = crate::loaded::Loaded::new(crate::location::read(&at)?);
                Ok(crate::trend::handles([(view.label(), &stored)], options))
            }
        }
    })
    .await;
    match answer {
        Ok(Ok(report)) => json(&report),
        Ok(Err(error)) => refusal(&error),
        Err(_) => refusal(&CliError::new(
            "serve-failed",
            "the request stopped unexpectedly",
            "this is a bug; the schedule shown is unaffected",
        )),
    }
}

/// What `POST /api/1/risk` takes: `totalfloat risk`'s inputs and settings.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RiskBody {
    #[serde(default)]
    inputs: crate::risk::InputsFile,
    project: Option<u64>,
    iterations: Option<u32>,
    seed: Option<u64>,
    target: Option<String>,
}

/// Clears [`App`]'s risk flag when the analysis ends, however it ends.
struct RiskTurn(Arc<std::sync::atomic::AtomicBool>);

impl Drop for RiskTurn {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// A schedule risk analysis of what's shown. It calculates, but
/// changes nothing, so it records no changeset.
async fn risk(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let view = app.current();
    if app
        .risk_running
        .swap(true, std::sync::atomic::Ordering::AcqRel)
    {
        return refusal(&CliError::new(
            "risk-busy",
            "another schedule risk analysis is running",
            "run this one when it has finished",
        ));
    }
    let turn = RiskTurn(Arc::clone(&app.risk_running));
    let answer = tokio::task::spawn_blocking(move || -> Result<Response, CliError> {
        let _turn = turn;
        let body: RiskBody = serde_json::from_slice(&body).map_err(|e| {
            CliError::new(
                "bad-body",
                format!("the risk request doesn't fit: {e}"),
                "send {\"inputs\": {...}, \"iterations\": 1000}; docs/schemas/risk-inputs-1.schema.json gives the inputs",
            )
        })?;
        let run = crate::risk::Run {
            project: body.project,
            iterations: body
                .iterations
                .unwrap_or(1_000)
                .clamp(1, crate::risk::MAX_TOOL_ITERATIONS),
            seed: body.seed.unwrap_or(1),
            target: body.target,
        };
        let report = crate::risk::report(view.label(), &view.loaded, &body.inputs, &run)?;
        Ok(json(&report))
    })
    .await;
    match answer {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => refusal(&error),
        Err(_) => refusal(&CliError::new(
            "serve-failed",
            "the request stopped unexpectedly",
            "this is a bug; the schedule shown is unaffected",
        )),
    }
}

/// Whether `location` is a portfolio file rather than a schedule.
fn is_portfolio(location: &Path) -> bool {
    location
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

/// The portfolio's first schedule, read-only, to show first.
fn first_of_portfolio(location: &Path) -> Result<View, CliError> {
    let read = crate::portfolio::read(location)?;
    let file = read.files().into_iter().next().ok_or_else(|| {
        CliError::new(
            "portfolio-empty",
            format!("{} places no project", location.display()),
            "add a [[project]] to it; docs/guide/portfolio.md shows how",
        )
    })?;
    open_in_portfolio(location, &file)
}

/// A schedule of the portfolio at `location`, as the portfolio names it,
/// shown read-only.
fn open_in_portfolio(location: &Path, file: &str) -> Result<View, CliError> {
    let base = location.parent().unwrap_or(Path::new(""));
    Ok(View::open(&base.join(file))?.elsewhere())
}

/// The portfolio served, or why there isn't one.
fn served_portfolio(app: &App) -> Result<PathBuf, CliError> {
    app.portfolio.clone().ok_or_else(|| {
        CliError::new(
            "not-a-portfolio",
            "this server shows one schedule, not a portfolio",
            "serve a portfolio file to see its projects: totalfloat serve plan.portfolio.toml",
        )
    })
}

/// Runs `work` on a blocking thread, answering its JSON or its refusal.
async fn blocking(work: impl FnOnce() -> Result<Response, CliError> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => refusal(&error),
        Err(_) => refusal(&CliError::new(
            "serve-failed",
            "the request stopped unexpectedly",
            "this is a bug; the schedule shown is unaffected",
        )),
    }
}

/// `GET /api/1/portfolio`: `portfolio show --json` of the portfolio served,
/// with each file calculated as the grid shows it.
async fn portfolio_show(State(app): State<Arc<App>>) -> Response {
    let path = match served_portfolio(&app) {
        Ok(path) => path,
        Err(error) => return refusal(&error),
    };
    blocking(move || {
        let read = crate::portfolio::read_calculated(&path)?;
        Ok(json(&crate::portfolio::show(
            &path.display().to_string(),
            &read,
        )))
    })
    .await
}

/// `GET /api/1/portfolio/capacity?by=week&resource=CREW`: `portfolio
/// capacity --json` of the portfolio served, with each file calculated as
/// the roll-ups are, where the command line spreads the stored dates.
async fn portfolio_capacity(
    State(app): State<Arc<App>>,
    params: Result<Query<Params>, QueryRejection>,
) -> Response {
    let params = match checked(params, &["by", "resource", "role"]) {
        Ok(params) => params,
        Err(error) => return refusal(&error),
    };
    let path = match served_portfolio(&app) {
        Ok(path) => path,
        Err(error) => return refusal(&error),
    };
    blocking(move || {
        let by = match params.get("by") {
            None => crate::usage::By::Week,
            Some(text) => {
                <crate::usage::By as clap::ValueEnum>::from_str(text, true).map_err(|_| {
                    CliError::new(
                        "bad-period",
                        format!("capacity has no period {text}"),
                        "by is week or month",
                    )
                })?
            }
        };
        // Calculated, as the roll-ups beside the chart are.
        let read = crate::portfolio::read_calculated_keeping(&path)?;
        let report = crate::portfolio::capacity::report(
            &path.display().to_string(),
            &read,
            by,
            (
                params.get("resource").map(String::as_str),
                params.get("role").map(String::as_str),
            ),
        )?;
        Ok(json(&report))
    })
    .await
}

/// What `POST /api/1/portfolio/open` takes: a schedule file as the
/// portfolio names it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenBody {
    file: String,
}

/// Shows another of the portfolio's schedules, read-only, and answers its
/// summary. Nothing is changed or recorded.
async fn portfolio_open(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let path = match served_portfolio(&app) {
        Ok(path) => path,
        Err(error) => return refusal(&error),
    };
    let shown = Arc::clone(&app);
    blocking(move || {
        let body: OpenBody = serde_json::from_slice(&body).map_err(|e| {
            CliError::new(
                "bad-body",
                format!("the open request doesn't fit: {e}"),
                "send {\"file\": \"plant.xer\"}, a file the portfolio names",
            )
        })?;
        let read = crate::portfolio::read(&path)?;
        if !read.files().contains(&body.file) {
            return Err(CliError::new(
                "not-in-portfolio",
                format!("{} isn't one of the portfolio's files", body.file),
                "`GET /api/1/portfolio` lists its projects and their files",
            ));
        }
        let view = shown.show(open_in_portfolio(&path, &body.file)?);
        Ok(json(&view.summary().in_portfolio(Some(&path))))
    })
    .await
}

/// The `level` parameter: `resource_limited` or `time_limited` levels every
/// project in the view together (docs/rules/TF-043-resource-leveling.md);
/// `off`, or none, doesn't.
fn leveling(params: &Params) -> Result<totalfloat_model::Leveling, CliError> {
    use totalfloat_model::Leveling;
    match params.get("level").map(String::as_str) {
        None | Some("off") => Ok(Leveling::Off),
        Some("resource_limited") => Ok(Leveling::ResourceLimited),
        Some("time_limited") => Ok(Leveling::TimeLimited),
        Some(other) => Err(CliError::new(
            "bad-level",
            format!("there's no leveling {other}"),
            "level is resource_limited, time_limited or off",
        )),
    }
}

/// The `project` parameter, a `proj_id`.
fn project(params: &Params) -> Result<Option<u64>, CliError> {
    params
        .get("project")
        .map(|text| {
            text.parse().map_err(|_| {
                CliError::new(
                    "bad-project",
                    format!("project {text} isn't a proj_id"),
                    "`/api/1/summary` lists each project's id",
                )
            })
        })
        .transpose()
}

#[cfg(test)]
mod tests;
