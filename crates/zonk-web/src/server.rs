//! Puts the pages and the API on the network.

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use axum::{Router, extract::DefaultBodyLimit, middleware};
use tokio::net::TcpListener;
use zonk_errors::{MOST_PROJECT_BYTES, ZonkError};

use crate::{WebError, answer, api, files, guard, site::Site};

/// Room in a request for what is sent along with a project, such as the page and its revision.
const ROOM_AROUND_A_PROJECT: usize = 100_000;
/// The biggest request: the biggest project, with room for what is sent along with it.
const LARGEST_REQUEST: usize = MOST_PROJECT_BYTES + ROOM_AROUND_A_PROJECT;

/// Every page and API call.
pub fn router(app: Arc<Site>) -> Router {
    api::routes()
        .merge(files::routes())
        .fallback(|| async { api::no_such_address() })
        .method_not_allowed_fallback(|| async { answer::wrong_method() })
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            guard::check,
        ))
        .with_state(app)
}

/// Serves the editor until `stopped` is done. `ready` gets the address once pages can be opened.
pub async fn serve(
    app: Arc<Site>,
    address: IpAddr,
    port: u16,
    ready: impl FnOnce(SocketAddr),
    stopped: impl Future<Output = ()>,
) -> Result<(), ZonkError> {
    let unavailable = |error: std::io::Error| WebError::WebUnavailable {
        port,
        detail: error.to_string(),
    };
    let listener = TcpListener::bind((address, port))
        .await
        .map_err(unavailable)?;
    ready(listener.local_addr().map_err(unavailable)?);
    let service = router(app).into_make_service_with_connect_info::<SocketAddr>();
    // Pages keep a connection open for as long as they like, so stopping doesn't wait for them.
    tokio::select! {
        result = axum::serve(listener, service) => Ok(result.map_err(unavailable)?),
        () = stopped => Ok(()),
    }
}
