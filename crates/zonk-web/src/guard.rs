//! Checks every request before anything else sees it.

use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{WebError, answer::Failure, app::App, class_code::Access, files};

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
    // A response that brings its own, stricter policy keeps it.
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert_with(files::policy);
    let fixed = [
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
) -> Result<(), WebError> {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let host = text(header::HOST).unwrap_or_default();
    let wrong = |what: &str, found: &str| {
        Err(WebError::BadRequest {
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

fn check_code(app: &App, path: &str, headers: &HeaderMap) -> Result<(), WebError> {
    if !path.starts_with("/api/") || OPEN_TO_ALL.contains(&path) {
        return Ok(());
    }
    if is_allowed(app, headers) {
        Ok(())
    } else if *app.class_code.access() == Access::Locked {
        Err(WebError::ClassCodeUnknown)
    } else {
        Err(WebError::NotLoggedIn)
    }
}

/// Whether a request comes from someone who may use the editor.
pub(crate) fn is_allowed(app: &App, headers: &HeaderMap) -> bool {
    let cookies: Vec<&str> = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|cookies| cookies.to_str().ok())
        .collect();
    app.class_code.allows(&cookies.join("; "))
}
