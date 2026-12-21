//! Puts the pages and the API on the network.

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use axum::{Router, extract::DefaultBodyLimit, middleware};
use tokio::net::TcpListener;
use zonk_errors::ZonkError;

use crate::{WebError, answer::Failure, api, app::App, files, guard};

/// A project can be 1 MB. The rest is for what is sent along with it.
const LARGEST_REQUEST: usize = 1_100_000;

/// Every page and API call.
pub fn router(app: Arc<App>) -> Router {
    api::routes()
        .merge(files::routes())
        .fallback(|| async {
            Failure::from(WebError::BadRequest {
                detail: "no such address".into(),
            })
        })
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            guard::check,
        ))
        .with_state(app)
}

/// Serves the editor until `stopped` is done. `ready` gets the address once pages can be opened.
pub async fn serve(
    app: Arc<App>,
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
