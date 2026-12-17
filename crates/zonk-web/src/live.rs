//! The live connection: what each page sees while it is open.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{
        Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
};
use serde::Deserialize;
use tokio::time::{Instant, MissedTickBehavior, interval};

use crate::app::App;

const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Something is sent at least this often, so a page knows the Pi is still there.
const SPEAK_EVERY: Duration = Duration::from_secs(3);
/// A page pings every 3 seconds. After this much silence its connection is gone.
const PAGE_SILENT: Duration = Duration::from_secs(10);
const LONGEST_MESSAGE: usize = 1_000;

#[derive(Deserialize)]
pub(crate) struct Who {
    page: String,
}

/// What a page says: the project it has open. Saying it again is the ping.
#[derive(Deserialize)]
struct Says {
    project: Option<String>,
}

pub(crate) async fn connect(
    State(app): State<Arc<App>>,
    Query(who): Query<Who>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let upgrade = upgrade.max_message_size(LONGEST_MESSAGE);
    upgrade.on_upgrade(move |socket| talk(app, who.page, socket))
}

async fn talk(app: Arc<App>, page: String, mut socket: WebSocket) {
    let mut project: Option<String> = None;
    let mut sent = String::new();
    let mut spoke = Instant::now();
    let mut heard = Instant::now();
    let mut looks = interval(LOOK_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            message = socket.recv() => {
                let Some(Ok(message)) = message else { return };
                let Message::Text(text) = message else { continue };
                let Ok(says) = serde_json::from_str::<Says>(&text) else { return };
                heard = Instant::now();
                project = says.project;
                if let Some(id) = &project {
                    app.heard_from(id, &page);
                }
            }
            _ = looks.tick() => {
                if heard.elapsed() > PAGE_SILENT {
                    return;
                }
                let Some(seen) = look(&app, &page, project.clone()).await else { return };
                if seen == sent && spoke.elapsed() < SPEAK_EVERY {
                    continue;
                }
                spoke = Instant::now();
                if socket.send(Message::Text(seen.as_str().into())).await.is_err() {
                    return;
                }
                sent = seen;
            }
        }
    }
}

/// What the page should see now. Looking can wait for the SD card, so it has its own thread.
async fn look(app: &Arc<App>, page: &str, project: Option<String>) -> Option<String> {
    let (app, page) = (Arc::clone(app), page.to_owned());
    let look = tokio::task::spawn_blocking(move || {
        serde_json::to_string(&app.seen(&page, project.as_deref())).ok()
    });
    look.await.ok().flatten()
}
