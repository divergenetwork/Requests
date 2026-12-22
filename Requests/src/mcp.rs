//! The MCP server at `/mcp`: the tools an agent calls.
//!
//! To add a tool: a parameters type, an entry in [`NAMES`] and in
//! [`all`], and an arm in [`call`].

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use diverge_sdk::daemon::endpoints::agents::message::client::request::Account;
use diverge_sdk::daemon::endpoints::requests::create::client::request::{Only, To};
use diverge_sdk::shared::mcp::attestation::{self, Caller};
use rmcp::model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, JsonObject, ListToolsResult, MetaObject, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::NAME;
use crate::ask::Asker;
use crate::requests::{self, Status, Waited};
use crate::state::Shared;
use crate::store::Answered;

/// Every tool's name, in the order they are listed.
pub const NAMES: [&str; 6] = ["list_targets", "create_request", "list_requests", "wait_request", "read_request", "retract_request"];

/// How long a call waits for an answer at most, in seconds.
pub const LONGEST: u64 = 3600;

/// How long a call waits for an answer where it does not say, in
/// seconds.
pub const USUAL: u64 = 300;

/// A tool that takes nothing.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

/// What `create_request` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    /// The question, as text.
    #[schemars(length(min = 1))]
    pub request: String,
    /// Whom the request is made of, among this tool's targets: the
    /// ones named, each by itself or by a tag. Absent, every target.
    #[serde(default)]
    pub to: Option<Only>,
    /// Whether the request takes an answer: `true` where absent.
    /// `false` makes one nobody answers, which stands, and the call
    /// answers at once.
    #[serde(default)]
    pub respondable: Option<bool>,
    /// How many seconds the call waits for the answer: 300 where
    /// absent, 3600 at most. The request stays outgoing after them.
    /// Not with `respondable` `false`.
    #[serde(default)]
    #[schemars(range(max = 3600))]
    pub wait_seconds: Option<u64>,
}

/// What `wait_request` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    /// The request's index, as `create_request` answered it.
    pub index: u64,
    /// How many seconds the call waits for the answer: 300 where
    /// absent, 3600 at most. The request stays outgoing after them.
    #[serde(default)]
    #[schemars(range(max = 3600))]
    pub wait_seconds: Option<u64>,
}

/// What `read_request` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// The request's index.
    pub index: u64,
}

/// What `retract_request` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Retract {
    /// The request's index.
    pub index: u64,
}

