//! `POST /register`: the registration, once.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use diverge_sdk::container_proxy::inside::register::request::Request;
use serde_json::{Value, json};

use crate::arguments::Arguments;
use crate::requests;
use crate::state::Shared;

/// `POST /register`. The rules:
///
/// 1. Arguments that are not [`Arguments`] are `400`, with why: this
///    is the only check of them there is, and what it says is what a
///    person reads as the tool's start error.
/// 2. A second registration is `409`, whatever it carries.
/// 3. Otherwise `204`, and every request is held to the targets.
/// 4. **The outgoing requests kept are made again**, once:
///    [`resume`](requests::resume). The civilization serves what the program
///    asks once the registration is done, so they are asked for at
///    once, and made when it is.
pub async fn register(State(state): State<Shared>, Json(request): Json<Request>) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    // Rule 1.
    let Arguments { targets } = serde_json::from_value::<Arguments>(request.arguments).map_err(|error| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "arguments", "error": error.to_string() }))))?;
    // Rules 2 and 3.
    if !state.ask.register(targets) {
        return Err((StatusCode::CONFLICT, Json(json!({ "kind": "registered", "error": "already registered, and it never changes" }))));
    }
    // Rule 4.
    tokio::spawn(requests::resume(state));
    Ok(StatusCode::NO_CONTENT)
}
