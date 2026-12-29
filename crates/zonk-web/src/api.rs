//! What pages can ask for.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{ConnectInfo, State},
    http::{HeaderMap, HeaderValue, header},
    response::IntoResponse,
    routing::{delete, get, post},
};
use serde_json::value::RawValue;
use zonk_app::{App, RunAction, Start, Watching};
use zonk_errors::ZonkError;
use zonk_runner::StartedBy;
use zonk_store::{ProjectId, StoreError};
use zonk_wire::{
    RunId,
    api::{
        Breakpoints, Done, Duplicate, Hello, HowToRun, LogForm, Login, Made, Name, NewCheckpoint,
        NewProject, Opened, Order, Page, Save, Saved, Slow, StartNow, Started, Status, Switch,
        Trouble, TryTune, Trying, Typed, Warned,
    },
};

use crate::{
    WebError,
    answer::{Answer, Asked, Asker, Body, Failure, Place, answer},
    guard::is_allowed,
    live,
    site::Site,
};

type Shared = State<Arc<Site>>;

pub(crate) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/api/hello", get(hello))
        .route("/api/login", post(log_in))
        .route("/api/blocks", get(blocks))
        .route("/api/lessons", get(lessons))
        .route("/api/pathways", get(pathways))
        .route("/api/pathways/{id}", get(pathway))
        .route("/api/pathways/{id}/pictures/{*path}", get(picture))
        .route("/api/pathways/{id}/projects/{*path}", get(starter))
        .route("/api/status", get(status))
        .route("/api/live", get(live::connect))
        .route("/api/projects", get(list).post(create))
        .route("/api/projects/{id}", delete(remove).put(save))
        .route("/api/projects/{id}/open", post(open))
        .route("/api/projects/{id}/close", post(close))
        .route("/api/projects/{id}/name", post(rename))
        .route("/api/projects/{id}/duplicate", post(duplicate))
        .route("/api/projects/{id}/start-with-pi", post(start_with_pi))
        .route("/api/starts", get(starts).post(order_starts))
        .route("/api/projects/{id}/run", post(run))
        .route("/api/projects/{id}/log", get(read_log))
        .route("/api/projects/{id}/file", get(project_file))
        .route(
            "/api/projects/{id}/checkpoints",
            get(checkpoints).post(checkpoint),
        )
        .route(
            "/api/projects/{id}/checkpoints/{number}/go-back",
            post(go_back),
        )
        .route("/api/trash", get(trash).delete(empty_trash))
        .route("/api/trash/{id}", delete(remove_deleted))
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
    app: Arc<Site>,
    work: impl FnOnce(&App) -> Result<T, F> + Send + 'static,
) -> Result<T, Failure> {
    let done = tokio::task::spawn_blocking(move || work(app.app())).await;
    done.map_err(|error| {
        tracing::error!(%error, "a request broke");
        WebError::RequestBroke {
            detail: error.to_string(),
        }
    })?
    .map_err(Into::into)
}

async fn hello(State(app): Shared, headers: HeaderMap) -> Answer {
    answer(&Hello {
        name: app.name().to_owned(),
        locked: app.is_locked(),
        logged_in: is_allowed(&app, &headers),
    })
}

async fn log_in(
    State(app): Shared,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    Body(login): Body<Login>,
) -> Answer {
    let cookie = app.log_in(from.ip(), &login.code)?;
    Ok(([(header::SET_COOKIE, cookie)], axum::Json(Done {})).into_response())
}

async fn blocks(State(app): Shared) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.blocks().to_owned()).into_response())
}

async fn lessons(State(app): Shared) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.lessons().to_owned()).into_response())
}

async fn pathways(State(app): Shared) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.pathways().to_owned()).into_response())
}

async fn pathway(State(app): Shared, Place(id): Place<String>) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.pathway(&id)?.to_owned()).into_response())
}

