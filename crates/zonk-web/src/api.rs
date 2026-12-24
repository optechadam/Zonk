//! What pages can ask for.

use std::{collections::BTreeSet, io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{ConnectInfo, Path, Query, State},
    http::{HeaderMap, header},
    response::IntoResponse,
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use zonk_errors::ZonkError;
use zonk_runner::{Runner, StartedBy, StoppedBy};
use zonk_store::{Entry, Kind, ProjectId, StoreError};
use zonk_wire::RunId;

use crate::{
    WebError,
    answer::{Answer, Body, Failure, answer},
    app::{App, Start, Watching},
    class_code::Access,
    guard::is_allowed,
    live,
};

const MOST_LOG_LINES: usize = 1_000;

type Shared = State<Arc<App>>;

pub(crate) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/hello", get(hello))
        .route("/api/login", post(log_in))
        .route("/api/blocks", get(blocks))
        .route("/api/lessons", get(lessons))
        .route("/api/pathways", get(pathways))
        .route("/api/pathways/{id}", get(pathway))
        .route("/api/pathways/{id}/pictures/{*path}", get(picture))
        .route("/api/status", get(status))
        .route("/api/live", get(live::connect))
        .route("/api/projects", get(list).post(create))
        .route("/api/projects/{id}", delete(remove).put(save))
        .route("/api/projects/{id}/open", post(open))
        .route("/api/projects/{id}/close", post(close))
        .route("/api/projects/{id}/name", post(rename))
        .route("/api/projects/{id}/start-with-pi", post(start_with_pi))
        .route("/api/starts", get(starts).post(order_starts))
        .route("/api/projects/{id}/run", post(run))
        .route("/api/projects/{id}/log", get(read_log))
        .route(
            "/api/projects/{id}/checkpoints",
            get(checkpoints).post(checkpoint),
        )
        .route(
            "/api/projects/{id}/checkpoints/{number}/go-back",
            post(go_back),
        )
        .route("/api/trash", get(trash))
        .route("/api/trash/{id}/restore", post(restore))
        .route("/api/runs/{run}/breakpoints", post(set_breakpoints))
        .route("/api/runs/{run}/slow", post(set_slow))
        .route("/api/runs/{run}/answer", post(give_answer))
        .route("/api/runs/{run}/{action}", post(act))
        .route("/api/stop-everything", post(stop_everything))
        .route("/api/tune/play", post(play_tune))
        .route("/api/tune/stop", post(stop_tune))
}

/// Does work that may wait for the SD card, away from the threads that serve pages.
async fn work<T: Send + 'static, F: Into<Failure> + Send + 'static>(
    app: Arc<App>,
    work: impl FnOnce(&App) -> Result<T, F> + Send + 'static,
) -> Result<T, Failure> {
    let done = tokio::task::spawn_blocking(move || work(&app)).await;
    done.map_err(|error| {
        tracing::error!(%error, "a request broke");
        ZonkError::from(StoreError::failed("a request", io::Error::other(error)))
    })?
    .map_err(Into::into)
}

async fn hello(State(app): Shared, headers: HeaderMap) -> Answer {
    answer(&Hello {
        name: &app.name,
        locked: *app.class_code.access() == Access::Locked,
        logged_in: is_allowed(&app, &headers),
    })
}

#[derive(Deserialize)]
struct Login {
    code: String,
}

async fn log_in(
    State(app): Shared,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    Body(login): Body<Login>,
) -> Answer {
    let cookie = app.class_code.log_in(from.ip(), &login.code)?;
    Ok(([(header::SET_COOKIE, cookie)], axum::Json(Done {})).into_response())
}

async fn blocks(State(app): Shared) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.blocks.clone()).into_response())
}

async fn lessons(State(app): Shared) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.lessons.clone()).into_response())
}

async fn pathways(State(app): Shared) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.pathways.list.clone()).into_response())
}

async fn pathway(State(app): Shared, Path(id): Path<String>) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    let found = app
        .pathways
        .get(&id)
        .ok_or(WebError::NoPathway { id: id.clone() })?;
    Ok((json, found.to_owned()).into_response())
}

/// A picture is shown only as an image. Opened on its own, an SVG can't run anything or reach
/// this Pi's pages, because it is sandboxed and may load nothing.
const PICTURE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

async fn picture(State(app): Shared, Path((id, path)): Path<(String, String)>) -> Answer {
    let found = app.pathways.picture(&id, &path);
    let (kind, bytes) = found.ok_or(WebError::NoPicture {
        pathway: id,
        picture: path,
    })?;
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CONTENT_SECURITY_POLICY, PICTURE_POLICY),
    ];
    Ok((headers, bytes).into_response())
}

