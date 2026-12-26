//! Reads what pages send, and turns results into answers.

use axum::{
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Request},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use zonk_errors::{Kind, ProjectError, ZonkError};
use zonk_runner::{Caller, Refused};
use zonk_wire::{RunId, api::PageId};

use crate::WebError;

/// What an API call gives back.
pub(crate) type Answer = Result<Response, Failure>;

/// An error as a page gets it. The technical detail stays on the Pi.
#[derive(Debug, PartialEq)]
pub(crate) struct Failure {
    error: ZonkError,
    block: Option<String>,
    holder: Option<RunId>,
}

impl From<ZonkError> for Failure {
    fn from(error: ZonkError) -> Self {
        Self {
            error,
            block: None,
            holder: None,
        }
    }
}

impl From<WebError> for Failure {
    fn from(error: WebError) -> Self {
        Self::from(ZonkError::from(error))
    }
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Self {
        Self {
            error: refused.problem.error,
            block: refused.problem.block,
            holder: refused.holder,
        }
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let status = status(&self.error);
        tracing::info!(error = %self.error, block = self.block, "refused");
        let body = json!({
            "code": self.error.code(),
            "message": self.error.message(),
            "block": self.block,
            "holder": self.holder,
        });
        (status, axum::Json(body)).into_response()
    }
}

fn status(error: &ZonkError) -> StatusCode {
    match error.kind() {
        Kind::LoginNeeded => StatusCode::UNAUTHORIZED,
        Kind::Locked => StatusCode::FORBIDDEN,
        Kind::TooManyTries => StatusCode::TOO_MANY_REQUESTS,
        Kind::Missing => StatusCode::NOT_FOUND,
        Kind::Clash => StatusCode::CONFLICT,
        Kind::PiFailed => StatusCode::INTERNAL_SERVER_ERROR,
        Kind::Mistake => StatusCode::BAD_REQUEST,
    }
}

/// A JSON answer. The text is kept as it is, so blocks nested very deeply are no trouble.
pub(crate) fn answer(body: &impl Serialize) -> Answer {
    let text = serde_json::to_string(body).map_err(|error| WebError::BadRequest {
        detail: error.to_string(),
    })?;
    Ok(([(header::CONTENT_TYPE, "application/json")], text).into_response())
}

/// The header a page names itself in, for requests whose body doesn't.
pub(crate) const PAGE_HEADER: &str = "x-zonk-page";

/// Who is asking: the page that names itself in the request's `x-zonk-page` header, or someone
/// who named none. A name that isn't a page's name is refused.
pub(crate) struct Asker(pub(crate) Caller);

impl<S: Send + Sync> FromRequestParts<S> for Asker {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Failure> {
        let Some(named) = parts.headers.get(PAGE_HEADER) else {
            return Ok(Self(Caller::Unnamed));
        };
        let page = named.to_str().ok().and_then(|name| name.parse().ok());
        let page: PageId = page.ok_or_else(|| WebError::BadRequest {
            detail: format!("{PAGE_HEADER} is not the name of a page"),
        })?;
        Ok(Self(Caller::Page(page)))
    }
}

/// A JSON body.
pub(crate) struct Body<T>(pub(crate) T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Body<T> {
    type Rejection = Failure;

    async fn from_request(request: Request, state: &S) -> Result<Self, Failure> {
        let bytes = Bytes::from_request(request, state).await;
        let bytes = bytes.map_err(|error| {
            let detail = error.to_string();
            if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
                ZonkError::from(ProjectError::TooBig { detail })
            } else {
                WebError::BadRequest { detail }.into()
            }
        })?;
        let body = serde_json::from_slice(&bytes).map_err(|error| WebError::BadRequest {
            detail: error.to_string(),
        })?;
        Ok(Self(body))
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::HardwareError;
    use zonk_engine::BlockError;
    use zonk_errors::Internal;
    use zonk_store::StoreError;

    use super::*;

    #[test]
    fn each_error_has_the_status_that_fits_it() {
        let errors: [(ZonkError, StatusCode); _] = [
            (WebError::NotLoggedIn.into(), StatusCode::UNAUTHORIZED),
            (WebError::WrongCode.into(), StatusCode::UNAUTHORIZED),
            (WebError::ClassCodeUnknown.into(), StatusCode::FORBIDDEN),
            (
                WebError::TooManyGuesses { seconds: 30 }.into(),
                StatusCode::TOO_MANY_REQUESTS,
            ),
            (
                zonk_app::AppError::OpenElsewhere.into(),
                StatusCode::CONFLICT,
            ),
            (
                WebError::WebUnavailable {
                    port: 80,
                    detail: "taken".into(),
                }
                .into(),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (StoreError::ProjectMissing.into(), StatusCode::NOT_FOUND),
            (StoreError::CheckpointMissing.into(), StatusCode::NOT_FOUND),
            (StoreError::ProjectChanged.into(), StatusCode::CONFLICT),
            (StoreError::StartsChanged.into(), StatusCode::CONFLICT),
            (
                ZonkError::from(zonk_runner::RunError::RunBroke {
                    why: zonk_runner::Broke::Panicked("a bug".into()),
                }),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                StoreError::failed("disk", std::io::Error::other("gone")).into(),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                HardwareError::SocketBusy {
                    socket: "D5".into(),
                }
                .into(),
                StatusCode::CONFLICT,
            ),
            (
                HardwareError::PinFailed {
                    socket: "D5".into(),
                    detail: "gone".into(),
                }
                .into(),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (
                Internal {
                    detail: "bug".into(),
                }
                .into(),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (BlockError::EmptySlot.into(), StatusCode::BAD_REQUEST),
            (
                WebError::BadRequest {
                    detail: "odd".into(),
                }
                .into(),
                StatusCode::BAD_REQUEST,
            ),
        ];
        for (error, wanted) in errors {
            assert_eq!(status(&error), wanted, "{error}");
        }
    }

    /// An area's error, as one from another crate would be.
    #[derive(Debug)]
    struct SampleFailed(Kind);

    impl std::fmt::Display for SampleFailed {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("sample_failed")
        }
    }

    impl std::error::Error for SampleFailed {}

    impl zonk_errors::Problem for SampleFailed {
        fn code(&self) -> &'static str {
            "sample_failed"
        }

        fn message(&self) -> String {
            "It didn't work.".into()
        }

        fn kind(&self) -> Kind {
            self.0
        }
    }

    #[test]
    fn each_kind_has_its_status() {
        for (kind, wanted) in [
            (Kind::LoginNeeded, StatusCode::UNAUTHORIZED),
            (Kind::Locked, StatusCode::FORBIDDEN),
            (Kind::TooManyTries, StatusCode::TOO_MANY_REQUESTS),
            (Kind::Missing, StatusCode::NOT_FOUND),
            (Kind::Clash, StatusCode::CONFLICT),
            (Kind::PiFailed, StatusCode::INTERNAL_SERVER_ERROR),
            (Kind::Mistake, StatusCode::BAD_REQUEST),
        ] {
            let error = ZonkError::from(SampleFailed(kind));
            assert_eq!(status(&error), wanted, "{kind:?}");
            assert_eq!(
                (error.code(), error.message(), error.to_string()),
                (
                    "sample_failed",
                    "It didn't work.".into(),
                    "sample_failed".into()
                )
            );
        }
    }
}