/// A picture is shown only as an image. Opened on its own, an SVG can't run anything or reach
/// this Pi's pages, because it is sandboxed and may load nothing.
const PICTURE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

async fn picture(State(app): Shared, Place((id, path)): Place<(String, String)>) -> Answer {
    let (kind, bytes) = app.picture(&id, &path)?;
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CONTENT_SECURITY_POLICY, PICTURE_POLICY),
    ];
    Ok((headers, bytes).into_response())
}

/// The blocks a lesson's project starts from, for the page to make a new project with.
async fn starter(State(app): Shared, Place((id, path)): Place<(String, String)>) -> Answer {
    let json = [(header::CONTENT_TYPE, "application/json")];
    Ok((json, app.starter(&id, &path)?.to_owned()).into_response())
}

async fn status(State(app): Shared) -> Answer {
    let problems = app.app().problems().into_iter();
    let problems: Vec<_> = problems
        .map(|(message, detail)| Trouble { message, detail })
        .collect();
    answer(&Status {
        name: app.name().to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        source: env!("CARGO_PKG_REPOSITORY").to_owned(),
        license: env!("CARGO_PKG_LICENSE").to_owned(),
        on_network: app.on_network(),
        class_code: app.asks_for_code(),
        problems,
    })
}

async fn list(State(app): Shared) -> Answer {
    answer(&app.app().projects())
}

async fn create(State(app): Shared, Body(new): Body<NewProject<Box<RawValue>>>) -> Answer {
    let made = work(app, move |app| {
        let workspace = new.workspace.as_ref().map(|found| found.get());
        app.create(&new.name, workspace)
    });
    answer(&made.await?.summary())
}

async fn open(State(app): Shared, Place(id): Place<String>, Body(page): Body<Page>) -> Answer {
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

async fn close(State(app): Shared, Place(id): Place<String>, Body(page): Body<Page>) -> Answer {
    let id = project_id(&id)?;
    app.app().close(&id, &page.page);
    done()
}

async fn save(
    State(app): Shared,
    Place(id): Place<String>,
    Body(save): Body<Save<Box<RawValue>>>,
) -> Answer {
    let id = project_id(&id)?;
    let saved = work(app, move |app| {
        app.save(&id, &save.page, save.revision, &save.workspace)
    });
    answer(&Saved {
        revision: saved.await?,
    })
}

async fn remove(State(app): Shared, Place(id): Place<String>, Body(page): Body<Page>) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| app.delete(&id, &page.page)).await?;
    done()
}

async fn rename(State(app): Shared, Place(id): Place<String>, Body(new): Body<Name>) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| app.rename(&id, &new.page, &new.name)).await?;
    done()
}

async fn duplicate(
    State(app): Shared,
    Place(id): Place<String>,
    Body(copy): Body<Duplicate>,
) -> Answer {
    let id = project_id(&id)?;
    let made = work(app, move |app| app.duplicate(&id, &copy.name));
    answer(&made.await?.summary())
}

/// Only a page that may change the project can flip its switch, as with renaming it.
async fn start_with_pi(
    State(app): Shared,
    Place(id): Place<String>,
    Body(switch): Body<Switch>,
) -> Answer {
    let id = project_id(&id)?;
    let warning = work(app, move |app| {
        app.set_start_with_pi(&id, &switch.page, switch.on)
    })
    .await?;
    answer(&Warned {
        warning: warning.words,
        clash: warning.clash,
    })
}

/// The project a page's address names. Anything that isn't an ID names no project.
fn project_id(text: &str) -> Result<ProjectId, ZonkError> {
    Ok(text.parse::<ProjectId>()?)
}

fn starts_json(starts: &[Start]) -> Vec<StartNow> {
    let starts = starts.iter().map(|start| StartNow {
        id: start.id.as_str().to_owned(),
        name: start.name.clone(),
        problem: start.problem.as_ref().map(ZonkError::message),
    });
    starts.collect()
}

