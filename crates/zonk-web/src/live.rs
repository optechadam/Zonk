//! The live connection: what each page sees while it is open.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
};
use serde::Deserialize;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};
use zonk_store::ProjectId;
use zonk_util::sync::Watch;
use zonk_wire::{
    api::PageId,
    messages::{FromPage, FromPi, Seen},
};

use zonk_app::PAGE_GONE;

use crate::{answer::Asked, site::Site};

/// A page looks again when something it shows may have changed, at most this often.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Something is sent at least this often, so a page knows the Pi is still there.
const SPEAK_EVERY: Duration = Duration::from_secs(3);
const LONGEST_MESSAGE: usize = 1_000;

#[derive(Deserialize)]
pub(crate) struct Who {
    page: PageId,
}

pub(crate) async fn connect(
    State(app): State<Arc<Site>>,
    Asked(who): Asked<Who>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let upgrade = upgrade.max_message_size(LONGEST_MESSAGE);
    upgrade.on_upgrade(move |socket| talk(app, who.page, socket))
}

async fn talk(app: Arc<Site>, page: PageId, mut socket: WebSocket) {
    let mut project: Option<String> = None;
    // What the page was last sent. The first message also says the version of these messages.
    let mut sent: Option<Seen> = None;
    let mut heard = Instant::now();
    let [mut runs, mut projects, mut pages] = app.app().changes();
    // What the run of the project it watches does, which no other page needs to hear of.
    let mut run: Option<Watch> = None;
    // The lines its log gets, likewise.
    let mut log: Option<Watch> = None;
    let mut speak = interval(SPEAK_EVERY);
    speak.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // Something to look at: it may have changed. The first look is at once.
    let mut due = true;
    let mut must_speak = false;
    let mut look_at = Instant::now();
    loop {
        tokio::select! {
            message = socket.recv() => {
                let Some(Ok(message)) = message else { return };
                let Message::Text(text) = message else { continue };
                let Ok(says) = serde_json::from_str::<FromPage>(&text) else { return };
                heard = Instant::now();
                match says {
                    FromPage::Watching { project: watched } => {
                        if project != watched {
                            project = watched;
                            // Before the look, so nothing the run does in between is missed.
                            // Only a saved project has a run and a log for its pages.
                            let id = project.as_deref().and_then(|id| id.parse::<ProjectId>().ok());
                            run = id.as_ref().map(|id| app.app().run_changes(id));
                            log = id.as_ref().map(|id| app.app().log_changes(id));
                            due = true;
                        }
                    }
                    // A newer page said something this Zonk doesn't know. It is still there.
                    FromPage::Unknown => {}
                }
                if let Some(Ok(id)) = project.as_deref().map(str::parse) {
                    app.app().heard_from(&id, &page);
                }
            }
            // The app keeps what sends these until Zonk ends, and then nobody is left to tell.
            changed = runs.changed() => { if changed.is_err() { return } due = true; }
            changed = projects.changed() => { if changed.is_err() { return } due = true; }
            changed = pages.changed() => { if changed.is_err() { return } due = true; }
            () = own_changed(&mut run) => { due = true; }
            () = own_changed(&mut log) => { due = true; }
            // Who has a project open also changes as time passes, when a page goes quiet.
            _ = speak.tick() => {
                if heard.elapsed() > PAGE_GONE {
                    return;
                }
                due = true;
                must_speak = true;
            }
            () = sleep_until(look_at), if due => {
                due = false;
                look_at = Instant::now() + LOOK_EVERY;
                let Some(seen) = look(&app, &page, project.clone()).await else { return };
                if sent.as_ref() == Some(&seen) && !must_speak {
                    continue;
                }
                must_speak = false;
                let version = sent.is_none().then(|| app.live_version());
                let message = FromPi::Seen(Seen { version, ..seen.clone() });
                let Ok(text) = serde_json::to_string(&message) else { return };
                if socket.send(Message::Text(text.into())).await.is_err() {
                    return;
                }
                sent = Some(seen);
            }
        }
    }
}

/// Waits until the project a page watches has something new of this kind: its run does
/// something, or its log gets a line. A page that watches no project has nothing to wait for
/// here.
async fn own_changed(run: &mut Option<Watch>) {
    // The runner keeps what sends these for as long as someone waits.
    if let Some(run) = run
        && run.changed().await.is_ok()
    {
        return;
    }
    std::future::pending().await
}

/// What the page should see now. Looking can wait for the SD card, so it has its own thread.
async fn look(app: &Arc<Site>, page: &PageId, project: Option<String>) -> Option<Seen> {
    let (app, page) = (Arc::clone(app), page.clone());
    let look = tokio::task::spawn_blocking(move || app.app().seen(&page, project.as_deref()));
    look.await.ok()
}
