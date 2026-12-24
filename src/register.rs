//! `POST /register`: the registration, once, and what the tool asks of
//! the civilization.

use std::sync::OnceLock;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use diverge_sdk::container_proxy::inside::register::request::Request;
use diverge_sdk::container_proxy::inside::register::response::Response;
use diverge_sdk::shared::permission::{Grant, agents};
use serde_json::{Value, json};

use crate::arguments::Arguments;
use crate::requests;
use crate::state::Shared;

/// The one registration: the request, and its arguments as read.
static REGISTERED: OnceLock<(Request, Arguments)> = OnceLock::new();

/// What the tool asks of the civilization:
///
/// - **To send a message to the agents that have it**, which is
///   how the agent that made a request is told its answer came while
///   no call of its was waiting. See [`requests`](crate::requests).
/// - **For each target its template names, to make a request of what
///   it reaches and to list it.** See
///   [`Target`](crate::arguments::Target).
///
/// It asks for nothing else, so a tool whose template names no target
/// may ask nobody.
fn permissions(arguments: &Arguments) -> Vec<Grant> {
    let told = Grant::Agents(agents::Permission::Over { actions: vec![agents::Over::Message], within: agents::Within::Attached });
    std::iter::once(told).chain(arguments.targets.iter().cloned().map(Grant::from)).collect()
}

/// `POST /register`. The rules:
///
/// 1. Arguments that are not [`Arguments`] are `400`, with why: this
///    is the only check of them there is, and what it says is what a
///    person reads as the tool's start error.
/// 2. A second registration is `409`, whatever it carries.
/// 3. Otherwise `200`, with [`permissions`]. A tool declares no
///    tools.
/// 4. **The outgoing requests kept are made again**, once:
///    [`resume`](requests::resume). The civilization serves what the program
///    asks once the registration is done, so they are asked for at
///    once, and made when it is.
pub async fn register(State(state): State<Shared>, Json(request): Json<Request>) -> Result<(StatusCode, Json<Response>), (StatusCode, Json<Value>)> {
    // Rule 1.
    let arguments = serde_json::from_value::<Arguments>(request.arguments.clone()).map_err(|error| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "arguments", "error": error.to_string() }))))?;
    let permissions = permissions(&arguments);
    // Rule 2.
    if REGISTERED.set((request, arguments)).is_err() {
        return Err((StatusCode::CONFLICT, Json(json!({ "kind": "registered", "error": "already registered, and it never changes" }))));
    }
    // Rule 4.
    tokio::spawn(requests::resume(state));
    // Rule 3.
    Ok((StatusCode::OK, Json(Response { dependencies: Vec::new(), permissions })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tool_asks_to_tell_its_agents_and_for_its_targets_and_nothing_else() {
        let none: Arguments = serde_json::from_value(json!({ "targets": [] })).expect("the arguments");
        assert_eq!(serde_json::to_value(permissions(&none)).expect("the grants are JSON"), json!([{ "agents": { "actions": ["message"], "within": "attached" } }]));
        let some: Arguments = serde_json::from_value(json!({ "targets": [{ "accounts": "any" }, { "agents": "attached" }] })).expect("the arguments");
        assert_eq!(
            serde_json::to_value(permissions(&some)).expect("the grants are JSON"),
            json!([{ "agents": { "actions": ["message"], "within": "attached" } }, { "accounts": { "actions": ["request", "list"], "within": "any" } }, { "agents": { "actions": ["request", "list"], "within": "attached" } }])
        );
    }
}
