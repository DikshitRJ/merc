//! HTTP routes of lean-checker: `POST /check` and `GET /health`.
//!
//! Imports: `axum` for routing, [`crate::check`] for the work.
//! Exports: [`router`]. Errors are JSON `{"error": "..."}`: 400 for a malformed
//! request, 500 when the service cannot run Lean.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;

use crate::check::{CheckError, CheckRequest, Checker};

/// Largest accepted request body, in bytes.
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;

/// Builds the router around a shared [`Checker`].
pub fn router(checker: Arc<Checker>) -> Router {
    Router::new()
        .route("/check", post(check))
        .route("/health", get(health))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(checker)
}

/// `POST /check`.
async fn check(
    State(checker): State<Arc<Checker>>,
    body: Result<Json<CheckRequest>, JsonRejection>,
) -> Response {
    let Json(req) = match body {
        Ok(req) => req,
        Err(rejection) => return error(StatusCode::BAD_REQUEST, &rejection.body_text()),
    };
    match checker.check(req).await {
        Ok(resp) => {
            tracing::info!(status = ?resp.status, elapsed_ms = resp.elapsed_ms, "check");
            Json(resp).into_response()
        }
        Err(CheckError::BadRequest(msg)) => error(StatusCode::BAD_REQUEST, &msg),
        Err(e) => {
            tracing::error!(error = %e, "check failed");
            error(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
        }
    }
}

/// `GET /health`.
async fn health(State(checker): State<Arc<Checker>>) -> Response {
    Json(checker.health()).into_response()
}

/// A JSON error response.
fn error(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}