async fn status(State(app): Shared) -> Answer {
    let problems = app.problems().into_iter();
    let problems: Vec<_> = problems
        .map(|(message, detail)| Trouble { message, detail })
        .collect();
    answer(&Status {
        name: &app.name,
        version: env!("CARGO_PKG_VERSION"),
        source: env!("CARGO_PKG_REPOSITORY"),
        license: env!("CARGO_PKG_LICENSE"),
        on_network: app.on_network,
        class_code: matches!(app.class_code.access(), Access::Code(_)),
        problems,
    })
}

async fn list(State(app): Shared) -> Answer {
    answer(&app.store.list())
}

#[derive(Deserialize)]
struct NewProject {
    name: String,
    workspace: Option<Box<RawValue>>,
}

async fn create(State(app): Shared, Body(new): Body<NewProject>) -> Answer {
    let made = work(app, move |app| {
        let workspace = new.workspace.as_ref().map_or("{}", |found| found.get());
        app.store.create(&new.name, workspace)
    });
    answer(&made.await?.summary())
}

/// The page that is asking.
#[derive(Deserialize)]
struct Page {
    page: String,
    #[serde(default)]
    take_over: bool,
}

async fn open(State(app): Shared, Path(id): Path<String>, Body(page): Body<Page>) -> Answer {
    let id = project_id(&id)?;
    let opened = work(app, move |app| app.open(&id, &page.page, page.take_over));
    let (project, editor) = opened.await?;
    let summary = project.summary();
    answer(&Opened {
        project: &summary,
        editor,
        workspace: &project.workspace,
    })
}

/// Blocks can be nested too deeply to copy into another JSON value, so they go out as they are.
#[derive(serde::Serialize)]
struct Opened<'a> {
    project: &'a zonk_store::Summary,
    editor: crate::app::Editor,
    workspace: &'a RawValue,
}

async fn close(State(app): Shared, Path(id): Path<String>, Body(page): Body<Page>) -> Answer {
    let id = project_id(&id)?;
    app.close(&id, &page.page);
    done()
}

#[derive(Deserialize)]
struct Save {
    page: String,
    revision: u64,
    workspace: Box<RawValue>,
}

async fn save(State(app): Shared, Path(id): Path<String>, Body(save): Body<Save>) -> Answer {
    let id = project_id(&id)?;
    let saved = work(app, move |app| {
        app.save(&id, &save.page, save.revision, &save.workspace)
    });
    answer(&Saved {
        revision: saved.await?,
    })
}

async fn remove(State(app): Shared, Path(id): Path<String>, Body(page): Body<Page>) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| app.delete(&id, &page.page)).await?;
    done()
}

#[derive(Deserialize)]
struct Name {
    page: String,
    name: String,
}

async fn rename(State(app): Shared, Path(id): Path<String>, Body(new): Body<Name>) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| {
        app.check_editor(&id, &new.page)?;
        app.store.rename(&id, &new.name)
    })
    .await?;
    done()
}

#[derive(Deserialize)]
struct Switch {
    on: bool,
}

async fn start_with_pi(
    State(app): Shared,
    Path(id): Path<String>,
    Body(switch): Body<Switch>,
) -> Answer {
    let id = project_id(&id)?;
    let warning = work(app, move |app| app.set_start_with_pi(&id, switch.on)).await?;
    let (warning, clash) = warning_words(warning);
    answer(&Warned { warning, clash })
}

/// The project a page's address names. Anything that isn't an ID names no project.
fn project_id(text: &str) -> Result<ProjectId, ZonkError> {
    Ok(text.parse::<ProjectId>()?)
}

/// What may keep projects from starting with the Pi, and whether it's about sharing a socket.
fn warning_words(warning: Option<ZonkError>) -> (Option<String>, bool) {
    let clash = matches!(
        warning.as_ref().and_then(ZonkError::downcast_ref),
        Some(WebError::StartClash { .. } | WebError::StartBlocked { .. })
    );
    (warning.map(|warning| warning.message()), clash)
}

fn starts_json(starts: &[Start]) -> Vec<StartNow<'_>> {
    let starts = starts.iter().map(|start| StartNow {
        id: start.id.as_str(),
        name: &start.name,
        problem: start.problem.as_ref().map(ZonkError::message),
    });
    starts.collect()
}

async fn starts(State(app): Shared) -> Answer {
    let starts = work(app, |app| Ok::<_, ZonkError>(app.starts())).await?;
    answer(&starts_json(&starts))
}