async fn starts(State(app): Shared) -> Answer {
    let starts = work(app, |app| Ok::<_, ZonkError>(app.starts())).await?;
    answer(&starts_json(&starts))
}

async fn order_starts(State(app): Shared, Body(order): Body<Order>) -> Answer {
    // An ID that isn't one can't be a project that starts with the Pi.
    let ids: Result<Vec<ProjectId>, _> = order.ids.iter().map(|id| id.parse()).collect();
    let ids = ids.map_err(|_not_an_id| ZonkError::from(StoreError::StartsChanged))?;
    let starts = work(app, move |app| app.set_start_order(&ids)).await?;
    answer(&starts_json(&starts))
}

/// Any page may run a project, even one that is only looking: see [`App::run`].
async fn run(
    State(app): Shared,
    Place(id): Place<String>,
    Asker(caller): Asker,
    Body(start): Body<HowToRun>,
) -> Answer {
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
    let (run, warning) = work(app, move |app| app.run(&id, by, &caller, &watching)).await?;
    answer(&Started {
        run,
        warning: warning.words,
        clash: warning.clash,
    })
}

async fn set_breakpoints(
    State(app): Shared,
    Place(run): Place<RunId>,
    Body(breakpoints): Body<Breakpoints>,
) -> Answer {
    app.app().set_breakpoints(run, breakpoints.blocks);
    done()
}

async fn set_slow(State(app): Shared, Place(run): Place<RunId>, Body(slow): Body<Slow>) -> Answer {
    app.app().set_slow(run, gap(slow.seconds)?);
    done()
}

async fn give_answer(
    State(app): Shared,
    Place(run): Place<RunId>,
    Body(typed): Body<Typed>,
) -> Answer {
    app.app().give_answer(run, typed.text);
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

/// Every action a page can ask of a run, with the word at the end of an address that names it.
const ACTIONS: [(&str, RunAction); 6] = [
    ("stop", RunAction::Stop),
    ("pause", RunAction::Pause),
    ("step", RunAction::Step),
    ("step-over", RunAction::StepOver),
    ("step-out", RunAction::StepOut),
    ("keep-going", RunAction::KeepGoing),
];

/// The action an address names.
fn action_named(word: &str) -> Option<RunAction> {
    let mut all = ACTIONS.into_iter();
    all.find(|(name, _)| *name == word)
        .map(|(_, action)| action)
}

async fn act(
    State(app): Shared,
    Place((run, action)): Place<(RunId, String)>,
    Asker(caller): Asker,
) -> Answer {
    let action = action_named(&action).ok_or_else(no_such_address)?;
    app.app().ask(run, action, &caller);
    done()
}

/// The answer to an address that isn't one.
pub(crate) fn no_such_address() -> Failure {
    Failure::from(WebError::BadRequest {
        detail: "no such address".into(),
    })
}

async fn stop_everything(State(app): Shared, Asker(caller): Asker) -> Answer {
    app.app().stop_everything(&caller);
    done()
}

async fn checkpoints(State(app): Shared, Place(id): Place<String>) -> Answer {
    let id = project_id(&id)?;
    answer(&work(app, move |app| app.checkpoints(&id)).await?)
}

/// Any page may make a checkpoint, even one that is only looking: it only adds a copy.
async fn checkpoint(
    State(app): Shared,
    Place(id): Place<String>,
    Body(new): Body<NewCheckpoint>,
) -> Answer {
    let id = project_id(&id)?;
    let made = work(app, move |app| app.checkpoint(&id, new.name.as_deref()));
    answer(&Made {
        number: made.await?,
    })
}

async fn go_back(
    State(app): Shared,
    Place((id, number)): Place<(String, u64)>,
    Body(page): Body<Page>,
) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| app.go_back(&id, &page.page, number)).await?;
    done()
}

async fn trash(State(app): Shared) -> Answer {
    answer(&work(app, |app| app.deleted()).await?)
}

