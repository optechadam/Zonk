//! Checks every request before anything else sees it.

use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use zonk_errors::ZonkError;

use crate::{answer::Failure, app::App, files};

/// What a page can ask for without the class code.
const OPEN_TO_ALL: [&str; 2] = ["/api/hello", "/api/login"];

/// Lets a request through if it comes from this Pi's own pages, by someone who may be here.
pub(crate) async fn check(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let refused = check_origin(&app, request.method(), path, request.headers()).err();
    let refused = refused.or_else(|| check_code(&app, path, request.headers()).err());
    let mut response = match refused {
        Some(error) => Failure::from(error).into_response(),
        None => next.run(request).await,
    };
    let headers = response.headers_mut();
    let fixed = [
        (header::CONTENT_SECURITY_POLICY, files::policy()),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (
            header::REFERRER_POLICY,
            // Tells other websites nothing. "no-referrer" would also hide where a closing page's
            // goodbye is from, and then it is refused.
            HeaderValue::from_static("same-origin"),
        ),
    ];
    headers.extend(fixed);
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response
}

fn check_origin(
    app: &App,
    method: &Method,
    path: &str,
    headers: &HeaderMap,
) -> Result<(), ZonkError> {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let host = text(header::HOST).unwrap_or_default();
    let wrong = |what: &str, found: &str| {
        Err(ZonkError::BadRequest {
            detail: format!("{what} {found:?}"),
        })
    };
    if !app.is_called(host) {
        return wrong("wrong host", host);
    }
    // Only a page's own requests that change something, or stay open, have to say where they are
    // from. Browsers always do.
    let changes = !matches!(*method, Method::GET | Method::HEAD) || path == "/api/live";
    let origin = text(header::ORIGIN).unwrap_or_default();
    let from = origin.split_once("://").map_or("", |(_, from)| from);
    if changes && !from.eq_ignore_ascii_case(host) {
        return wrong("wrong origin", origin);
    }
    Ok(())
}

fn check_code(app: &App, path: &str, headers: &HeaderMap) -> Result<(), ZonkError> {
    if !path.starts_with("/api/") || OPEN_TO_ALL.contains(&path) {
        return Ok(());
    }
    if !app.class_code.is_set() {
        return Err(ZonkError::NoClassCode);
    }
    let mut cookies = headers.get_all(header::COOKIE).iter();
    let allowed = cookies.any(|cookie| {
        let cookie = cookie.to_str().ok();
        cookie.is_some_and(|cookie| app.class_code.allows(cookie))
    });
    if allowed {
        Ok(())
    } else {
        Err(ZonkError::NotLoggedIn)
    }
}
