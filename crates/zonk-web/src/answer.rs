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
        // Everything else is about what was asked for. Listed one by one, so a new error
        // must be given a status.
        ZonkError::GpioUnavailable { .. }
        | ZonkError::UnknownSocket { .. }
        | ZonkError::SocketBusy { .. }
        | ZonkError::PinFailed { .. }
        | ZonkError::OutputNotSafe { .. }
        | ZonkError::SensorNoEcho { .. }
        | ZonkError::SensorTooLate { .. }
        | ZonkError::ClimateNoAnswer { .. }
        | ZonkError::ScreenMissing { .. }
        | ZonkError::NoBacklight { .. }
        | ZonkError::BusUnavailable { .. }
        | ZonkError::PwmOff { .. }
        | ZonkError::BadModule { .. }
        | ZonkError::ProjectUnreadable { .. }
        | ZonkError::ProjectTooBig { .. }
        | ZonkError::StackTooLong { .. }
        | ZonkError::NothingToStart
        | ZonkError::EmptySlot
        | ZonkError::UnknownBlock { .. }
        | ZonkError::UnknownChoice { .. }
        | ZonkError::WrongSocket { .. }
        | ZonkError::SocketShared { .. }
        | ZonkError::MissingTune
        | ZonkError::BadTune { .. }
        | ZonkError::BadMorse { .. }
        | ZonkError::DividedByZero
        | ZonkError::ServoAngleUnknown
        | ZonkError::WrongType { .. }
        | ZonkError::CannotOrder
        | ZonkError::ChangeNotNumber { .. }
        | ZonkError::NotANumber { .. }
        | ZonkError::AnswerNotANumber { .. }
        | ZonkError::StringTooLong { .. }
        | ZonkError::UnknownFunction
        | ZonkError::FunctionHasNoBlocks { .. }
        | ZonkError::FunctionTwice { .. }
        | ZonkError::GivesNothing { .. }
        | ZonkError::InputOutside { .. }
        | ZonkError::ReturnOutside
        | ZonkError::StopLoopOutside
        | ZonkError::MissingReturn { .. }
        | ZonkError::ReturnNeedsValue { .. }
        | ZonkError::ReturnHasValue { .. }
        | ZonkError::TooDeep { .. }
        | ZonkError::BadName { .. }
        | ZonkError::TooManyProjects { .. }
        | ZonkError::ProjectNewer { .. }
        | ZonkError::TrashedProjectNewer { .. }
        | ZonkError::NeverRun
        | ZonkError::NotStarted { .. }
        | ZonkError::StartsSkipped { .. }
        | ZonkError::StartClash { .. }
        | ZonkError::StartBlocked { .. }
        | ZonkError::BadRequest { .. }
        | ZonkError::WebUnavailable { .. }
        | ZonkError::BadSettings { .. }
        | ZonkError::BadPiName { .. }
        | ZonkError::BadCommand { .. }
        | ZonkError::Internal { .. }
        | ZonkError::CtrlCUnavailable { .. }
        | ZonkError::NoPasswordPrompt { .. }
        | ZonkError::PrintFailed { .. } => StatusCode::BAD_REQUEST,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_has_the_status_that_fits_it() {
        for (error, wanted) in [
            (ZonkError::NotLoggedIn, StatusCode::UNAUTHORIZED),
            (ZonkError::WrongCode, StatusCode::UNAUTHORIZED),
            (ZonkError::ClassCodeUnknown, StatusCode::FORBIDDEN),
            (
                ZonkError::TooManyGuesses { seconds: 30 },
                StatusCode::TOO_MANY_REQUESTS,
            ),
            (ZonkError::ProjectMissing, StatusCode::NOT_FOUND),
            (ZonkError::CheckpointMissing, StatusCode::NOT_FOUND),
            (ZonkError::ProjectChanged, StatusCode::CONFLICT),
            (ZonkError::StartsChanged, StatusCode::CONFLICT),
            (ZonkError::RunBroke, StatusCode::INTERNAL_SERVER_ERROR),
            (
                ZonkError::StorageFailed {
                    detail: "disk".into(),
                },
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (ZonkError::EmptySlot, StatusCode::BAD_REQUEST),
            (
                ZonkError::BadRequest {
                    detail: "odd".into(),
                },
                StatusCode::BAD_REQUEST,
            ),
        ] {
            assert_eq!(status(&error), wanted, "{error}");
        }
    }
}