#[derive(Deserialize)]
struct Order {
    ids: Vec<String>,
}

async fn order_starts(State(app): Shared, Body(order): Body<Order>) -> Answer {
    // An ID that isn't one can't be a project that starts with the Pi.
    let ids: Result<Vec<ProjectId>, _> = order.ids.iter().map(|id| id.parse()).collect();
    let ids = ids.map_err(|_not_an_id| ZonkError::from(StoreError::StartsChanged))?;
    let starts = work(app, move |app| app.set_start_order(&ids)).await?;
    answer(&starts_json(&starts))
}

/// How to start a project: with ZONK!, or paused before its first block, where to pause, and in
/// slow motion with this many seconds before each block.
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct HowToRun {
    step: bool,
    breakpoints: BTreeSet<String>,
    slow: Option<f64>,
}

async fn run(State(app): Shared, Path(id): Path<String>, Body(start): Body<HowToRun>) -> Answer {
    let id = project_id(&id)?;
    let by = if start.step {
        StartedBy::Step
    } else {
        StartedBy::Zonk
    };
    let watching = Watching {
        breakpoints: start.breakpoints,
        slow: gap(start.slow)?,
    };
    let (run, warning) = work(app, move |app| app.run(&id, by, &watching)).await?;
    let (warning, clash) = warning_words(warning);
    answer(&Started {
        run,
        warning,
        clash,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Breakpoints {
    blocks: BTreeSet<String>,
}

async fn set_breakpoints(
    State(app): Shared,
    Path(run): Path<RunId>,
    Body(breakpoints): Body<Breakpoints>,
) -> Answer {
    app.runner.set_breakpoints(run, breakpoints.blocks);
    done()
}

/// Slow motion: the seconds before each block, or nothing for full speed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Slow {
    seconds: Option<f64>,
}

async fn set_slow(State(app): Shared, Path(run): Path<RunId>, Body(slow): Body<Slow>) -> Answer {
    app.runner.set_slow(run, gap(slow.seconds)?);
    done()
}

/// An answer typed in the console, for the oldest question a run's "ask" printed.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Typed {
    text: String,
}

async fn give_answer(
    State(app): Shared,
    Path(run): Path<RunId>,
    Body(typed): Body<Typed>,
) -> Answer {
    app.runner.answer(run, typed.text);
    done()
}

/// The wait before each block in slow motion. A number of seconds that isn't one is refused.
fn gap(seconds: Option<f64>) -> Result<Option<Duration>, ZonkError> {
    seconds
        .map(|seconds| {
            Duration::try_from_secs_f64(seconds).map_err(|error| {
                ZonkError::from(WebError::BadRequest {
                    detail: format!("slow motion of {seconds} seconds: {error}"),
                })
            })
        })
        .transpose()
}

/// Something a page asks a run to do, named by the end of the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunAction {
    Stop,
    Pause,
    Step,
    StepOver,
    StepOut,
    KeepGoing,
}

impl RunAction {
    /// Every action, with the word that names it.
    const ALL: [(&str, Self); 6] = [
        ("stop", Self::Stop),
        ("pause", Self::Pause),
        ("step", Self::Step),
        ("step-over", Self::StepOver),
        ("step-out", Self::StepOut),
        ("keep-going", Self::KeepGoing),
    ];

    fn named(word: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|(name, _)| *name == word)
            .map(|(_, action)| action)
    }

    /// Asks the run. A run that has ended has nothing to do.
    fn ask(self, runner: &Runner, run: RunId) {
        match self {
            Self::Stop => runner.stop(run, StoppedBy::Stop),
            Self::Pause => runner.pause(run),
            Self::Step => runner.step(run),
            Self::StepOver => runner.step_over(run),
            Self::StepOut => runner.step_out(run),
            Self::KeepGoing => runner.keep_going(run),
        }
    }
}

async fn act(State(app): Shared, Path((run, action)): Path<(RunId, String)>) -> Answer {
    let action = RunAction::named(&action).ok_or_else(no_such_address)?;
    action.ask(&app.runner, run);
    done()
}

/// The answer to an address that isn't one.
pub(crate) fn no_such_address() -> Failure {
    Failure::from(WebError::BadRequest {
        detail: "no such address".into(),
    })
}

async fn stop_everything(State(app): Shared) -> Answer {
    app.runner.stop_everything(StoppedBy::StopEverything);
    done()
}

async fn checkpoints(State(app): Shared, Path(id): Path<String>) -> Answer {
    let id = project_id(&id)?;
    answer(&work(app, move |app| app.store.checkpoints(&id)).await?)
}