/// Every tool, as `tools/list` states them.
///
/// A description is what an agent reads to decide whether to call the
/// tool and how: say what it does, what it answers and what it keeps.
pub fn all() -> Vec<Tool> {
    vec![
        tool::<Nothing>(
            "list_targets",
            "Who can be asked: the accounts, the agents and the tools this tool's template lets it make a request of, as the daemon has them now. An account is a person, or a program that acts as one. \
             Answers `accounts`, each with its `identity`, whether a client is `connected` as it, and its `tags`; `agents`, each with its `name` where it has one, its `template`, its `index` and its `tags`; and `tools`, each with its `template`, its `owner` and its `tags`. Each is stated as the `to` of `create_request` names it. \
             At most 500 of a kind are answered, and `more_of` names the kinds that have more. Whether one of them is looking at its requests now is not known.",
        ),
        tool::<Create>(
            "create_request",
            "Ask a question of people, agents or tools, and wait for the one answer it gets. `request` is the question, as text. \
             `to` says whom it is made of, by any of `accounts`, each an identity; `account_tags`; `agents`, each `{\"name\": …}` or `{\"template\": …, \"index\": …}`; `agent_tags`; `tools`, each `{\"template\": …, \"owner\": …}`; and `tool_tags`. One that is named and is not among this tool's targets is passed over, and without `to` the request is made of every target. A request that would go to nobody is refused. \
             The first to answer has answered it, and the others are told it is withdrawn. `wait_seconds` is how long the call waits for the answer, from 0 to 3600, and 300 where absent. \
             Where the answer comes in that time, the call answers it: a first text block, JSON with the request's `index`, its `request` and `from`, who answered, and after it the response's own content, as it was written. The request is then gone. \
             Otherwise the call answers the request's `index` and `state` `outgoing`: who has seen it is not known. The wait running out ends nothing: the request stays outgoing until it is answered, and `wait_request` waits for it again. \
             Where its answer comes while no call waits for it, the agent that made the request is sent a message, `Request N has received its response.` between `<Requests>` and `</Requests>`, and `read_request` reads the response. \
             With `respondable` `false`, the request takes no answer: it is a notice, made of whoever `to` says, which nobody can answer. The call answers at once, its `index` and `state` `standing`, and takes no `wait_seconds`; such a request can't be waited for or read, and stands until `retract_request` takes it back. \
             An outgoing or standing request is kept until it is answered or retracted: where this tool or the daemon stops, it is asked again when they are back, under the same index, and whoever it is made of has it again. At most 64, of both kinds, are outgoing at once.",
        ),
        tool::<Nothing>(
            "list_requests",
            "Every request of this tool's that is outgoing or standing, and every one that was answered while no call waited for it and has not been read since, as `requests`, by index: each with its `index`, its `request`, when it was `asked`, and its `state`. \
             One that is `outgoing` waits for an answer: `wait_request` waits for it. One that is `standing` takes no answer. One that is `answered` has `from`, who answered, and `answered`, when: `read_request` reads the response, and the agent that made the request was sent a message when it came. \
             A request whose response a call was given is not listed, and neither is one that ended with no answer.",
        ),
        tool::<Wait>(
            "wait_request",
            "Wait for the answer to an outgoing request, by its `index`, for `wait_seconds`, from 0 to 3600, and 300 where absent. \
             Where it is answered already, or is in that time, the call answers the response as `create_request` does, and the request is then gone. Otherwise it answers the request's `index` and `state` `outgoing`, and the request stays outgoing. \
             A request that ended with no answer while the call waited is an error that says why, and one that is not there is an error too. A `standing` request takes no answer, and can't be waited for.",
        ),
        tool::<Read>(
            "read_request",
            "Read the response to a request that was answered, by its `index`: a first text block, JSON with the request's `index`, its `request` and `from`, who answered, and after it the response's own content, as it was written. \
             It is read once: the request is then gone, and listed no longer. A request that is outgoing has no response yet, and is an error, as is a `standing` one, which never has.",
        ),
        tool::<Retract>(
            "retract_request",
            "Take back a request that is outgoing or standing, by its `index`: it is withdrawn from everyone it is made of, nobody can answer it any more, and it is gone, listed no longer and asked no more. A call waiting for its answer is told it was taken back. \
             Answers its `index` and `retracted` `true`. A request that was answered is not taken back, and is an error: `read_request` reads its response.",
        ),
    ]
}

/// What a tool answers.
#[derive(Debug, PartialEq)]
enum Answer {
    /// A value, stated as JSON.
    Value(Value),
    /// A response: what it is of, and its own content after.
    Response(Answered),
}

