use crate::eval::EvalError;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized,
    InvalidCredentials,
    PasswordChange,
    Forbidden,
    /// 403 with an explanation.
    Denied(String),
    NotFound(String),
    Conflict(String),
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (code, msg) = match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "missing or invalid API key".into(),
            ),
            AppError::InvalidCredentials => {
                (StatusCode::UNAUTHORIZED, "invalid credentials".into())
            }
            AppError::PasswordChange => (
                StatusCode::FORBIDDEN,
                "password change required before using the API".into(),
            ),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                "you do not have permission for this action".into(),
            ),
            AppError::Denied(m) => (StatusCode::FORBIDDEN, m),
            AppError::NotFound(m) => (StatusCode::NOT_FOUND, m),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m),
            AppError::Internal(m) => {
                tracing::error!(error = %m, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
            }
        };
        (code, Json(json!({ "error": msg }))).into_response()
    }
}

impl From<libsql::Error> for AppError {
    fn from(e: libsql::Error) -> Self {
        // libsql exposes constraint failures only through the SQLite message text.
        let m = e.to_string();
        if m.contains("UNIQUE constraint failed") {
            AppError::Conflict("already exists".into())
        } else if m.contains("FOREIGN KEY constraint failed") {
            AppError::BadRequest("unknown namespace, environment or flag".into())
        } else {
            AppError::Internal(m)
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Internal(e.to_string())
    }
}

impl From<webauthn_rs::prelude::WebauthnError> for AppError {
    fn from(e: webauthn_rs::prelude::WebauthnError) -> Self {
        tracing::warn!(error = ?e, "webauthn failure");
        AppError::BadRequest("passkey verification failed".into())
    }
}

impl From<EvalError> for AppError {
    fn from(e: EvalError) -> Self {
        AppError::BadRequest(e.to_string())
    }
}