async fn empty_trash(State(app): Shared) -> Answer {
    work(app, |app| app.empty_trash()).await?;
    done()
}

async fn remove_deleted(State(app): Shared, Place(id): Place<String>) -> Answer {
    let id = project_id(&id)?;
    work(app, move |app| app.remove_deleted(&id)).await?;
    done()
}

async fn restore(State(app): Shared, Place(id): Place<String>) -> Answer {
    let id = project_id(&id)?;
    answer(&work(app, move |app| app.restore(&id)).await?)
}

async fn read_log(
    State(app): Shared,
    Place(id): Place<String>,
    Asked(form): Asked<LogForm>,
) -> Answer {
    let id = project_id(&id)?;
    if !form.file {
        return answer(&work(app, move |app| app.log(&id)).await?);
    }
    let text = work(app, move |app| app.log_text(&id)).await?;
    let headers = [
        (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"zonk-log.txt\"",
        ),
    ];
    Ok((headers, text).into_response())
}

/// A project's blocks as a file to download, named after the project.
async fn project_file(State(app): Shared, Place(id): Place<String>) -> Answer {
    let id = project_id(&id)?;
    let (name, text) = work(app, move |app| app.as_file(&id)).await?;
    let attached = format!("attachment; filename=\"{}\"", file_name(&name));
    // The name is plain letters by now, so it always makes a header.
    let attached = HeaderValue::from_str(&attached).unwrap_or(HeaderValue::from_static(
        "attachment; filename=\"project.json\"",
    ));
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        ),
        (header::CONTENT_DISPOSITION, attached),
    ];
    Ok((headers, text).into_response())
}

/// A name for a project's file that any computer can keep: its letters, digits, spaces, `-` and
/// `_`, with `_` for anything else, then `.json`. A name with nothing of those is `project`.
fn file_name(project: &str) -> String {
    let kept = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, ' ' | '-' | '_');
    let name: String = project
        .chars()
        .map(|letter| if kept(letter) { letter } else { '_' })
        .collect();
    let name = name.trim();
    if name.chars().all(|letter| matches!(letter, '_' | ' ')) {
        "project.json".into()
    } else {
        format!("{name}.json")
    }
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

fn done() -> Answer {
    answer(&Done {})
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use zonk_board::MemoryBoard;
    use zonk_store::Store;

    use super::*;
    use crate::{Access, testing::app_on};

    #[test]
    fn a_request_whose_code_crashed_is_not_blamed_on_the_sd_card() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let board = MemoryBoard::new();
        let (app, _recorder) = app_on(&board, &store, folder.path(), Access::Open, &[]).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let crashed = runtime.block_on(work(app, |_app| -> Result<(), ZonkError> {
            panic!("a mistake in Zonk")
        }));
        let response = crashed.unwrap_err().into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = runtime
            .block_on(axum::body::to_bytes(response.into_body(), usize::MAX))
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], "request_broke", "{body}");
        let message = body["message"].as_str().unwrap();
        assert!(!message.contains("SD card"), "{message}");
    }

    #[test]
    fn a_project_s_file_is_named_after_it_in_letters_any_computer_keeps() {
        for (project, file) in [
            ("Motion alarm", "Motion alarm.json"),
            ("Day 2_door-bell", "Day 2_door-bell.json"),
            ("a/b\\c:d", "a_b_c_d.json"),
            ("../../etc", "______etc.json"),
            ("say \"hi\"\r\nX: y", "say _hi___X_ y.json"),
            ("Café", "Caf_.json"),
            ("日本", "project.json"),
            ("?", "project.json"),
            ("", "project.json"),
        ] {
            let name = file_name(project);
            assert_eq!(name, file, "{project}");
            let header = format!("attachment; filename=\"{name}\"");
            assert!(HeaderValue::from_str(&header).is_ok(), "{header}");
        }
    }
}