/// A time, as it is stated.
fn time(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// How long a call waits: what it asks for, or [`USUAL`], and no more
/// than [`LONGEST`].
fn limit(wait_seconds: Option<u64>) -> Result<Duration, String> {
    match wait_seconds.unwrap_or(USUAL) {
        seconds if seconds > LONGEST => Err(format!("`wait_seconds` is {LONGEST} at most, and {seconds} was asked for: a request stays outgoing after a wait, and `wait_request` waits again")),
        seconds => Ok(Duration::from_secs(seconds)),
    }
}

/// What a wait came to, as a tool answers it.
fn waited(index: u64, waited: Waited) -> Answer {
    match waited {
        Waited::Answered(answered) => Answer::Response(answered),
        Waited::Outgoing => Answer::Value(json!({ "index": index, "state": "outgoing" })),
    }
}

/// A response, as content: what it is of, then its own.
fn response(answered: Answered) -> Vec<ContentBlock> {
    let of = json!({ "index": answered.index, "state": "answered", "request": answered.request, "asked": time(answered.asked), "from": answered.from, "answered": time(answered.answered) });
    std::iter::once(ContentBlock::text(of.to_string())).chain(answered.response).collect()
}

/// Do what the tool `name` does with `arguments`, for `asker`: the
/// agent calling, where an agent is.
async fn answer(state: &Shared, name: &str, arguments: JsonObject, asker: Option<Asker>) -> Result<Answer, String> {
    Ok(match name {
        "list_targets" => {
            let Nothing {} = parameters(arguments)?;
            Answer::Value(serde_json::to_value(state.ask.targets(&state.client).await?).map_err(|error| format!("who can be asked is not JSON: {error}"))?)
        }
        "create_request" => {
            let Create { request, to, respondable, wait_seconds } = parameters(arguments)?;
            if request.trim().is_empty() {
                return Err("`request` is the question, and it is empty".to_string());
            }
            let to = to.map_or(To::All, To::Only);
            if respondable == Some(false) {
                if wait_seconds.is_some() {
                    return Err("`wait_seconds` is for a request that takes an answer: one with `respondable` false is answered by nobody, and the call answers at once".to_string());
                }
                let index = requests::create(state, request, to, false, asker).await?;
                return Ok(Answer::Value(json!({ "index": index, "state": "standing" })));
            }
            // Before anybody is asked: a wait that is refused makes no request.
            let limit = limit(wait_seconds)?;
            let index = requests::create(state, request, to, true, asker).await?;
            waited(index, requests::wait(state, index, limit).await?)
        }
        "list_requests" => {
            let Nothing {} = parameters(arguments)?;
            let listed = requests::list(state).await?;
            let stated = |listed: requests::Listed| match listed.state {
                Status::Outgoing => json!({ "index": listed.index, "request": listed.request, "asked": time(listed.asked), "state": "outgoing" }),
                Status::Standing => json!({ "index": listed.index, "request": listed.request, "asked": time(listed.asked), "state": "standing" }),
                Status::Answered(from, answered) => json!({ "index": listed.index, "request": listed.request, "asked": time(listed.asked), "state": "answered", "from": from, "answered": time(answered) }),
            };
            Answer::Value(json!({ "requests": listed.into_iter().map(stated).collect::<Vec<_>>() }))
        }
        "wait_request" => {
            let Wait { index, wait_seconds } = parameters(arguments)?;
            waited(index, requests::wait(state, index, limit(wait_seconds)?).await?)
        }
        "read_request" => {
            let Read { index } = parameters(arguments)?;
            Answer::Response(requests::read(state, index).await?)
        }
        "retract_request" => {
            let Retract { index } = parameters(arguments)?;
            requests::retract(state, index).await?;
            Answer::Value(json!({ "index": index, "retracted": true }))
        }
        _ => return Err(format!("there is no tool named {name}")),
    })
}

/// Call the tool `name` with `arguments`, for `asker`. A tool's own
/// failure is its error result, for the agent to read.
async fn call(state: &Shared, name: &str, arguments: JsonObject, asker: Option<Asker>) -> CallToolResult {
    match answer(state, name, arguments, asker).await {
        Ok(Answer::Value(value)) => CallToolResult::structured(value),
        Ok(Answer::Response(answered)) => CallToolResult::success(response(answered)),
        Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
    }
}

/// The agent calling, from the call's `_meta`, as the daemon attests
/// it and never as the call says: the one that is sent a message where
/// an answer to its request comes while no call of its waits. An agent
/// of this daemon's; or of another's, using this tool over a connect
/// its daemon holds for it, which the call names by the account the
/// connect is and the agent there. Nobody where the caller is no agent:
/// an account by itself, a tool, or one the daemon attested nothing of.
fn asker(meta: &MetaObject) -> Option<Asker> {
    match attestation::request(meta) {
        Ok(Caller::Agent(agent)) => Some(Asker::Local(agent.key)),
        Ok(Caller::Client { identity, via, agent: Some(agent), .. }) => Some(Asker::Remote { account: Account { identity, via }, agent }),
        _ => None,
    }
}

/// A tool, its input schema the JSON Schema of its parameters.
fn tool<P: JsonSchema>(name: &'static str, description: &'static str) -> Tool {
    let schema = serde_json::to_value(schemars::schema_for!(P)).ok().and_then(|value| value.as_object().cloned()).unwrap_or_default();
    Tool::new(name, description, Arc::new(schema))
}

/// The call's arguments, read as the tool's parameters.
fn parameters<P: DeserializeOwned>(arguments: JsonObject) -> Result<P, String> {
    serde_json::from_value(Value::Object(arguments)).map_err(|error| format!("the parameters are not what this tool takes: {error}"))
}

/// The MCP server: one for each session the proxy opens, all sharing
/// the container's state.
#[derive(Clone)]
pub struct Server(pub Shared);

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(Implementation::new(NAME, env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(all()))
    }

    async fn call_tool(&self, request: CallToolRequestParams, context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        if !NAMES.contains(&request.name.as_ref()) {
            return Err(ErrorData::invalid_params(format!("there is no tool named {}", request.name), None));
        }
        // Who is calling, as the daemon stamped it. rmcp moves a
        // request's `_meta` into the context before the handler runs,
        // so that is where it is, unless only the request has it.
        let stamped = |meta: &MetaObject| meta.0.contains_key(diverge_sdk::shared::mcp::KEY);
        let meta = match request.meta.as_ref() {
            Some(meta) if !stamped(&context.meta.0) && stamped(&meta.0) => meta.0.clone(),
            _ => context.meta.0.clone(),
        };
        Ok(CallToolResponse::from(call(&self.0, &request.name, request.arguments.clone().unwrap_or_default(), asker(&meta)).await))
    }
}

