//! The A2A endpoint: JSON-RPC 2.0 at `/a2a` (docs/INTERFACES.md §2).
//!
//! `message/send` takes a message with one data part. The part type is `rfq.request`,
//! `rfq.reply` or `rfq.get`. `tasks/get` reads an RFQ by task id. Each RFQ is one task. The
//! task state follows the RFQ status. Seller text stays data.
//!
//! Imports: `axum`, [`crate::wire`], `merc-graph` (`Desk`).
//! Exports: the crate function `message`.
//! Functions: `message`, `dispatch`, `task`, `rpc_error`.

#![allow(clippy::indexing_slicing)] // indexing a serde_json::Value returns Null, it never panics

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use merc_graph::Desk;
use serde_json::{Value, json};

use crate::wire::{self, ApiError, GetQuoteArgs, ReplyQuoteArgs, RequestQuoteArgs};

/// JSON-RPC: the body is not JSON.
const PARSE_ERROR: i64 = -32700;
/// JSON-RPC: the method does not exist.
const METHOD_NOT_FOUND: i64 = -32601;
/// JSON-RPC: the parameters are not valid.
const INVALID_PARAMS: i64 = -32602;
/// JSON-RPC: the server failed.
const INTERNAL_ERROR: i64 = -32603;

/// Handles one JSON-RPC request.
pub(crate) async fn message<D: Desk + 'static>(
    State(desk): State<Arc<D>>,
    body: Result<Json<Value>, JsonRejection>,
) -> Json<Value> {
    let Ok(Json(body)) = body else {
        return Json(json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": rpc_error(PARSE_ERROR, "the body is not JSON"),
        }));
    };
    let id = body.get("id").cloned().unwrap_or(Value::Null);
    let method = body
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let reply = match dispatch(desk.as_ref(), method, &body["params"]).await {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, text)) => json!({"jsonrpc": "2.0", "id": id, "error": rpc_error(code, &text)}),
    };
    Json(reply)
}

/// A JSON-RPC error object.
fn rpc_error(code: i64, message: &str) -> Value {
    json!({"code": code, "message": message})
}

/// Maps an API error to a JSON-RPC code and text.
fn failure(error: &ApiError) -> (i64, String) {
    let code = match error {
        ApiError::Internal => INTERNAL_ERROR,
        _ => INVALID_PARAMS,
    };
    (code, error.to_string())
}

/// Runs one method.
async fn dispatch<D: Desk>(desk: &D, method: &str, params: &Value) -> Result<Value, (i64, String)> {
    match method {
        "message/send" => {
            let data = data_part(params).ok_or((
                INVALID_PARAMS,
                "send one data part with a type of rfq.request, rfq.reply or rfq.get".to_owned(),
            ))?;
            let reply = match data.get("type").and_then(Value::as_str) {
                Some("rfq.request") => {
                    let args: RequestQuoteArgs = parse(data)?;
                    wire::request(desk, args).await
                }
                Some("rfq.reply") => {
                    let args: ReplyQuoteArgs = parse(data)?;
                    wire::reply(desk, args).await
                }
                Some("rfq.get") => {
                    let args: GetQuoteArgs = parse(data)?;
                    wire::get(desk, &args.rfq_id).await
                }
                _ => {
                    return Err((INVALID_PARAMS, "unknown data part type".to_owned()));
                }
            };
            reply.map(|r| task(&r)).map_err(|e| failure(&e))
        }
        "tasks/get" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .ok_or((INVALID_PARAMS, "id is required".to_owned()))?;
            wire::get(desk, id)
                .await
                .map(|r| task(&r))
                .map_err(|e| failure(&e))
        }
        _ => Err((METHOD_NOT_FOUND, "method not found".to_owned())),
    }
}

/// Reads the typed arguments of a data part.
fn parse<T: serde::de::DeserializeOwned>(data: &Value) -> Result<T, (i64, String)> {
    serde_json::from_value(data.clone())
        .map_err(|e| (INVALID_PARAMS, format!("bad data part: {e}")))
}

/// The first data part of `params.message`.
fn data_part(params: &Value) -> Option<&Value> {
    params
        .get("message")?
        .get("parts")?
        .as_array()?
        .iter()
        .find(|p| p["kind"] == "data" || p["type"] == "data")?
        .get("data")
}

/// An A2A task for an RFQ reply. The RFQ id is the task id.
fn task(reply: &Value) -> Value {
    let state = match reply["status"].as_str() {
        Some("offer") => "input-required",
        Some("quote" | "filled") => "completed",
        Some("declined") => "rejected",
        _ => "failed",
    };
    json!({
        "kind": "task",
        "id": reply["rfq_id"],
        "contextId": reply["rfq_id"],
        "status": {"state": state},
        "artifacts": [{
            "artifactId": "rfq-reply",
            "name": "RFQ reply",
            "parts": [{"kind": "data", "data": reply}]
        }]
    })
}