#[derive(Deserialize)]
struct NewCheckpoint {
    name: Option<String>,
}

async fn checkpoint(
    State(app): Shared,
    Path(id): Path<String>,
    Body(new): Body<NewCheckpoint>,
) -> Answer {
    let id = project_id(&id)?;
    let made = work(app, move |app| {
        let name = new.name.filter(|name| !name.trim().is_empty());
        // One that was asked for is kept like a named one, so it needs a name.
        let name = name.unwrap_or_else(|| "Saved by you".into());
        app.store.checkpoint(&id, Kind::Asked, Some(&name))
    });
    answer(&Made {
        number: made.await?,
    })
}

async fn go_back(
    State(app): Shared,
    Path((id, number)): Path<(String, u64)>,
    Body(page): Body<Page>,
) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| {
        app.check_editor(&id, &page.page)?;
        app.store.go_back(&id, number).map(|_project| ())
    })
    .await?;
    done()
}

async fn trash(State(app): Shared) -> Answer {
    answer(&work(app, |app| app.store.deleted()).await?)
}

async fn restore(State(app): Shared, Path(id): Path<String>) -> Answer {
    let id = project_id(&id)?;
    answer(&work(app, move |app| app.store.undelete(&id)).await?)
}

#[derive(Deserialize)]
struct LogForm {
    /// Asks for a file to keep instead of data for a page.
    #[serde(default)]
    file: bool,
}

async fn read_log(
    State(app): Shared,
    Path(id): Path<String>,
    Query(form): Query<LogForm>,
) -> Answer {
    let id = project_id(&id)?;
    let lines = work(app, move |app| app.store.newest_lines(&id, MOST_LOG_LINES)).await?;
    if !form.file {
        return answer(&lines);
    }
    let text: String = lines.iter().map(as_text).collect();
    let headers = [
        (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"zonk-log.txt\"",
        ),
    ];
    Ok((headers, text).into_response())
}

/// One line of a log file, with the detail for whoever is looking for the cause.
fn as_text(entry: &Entry) -> String {
    let detail = entry
        .detail
        .as_deref()
        .map(|detail| format!("  [{detail}]"));
    format!(
        "{:>10.2} s  {}{}\n",
        entry.seconds,
        entry.text,
        detail.unwrap_or_default()
    )
}

#[derive(Deserialize)]
struct TryTune {
    page: String,
    /// The type of block that plays tunes on this kind of buzzer.
    block: String,
    socket: String,
    notes: String,
    tempo: f64,
}

async fn play_tune(State(app): Shared, Body(tune): Body<TryTune>) -> Answer {
    let run = work(app, move |app| {
        app.try_tune(
            &tune.page,
            &tune.block,
            &tune.socket,
            &tune.notes,
            tune.tempo,
        )
    });
    answer(&Trying { run: run.await? })
}

async fn stop_tune(State(app): Shared, Body(page): Body<Page>) -> Answer {
    work(app, move |app| app.stop_tune(&page.page)).await?;
    done()
}

/// The reply to a request that worked and has nothing more to say: `{}`.
#[derive(Serialize)]
struct Done {}

fn done() -> Answer {
    answer(&Done {})
}

/// Who the editor is, and whether this page may use it.
#[derive(Serialize)]
struct Hello<'a> {
    name: &'a str,
    locked: bool,
    logged_in: bool,
}

/// What the status page shows.
#[derive(Serialize)]
struct Status<'a> {
    name: &'a str,
    version: &'static str,
    source: &'static str,
    license: &'static str,
    on_network: bool,
    class_code: bool,
    problems: Vec<Trouble>,
}

/// A problem on the status page, in a kid's words and for whoever fixes it.
#[derive(Serialize)]
struct Trouble {
    message: String,
    detail: String,
}

/// A project's revision after it was saved.
#[derive(Serialize)]
struct Saved {
    revision: u64,
}

/// What may keep projects from starting with the Pi, and whether it is about sharing a socket.
#[derive(Serialize)]
struct Warned {
    warning: Option<String>,
    clash: bool,
}

/// A project in the list of those that start with the Pi.
#[derive(Serialize)]
struct StartNow<'a> {
    id: &'a str,
    name: &'a str,
    problem: Option<String>,
}

/// A run that started, and what may keep it from starting with the Pi.
#[derive(Serialize)]
struct Started {
    run: RunId,
    warning: Option<String>,
    clash: bool,
}

/// The number of a checkpoint that was made.
#[derive(Serialize)]
struct Made {
    number: u64,
}

/// The run that plays a tune being tried out.
#[derive(Serialize)]
struct Trying {
    run: RunId,
}
