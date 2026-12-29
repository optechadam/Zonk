//! Reads what pages send, and turns results into answers.

use axum::{
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Path, Query, Request},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use serde::{Serialize, de::DeserializeOwned};
use zonk_errors::{Kind, ProjectError, ZonkError};
use zonk_runner::{Caller, Refused};
use zonk_wire::{
    RunId,
    api::{PageId, Refusal},
};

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

impl Failure {
    /// What the page is told.
    fn refusal(&self) -> Refusal {
        Refusal {
            code: self.error.code().into(),
            message: self.error.message(),
            block: self.block.clone(),
            holder: self.holder,
        }
    }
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
        (status, axum::Json(self.refusal())).into_response()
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

/// The parts of the address, such as a project's ID or a run's number. One that can't be read is
/// refused with Zonk's own error, not the web framework's words.
pub(crate) struct Place<T>(pub(crate) T);

impl<T: DeserializeOwned + Send, S: Send + Sync> FromRequestParts<S> for Place<T> {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Failure> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(place)) => Ok(Self(place)),
            Err(rejection) => Err(bad_request(rejection.body_text())),
        }
    }
}

/// What is asked after the `?` in the address. One that can't be read is refused with Zonk's own
/// error.
pub(crate) struct Asked<T>(pub(crate) T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for Asked<T> {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Failure> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(asked)) => Ok(Self(asked)),
            Err(rejection) => Err(bad_request(rejection.body_text())),
        }
    }
}

/// A request asked with a method its address doesn't take. It keeps its 405 status.
pub(crate) fn wrong_method() -> Response {
    let mut answer = bad_request("this address doesn't take that method".into()).into_response();
    *answer.status_mut() = StatusCode::METHOD_NOT_ALLOWED;
    answer
}

fn bad_request(detail: String) -> Failure {
    WebError::BadRequest { detail }.into()
}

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
                StoreError::failed("projects/1/project.json", std::io::Error::other("gone")).into(),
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

    /// The status and body a failure is answered with.
    async fn answered(failure: Failure) -> (StatusCode, Refusal) {
        let answer = failure.into_response();
        let status = answer.status();
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn a_failure_is_answered_with_its_refusal() {
        let plain = Failure::from(ZonkError::from(StoreError::ProjectMissing));
        assert_eq!(
            answered(plain).await,
            (
                StatusCode::NOT_FOUND,
                Refusal {
                    code: "project_missing".into(),
                    message: ZonkError::from(StoreError::ProjectMissing).message(),
                    block: None,
                    holder: None,
                }
            )
        );
        let busy = ZonkError::from(HardwareError::SocketBusy {
            socket: "D5".into(),
        });
        let refused = Refused {
            problem: zonk_engine::Problem {
                error: busy.clone(),
                block: Some("b7".into()),
            },
            holder: Some(RunId::new(3)),
        };
        assert_eq!(
            answered(Failure::from(refused)).await,
            (
                StatusCode::CONFLICT,
                Refusal {
                    code: busy.code().into(),
                    message: busy.message(),
                    block: Some("b7".into()),
                    holder: Some(RunId::new(3)),
                }
            )
        );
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