#[cfg(test)]
mod tests {
    use diverge_sdk::daemon::creator::Creator;

    use super::*;
    use crate::ask::{Event, Named, Targets};
    use crate::state::faked;

    /// The agent that calls, in these tests.
    fn helper() -> Asker {
        Asker::Local(serde_json::from_value(json!({ "template": "9f2c", "index": 0 })).expect("an agent"))
    }

    /// A call, as that agent makes it.
    async fn call(state: &Shared, name: &str, arguments: JsonObject) -> CallToolResult {
        super::call(state, name, arguments, Some(helper())).await
    }

    #[test]
    fn a_caller_that_is_no_agent_is_nobody_to_tell() {
        assert_eq!(asker(&MetaObject::default()), None);
        let stamped = |caller: Value| {
            let mut meta = MetaObject::default();
            meta.0.insert(diverge_sdk::shared::mcp::KEY.to_string(), caller);
            asker(&meta)
        };
        let daemon_b = json!({ "issuer": "https://identity.diverge.network", "subject": "ronald.daemon-b" });
        // An account by itself is nobody to tell.
        assert_eq!(stamped(json!({ "kind": "client", "identity": daemon_b, "scope": "s" })), None);
        // An agent of another daemon's, over the connect its daemon holds for it, is told as the account and the agent there.
        let via = json!([{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }]);
        let remote = stamped(json!({ "kind": "client", "identity": daemon_b, "via": via, "scope": "s", "agent": { "template": "9f2c", "index": 4 } }));
        assert_eq!(serde_json::to_value(remote).expect("JSON"), json!({ "account": { "issuer": "https://identity.diverge.network", "subject": "ronald.daemon-b", "via": via }, "agent": { "template": "9f2c", "index": 4 } }));
    }

    #[test]
    fn every_name_is_a_tool_and_no_description_breaks_a_line() {
        let all = all();
        assert_eq!(all.iter().map(|tool| tool.name.as_ref()).collect::<Vec<_>>(), NAMES);
        for tool in &all {
            let description = tool.description.as_deref().unwrap_or_default();
            assert!(!description.is_empty() && !description.contains('\n') && !description.contains("  "), "{}", tool.name);
        }
    }

    #[test]
    fn a_wait_is_an_hour_at_most_and_five_minutes_where_it_does_not_say() {
        assert_eq!(limit(None), Ok(Duration::from_secs(300)));
        assert_eq!((limit(Some(0)), limit(Some(3600))), (Ok(Duration::ZERO), Ok(Duration::from_secs(3600))));
        assert!(limit(Some(3601)).expect_err("too long").contains("3600 at most"));
    }

    fn arguments(value: Value) -> JsonObject {
        value.as_object().cloned().expect("an object")
    }

