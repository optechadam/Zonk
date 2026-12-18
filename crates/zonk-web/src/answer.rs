//! Reads what pages send, and turns results into answers.

use axum::{
    body::Bytes,
    extract::{FromRequest, Request},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;
use zonk_errors::ZonkError;
use zonk_runner::{Refused, RunId};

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
    match error {
        ZonkError::NotLoggedIn | ZonkError::WrongCode => StatusCode::UNAUTHORIZED,
        ZonkError::ClassCodeUnknown => StatusCode::FORBIDDEN,
        ZonkError::TooManyGuesses { .. } => StatusCode::TOO_MANY_REQUESTS,
        ZonkError::ProjectMissing | ZonkError::CheckpointMissing => StatusCode::NOT_FOUND,
        ZonkError::ProjectChanged
        | ZonkError::OpenElsewhere
        | ZonkError::NameTaken { .. }
        | ZonkError::SocketLeased { .. }
        | ZonkError::StartsChanged
        | ZonkError::TooManyRunning { .. } => StatusCode::CONFLICT,
        ZonkError::StorageFailed { .. } | ZonkError::StorageFull { .. } | ZonkError::RunBroke => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
        // Everything else is about what was asked for.
        _ => StatusCode::BAD_REQUEST,
    }
}

/// A JSON answer. The text is kept as it is, so blocks nested very deeply are no trouble.
pub(crate) fn answer(body: &impl Serialize) -> Answer {
    let text = serde_json::to_string(body).map_err(|error| ZonkError::BadRequest {
        detail: error.to_string(),
    })?;
    Ok(([(header::CONTENT_TYPE, "application/json")], text).into_response())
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
                ZonkError::ProjectTooBig { detail }
            } else {
                ZonkError::BadRequest { detail }
            }
        })?;
        let body = serde_json::from_slice(&bytes).map_err(|error| ZonkError::BadRequest {
            detail: error.to_string(),
        })?;
        Ok(Self(body))
    }
}