    fn alice() -> Creator {
        serde_json::from_value(json!({ "type": "client", "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" } })).expect("an account")
    }

    /// What a call answered, as JSON, with its `asked` and `answered`
    /// times left out of a response's first block.
    fn said(result: CallToolResult) -> Value {
        let mut said = serde_json::to_value(result).expect("JSON");
        if said.get("structuredContent").is_none()
            && let Some(first) = said.pointer_mut("/content/0/text")
            && let Ok(Value::Object(mut of)) = serde_json::from_str(first.as_str().unwrap_or_default())
        {
            assert!(of.remove("asked").is_some() && of.remove("answered").is_some());
            *first = Value::Object(of);
        }
        said
    }

    fn run(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(test);
    }

    #[test]
    fn what_a_tool_does_not_take_is_refused_and_asks_nobody() {
        run(async {
            let Some((state, fake, _)) = faked("refused").await else { return };
            for (name, wrong) in [
                ("create_request", json!({})),
                ("create_request", json!({ "request": "  " })),
                ("create_request", json!({ "request": "ready?", "wait_seconds": 3601 })),
                ("create_request", json!({ "request": "ready?", "wait": 5 })),
                ("create_request", json!({ "request": "ready?", "to": { "people": ["alice"] } })),
                ("create_request", json!({ "request": "ready?", "respondable": false, "wait_seconds": 0 })),
                ("create_request", json!({ "request": "ready?", "respondable": "no" })),
                ("wait_request", json!({ "index": 0, "wait_seconds": 3601 })),
                ("wait_request", json!({})),
                ("read_request", json!({ "index": -1 })),
                ("retract_request", json!({})),
                ("retract_request", json!({ "index": 0, "all": true })),
                ("list_requests", json!({ "all": true })),
                ("list_targets", json!({ "kind": "agents" })),
            ] {
                assert_eq!(call(&state, name, arguments(wrong.clone())).await.is_error, Some(true), "{name} {wrong}");
            }
            assert!(fake.made.lock().await.is_empty());
        });
    }

    #[test]
    fn the_tools_ask_wait_list_and_read() {
        run(async {
            let Some((state, fake, _)) = faked("tools").await else { return };
            // Who can be asked is what the daemon lists.
            *fake.targets.lock().await = Targets { agents: vec![Named { name: Some("helper".to_string()), template: "9f2c".to_string(), index: 0, tags: Vec::new() }], ..Targets::default() };
            assert_eq!(
                said(call(&state, "list_targets", JsonObject::new()).await)["structuredContent"],
                json!({ "accounts": [], "agents": [{ "name": "helper", "template": "9f2c", "index": 0, "tags": [] }], "tools": [] })
            );
            // Without `to`, of everyone; with it, of whom it says, as it says it.
            let outgoing = said(call(&state, "create_request", arguments(json!({ "request": "Deploy to production?", "wait_seconds": 0 }))).await);
            assert_eq!(outgoing["structuredContent"], json!({ "index": 0, "state": "outgoing" }));
            let to = json!({ "accounts": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }], "agent_tags": ["oncall"] });
            let outgoing = said(call(&state, "create_request", arguments(json!({ "request": "Ready?", "to": to, "wait_seconds": 0 }))).await);
            assert_eq!(outgoing["structuredContent"]["index"], 1);
            {
                let made = fake.made.lock().await;
                assert_eq!((made[0].request.as_str(), &made[0].to, made[0].respondable), ("Deploy to production?", &To::All, true));
                assert_eq!((made[1].request.as_str(), serde_json::to_value(&made[1].to).expect("JSON")), ("Ready?", json!({ "only": to })));
            }
            // An answer inside a call's wait is what the call answers.
            let waiting = tokio::spawn({
                let state = state.clone();
                async move { call(&state, "wait_request", arguments(json!({ "index": 0 }))).await }
            });
            tokio::time::sleep(Duration::from_millis(200)).await;
            fake.say(0, Event::Responded { response: vec![ContentBlock::text("yes"), ContentBlock::text("after the tests pass")], from: alice() }).await;
            let waited = said(waiting.await.expect("waited"));
            assert_eq!(waited["isError"], false);
            assert_eq!(
                waited["content"],
                json!([
                    { "type": "text", "text": { "index": 0, "state": "answered", "request": "Deploy to production?", "from": { "type": "client", "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" } } } },
                    { "type": "text", "text": "yes" },
                    { "type": "text", "text": "after the tests pass" },
                ])
            );
            // An answer nobody waited for is listed until it is read.
            fake.say(1, Event::Responded { response: vec![ContentBlock::text("ready")], from: alice() }).await;
            let mut listed = Value::Null;
            for _ in 0..200 {
                listed = said(call(&state, "list_requests", JsonObject::new()).await)["structuredContent"]["requests"].clone();
                if listed[0]["state"] == "answered" {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            assert_eq!(listed.as_array().map(Vec::len), Some(1));
            // And the agent that made the request is told, since no call of its was waiting.
            for _ in 0..200 {
                if !fake.told.lock().await.is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            assert_eq!(*fake.told.lock().await, [(helper(), "<Requests>\nRequest 1 has received its response.\n</Requests>".to_string())]);
            assert_eq!((&listed[0]["index"], &listed[0]["request"], &listed[0]["from"]["identity"]["subject"]), (&json!(1), &json!("Ready?"), &json!("ronald.alice")));
            assert!(listed[0]["asked"].is_string() && listed[0]["answered"].is_string());
            let read = said(call(&state, "read_request", arguments(json!({ "index": 1 }))).await);
            assert_eq!((&read["content"][0]["text"]["index"], &read["content"][1]["text"]), (&json!(1), &json!("ready")));
            assert_eq!(said(call(&state, "list_requests", JsonObject::new()).await)["structuredContent"], json!({ "requests": [] }));
            // Read, it is there no longer, for a read or a wait.
            for name in ["read_request", "wait_request"] {
                assert_eq!(call(&state, name, arguments(json!({ "index": 1, }))).await.is_error, Some(true), "{name}");
            }
            // An answer inside the wait of the call that asked is what that call answers.
            let asking = tokio::spawn({
                let state = state.clone();
                async move { call(&state, "create_request", arguments(json!({ "request": "Still there?" }))).await }
            });
            for _ in 0..200 {
                if fake.made.lock().await.len() == 3 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            fake.say(2, Event::Responded { response: vec![ContentBlock::text("here")], from: alice() }).await;
            let asked = said(asking.await.expect("asked"));
            assert_eq!((&asked["content"][0]["text"]["index"], &asked["content"][1]["text"]), (&json!(2), &json!("here")));
            assert_eq!(said(call(&state, "list_requests", JsonObject::new()).await)["structuredContent"], json!({ "requests": [] }));
            // An answer a call was given is told to nobody: the one message is the one above.
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(fake.told.lock().await.len(), 1);
        });
    }

    #[test]
    fn a_request_that_takes_no_answer_is_made_and_answered_at_once() {
        run(async {
            let Some((state, fake, _)) = faked("standing_tools").await else { return };
            let standing = said(call(&state, "create_request", arguments(json!({ "request": "The deploy is at noon.", "respondable": false }))).await);
            assert_eq!(standing["structuredContent"], json!({ "index": 0, "state": "standing" }));
            assert!(!fake.made.lock().await[0].respondable);
            // `true` is a request as one without it.
            let outgoing = said(call(&state, "create_request", arguments(json!({ "request": "Ready?", "respondable": true, "wait_seconds": 0 }))).await);
            assert_eq!(outgoing["structuredContent"], json!({ "index": 1, "state": "outgoing" }));
            assert!(fake.made.lock().await[1].respondable);
            // It can't be waited for or read.
            for name in ["wait_request", "read_request"] {
                let refused = said(call(&state, name, arguments(json!({ "index": 0 }))).await);
                assert_eq!((&refused["isError"], &refused["content"][0]["text"]), (&json!(true), &json!("request 0 takes no answer: it can't be waited for or read. `retract_request` takes it back")), "{name}");
            }
            let listed = said(call(&state, "list_requests", JsonObject::new()).await)["structuredContent"]["requests"].clone();
            assert_eq!((&listed[0]["index"], &listed[0]["state"], listed[0].get("delivered_to")), (&json!(0), &json!("standing"), None));
            assert_eq!((&listed[1]["index"], &listed[1]["state"]), (&json!(1), &json!("outgoing")));
            // Retracted, each is gone; again, it is not there.
            for index in [0, 1] {
                assert_eq!(said(call(&state, "retract_request", arguments(json!({ "index": index }))).await)["structuredContent"], json!({ "index": index, "retracted": true }));
            }
            assert_eq!(said(call(&state, "list_requests", JsonObject::new()).await)["structuredContent"], json!({ "requests": [] }));
            assert_eq!(call(&state, "retract_request", arguments(json!({ "index": 0 }))).await.is_error, Some(true));
        });
    }
}
